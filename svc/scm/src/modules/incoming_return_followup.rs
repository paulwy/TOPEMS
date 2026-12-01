//! 来料退货的后续处置（T79）。
//!
//! 退货单在 T76 只能发运、办结，货退回去之后就没有下文：供应商补发没有单据可跟，
//! 因不合格产生的扣款也没落账——财务来问"这笔退了多少、扣了多少钱"只能翻聊天记录。
//!
//! 本模块把退货的"善后"做成可跟的单据：
//! - 补发（replacement）：按退货量生成一张到货通知（`ASN-RET-{检验单号}`），
//!   直接回到收货流程，到货后照常检验；处置置为 done。
//! - 扣款（deduction）：登记扣款金额，处置置为 done，作为应付账款侧的凭据。
//! - 放弃（waived）：供应商已用别的方式赔了，留痕不留单。
//!
//! 规则：
//! - 只有已发运/已办结的退货单才能做后续（还在待发运就没真退走）；
//! - 补发数量必须大于 0 且不超过退货量；
//! - 同一张退货单每种处置只做一次，重复提交返回已有单据（幂等）。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub const FOLLOWUP_TYPES: [&str; 2] = ["replacement", "deduction"];

pub fn followup_type_label(value: &str) -> &'static str {
    match value {
        "replacement" => "供应商补发",
        "deduction" => "质量扣款",
        _ => "未知处置",
    }
}

pub fn followup_status_label(value: &str) -> &'static str {
    match value {
        "pending" => "待处理",
        "done" => "已闭环",
        "waived" => "已放弃",
        _ => "未知状态",
    }
}

/// 处置单号：一眼看出是哪张检验单、哪种处置。
pub fn followup_number(inspection_number: &str, followup_type: &str) -> String {
    let suffix = if followup_type == "deduction" {
        "D"
    } else {
        "R"
    };
    format!("RF-{inspection_number}-{suffix}")
}

/// 补发到货通知单号：与退货单同源，收发货两边都能对上。
pub fn replacement_notice_number(return_number: &str) -> String {
    format!("ASN-{return_number}")
}

/// 只有真的退走了（已发运/已办结）才谈得上补发与扣款。
#[must_use]
pub fn can_followup(return_status: &str) -> bool {
    return_status == "shipped" || return_status == "completed"
}

/// 补发数量校验：必须为正，且不能超过退货量。
pub fn validate_replacement(quantity: f64, return_quantity: f64) -> Result<(), &'static str> {
    if quantity <= 0.0 {
        return Err("补发数量必须大于 0");
    }
    if return_quantity > 0.0 && quantity > return_quantity + 1e-9 {
        return Err("补发数量不能超过退货数量");
    }
    Ok(())
}

/// 扣款金额校验：必须为正。
pub fn validate_deduction(amount: f64) -> Result<(), &'static str> {
    if amount <= 0.0 {
        return Err("扣款金额必须大于 0");
    }
    Ok(())
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/incoming-returns/{id}/followups",
            get(list_followups).post(create_followup),
        )
        .route("/return-followups/{id}/waive", post(waive_followup))
        .route("/return-followups", get(list_all_followups))
}

