//! 来料退货单（T76）。
//!
//! T74 的 `return` 处置只把结论写进检验单：货要退给谁、退了多少、退到哪一步了，
//! 系统里没有任何单据可跟。采购问"这批退了吗"，只能靠人问仓库。
//!
//! 这里把退货做成真正的单据：
//! - 处置选退货时自动生成 `RET-{检验单号}`（一张检验单一张退货单，重复生成幂等）；
//! - 状态机 pending（待发运）→ shipped（已发运）→ completed（已办结）；
//! - 列表带状态汇总，可按状态、单号、物料、供应商筛选，能按退货量统计。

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
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{
    check_permission, check_scm_code, require_tenant_bind, ModulePermission,
};

/// 退货单状态：待发运 / 已发运 / 已办结。
pub const RETURN_STATUSES: [&str; 3] = ["pending", "shipped", "completed"];

pub fn return_status_label(value: &str) -> &'static str {
    match value {
        "pending" => "待发运",
        "shipped" => "已发运",
        "completed" => "已办结",
        _ => "未知状态",
    }
}

/// 退货单号：与检验单一一对应，一眼看出是哪张检验单退的。
pub fn return_order_number(inspection_number: &str) -> String {
    format!("RET-{inspection_number}")
}

/// 能否确认发运：只有待发运的能发。
pub fn can_ship(status: &str) -> bool {
    status == "pending"
}

/// 能否办结：只有已发运的能办结（没发运就办结 = 账实不符）。
pub fn can_complete(status: &str) -> bool {
    status == "shipped"
}

#[derive(Debug)]
pub(crate) struct ReturnOrderDraft {
    pub tenant: Uuid,
    pub inspection_id: Uuid,
    pub inspection_number: String,
    pub notice_id: Option<Uuid>,
    pub notice_number: Option<String>,
    pub purchase_order_number: Option<String>,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub batch_number: Option<String>,
    pub return_quantity: f64,
    pub reason: Option<String>,
    pub now: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug)]
pub(crate) struct ReturnOrderRef {
    pub id: Uuid,
    pub number: String,
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/incoming-returns", get(list_return_orders))
        .route("/incoming-returns/{id}/ship", post(ship_return_order))
        .route(
            "/incoming-returns/{id}/complete",
            post(complete_return_order),
        )
}

/// 生成退货单。同一张检验单重复调用返回已有单据，不重复建单。
pub(crate) async fn create_return_order(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    draft: ReturnOrderDraft,
) -> Result<ReturnOrderRef, String> {
    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, return_number FROM scm.incoming_return_orders \
         WHERE tenant_id = $1::uuid AND inspection_id = $2 AND deleted_at IS NULL \
         LIMIT 1"
    ))
    .bind(draft.tenant)
    .bind(draft.inspection_id)
    .fetch_optional(&mut *scope)
    .await;

    match existing {
        Ok(Some(row)) => {
            return Ok(ReturnOrderRef {
                id: row.try_get("id").unwrap_or_default(),
                number: row.try_get("return_number").unwrap_or_default(),
            })
        }
        Ok(None) => {}
        Err(e) => return Err(format!("查询退货单失败: {e}")),
    }

    let number = return_order_number(&draft.inspection_number);
    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.incoming_return_orders \
         (tenant_id, return_number, inspection_id, inspection_number, notice_id, notice_number, \
          purchase_order_number, supplier_id, supplier_name, warehouse_id, warehouse_name, \
          material_code, material_name, specification, unit, batch_number, return_quantity, \
          reason, status, created_at, updated_at) \
         VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
                 $12, $13, $14, $15, $16, $17, $18, 'pending', $19, $19) \
         RETURNING id"
    ))
    .bind(draft.tenant)
    .bind(&number)
    .bind(draft.inspection_id)
    .bind(&draft.inspection_number)
    .bind(draft.notice_id)
    .bind(&draft.notice_number)
    .bind(&draft.purchase_order_number)
    .bind(draft.supplier_id)
    .bind(&draft.supplier_name)
    .bind(draft.warehouse_id)
    .bind(&draft.warehouse_name)
    .bind(&draft.material_code)
    .bind(&draft.material_name)
    .bind(&draft.specification)
    .bind(&draft.unit)
    .bind(&draft.batch_number)
    .bind(draft.return_quantity)
    .bind(&draft.reason)
    .bind(draft.now)
    .fetch_one(&mut *scope)
    .await;

    match inserted {
        Ok(row) => Ok(ReturnOrderRef {
            id: row.try_get("id").unwrap_or_default(),
            number,
        }),
        Err(e) => Err(format!("生成退货单失败: {e}")),
    }
}

