//! 资质催办超期升级（T104）。
//!
//! T102 能发起催办，T103 让超期进了画像并给"该升级"的建议。但建议点下去只是回到台账：
//! 再催一遍没人记次数，要冻结还得去冻结台账把供应商重选一遍、理由重敲一遍，
//! 于是超期的催办单就永远挂在 open，例会上一遍遍出现。
//!
//! 这里补最后一段：
//! - 台账：只列在催的，把超期天数、催过几回、建议升到哪一档摆在一起按时限排；
//! - 再催一次：记次数、把期望回传日往后推（默认 7 天），留一条痕；
//! - 升级：14 天内先催，14 天以上可升级冻结（直接落冻结记录、供应商转 inactive），
//!   30 天以上建议转退出评估。升级必须写理由。

// 计数/长度转换（Vec::len() → i64/f64、序号 → i32 等）：来源都是内存集合长度或行数，
// 量级远小于 2^53 且非负，不存在截断与符号风险；沿用 delivery_receipt.rs 的既有约定。
#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/cert-escalations", get(board))
        .route("/suppliers/certificate-requests/{id}/remind", post(remind))
        .route(
            "/suppliers/certificate-requests/{id}/escalate",
            post(escalate),
        )
}

// ===================== 纯判定 =====================

/// 再催一次默认多给 7 天：比首次的 14 天短，逼出结论。
pub const REMIND_EXTEND_DAYS: i64 = 7;
/// 超过这个天数，光催已经没用了，该上冻结。
pub const FREEZE_AFTER_DAYS: i64 = 14;
/// 拖到一个月还拿不出资质，这家大概率进不了合格名录。
pub const EXIT_AFTER_DAYS: i64 = 30;

/// 按超期天数给建议档位：先催 → 冻结 → 退出评估。
#[must_use]
pub fn suggested_level(overdue_days: i64) -> &'static str {
    if overdue_days >= EXIT_AFTER_DAYS {
        "exit_review"
    } else if overdue_days >= FREEZE_AFTER_DAYS {
        "freeze"
    } else if overdue_days > 0 {
        "remind"
    } else {
        "none"
    }
}

/// 允许的升级档位：只有冻结和退出评估。
#[must_use]
pub fn normalize_escalate_level(raw: Option<&str>) -> Option<&'static str> {
    match raw.map(|v| v.trim().to_ascii_lowercase()) {
        Some(ref v) if v == "freeze" => Some("freeze"),
        Some(ref v) if v == "exit_review" => Some("exit_review"),
        _ => None,
    }
}

/// 再催后新的期望回传日；天数收敛在 3~30 天，免得被推成"下个季度"。
#[must_use]
pub fn next_due(today: NaiveDate, extend_days: Option<i64>) -> NaiveDate {
    let days = extend_days.unwrap_or(REMIND_EXTEND_DAYS).clamp(3, 30);
    today + chrono::Duration::days(days)
}