// ---------------------------------------------------------------------------
// 结构
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowupRow {
    pub id: String,
    pub followup_number: String,
    pub return_order_id: String,
    pub return_number: String,
    pub followup_type: String,
    pub followup_type_label: String,
    pub status: String,
    pub status_label: String,
    pub quantity: f64,
    pub amount: f64,
    pub received_quantity: f64,
    pub variance_quantity: f64,
    pub notice_id: Option<String>,
    pub notice_number: Option<String>,
    pub remark: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct FollowupQuery {
    pub status: Option<String>,
    pub followup_type: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowupList {
    pub items: Vec<FollowupRow>,
    pub total: i64,
    pub summary: FollowupSummary,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowupSummary {
    pub replacements: i64,
    pub deducted_amount: f64,
    pub pending: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateFollowupRequest {
    pub followup_type: String,
    pub quantity: Option<f64>,
    pub amount: Option<f64>,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct WaiveFollowupRequest {
    pub remark: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFollowupResult {
    pub id: String,
    pub followup_number: String,
    pub followup_type: String,
    pub status: String,
    pub notice_number: Option<String>,
    /// 是否新建（重复提交返回已有单据时 false）
    pub created: bool,
}

// ---------------------------------------------------------------------------
// 列表
// ---------------------------------------------------------------------------

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/incoming-returns/{id}/followups",
    params(("id" = String, Path, description = "退货单 ID")),
    responses(
        (status = 200, description = "退货单的处置列表", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn list_followups(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(return_id): Path<String>,
) -> ApiResponse<Vec<FollowupRow>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let rid = match Uuid::parse_str(&return_id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("退货单 ID 不合法".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立退货后续作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id::text AS id, followup_number, return_order_id::text AS return_order_id, \
                return_number, followup_type, status, quantity::float8 AS quantity, \
                amount::float8 AS amount, received_quantity::float8 AS received_quantity, \
                variance_quantity::float8 AS variance_quantity, notice_id::text AS notice_id, notice_number, \
                remark, completed_at, created_at \
         FROM scm.incoming_return_followups \
         WHERE tenant_id = $1::uuid AND return_order_id = $2 AND deleted_at IS NULL \
         ORDER BY created_at"
    ))
    .bind(tenant)
    .bind(rid)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => ApiResponse::success(rows.into_iter().map(map_row).collect(), "查询成功"),
        Err(e) => {
            tracing::error!("查询退货后续失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询退货后续失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/return-followups",
    responses(
        (status = 200, description = "退货后续处置列表（跨退货单）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn list_all_followups(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<FollowupQuery>,
) -> ApiResponse<FollowupList> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立退货后续作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * page_size;
    let keyword = query
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!("%{v}%"));

    // 条件组合用两条字面量 SQL，避免拼接（only_own_schema_query! 只认字面量）
    let (rows_result, count, summary) = if let Some(kw) = keyword {
        let rows = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT id::text AS id, followup_number, return_order_id::text AS return_order_id, \
                    return_number, followup_type, status, quantity::float8 AS quantity, \
                    amount::float8 AS amount, received_quantity::float8 AS received_quantity, \
                variance_quantity::float8 AS variance_quantity, notice_id::text AS notice_id, notice_number, \
                    remark, completed_at, created_at \
             FROM scm.incoming_return_followups \
             WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
               AND ($2::text IS NULL OR status = $2) \
               AND ($3::text IS NULL OR followup_type = $3) \
               AND (return_number ILIKE $4 OR notice_number ILIKE $4 OR followup_number ILIKE $4) \
             ORDER BY created_at DESC LIMIT $5 OFFSET $6"
        ))
        .bind(tenant)
        .bind(&query.status)
        .bind(&query.followup_type)
        .bind(kw)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
        let count = count_followups(&mut scope, tenant, &query, true).await;
        let summary = load_summary(&mut scope, tenant).await;
        (rows, count, summary)
    } else {
        let rows = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT id::text AS id, followup_number, return_order_id::text AS return_order_id, \
                    return_number, followup_type, status, quantity::float8 AS quantity, \
                    amount::float8 AS amount, received_quantity::float8 AS received_quantity, \
                variance_quantity::float8 AS variance_quantity, notice_id::text AS notice_id, notice_number, \
                    remark, completed_at, created_at \
             FROM scm.incoming_return_followups \
             WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
               AND ($2::text IS NULL OR status = $2) \
               AND ($3::text IS NULL OR followup_type = $3) \
             ORDER BY created_at DESC LIMIT $4 OFFSET $5"
        ))
        .bind(tenant)
        .bind(&query.status)
        .bind(&query.followup_type)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
        let count = count_followups(&mut scope, tenant, &query, false).await;
        let summary = load_summary(&mut scope, tenant).await;
        (rows, count, summary)
    };

    let rows = match rows_result {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询退货后续列表失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询退货后续失败", e));
        }
    };
    let count = count.unwrap_or_else(|| i64::try_from(rows.len()).unwrap_or(i64::MAX));
    let summary = summary.unwrap_or(FollowupSummary {
        replacements: 0,
        deducted_amount: 0.0,
        pending: 0,
    });

    ApiResponse::success(
        FollowupList {
            items: rows.into_iter().map(map_row).collect(),
            total: count,
            summary,
        },
        "查询成功",
    )
}

async fn count_followups(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
    query: &FollowupQuery,
    with_keyword: bool,
) -> Option<i64> {
    let rows = if with_keyword {
        sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT count(*)::bigint AS cnt FROM scm.incoming_return_followups \
             WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
               AND ($2::text IS NULL OR status = $2) \
               AND ($3::text IS NULL OR followup_type = $3) \
               AND (return_number ILIKE $4 OR notice_number ILIKE $4 OR followup_number ILIKE $4)"
        ))
        .bind(tenant)
        .bind(&query.status)
        .bind(&query.followup_type)
        .bind(
            query
                .keyword
                .as_deref()
                .map(str::trim)
                .map(|v| format!("%{v}%")),
        )
        .fetch_one(&mut *scope)
        .await
    } else {
        sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT count(*)::bigint AS cnt FROM scm.incoming_return_followups \
             WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
               AND ($2::text IS NULL OR status = $2) \
               AND ($3::text IS NULL OR followup_type = $3)"
        ))
        .bind(tenant)
        .bind(&query.status)
        .bind(&query.followup_type)
        .fetch_one(&mut *scope)
        .await
    };
    rows.ok().and_then(|r| r.try_get::<i64, _>("cnt").ok())
}