#[derive(Debug, Deserialize)]
pub struct ReturnOrderQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReturnOrderRow {
    pub id: String,
    pub return_number: String,
    pub inspection_number: Option<String>,
    pub notice_number: Option<String>,
    pub purchase_order_number: Option<String>,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub warehouse_name: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub batch_number: Option<String>,
    pub return_quantity: f64,
    pub reason: Option<String>,
    pub status: String,
    pub status_label: String,
    pub shipped_at: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReturnStatusBucket {
    pub status: String,
    pub label: String,
    pub count: i64,
    pub quantity: f64,
}

#[derive(Debug, Serialize)]
pub struct ReturnOrderSummary {
    pub total: i64,
    pub pending: i64,
    pub shipped: i64,
    pub completed: i64,
    pub total_quantity: f64,
    pub buckets: Vec<ReturnStatusBucket>,
}

#[derive(Debug, Serialize)]
pub struct ReturnOrderList {
    pub items: Vec<ReturnOrderRow>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
    pub summary: ReturnOrderSummary,
}

fn row_to_json(row: &sqlx::postgres::PgRow) -> ReturnOrderRow {
    let status: String = row.try_get("status").unwrap_or_default();
    ReturnOrderRow {
        id: row
            .try_get::<Uuid, _>("id")
            .map(|v| v.to_string())
            .unwrap_or_default(),
        return_number: row.try_get("return_number").unwrap_or_default(),
        inspection_number: row.try_get("inspection_number").ok(),
        notice_number: row.try_get("notice_number").ok(),
        purchase_order_number: row.try_get("purchase_order_number").ok(),
        supplier_id: row
            .try_get::<Option<Uuid>, _>("supplier_id")
            .ok()
            .flatten()
            .map(|v| v.to_string()),
        supplier_name: row.try_get("supplier_name").ok(),
        warehouse_name: row.try_get("warehouse_name").ok(),
        material_code: row.try_get("material_code").ok(),
        material_name: row.try_get("material_name").ok(),
        specification: row.try_get("specification").ok(),
        unit: row.try_get("unit").ok(),
        batch_number: row.try_get("batch_number").ok(),
        return_quantity: row.try_get("return_quantity").unwrap_or(0.0),
        reason: row.try_get("reason").ok(),
        status_label: return_status_label(&status).to_string(),
        status,
        shipped_at: row
            .try_get::<Option<chrono::DateTime<Utc>>, _>("shipped_at")
            .ok()
            .flatten()
            .map(|v| v.to_rfc3339()),
        completed_at: row
            .try_get::<Option<chrono::DateTime<Utc>>, _>("completed_at")
            .ok()
            .flatten()
            .map(|v| v.to_rfc3339()),
        created_at: row
            .try_get::<Option<chrono::DateTime<Utc>>, _>("created_at")
            .ok()
            .flatten()
            .map(|v| v.to_rfc3339()),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/incoming-returns",
    responses(
        (status = 200, description = "来料退货单列表", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn list_return_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<ReturnOrderQuery>,
) -> ApiResponse<ReturnOrderList> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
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
            tracing::error!("建立退货单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * page_size;
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != "all")
        .map(str::to_string);
    let keyword = query
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, return_number, inspection_number, notice_number, purchase_order_number, \
                supplier_id, supplier_name, warehouse_name, material_code, material_name, \
                specification, unit, batch_number, return_quantity::float8 AS return_quantity, \
                reason, status, shipped_at, completed_at, created_at \
         FROM scm.incoming_return_orders \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
           AND ($2::text IS NULL OR status = $2) \
           AND ($3::text IS NULL OR return_number ILIKE '%' || $3 || '%' \
                OR inspection_number ILIKE '%' || $3 || '%' \
                OR material_code ILIKE '%' || $3 || '%' \
                OR material_name ILIKE '%' || $3 || '%' \
                OR supplier_name ILIKE '%' || $3 || '%') \
         ORDER BY created_at DESC \
         LIMIT $4 OFFSET $5"
    ))
    .bind(tenant)
    .bind(&status)
    .bind(&keyword)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询退货单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询退货单失败", e));
        }
    };

    let total_row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT count(*)::bigint AS total FROM scm.incoming_return_orders \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
           AND ($2::text IS NULL OR status = $2) \
           AND ($3::text IS NULL OR return_number ILIKE '%' || $3 || '%' \
                OR inspection_number ILIKE '%' || $3 || '%' \
                OR material_code ILIKE '%' || $3 || '%' \
                OR material_name ILIKE '%' || $3 || '%' \
                OR supplier_name ILIKE '%' || $3 || '%')"
    ))
    .bind(tenant)
    .bind(&status)
    .bind(&keyword)
    .fetch_one(&mut scope)
    .await;

    let total: i64 = total_row
        .ok()
        .and_then(|r| r.try_get::<i64, _>("total").ok())
        .unwrap_or(0);

    // 汇总不受筛选影响：给的是全局库存（待发运/已发运/已办结）一眼看清
    let buckets = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT status, count(*)::bigint AS cnt, \
                COALESCE(sum(return_quantity), 0)::float8 AS quantity \
         FROM scm.incoming_return_orders \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
         GROUP BY status"
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await;

    let mut summary = ReturnOrderSummary {
        total: 0,
        pending: 0,
        shipped: 0,
        completed: 0,
        total_quantity: 0.0,
        buckets: RETURN_STATUSES
            .iter()
            .map(|s| ReturnStatusBucket {
                status: s.to_string(),
                label: return_status_label(s).to_string(),
                count: 0,
                quantity: 0.0,
            })
            .collect(),
    };
    if let Ok(rows) = buckets {
        for row in rows {
            let s: String = row.try_get("status").unwrap_or_default();
            let cnt: i64 = row.try_get("cnt").unwrap_or(0);
            let qty: f64 = row.try_get("quantity").unwrap_or(0.0);
            summary.total += cnt;
            summary.total_quantity += qty;
            match s.as_str() {
                "pending" => summary.pending = cnt,
                "shipped" => summary.shipped = cnt,
                "completed" => summary.completed = cnt,
                _ => {}
            }
            if let Some(bucket) = summary.buckets.iter_mut().find(|b| b.status == s) {
                bucket.count = cnt;
                bucket.quantity = qty;
            }
        }
    }

    let items: Vec<ReturnOrderRow> = rows.iter().map(row_to_json).collect();
    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        ReturnOrderList {
            items,
            total,
            page,
            page_size,
            summary,
        },
        "ok",
    )
}