// ===================== 数据 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationRow {
    pub request_id: String,
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: Option<String>,
    pub cert_type: Option<String>,
    pub cert_name: Option<String>,
    pub owner: Option<String>,
    pub due_date: Option<String>,
    /// 已超期天数，0 = 还没到期
    pub overdue_days: i64,
    pub remind_count: i64,
    pub last_reminded_at: Option<String>,
    /// 已升级到哪一档（空 = 还没升）
    pub escalated_level: Option<String>,
    pub escalated_at: Option<String>,
    /// 按超期天数算出来的建议档：none / remind / freeze / exit_review
    pub suggested_level: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationSummary {
    pub open_count: i64,
    pub overdue_count: i64,
    pub escalated_count: i64,
    /// 升级过的催办单里，已经真的冻结了的家数
    pub frozen_count: i64,
    pub max_overdue_days: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationBoard {
    pub summary: EscalationSummary,
    pub items: Vec<EscalationRow>,
    pub remind_extend_days: i64,
    pub freeze_after_days: i64,
    pub exit_after_days: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemindRequest {
    pub extend_days: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalateRequest {
    pub level: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalateResult {
    pub item: EscalationRow,
    pub level: String,
    /// 冻结是否真的生效（exit_review 只留痕，不动供应商状态）
    pub supplier_status: String,
    pub blocks_order: bool,
    /// T105：冻完马上要知道这家的在途订单怎么处理
    pub inflight_orders: i64,
    pub inflight_amount: f64,
    pub hint: String,
}

fn to_row(r: &sqlx::postgres::PgRow) -> EscalationRow {
    let overdue_days: i64 = r.try_get("overdue_days").unwrap_or(0);
    EscalationRow {
        request_id: r.try_get("request_id").unwrap_or_default(),
        supplier_id: r.try_get("supplier_id").unwrap_or_default(),
        supplier_no: r.try_get("supplier_no").ok(),
        supplier_name: r.try_get("supplier_name").ok(),
        cert_type: r.try_get("cert_type").ok(),
        cert_name: r.try_get("cert_name").ok(),
        owner: r.try_get("owner").ok(),
        due_date: r.try_get("due_date").ok(),
        overdue_days,
        remind_count: r.try_get("remind_count").unwrap_or(0),
        last_reminded_at: r.try_get("last_reminded_at").ok(),
        escalated_level: r.try_get("escalated_level").ok(),
        escalated_at: r.try_get("escalated_at").ok(),
        suggested_level: suggested_level(overdue_days).to_string(),
    }
}

// ===================== 端点 =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/cert-escalations",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/suppliers/cert-escalations"), (status = 500, description = "服务内部错误")),
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<EscalationBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }

    // 超期越久排越前：例会从最上面开始过
    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id::text AS request_id,
               r.supplier_id::text AS supplier_id,
               r.supplier_no,
               r.supplier_name,
               r.cert_type,
               r.cert_name,
               r.owner,
               to_char(r.due_date, 'YYYY-MM-DD') AS due_date,
               COALESCE(GREATEST(CURRENT_DATE - r.due_date, 0), 0)::bigint AS overdue_days,
               r.remind_count::bigint AS remind_count,
               to_char(r.last_reminded_at, 'YYYY-MM-DD HH24:MI') AS last_reminded_at,
               r.escalated_level,
               (SELECT to_char(e.acted_at, 'YYYY-MM-DD HH24:MI')
                  FROM scm.supplier_cert_escalations e
                 WHERE e.request_id = r.id AND e.action = 'escalate' AND e.deleted_at IS NULL
                 ORDER BY e.acted_at DESC LIMIT 1) AS escalated_at
        FROM scm.supplier_certificate_requests r
        WHERE r.deleted_at IS NULL AND r.status = 'open'
        ORDER BY overdue_days DESC, r.due_date NULLS LAST
        LIMIT 200
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load escalations", e)),
    };
    let items: Vec<EscalationRow> = rows.iter().map(to_row).collect();

    let open_count = items.len() as i64;
    let overdue_count = items.iter().filter(|i| i.overdue_days > 0).count() as i64;
    let escalated_count = items.iter().filter(|i| i.escalated_level.is_some()).count() as i64;
    let frozen_count = items
        .iter()
        .filter(|i| i.escalated_level.as_deref() == Some("freeze"))
        .count() as i64;
    let max_overdue_days = items.iter().map(|i| i.overdue_days).max().unwrap_or(0);

    ApiResponse::success(
        EscalationBoard {
            summary: EscalationSummary {
                open_count,
                overdue_count,
                escalated_count,
                frozen_count,
                max_overdue_days,
            },
            items,
            remind_extend_days: REMIND_EXTEND_DAYS,
            freeze_after_days: FREEZE_AFTER_DAYS,
            exit_after_days: EXIT_AFTER_DAYS,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/certificate-requests/{id}/remind",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /suppliers/certificate-requests/{id}/remind"), (status = 500, description = "服务内部错误")),
)]
pub async fn remind(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<Json<RemindRequest>>,
) -> ApiResponse<EscalationRow> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let Some(rid) = parse_id(&id) else {
        return ApiResponse::from(TopemsError::ValidationFailed("催办单号不合法".into()));
    };
    let req = body.map(|b| b.0).unwrap_or(RemindRequest {
        extend_days: None,
        note: None,
    });

    let item = match load_one(&mut **txn, rid).await {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("催办单不存在或已收口".into()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load request", e)),
    };

    let today = chrono::Local::now().date_naive();
    let due = next_due(today, req.extend_days);

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_certificate_requests
        SET remind_count = remind_count + 1,
            last_reminded_at = now(),
            due_date = $2,
            updated_at = now()
        WHERE id = $1::uuid AND status = 'open' AND deleted_at IS NULL
        "#
    ))
    .bind(rid)
    .bind(due)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("update request", e));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_cert_escalations
            (tenant_id, supplier_id, supplier_no, supplier_name, request_id, cert_type,
             cert_name, action, overdue_days, remind_count, note, acted_by)
        VALUES ($1::uuid, $2::uuid, $3, $4, $5::uuid, $6, $7, 'remind', $8, $9, $10, $11)
        "#
    ))
    .bind(tenant)
    .bind(parse_uuid(&item.supplier_id))
    .bind(&item.supplier_no)
    .bind(&item.supplier_name)
    .bind(rid)
    .bind(&item.cert_type)
    .bind(&item.cert_name)
    .bind(item.overdue_days as i32)
    .bind(item.remind_count as i32 + 1)
    .bind(clean_note(&req.note))
    .bind(claims.sub.parse::<Uuid>().ok())
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert remind log", e));
    }

    let updated = match load_one(&mut **txn, rid).await {
        Ok(Some(v)) => v,
        Ok(None) => return ApiResponse::server_error("催办单读回失败"),
        Err(e) => return ApiResponse::from(TopemsError::internal("reload request", e)),
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit remind", e));
        }
    }
    ApiResponse::success(updated, "已再催一次")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/certificate-requests/{id}/escalate",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /suppliers/certificate-requests/{id}/escalate"), (status = 500, description = "服务内部错误")),
)]
pub async fn escalate(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<Json<EscalateRequest>>,
) -> ApiResponse<EscalateResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let Some(rid) = parse_id(&id) else {
        return ApiResponse::from(TopemsError::ValidationFailed("催办单号不合法".into()));
    };
    let req = body.map(|b| b.0).unwrap_or(EscalateRequest {
        level: None,
        note: None,
    });
    let Some(level) = normalize_escalate_level(req.level.as_deref()) else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "升级只能选 freeze（冻结）或 exit_review（退出评估）".into(),
        ));
    };
    let note = clean_note(&req.note);
    if note.as_deref().is_none_or(|v| v.chars().count() < 4) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "升级要写清为什么（至少 4 个字）".into(),
        ));
    }

    let item = match load_one(&mut **txn, rid).await {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("催办单不存在或已收口".into()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load request", e)),
    };
    if item.overdue_days <= 0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "还没到期望回传日，先催一次再说".into(),
        ));
    }
    if item.escalated_level.is_some() {
        return ApiResponse::from(TopemsError::ValidationFailed("这条已经升级过了".into()));
    }

    let mut supplier_status = String::from("active");
    let mut blocks_order = false;
    // T105：不管升不升级，先把这家的在途单摆出来，让人知道冻完还要处置什么
    let (inflight_orders, inflight_amount) =
        match load_inflight(&mut **txn, &item.supplier_id).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("load inflight orders", e)),
        };
    if level == "freeze" {
        // 冻结直接落记录，别让人再去冻结台账重填一遍
        let supplier = match sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT status, COALESCE(name, '') AS name
            FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL
            "#
        ))
        .bind(parse_uuid(&item.supplier_id))
        .fetch_optional(&mut **txn)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => {
                return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into()));
            }
            Err(e) => return ApiResponse::from(TopemsError::internal("load supplier", e)),
        };
        supplier_status = supplier
            .try_get("status")
            .unwrap_or_else(|_| "active".into());
        if supplier_status == "inactive" {
            blocks_order = true;
        } else {
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                INSERT INTO scm.supplier_freeze_records
                    (id, tenant_id, supplier_id, supplier_no, supplier_name, action, level,
                     previous_status, reason, owner, status, created_by, source, source_ref,
                     created_at, updated_at)
                VALUES ($1::uuid, $2::uuid, $3::uuid, $4, $5, 'freeze', 'suspended', $6, $7,
                        $8, 'frozen', $9, 'cert_escalation', $10::uuid, now(), now())
                "#
            ))
            .bind(Uuid::new_v4())
            .bind(tenant)
            .bind(parse_uuid(&item.supplier_id))
            .bind(&item.supplier_no)
            .bind(&item.supplier_name)
            .bind(&supplier_status)
            .bind(format!(
                "资质催办超期 {} 天未回传，升级冻结。{}",
                item.overdue_days,
                note.clone().unwrap_or_default()
            ))
            .bind(&item.owner)
            .bind(claims.sub.parse::<Uuid>().ok())
            .bind(rid)
            .execute(&mut **txn)
            .await
            {
                return ApiResponse::from(TopemsError::internal("insert freeze", e));
            }
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                UPDATE scm.suppliers SET status = 'inactive', updated_at = now()
                WHERE id = $1::uuid
                "#
            ))
            .bind(parse_uuid(&item.supplier_id))
            .execute(&mut **txn)
            .await
            {
                return ApiResponse::from(TopemsError::internal("update supplier", e));
            }
            supplier_status = "inactive".into();
            blocks_order = true;
        }
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_cert_escalations
            (tenant_id, supplier_id, supplier_no, supplier_name, request_id, cert_type,
             cert_name, action, level, overdue_days, remind_count, note, acted_by)
        VALUES ($1::uuid, $2::uuid, $3, $4, $5::uuid, $6, $7, 'escalate', $8, $9, $10, $11, $12)
        "#
    ))
    .bind(tenant)
    .bind(parse_uuid(&item.supplier_id))
    .bind(&item.supplier_no)
    .bind(&item.supplier_name)
    .bind(rid)
    .bind(&item.cert_type)
    .bind(&item.cert_name)
    .bind(level)
    .bind(item.overdue_days as i32)
    .bind(item.remind_count as i32)
    .bind(&note)
    .bind(claims.sub.parse::<Uuid>().ok())
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert escalation", e));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_certificate_requests
        SET escalated_level = $2, updated_at = now()
        WHERE id = $1::uuid
        "#
    ))
    .bind(rid)
    .bind(level)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("mark escalated", e));
    }

    let updated = match load_one(&mut **txn, rid).await {
        Ok(Some(v)) => v,
        Ok(None) => return ApiResponse::server_error("催办单读回失败"),
        Err(e) => return ApiResponse::from(TopemsError::internal("reload request", e)),
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit escalate", e));
        }
    }

    let hint = if level == "freeze" {
        freeze_hint(inflight_orders, inflight_amount)
    } else {
        "已转退出评估：去供应商退出交接做 8 项体检，体检通过再执行退出".to_string()
    };
    ApiResponse::success(
        EscalateResult {
            item: updated,
            level: level.to_string(),
            supplier_status,
            blocks_order,
            inflight_orders,
            inflight_amount,
            hint: hint.clone(),
        },
        &hint,
    )
}