async fn load_summary(scope: &mut ScopedTxn<'_>, tenant: Uuid) -> Option<FollowupSummary> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT count(*) FILTER (WHERE followup_type = 'replacement' AND status <> 'waived')::bigint AS replacements, \
                COALESCE(sum(CASE WHEN followup_type = 'deduction' AND status = 'done' THEN amount ELSE 0 END), 0)::float8 AS deducted, \
                count(*) FILTER (WHERE status = 'pending')::bigint AS pending \
         FROM scm.incoming_return_followups \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(tenant)
    .fetch_one(&mut *scope)
    .await
    .ok()?;

    Some(FollowupSummary {
        replacements: row.try_get("replacements").unwrap_or(0),
        deducted_amount: round2(row.try_get("deducted").unwrap_or(0.0)),
        pending: row.try_get("pending").unwrap_or(0),
    })
}

fn map_row(row: sqlx::postgres::PgRow) -> FollowupRow {
    let followup_type: String = row.try_get("followup_type").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    FollowupRow {
        id: row.try_get("id").unwrap_or_default(),
        followup_number: row.try_get("followup_number").unwrap_or_default(),
        return_order_id: row.try_get("return_order_id").unwrap_or_default(),
        return_number: row.try_get("return_number").unwrap_or_default(),
        followup_type_label: followup_type_label(&followup_type).to_string(),
        followup_type,
        status_label: followup_status_label(&status).to_string(),
        status,
        quantity: row.try_get("quantity").unwrap_or(0.0),
        amount: row.try_get("amount").unwrap_or(0.0),
        received_quantity: row.try_get("received_quantity").unwrap_or(0.0),
        variance_quantity: row.try_get("variance_quantity").unwrap_or(0.0),
        notice_id: row.try_get("notice_id").ok().flatten(),
        notice_number: row.try_get("notice_number").ok().flatten(),
        remark: row.try_get("remark").ok().flatten(),
        completed_at: row
            .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("completed_at")
            .ok()
            .flatten()
            .map(|v| v.to_rfc3339()),
        created_at: row
            .try_get::<chrono::DateTime<chrono::Utc>, _>("created_at")
            .map(|v| v.to_rfc3339())
            .unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// 创建处置
// ---------------------------------------------------------------------------

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/incoming-returns/{id}/followups",
    params(("id" = String, Path, description = "退货单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "登记退货后续处置（供应商补发/质量扣款）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn create_followup(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(return_id): Path<String>,
    Json(req): Json<CreateFollowupRequest>,
) -> ApiResponse<CreateFollowupResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let rid = match Uuid::parse_str(&return_id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("退货单 ID 不合法".into()))
        }
    };

    let followup_type = req.followup_type.trim().to_string();
    if !FOLLOWUP_TYPES.contains(&followup_type.as_str()) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "处置类型只能是 replacement（补发）或 deduction（扣款）".into(),
        ));
    }

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立退货后续作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    // 读退货单：要状态、退货量、物料、供应商、仓库，补发通知要靠这些字段
    let order = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT o.id::text AS id, o.return_number, o.inspection_number, \
                o.notice_id::text AS notice_id, o.notice_number, \
                COALESCE(o.purchase_order_number, n.purchase_order_number) AS purchase_order_number, \
                COALESCE(o.supplier_id, n.supplier_id)::text AS supplier_id, \
                COALESCE(o.supplier_name, n.supplier_name) AS supplier_name, \
                COALESCE(o.warehouse_id, n.warehouse_id)::text AS warehouse_id, \
                COALESCE(o.warehouse_name, n.warehouse_name) AS warehouse_name, \
                o.material_code, o.material_name, o.unit, o.status, \
                o.return_quantity::float8 AS return_quantity \
         FROM scm.incoming_return_orders o \
         LEFT JOIN scm.incoming_notices n ON n.id = o.notice_id AND n.tenant_id = o.tenant_id \
         WHERE o.tenant_id = $1::uuid AND o.id = $2 AND o.deleted_at IS NULL"
    ))
    .bind(tenant)
    .bind(rid)
    .fetch_optional(&mut scope)
    .await;

    let order = match order {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("退货单不存在".into())),
        Err(e) => {
            tracing::error!("读取退货单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("读取退货单失败", e));
        }
    };

    let return_status: String = order.try_get("status").unwrap_or_default();
    if !can_followup(&return_status) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有已发运或已办结的退货单才能做后续处置（还没退走，谈不上补发与扣款）".into(),
        ));
    }

    let return_number: String = order.try_get("return_number").unwrap_or_default();
    let inspection_number: String = order
        .try_get::<Option<String>, _>("inspection_number")
        .ok()
        .flatten()
        .unwrap_or_else(|| return_number.clone());
    let number = followup_number(&inspection_number, &followup_type);

    // 幂等：同退货单同类型已存在，直接返回
    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id::text AS id, followup_number, followup_type, status, notice_number \
         FROM scm.incoming_return_followups \
         WHERE tenant_id = $1::uuid AND return_order_id = $2 AND followup_type = $3 \
           AND deleted_at IS NULL AND status <> 'waived' LIMIT 1"
    ))
    .bind(tenant)
    .bind(rid)
    .bind(&followup_type)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or(None);

    if let Some(row) = existing {
        return ApiResponse::success(
            CreateFollowupResult {
                id: row.try_get("id").unwrap_or_default(),
                followup_number: row.try_get("followup_number").unwrap_or_default(),
                followup_type: row.try_get("followup_type").unwrap_or_default(),
                status: row.try_get("status").unwrap_or_default(),
                notice_number: row.try_get("notice_number").ok().flatten(),
                created: false,
            },
            "该退货单已登记过同类处置",
        );
    }

    let now = Utc::now();
    let return_quantity: f64 = order.try_get("return_quantity").unwrap_or(0.0);

    let (quantity, amount, notice_id, notice_number, status, completed_at) = if followup_type
        == "replacement"
    {
        let quantity = req.quantity.unwrap_or(return_quantity);
        if let Err(msg) = validate_replacement(quantity, return_quantity) {
            return ApiResponse::from(TopemsError::ValidationFailed(msg.into()));
        }
        let notice_number = replacement_notice_number(&return_number);
        // 同一退货单只会有一张补发通知：放弃后重新登记时复用，避免单号冲突
        let existing_notice = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT id::text AS id FROM scm.incoming_notices \
             WHERE tenant_id = $1::uuid AND notice_number = $2 LIMIT 1"
        ))
        .bind(tenant)
        .bind(&notice_number)
        .fetch_optional(&mut scope)
        .await
        .ok()
        .flatten()
        .and_then(|row| row.try_get::<String, _>("id").ok());

        if let Some(notice_id) = existing_notice {
            return finish_replacement(
                &mut scope,
                tenant,
                rid,
                &return_number,
                &number,
                &followup_type,
                quantity,
                notice_id,
                notice_number,
                req.remark.as_deref(),
                now,
            )
            .await;
        }

        // 生成到货通知，回到正常的收货/检验流程
        let notice = sqlx::query(only_own_schema_query!(
                "scm",
                "INSERT INTO scm.incoming_notices \
                 (tenant_id, notice_number, purchase_order_number, supplier_id, supplier_name, \
                  warehouse_id, warehouse_name, status, total_quantity, inspection_required, \
                  remarks, created_at, updated_at) \
                 VALUES ($1::uuid, $2, $3, $4::uuid, $5, $6::uuid, $7, 'pending', $8, true, $9, $10, $10) \
                 RETURNING id::text AS id"
            ))
            .bind(tenant)
            .bind(&notice_number)
            .bind(order.try_get::<Option<String>, _>("purchase_order_number").ok().flatten())
            .bind(order.try_get::<Option<String>, _>("supplier_id").ok().flatten())
            .bind(order.try_get::<Option<String>, _>("supplier_name").ok().flatten())
            .bind(order.try_get::<Option<String>, _>("warehouse_id").ok().flatten())
            .bind(order.try_get::<Option<String>, _>("warehouse_name").ok().flatten())
            .bind(quantity)
            .bind(format!("供应商补发（来源退货单 {return_number}）"))
            .bind(now)
            .fetch_one(&mut scope)
            .await;

        let notice_id: String = match notice {
            Ok(row) => row.try_get("id").unwrap_or_default(),
            Err(e) => {
                tracing::error!("生成补发到货通知失败: {}", e);
                return ApiResponse::from(TopemsError::internal("生成补发到货通知失败", e));
            }
        };
        (
            quantity,
            0.0,
            Some(notice_id),
            Some(notice_number),
            "pending".to_string(),
            None,
        )
    } else {
        let amount = req.amount.unwrap_or(0.0);
        if let Err(msg) = validate_deduction(amount) {
            return ApiResponse::from(TopemsError::ValidationFailed(msg.into()));
        }
        (
            return_quantity,
            round2(amount),
            None,
            None,
            "done".to_string(),
            Some(now),
        )
    };

    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.incoming_return_followups \
         (tenant_id, return_order_id, return_number, followup_number, followup_type, status, \
          quantity, amount, notice_id, notice_number, remark, completed_at, created_at, updated_at) \
         VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8, $9::uuid, $10, $11, $12, $13, $13) \
         RETURNING id::text AS id"
    ))
    .bind(tenant)
    .bind(rid)
    .bind(&return_number)
    .bind(&number)
    .bind(&followup_type)
    .bind(&status)
    .bind(quantity)
    .bind(amount)
    .bind(notice_id)
    .bind(&notice_number)
    .bind(req.remark.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(completed_at)
    .bind(now)
    .fetch_one(&mut scope)
    .await;

    match inserted {
        Ok(row) => ApiResponse::success(
            CreateFollowupResult {
                id: row.try_get("id").unwrap_or_default(),
                followup_number: number,
                followup_type: followup_type.clone(),
                status,
                notice_number,
                created: true,
            },
            if followup_type == "replacement" {
                "已生成补发到货通知"
            } else {
                "扣款已登记"
            },
        ),
        Err(e) => {
            tracing::error!("登记退货后续失败: {}", e);
            ApiResponse::from(TopemsError::internal("登记退货后续失败", e))
        }
    }
}

