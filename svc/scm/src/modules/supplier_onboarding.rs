#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::as_conversions
)]
//! 供应商准入 → 供应商档案建档闭环（T61）。
//!
//! 准入页早就有「提交 → 审批 → 激活」三个动作，但 `activate-supplier` 只做了一件事：
//! 把 `scm.supplier_admissions.status` 从 `approved` 改成 `active`。
//! `scm.suppliers` 里一行都不会多出来 —— 也就是说一家新供应商"准入通过并激活"之后，
//! 采购下单选供应商时根本选不到它，整个准入流程没有下游。
//!
//! 本模块把最后一个环节接上：
//! - `GET  /api/scm/supplier-onboarding/overview`         准入漏斗（各状态数量/待建档/建档率）
//! - `GET  /api/scm/supplier-onboarding/{id}/profile`     建档预览（准入字段 → 供应商字段 + 冲突检测）
//! - `POST /api/scm/supplier-onboarding/{id}/materialize` 建供应商档案（新档 or 关联同名已有）
//!
//! 建档语义：
//! 1. 只接受 `approved` / `active` 的准入单，其它状态直接拒绝；
//! 2. 幂等 —— 准入单已有 `supplier_id` 时不再建档，原样返回既有档案；
//! 3. 同名供应商已存在时不硬塞重复主数据，返回冲突并要求前端改用「关联已有」；
//! 4. 建档或关联成功后回写 `supplier_admissions.supplier_id`，并把状态推到 `active`。
//!
//! 口径：一律 `deleted_at IS NULL`；数量显式 `::int8`，比率在 Rust 侧算完再出。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/supplier-onboarding/overview", get(overview))
        .route("/supplier-onboarding/{id}/profile", get(profile))
        .route("/supplier-onboarding/{id}/materialize", post(materialize))
}

/// 能建供应商档案的准入状态：已审批（还没激活）与已激活（激活了但没建档）。
pub const MATERIALIZABLE_STATUSES: [&str; 2] = ["approved", "active"];

#[must_use]
pub fn status_allows_materialize(status: &str) -> bool {
    let normalized = status.trim().to_ascii_lowercase();
    MATERIALIZABLE_STATUSES
        .iter()
        .any(|value| *value == normalized)
}

/// 自动生成的供应商编码：`SUP-ONB-0001`，与手工/SRM 同步的 `SUP-*` 区分开。
#[must_use]
pub fn next_supplier_code(seq: u32) -> String {
    format!("SUP-ONB-{:04}", seq)
}

/// 建档率（百分比，保留一位小数）：已建档 / 已进入可建档阶段的准入单。
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 计数→比率，量级远小于 2^53
pub fn materialization_rate(materialized: i64, eligible: i64) -> f64 {
    if eligible <= 0 {
        return 0.0;
    }
    let raw = materialized as f64 / eligible as f64 * 100.0;
    (raw * 10.0).round() / 10.0
}