#[derive(Debug, Deserialize, Default)]
pub struct ReturnActionRequest {
    pub remark: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ReturnActionResult {
    pub id: String,
    pub return_number: String,
    pub status: String,
    pub status_label: String,
    pub changed: bool,
}

async fn advance_status(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    tenant: Uuid,
    id: Uuid,
    from: &str,
    to: &str,
    remark: Option<&str>,
    now: chrono::DateTime<Utc>,
) -> Result<(String, String, bool), TopemsError> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, return_number, status FROM scm.incoming_return_orders \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| TopemsError::internal("查询退货单失败", e))?;

    let Some(row) = row else {
        return Err(TopemsError::ResourceNotFound("退货单不存在".to_string()));
    };
    let number: String = row.try_get("return_number").unwrap_or_default();
    let current: String = row.try_get("status").unwrap_or_default();

    // 已经到目标态：幂等返回，不重复写时间戳
    if current == to {
        return Ok((number, to.to_string(), false));
    }
    if current != from {
        return Err(TopemsError::ValidationFailed(format!(
            "退货单当前是{}，不能执行该操作",
            return_status_label(&current)
        )));
    }

    let updated = if to == "shipped" {
        sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.incoming_return_orders SET status = $3, shipped_at = $4, \
             remark = COALESCE($5, remark), updated_at = $4 \
             WHERE id = $1 AND tenant_id = $2::uuid"
        ))
        .bind(id)
        .bind(tenant)
        .bind(to)
        .bind(now)
        .bind(remark)
        .execute(&mut *scope)
        .await
    } else {
        sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.incoming_return_orders SET status = $3, completed_at = $4, \
             remark = COALESCE($5, remark), updated_at = $4 \
             WHERE id = $1 AND tenant_id = $2::uuid"
        ))
        .bind(id)
        .bind(tenant)
        .bind(to)
        .bind(now)
        .bind(remark)
        .execute(&mut *scope)
        .await
    };
    updated.map_err(|e| TopemsError::internal("更新退货单状态失败", e))?;

    Ok((number, to.to_string(), true))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-returns/{id}/ship",
    params(("id" = uuid::Uuid, Path, description = "退货单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "退货发运", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn ship_return_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<ReturnActionRequest>,
) -> ApiResponse<ReturnActionResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    handle_return_action(state, claims, txn_arc, id, "shipped", req.remark).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-returns/{id}/complete",
    params(("id" = uuid::Uuid, Path, description = "退货单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "退货办结", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn complete_return_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<ReturnActionRequest>,
) -> ApiResponse<ReturnActionResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    handle_return_action(state, claims, txn_arc, id, "completed", req.remark).await
}

async fn handle_return_action(
    state: ApiState,
    claims: Claims,
    txn_arc: RlsTxnCell,
    id: Uuid,
    to: &'static str,
    remark: Option<String>,
) -> ApiResponse<ReturnActionResult> {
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

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立退货单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let from = if to == "shipped" {
        "pending"
    } else {
        "shipped"
    };
    let remark_text = remark.filter(|v| !v.trim().is_empty());
    let result = advance_status(
        &mut scope,
        tenant,
        id,
        from,
        to,
        remark_text.as_deref(),
        Utc::now(),
    )
    .await;

    let (number, status, changed) = match result {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let label = return_status_label(&status).to_string();
    ApiResponse::success(
        ReturnActionResult {
            id: id.to_string(),
            return_number: number,
            status,
            status_label: label,
            changed,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_follows_inspection_number() {
        assert_eq!(return_order_number("IQC20261201001"), "RET-IQC20261201001");
    }

    #[test]
    fn status_machine_is_linear() {
        assert!(can_ship("pending"));
        assert!(!can_ship("shipped"));
        assert!(!can_ship("completed"));
        assert!(can_complete("shipped"));
        assert!(!can_complete("pending"));
        assert!(!can_complete("completed"));
    }

    #[test]
    fn labels_cover_all_statuses() {
        for s in RETURN_STATUSES {
            assert_ne!(return_status_label(s), "未知状态");
        }
        assert_eq!(return_status_label("pending"), "待发运");
    }
}