/// 补发：写入处置单并回填到货通知（放弃后重新登记时复用原通知）。
#[allow(clippy::too_many_arguments)]
async fn finish_replacement(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
    return_order_id: Uuid,
    return_number: &str,
    number: &str,
    followup_type: &str,
    quantity: f64,
    notice_id: String,
    notice_number: String,
    remark: Option<&str>,
    now: chrono::DateTime<Utc>,
) -> ApiResponse<CreateFollowupResult> {
    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.incoming_return_followups \
         (tenant_id, return_order_id, return_number, followup_number, followup_type, status, \
          quantity, amount, notice_id, notice_number, remark, completed_at, created_at, updated_at) \
         VALUES ($1::uuid, $2, $3, $4, $5, 'pending', $6, 0, $7::uuid, $8, $9, NULL, $10, $10) \
         RETURNING id::text AS id"
    ))
    .bind(tenant)
    .bind(return_order_id)
    .bind(return_number)
    .bind(number)
    .bind(followup_type)
    .bind(quantity)
    .bind(notice_id)
    .bind(&notice_number)
    .bind(remark.map(str::trim).filter(|v| !v.is_empty()))
    .bind(now)
    .fetch_one(&mut *scope)
    .await;

    match inserted {
        Ok(row) => ApiResponse::success(
            CreateFollowupResult {
                id: row.try_get("id").unwrap_or_default(),
                followup_number: number.to_string(),
                followup_type: followup_type.to_string(),
                status: "pending".to_string(),
                notice_number: Some(notice_number),
                created: true,
            },
            "已生成补发到货通知",
        ),
        Err(e) => {
            tracing::error!("登记退货后续失败: {}", e);
            ApiResponse::from(TopemsError::internal("登记退货后续失败", e))
        }
    }
}