// ===================== 工具 =====================

/// 冻完的提示要把在途代价说清楚：没人提醒就会一直躺到交货。
#[must_use]
pub fn freeze_hint(inflight_orders: i64, inflight_amount: f64) -> String {
    if inflight_orders > 0 {
        format!(
            "已冻结：这家不能再下新单，还有 {} 单在途（约 ¥{:.0}）等你去冻结台账处置",
            inflight_orders, inflight_amount
        )
    } else {
        "已冻结：这家不能再下新单，当前没有在途订单".to_string()
    }
}

/// 在途口径与冻结台账保持一致：已审批、已确认、待审批。
async fn load_inflight(
    txn: &mut sqlx::PgConnection,
    supplier_id: &str,
) -> Result<(i64, f64), sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS cnt,
               COALESCE(SUM(total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND status = ANY($2::text[])
        "#
    ))
    .bind(parse_uuid(supplier_id))
    .bind(super::supplier_freeze::INFLIGHT_STATUSES.to_vec())
    .fetch_one(&mut *txn)
    .await?;
    Ok((
        row.try_get("cnt").unwrap_or(0),
        row.try_get("amount").unwrap_or(0.0),
    ))
}

async fn load_one(
    txn: &mut sqlx::PgConnection,
    rid: Uuid,
) -> Result<Option<EscalationRow>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id::text AS request_id,
               r.supplier_id::text AS supplier_id,
               r.supplier_no,
               r.supplier_name,
               r.cert_type,
               r.cert_name,
               r.owner,
               to_char(r.due_date, 'YYYY-MM-DD') AS due_date,
               COALESCE(GREATEST(CURRENT_DATE - r.due_date, 0), 0)::bigint AS overdue_days,
               r.remind_count::bigint AS remind_count,
               to_char(r.last_reminded_at, 'YYYY-MM-DD HH24:MI') AS last_reminded_at,
               r.escalated_level,
               (SELECT to_char(e.acted_at, 'YYYY-MM-DD HH24:MI')
                  FROM scm.supplier_cert_escalations e
                 WHERE e.request_id = r.id AND e.action = 'escalate' AND e.deleted_at IS NULL
                 ORDER BY e.acted_at DESC LIMIT 1) AS escalated_at
        FROM scm.supplier_certificate_requests r
        WHERE r.deleted_at IS NULL AND r.status = 'open' AND r.id = $1::uuid
        LIMIT 1
        "#
    ))
    .bind(rid)
    .fetch_optional(&mut *txn)
    .await?;
    Ok(row.as_ref().map(to_row))
}