/// 审批通过后还没建档的天数（未来时间与空值都算 0，避免出现负数挂账）。
#[must_use]
pub fn waiting_days(approved_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> i64 {
    match approved_at {
        Some(at) => (now - at).num_days().max(0),
        None => 0,
    }
}

/// 建档前置校验：返回 `Some(原因)` 表示不能建档。
#[must_use]
pub fn profile_block_reason(status: &str, already_linked: bool) -> Option<&'static str> {
    if already_linked {
        return Some("该准入单已建过供应商档案");
    }
    if !status_allows_materialize(status) {
        return Some("只有已审批或已激活的准入单能建供应商档案");
    }
    None
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingOverview {
    pub total: i64,
    pub draft: i64,
    pub pending: i64,
    pub approved: i64,
    pub rejected: i64,
    pub active: i64,
    /// 已审批/已激活但还没有供应商档案 —— 准入白走的那批。
    pub awaiting_profile: i64,
    pub materialized: i64,
    /// 建档率：materialized / (materialized + awaiting_profile)。
    pub materialization_rate: f64,
    pub recent: Vec<PendingProfileItem>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingProfileItem {
    pub id: String,
    pub admission_no: String,
    pub supplier_name: String,
    pub status: String,
    pub supplier_category: Option<String>,
    pub applicant: Option<String>,
    pub approved_at: Option<String>,
    pub waiting_days: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingProfile {
    pub admission: AdmissionView,
    pub proposed: ProposedSupplier,
    pub already_materialized: bool,
    pub supplier: Option<LinkedSupplier>,
    pub conflicts: Vec<SupplierConflict>,
    pub can_materialize: bool,
    pub block_reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdmissionView {
    pub id: String,
    pub admission_no: String,
    pub supplier_name: String,
    pub short_name: Option<String>,
    pub contact_person: Option<String>,
    pub contact_phone: Option<String>,
    pub contact_email: Option<String>,
    pub address: Option<String>,
    pub tax_registration: Option<String>,
    pub business_license: Option<String>,
    pub legal_representative: Option<String>,
    pub supplier_category: Option<String>,
    pub risk_level: Option<String>,
    pub status: String,
    pub applicant: Option<String>,
    pub approved_at: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposedSupplier {
    pub code: String,
    pub name: String,
    pub legal_name: Option<String>,
    pub category: Option<String>,
    pub status: String,
    pub risk_level: String,
    pub tax_id: Option<String>,
    pub address: Option<String>,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LinkedSupplier {
    pub id: String,
    pub code: Option<String>,
    pub name: String,
    pub status: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SupplierConflict {
    pub supplier_id: String,
    pub supplier_code: Option<String>,
    pub supplier_name: String,
    /// `same_name` / `same_tax_id`
    pub reason: String,
}

#[derive(Debug, Deserialize, Default, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MaterializeRequest {
    /// 冲突时改用「关联已有供应商」，传已有供应商 id。
    #[serde(default)]
    pub existing_supplier_id: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub level: Option<String>,
    #[serde(default)]
    pub remarks: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializeResult {
    pub created: bool,
    pub linked_existing: bool,
    pub admission_id: String,
    pub admission_no: String,
    pub supplier: LinkedSupplier,
    pub message: String,
}

fn fmt_ts(row: &sqlx::postgres::PgRow, column: &str) -> Option<String> {
    row.try_get::<Option<DateTime<Utc>>, _>(column)
        .ok()
        .flatten()
        .map(|v| v.to_rfc3339())
}

async fn load_conflicts(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    name: &str,
    tax_id: &str,
) -> Result<Vec<SupplierConflict>, sqlx::Error> {
    let rows =
        sqlx::query_as::<_, (String, Option<String>, String, String)>(only_own_schema_query!(
            "scm",
            r#"
            SELECT id::text, code, name, 'same_name'::text AS reason
            FROM scm.suppliers
            WHERE deleted_at IS NULL AND tenant_id = $1::uuid
              AND lower(btrim(name)) = lower(btrim($2))
            UNION ALL
            SELECT id::text, code, name, 'same_tax_id'::text AS reason
            FROM scm.suppliers
            WHERE deleted_at IS NULL AND tenant_id = $1::uuid
              AND $3 <> '' AND tax_id = $3
            "#
        ))
        .bind(tenant)
        .bind(name.trim())
        .bind(tax_id.trim())
        .fetch_all(&mut *txn)
        .await?;

    Ok(rows
        .into_iter()
        .map(|(id, code, name, reason)| SupplierConflict {
            supplier_id: id,
            supplier_code: code,
            supplier_name: name,
            reason,
        })
        .collect())
}

async fn next_code(txn: &mut sqlx::PgConnection, tenant: Uuid) -> Result<String, sqlx::Error> {
    for seq in 1..=9999u32 {
        let candidate = next_supplier_code(seq);
        let exists: Option<(i32,)> = sqlx::query_as(only_own_schema_query!(
            "scm",
            "SELECT 1 FROM scm.suppliers WHERE code = $1 AND tenant_id = $2::uuid LIMIT 1"
        ))
        .bind(&candidate)
        .bind(tenant)
        .fetch_optional(&mut *txn)
        .await?;
        if exists.is_none() {
            return Ok(candidate);
        }
    }
    Ok(format!("SUP-ONB-{}", Utc::now().timestamp()))
}

/// 准入漏斗。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier-onboarding:read"])),
    path = "/supplier-onboarding/overview",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-onboarding"
)]
pub async fn overview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OnboardingOverview> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier-onboarding:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let status_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
            SELECT status,
                   count(*)::int8 AS total,
                   count(*) FILTER (WHERE supplier_id IS NOT NULL)::int8 AS linked
            FROM scm.supplier_admissions
            WHERE deleted_at IS NULL AND tenant_id = $1::uuid
            GROUP BY status
            "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let status_rows = match status_rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("supplier onboarding overview failed: {}", e);
            return ApiResponse::server_error("统计供应商准入失败");
        }
    };

    let mut draft = 0i64;
    let mut pending = 0i64;
    let mut approved = 0i64;
    let mut rejected = 0i64;
    let mut active = 0i64;
    let mut linked_total = 0i64;
    for row in &status_rows {
        let status: String = row.try_get("status").unwrap_or_default();
        let total: i64 = row.try_get("total").unwrap_or(0);
        let linked: i64 = row.try_get("linked").unwrap_or(0);
        linked_total += linked;
        match status.as_str() {
            "draft" => draft = total,
            "pending" => pending = total,
            "approved" => approved = total,
            "rejected" => rejected = total,
            "active" => active = total,
            _ => {}
        }
    }

    // 待建档 = 已审批/已激活里还没有 supplier_id 的；已建档 = 有 supplier_id 的。
    let awaiting_profile = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
            SELECT count(*)::int8 FROM scm.supplier_admissions
            WHERE deleted_at IS NULL AND tenant_id = $1::uuid
              AND supplier_id IS NULL AND status IN ('approved', 'active')
            "#
    ))
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        0
    });

    let recent_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
            SELECT id::text, admission_no, supplier_name, status, supplier_category,
                   applicant, approved_at
            FROM scm.supplier_admissions
            WHERE deleted_at IS NULL AND tenant_id = $1::uuid
              AND supplier_id IS NULL AND status IN ('approved', 'active')
            ORDER BY approved_at NULLS LAST, created_at DESC
            LIMIT 5
            "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let recent_rows = match recent_rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("supplier onboarding recent failed: {}", e);
            return ApiResponse::server_error("统计待建档准入单失败");
        }
    };

    let now = Utc::now();
    let recent: Vec<PendingProfileItem> = recent_rows
        .iter()
        .map(|row| PendingProfileItem {
            id: row.try_get("id").unwrap_or_default(),
            admission_no: row.try_get("admission_no").unwrap_or_default(),
            supplier_name: row.try_get("supplier_name").unwrap_or_default(),
            status: row.try_get("status").unwrap_or_default(),
            supplier_category: row.try_get("supplier_category").ok().flatten(),
            applicant: row.try_get("applicant").ok().flatten(),
            approved_at: fmt_ts(row, "approved_at"),
            waiting_days: waiting_days(
                row.try_get::<Option<DateTime<Utc>>, _>("approved_at")
                    .ok()
                    .flatten(),
                now,
            ),
        })
        .collect();

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("supplier onboarding overview commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let total = draft + pending + approved + rejected + active;
    ApiResponse::success(
        OnboardingOverview {
            total,
            draft,
            pending,
            approved,
            rejected,
            active,
            awaiting_profile,
            materialized: linked_total,
            materialization_rate: materialization_rate(
                linked_total,
                linked_total + awaiting_profile,
            ),
            recent,
        },
        "查询成功",
    )
}