// ---------------------------------------------------------------------------
// 放弃
// ---------------------------------------------------------------------------

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/return-followups/{id}/waive",
    params(("id" = String, Path, description = "处置 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "放弃一条退货后续处置", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn waive_followup(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(followup_id): Path<String>,
    Json(req): Json<WaiveFollowupRequest>,
) -> ApiResponse<CreateFollowupResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let fid = match Uuid::parse_str(&followup_id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("处置 ID 不合法".into())),
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立退货后续作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_return_followups \
         SET status = 'waived', followup_number = followup_number || '-W', \
             remark = COALESCE($3, remark), updated_at = $4 \
         WHERE tenant_id = $1::uuid AND id = $2 AND deleted_at IS NULL AND status <> 'waived'"
    ))
    .bind(tenant)
    .bind(fid)
    .bind(
        req.remark
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .bind(Utc::now())
    .execute(&mut scope)
    .await;

    match updated {
        Ok(res) if res.rows_affected() > 0 => {
            let row = sqlx::query(only_own_schema_query!(
                "scm",
                "SELECT id::text AS id, followup_number, followup_type, status, notice_number \
                 FROM scm.incoming_return_followups \
                 WHERE tenant_id = $1::uuid AND id = $2"
            ))
            .bind(tenant)
            .bind(fid)
            .fetch_one(&mut scope)
            .await
            .ok();
            match row {
                Some(row) => ApiResponse::success(
                    CreateFollowupResult {
                        id: row.try_get("id").unwrap_or_default(),
                        followup_number: row.try_get("followup_number").unwrap_or_default(),
                        followup_type: row.try_get("followup_type").unwrap_or_default(),
                        status: row.try_get("status").unwrap_or_default(),
                        notice_number: row.try_get("notice_number").ok().flatten(),
                        created: false,
                    },
                    "已标记放弃",
                ),
                None => ApiResponse::from(TopemsError::ResourceNotFound("处置记录不存在".into())),
            }
        }
        Ok(_) => ApiResponse::from(TopemsError::ResourceNotFound("处置记录不存在".into())),
        Err(e) => {
            tracing::error!("放弃退货后续失败: {}", e);
            ApiResponse::from(TopemsError::internal("放弃退货后续失败", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_traceable_to_inspection() {
        assert_eq!(
            followup_number("IQC20261130", "replacement"),
            "RF-IQC20261130-R"
        );
        assert_eq!(
            followup_number("IQC20261130", "deduction"),
            "RF-IQC20261130-D"
        );
        assert_eq!(
            replacement_notice_number("RET-IQC20261130"),
            "ASN-RET-IQC20261130"
        );
    }

    #[test]
    fn only_shipped_or_completed_can_be_followed_up() {
        assert!(!can_followup("pending"), "还没退走不能补发");
        assert!(can_followup("shipped"));
        assert!(can_followup("completed"));
        assert!(!can_followup(""));
    }

    #[test]
    fn replacement_quantity_is_bounded_by_return() {
        assert!(validate_replacement(10.0, 10.0).is_ok());
        assert!(validate_replacement(5.0, 10.0).is_ok());
        assert!(validate_replacement(0.0, 10.0).is_err());
        assert!(validate_replacement(-1.0, 10.0).is_err());
        assert!(validate_replacement(11.0, 10.0).is_err());
    }

    #[test]
    fn deduction_must_be_positive() {
        assert!(validate_deduction(120.5).is_ok());
        assert!(validate_deduction(0.0).is_err());
        assert!(validate_deduction(-3.0).is_err());
    }

    #[test]
    fn labels_are_human_readable() {
        assert_eq!(followup_type_label("replacement"), "供应商补发");
        assert_eq!(followup_type_label("deduction"), "质量扣款");
        assert_eq!(followup_status_label("pending"), "待处理");
        assert_eq!(followup_status_label("done"), "已闭环");
        assert_eq!(followup_status_label("waived"), "已放弃");
    }
}