fn parse_id(raw: &str) -> Option<Uuid> {
    Uuid::parse_str(raw.trim()).ok()
}

fn parse_uuid(raw: &str) -> Option<Uuid> {
    Uuid::parse_str(raw.trim()).ok()
}

fn clean_note(raw: &Option<String>) -> Option<String> {
    raw.as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overdue_grading_matches_timeline() {
        assert_eq!(suggested_level(0), "none");
        assert_eq!(suggested_level(1), "remind");
        assert_eq!(suggested_level(13), "remind");
        assert_eq!(suggested_level(14), "freeze");
        assert_eq!(suggested_level(29), "freeze");
        assert_eq!(suggested_level(30), "exit_review");
        assert_eq!(suggested_level(120), "exit_review");
    }

    #[test]
    fn escalate_accepts_only_two_levels() {
        assert_eq!(normalize_escalate_level(Some("FREEZE")), Some("freeze"));
        assert_eq!(
            normalize_escalate_level(Some(" exit_review ")),
            Some("exit_review")
        );
        assert_eq!(normalize_escalate_level(Some("remind")), None);
        assert_eq!(normalize_escalate_level(Some("")), None);
        assert_eq!(normalize_escalate_level(None), None);
    }

    #[test]
    fn freeze_hint_counts_inflight_orders() {
        let none = freeze_hint(0, 0.0);
        assert!(none.contains("没有在途订单"));

        let some = freeze_hint(3, 6909.0);
        assert!(some.contains("3 单在途"));
        assert!(some.contains("6909"));
    }

    #[test]
    fn next_due_defaults_to_a_week() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(
            next_due(today, None),
            NaiveDate::from_ymd_opt(2026, 12, 8).unwrap()
        );
        // 太短逼不出结果，太长又变回"季度再说"
        assert_eq!(
            next_due(today, Some(1)),
            NaiveDate::from_ymd_opt(2026, 12, 4).unwrap()
        );
        assert_eq!(
            next_due(today, Some(90)),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
    }
}