/// 建档预览。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier-onboarding:read"])),
    path = "/supplier-onboarding/{id}/profile",
    params(
        ("id" = uuid::Uuid, Path, description = "id"),
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-onboarding"
)]
pub async fn profile(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OnboardingProfile> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier-onboarding:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let admission_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::bad_request("无效的供应商准入 ID");
        }
    };

    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
            SELECT id::text, admission_no, supplier_name, short_name, contact_person,
                   contact_phone, contact_email, address, tax_registration, business_license,
                   legal_representative, supplier_category, risk_level, status, applicant,
                   approved_at, remarks, supplier_id::text AS supplier_id
            FROM scm.supplier_admissions
            WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
            "#
    ))
    .bind(admission_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("供应商准入单不存在"),
        Err(e) => {
            tracing::error!("supplier onboarding profile failed: {}", e);
            return ApiResponse::server_error("查询准入单失败");
        }
    };

    let supplier_id: Option<String> = row.try_get("supplier_id").ok().flatten();
    let supplier_name: String = row.try_get("supplier_name").unwrap_or_default();
    let tax_registration: Option<String> = row.try_get("tax_registration").ok().flatten();
    let status: String = row.try_get("status").unwrap_or_default();
    let remarks: Option<String> = row.try_get("remarks").ok().flatten();
    let risk_level: Option<String> = row.try_get("risk_level").ok().flatten();
    let category: Option<String> = row.try_get("supplier_category").ok().flatten();

    let supplier = if let Some(sid) = supplier_id.as_deref() {
        match Uuid::parse_str(sid) {
            Ok(uuid) => sqlx::query(
                only_own_schema_query!(
                    "scm",
                    "SELECT id::text, code, name, status FROM scm.suppliers WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
                ),
            )
            .bind(uuid)
            .bind(tenant)
            .fetch_optional(&mut **txn)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
                None
            })
            .map(|r| LinkedSupplier {
                id: r.try_get("id").unwrap_or_default(),
                code: r.try_get("code").ok().flatten(),
                name: r.try_get("name").unwrap_or_default(),
                status: r.try_get("status").unwrap_or_default(),
            }),
            Err(_) => None,
        }
    } else {
        None
    };

    let conflicts = if supplier.is_some() {
        Vec::new()
    } else {
        match load_conflicts(
            txn,
            tenant,
            &supplier_name,
            tax_registration.as_deref().unwrap_or_default(),
        )
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("supplier onboarding conflicts failed: {}", e);
                return ApiResponse::server_error("检测供应商冲突失败");
            }
        }
    };

    let auto_code = match next_code(txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("supplier onboarding next code failed: {}", e);
            return ApiResponse::server_error("生成供应商编码失败");
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("supplier onboarding profile commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let already_materialized = supplier.is_some();
    let block = profile_block_reason(&status, already_materialized);

    ApiResponse::success(
        OnboardingProfile {
            admission: AdmissionView {
                id: row.try_get("id").unwrap_or_default(),
                admission_no: row.try_get("admission_no").unwrap_or_default(),
                supplier_name: supplier_name.clone(),
                short_name: row.try_get("short_name").ok().flatten(),
                contact_person: row.try_get("contact_person").ok().flatten(),
                contact_phone: row.try_get("contact_phone").ok().flatten(),
                contact_email: row.try_get("contact_email").ok().flatten(),
                address: row.try_get("address").ok().flatten(),
                tax_registration: tax_registration.clone(),
                business_license: row.try_get("business_license").ok().flatten(),
                legal_representative: row.try_get("legal_representative").ok().flatten(),
                supplier_category: category.clone(),
                risk_level: risk_level.clone(),
                status: status.clone(),
                applicant: row.try_get("applicant").ok().flatten(),
                approved_at: fmt_ts(&row, "approved_at"),
                remarks: remarks.clone(),
            },
            proposed: ProposedSupplier {
                code: auto_code,
                name: supplier_name,
                legal_name: row.try_get("short_name").ok().flatten(),
                category,
                status: "active".to_string(),
                risk_level: risk_level.unwrap_or_else(|| "medium".to_string()),
                tax_id: tax_registration,
                address: row.try_get("address").ok().flatten(),
                contact_person: row.try_get("contact_person").ok().flatten(),
                phone: row.try_get("contact_phone").ok().flatten(),
                email: row.try_get("contact_email").ok().flatten(),
                remarks: remarks.or_else(|| {
                    row.try_get::<String, _>("admission_no")
                        .ok()
                        .map(|no| format!("由供应商准入 {} 建档", no))
                }),
            },
            already_materialized,
            supplier,
            conflicts,
            can_materialize: block.is_none(),
            block_reason: block.map(str::to_string),
        },
        "查询成功",
    )
}

/// 建档（或关联已有供应商）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier-onboarding:write"])),
    request_body = MaterializeRequest,
    path = "/supplier-onboarding/{id}/materialize",
    params(
        ("id" = uuid::Uuid, Path, description = "id"),
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-onboarding"
)]
pub async fn materialize(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    body: Option<axum::Json<MaterializeRequest>>,
) -> ApiResponse<MaterializeResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:supplier-onboarding:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let admission_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("无效的供应商准入 ID"),
    };
    let req = body.map(|axum::Json(b)| b).unwrap_or_default();

    // 锁住准入单，避免并发双击建出两份档案。
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
            SELECT id::text, admission_no, supplier_name, short_name, contact_person,
                   contact_phone, contact_email, address, tax_registration, supplier_category,
                   risk_level, status, remarks, supplier_id::text AS supplier_id
            FROM scm.supplier_admissions
            WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
            FOR UPDATE
            "#
    ))
    .bind(admission_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("供应商准入单不存在"),
        Err(e) => {
            tracing::error!("supplier onboarding lock admission failed: {}", e);
            return ApiResponse::server_error("读取准入单失败");
        }
    };

    let admission_no: String = row.try_get("admission_no").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    let linked_id: Option<String> = row.try_get("supplier_id").ok().flatten();

    // 已建档：幂等返回。
    if let Some(sid) = linked_id.as_deref() {
        if let Ok(supplier_uuid) = Uuid::parse_str(sid) {
            let existing = sqlx::query(
                only_own_schema_query!(
                    "scm",
                    "SELECT id::text, code, name, status FROM scm.suppliers WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
                ),
            )
            .bind(supplier_uuid)
            .bind(tenant)
            .fetch_optional(&mut **txn)
            .await;

            if let Ok(Some(r)) = existing {
                let supplier = LinkedSupplier {
                    id: r.try_get("id").unwrap_or_default(),
                    code: r.try_get("code").ok().flatten(),
                    name: r.try_get("name").unwrap_or_default(),
                    status: r.try_get("status").unwrap_or_default(),
                };
                if let Some(t) = guard.take() {
                    let _ = t.commit().await;
                }
                return ApiResponse::success(
                    MaterializeResult {
                        created: false,
                        linked_existing: true,
                        admission_id: id.clone(),
                        admission_no,
                        supplier,
                        message: "该准入单已经建过供应商档案，未重复建档".to_string(),
                    },
                    "已存在供应商档案",
                );
            }
        }
    }

    if !status_allows_materialize(&status) {
        return ApiResponse::bad_request("只有已审批或已激活的准入单能建供应商档案");
    }

    // 模式二：直接关联到已有供应商（同名冲突时走这条）。
    if let Some(existing_raw) = req.existing_supplier_id.as_deref() {
        let existing_id = match Uuid::parse_str(existing_raw) {
            Ok(v) => v,
            Err(_) => return ApiResponse::bad_request("无效的已有供应商 ID"),
        };
        let existing = sqlx::query(
            only_own_schema_query!(
                "scm",
                "SELECT id::text, code, name, status FROM scm.suppliers WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
            ),
        )
        .bind(existing_id)
        .bind(tenant)
        .fetch_optional(&mut **txn)
        .await;

        let existing = match existing {
            Ok(Some(r)) => LinkedSupplier {
                id: r.try_get("id").unwrap_or_default(),
                code: r.try_get("code").ok().flatten(),
                name: r.try_get("name").unwrap_or_default(),
                status: r.try_get("status").unwrap_or_default(),
            },
            Ok(None) => return ApiResponse::not_found("要关联的供应商不存在"),
            Err(e) => {
                tracing::error!("supplier onboarding link existing failed: {}", e);
                return ApiResponse::server_error("读取供应商失败");
            }
        };

        let updated = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
                UPDATE scm.supplier_admissions
                SET supplier_id = $1, status = 'active', updated_at = now()
                WHERE id = $2 AND deleted_at IS NULL AND tenant_id = $3::uuid
                "#
        ))
        .bind(existing_id)
        .bind(admission_id)
        .bind(tenant)
        .execute(&mut **txn)
        .await;

        if let Err(e) = updated {
            tracing::error!("supplier onboarding link update failed: {}", e);
            return ApiResponse::server_error("关联供应商失败");
        }
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("supplier onboarding link commit failed: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
        }
        return ApiResponse::success(
            MaterializeResult {
                created: false,
                linked_existing: true,
                admission_id: id.clone(),
                admission_no: admission_no.clone(),
                supplier: existing.clone(),
                message: format!("已把准入单 {} 关联到供应商 {}", admission_no, existing.name),
            },
            "关联成功",
        );
    }

    // 模式一：新建供应商档案。
    let supplier_name: String = row.try_get("supplier_name").unwrap_or_default();
    let tax_id: Option<String> = row.try_get("tax_registration").ok().flatten();
    let conflicts = match load_conflicts(
        txn,
        tenant,
        &supplier_name,
        tax_id.as_deref().unwrap_or_default(),
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("supplier onboarding materialize conflicts failed: {}", e);
            return ApiResponse::server_error("检测供应商冲突失败");
        }
    };
    if let Some(hit) = conflicts.first() {
        let label = if hit.reason == "same_name" {
            "同名"
        } else {
            "同税号"
        };
        return ApiResponse::bad_request(&format!(
            "已存在{}供应商 {}（{}），请改用「关联已有供应商」",
            label,
            hit.supplier_name,
            hit.supplier_code.clone().unwrap_or_else(|| "-".to_string())
        ));
    }

    let code = match req.code.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => v.to_string(),
        None => match next_code(txn, tenant).await {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("supplier onboarding code failed: {}", e);
                return ApiResponse::server_error("生成供应商编码失败");
            }
        },
    };

    let level = req
        .level
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("C");
    let remarks = req
        .remarks
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .or_else(|| {
            Some(format!(
                "由供应商准入 {} 建档；业务范围：{}",
                admission_no,
                row.try_get::<Option<String>, _>("remarks")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "-".to_string())
            ))
        });
    let created_by = Uuid::parse_str(&claims.sub).ok();
    let risk_level: String = row
        .try_get::<Option<String>, _>("risk_level")
        .ok()
        .flatten()
        .unwrap_or_else(|| "medium".to_string());

    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
            INSERT INTO scm.suppliers (
                id, supplier_no, code, name, legal_name, category, status, risk_level,
                tax_id, address, contact_person, phone, email, level, remarks,
                tenant_id, created_by, created_at, updated_at
            ) VALUES (
                gen_random_uuid(), $1::text, $1::text, $2, $3, $4, 'active', $5,
                $6, $7, $8, $9, $10, $11, $12,
                $13::uuid, $14, now(), now()
            )
            RETURNING id::text, code, name, status
            "#
    ))
    .bind(&code)
    .bind(&supplier_name)
    .bind(
        row.try_get::<Option<String>, _>("short_name")
            .ok()
            .flatten(),
    )
    .bind(
        row.try_get::<Option<String>, _>("supplier_category")
            .ok()
            .flatten(),
    )
    .bind(&risk_level)
    .bind(&tax_id)
    .bind(row.try_get::<Option<String>, _>("address").ok().flatten())
    .bind(
        row.try_get::<Option<String>, _>("contact_person")
            .ok()
            .flatten(),
    )
    .bind(
        row.try_get::<Option<String>, _>("contact_phone")
            .ok()
            .flatten(),
    )
    .bind(
        row.try_get::<Option<String>, _>("contact_email")
            .ok()
            .flatten(),
    )
    .bind(level)
    .bind(&remarks)
    .bind(tenant)
    .bind(created_by)
    .fetch_one(&mut **txn)
    .await;

    let supplier = match inserted {
        Ok(r) => LinkedSupplier {
            id: r.try_get("id").unwrap_or_default(),
            code: r.try_get("code").ok().flatten(),
            name: r.try_get("name").unwrap_or_default(),
            status: r.try_get("status").unwrap_or_default(),
        },
        Err(e) => {
            tracing::error!("supplier onboarding insert failed: {}", e);
            return ApiResponse::server_error("创建供应商档案失败");
        }
    };

    let supplier_uuid = match Uuid::parse_str(&supplier.id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::server_error("供应商档案 ID 异常"),
    };

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
            UPDATE scm.supplier_admissions
            SET supplier_id = $1, status = 'active', updated_at = now()
            WHERE id = $2 AND deleted_at IS NULL AND tenant_id = $3::uuid
            "#
    ))
    .bind(supplier_uuid)
    .bind(admission_id)
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    if let Err(e) = updated {
        tracing::error!("supplier onboarding bind admission failed: {}", e);
        return ApiResponse::server_error("回写准入单失败");
    }

    // 建档即补推 MDM：工作流写路径也必须经主数据唯一写入口，
    // 否则 scm.suppliers 多出一条、mdm_suppliers 永远缺这家（T130 手工补推擦屁股）。
    // 失败只落 sync_error 并告警，不让准入审批因主数据服务抖动而失败。
    let pushed = match state.db.scope_with(txn).await {
        Ok(mut scope) => {
            super::supplier_mdm_sync::push_in_txn(&mut scope, tenant, supplier_uuid, None).await
        }
        Err(e) => Err(format!("建立 MDM 同步作用域失败: {e}")),
    };
    if let Err(e) = pushed {
        tracing::warn!("supplier onboarding push to MDM failed: {}", e);
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("supplier onboarding materialize commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        MaterializeResult {
            created: true,
            linked_existing: false,
            admission_id: id,
            admission_no: admission_no.clone(),
            supplier: supplier.clone(),
            message: format!(
                "已为{}建立供应商档案 {}，状态 active",
                supplier.name,
                supplier.code.clone().unwrap_or_default()
            ),
        },
        "建档成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn only_approved_and_active_can_materialize() {
        assert!(status_allows_materialize("approved"));
        assert!(status_allows_materialize(" ACTIVE "));
        assert!(!status_allows_materialize("draft"));
        assert!(!status_allows_materialize("pending"));
        assert!(!status_allows_materialize("rejected"));
        assert!(!status_allows_materialize(""));
    }

    #[test]
    fn supplier_code_is_padded_and_namespaced() {
        assert_eq!(next_supplier_code(1), "SUP-ONB-0001");
        assert_eq!(next_supplier_code(42), "SUP-ONB-0042");
        assert_eq!(next_supplier_code(9999), "SUP-ONB-9999");
    }

    #[test]
    fn materialization_rate_handles_zero_and_rounding() {
        assert_eq!(materialization_rate(0, 0), 0.0);
        assert_eq!(materialization_rate(1, 0), 0.0);
        assert_eq!(materialization_rate(1, 2), 50.0);
        assert_eq!(materialization_rate(1, 3), 33.3);
        assert_eq!(materialization_rate(3, 3), 100.0);
    }

    #[test]
    fn waiting_days_never_negative() {
        let now = Utc::now();
        assert_eq!(waiting_days(None, now), 0);
        assert_eq!(waiting_days(Some(now - Duration::days(3)), now), 3);
        assert_eq!(waiting_days(Some(now + Duration::days(2)), now), 0);
    }

    #[test]
    fn block_reason_prioritises_already_linked() {
        assert_eq!(
            profile_block_reason("approved", true),
            Some("该准入单已建过供应商档案")
        );
        assert_eq!(
            profile_block_reason("draft", false),
            Some("只有已审批或已激活的准入单能建供应商档案")
        );
        assert_eq!(profile_block_reason("approved", false), None);
    }

    fn _assert_materializable_set_stable() {
        assert_eq!(MATERIALIZABLE_STATUSES, ["approved", "active"]);
    }
}
