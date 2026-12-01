//! 到货通知闭环（T73）。
//!
//! 之前到货通知只有"建单"和"被改状态"两条路，业务上真正需要的三件事都缺：
//! 1. 货到了没人点"确认到货"，通知永远停在 pending；
//! 2. 通知没有收货仓库，后面质检入库生成的入库单/结存只能挂在空仓库上，
//!    按仓盘账时归到"无仓库"；
//! 3. 一张通知到底走到哪一步（到货了没、检验了没、入库了没）要靠人翻三个页面拼。
//!
//! 这里补三个端点：
//! - `GET  /incoming-notices/{id}/closure`          一屏看完到货→检验→入库进度与下一步
//! - `POST /incoming-notices/{id}/confirm-arrival`  pending -> arrived，回填到货日期
//! - `POST /incoming-notices/{id}/assign-warehouse` 指定收货仓库（已入库的拒绝改，避免账实不符）

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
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

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/incoming-notices/{id}/closure", get(closure))
        .route(
            "/incoming-notices/{id}/confirm-arrival",
            post(confirm_arrival),
        )
        .route(
            "/incoming-notices/{id}/assign-warehouse",
            post(assign_warehouse),
        )
}

/// 根据当前进度给出下一步该干什么；已闭环时给一条明确的收尾提示。
pub fn next_actions(
    status: &str,
    inspection_count: i64,
    passed_count: i64,
    inbound_count: i64,
    has_warehouse: bool,
) -> Vec<String> {
    let mut actions = Vec::new();
    if status == "pending" {
        actions.push("货物到厂后先确认到货".to_string());
    }
    if !has_warehouse {
        actions.push("给该到货通知指定收货仓库".to_string());
    }
    if inspection_count == 0 {
        actions.push("按到货通知创建来料检验单".to_string());
    } else if passed_count > inbound_count {
        actions.push("对合格检验单执行质检入库".to_string());
    }
    if actions.is_empty() {
        actions.push("该通知已闭环（已到货、已检验、已入库）".to_string());
    }
    actions
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeClosure {
    pub notice_id: String,
    pub notice_number: String,
    pub status: String,
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
    pub total_quantity: f64,
    pub inspection_count: i64,
    pub passed_count: i64,
    pub inbound_count: i64,
    pub inbound_numbers: Vec<String>,
    pub next_actions: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignWarehouseRequest {
    pub warehouse_id: Uuid,
    pub warehouse_name: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignWarehouseResult {
    pub notice_id: String,
    pub notice_number: String,
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmArrivalResult {
    pub notice_id: String,
    pub notice_number: String,
    pub status: String,
    /// 本次调用是否真的改了状态（false = 之前就已经是已到货）
    pub changed: bool,
}

async fn load_notice_row(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    id: Uuid,
    tenant: Uuid,
) -> Result<sqlx::postgres::PgRow, TopemsError> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, notice_number, status, warehouse_id, warehouse_name, \
                total_quantity::float8 AS total_quantity, actual_arrival_date \
         FROM scm.incoming_notices \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await;

    match row {
        Ok(Some(row)) => Ok(row),
        Ok(None) => Err(TopemsError::ResourceNotFound("到货通知不存在".to_string())),
        Err(e) => Err(TopemsError::internal("查询到货通知失败", e)),
    }
}

/// 该通知下已经生成过的质检入库单数量。
async fn first_inbound_number(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    notice_id: Uuid,
    tenant: Uuid,
) -> Result<Vec<String>, TopemsError> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT inbound_order_number FROM scm.incoming_inspections \
         WHERE notice_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
           AND inbound_order_number IS NOT NULL \
         ORDER BY created_at"
    ))
    .bind(notice_id)
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await;

    match rows {
        Ok(rows) => Ok(rows
            .iter()
            .filter_map(|r| r.try_get::<Option<String>, _>("inbound_order_number").ok())
            .flatten()
            .collect()),
        Err(e) => Err(TopemsError::internal("查询入库单号失败", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/incoming-notices/{id}/closure",
    params(("id" = uuid::Uuid, Path, description = "单据 ID")),
    responses(
        (status = 200, description = "到货通知闭环进度", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn closure(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<NoticeClosure> {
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
            tracing::error!("建立通知作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = match load_notice_row(&mut scope, id, tenant).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };

    let stats = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT count(*)::int8 AS total, \
                count(*) FILTER (WHERE status = 'passed')::int8 AS passed, \
                count(*) FILTER (WHERE inbound_order_id IS NOT NULL)::int8 AS inbound \
         FROM scm.incoming_inspections \
         WHERE notice_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await;

    let (inspection_count, passed_count, inbound_count) = match stats {
        Ok(s) => (
            s.try_get::<i64, _>("total").unwrap_or(0),
            s.try_get::<i64, _>("passed").unwrap_or(0),
            s.try_get::<i64, _>("inbound").unwrap_or(0),
        ),
        Err(e) => {
            return ApiResponse::from(TopemsError::internal("统计检验进度失败", e));
        }
    };

    let inbound_numbers = match first_inbound_number(&mut scope, id, tenant).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    let status: String = row.try_get("status").unwrap_or_default();
    let warehouse_id: Option<Uuid> = row.try_get("warehouse_id").ok();
    let warehouse_name: Option<String> = row.try_get("warehouse_name").ok();
    let notice_number: String = row.try_get("notice_number").unwrap_or_default();

    let actions = next_actions(
        &status,
        inspection_count,
        passed_count,
        inbound_count,
        warehouse_id.is_some(),
    );

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        NoticeClosure {
            notice_id: id.to_string(),
            notice_number,
            status,
            warehouse_id: warehouse_id.map(|v| v.to_string()),
            warehouse_name,
            total_quantity: row.try_get("total_quantity").unwrap_or(0.0),
            inspection_count,
            passed_count,
            inbound_count,
            inbound_numbers,
            next_actions: actions,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-notices/{id}/confirm-arrival",
    params(("id" = uuid::Uuid, Path, description = "单据 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "确认到货", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn confirm_arrival(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_body): Json<serde_json::Value>,
) -> ApiResponse<ConfirmArrivalResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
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
            tracing::error!("建立通知作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = match load_notice_row(&mut scope, id, tenant).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };
    let notice_number: String = row.try_get("notice_number").unwrap_or_default();
    let already: String = row.try_get("status").unwrap_or_default();

    if already == "arrived" {
        drop(scope);
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("rls commit failed: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
        }
        return ApiResponse::success(
            ConfirmArrivalResult {
                notice_id: id.to_string(),
                notice_number,
                status: "arrived".to_string(),
                changed: false,
            },
            "该通知已确认过到货",
        );
    }

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_notices \
         SET status = 'arrived', \
             actual_arrival_date = COALESCE(actual_arrival_date, CURRENT_DATE), \
             updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;

    if let Err(e) = updated {
        return ApiResponse::from(TopemsError::internal("确认到货失败", e));
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        ConfirmArrivalResult {
            notice_id: id.to_string(),
            notice_number,
            status: "arrived".to_string(),
            changed: true,
        },
        "到货确认成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-notices/{id}/assign-warehouse",
    params(("id" = uuid::Uuid, Path, description = "单据 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "指定收货仓库", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn assign_warehouse(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(body): Json<AssignWarehouseRequest>,
) -> ApiResponse<AssignWarehouseResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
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
            tracing::error!("建立通知作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = match load_notice_row(&mut scope, id, tenant).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };
    let notice_number: String = row.try_get("notice_number").unwrap_or_default();

    // 已经入过库的通知不允许再换仓库：库存流水与结存都按当时的仓库记过账。
    let inbound = first_inbound_number(&mut scope, id, tenant)
        .await
        .unwrap_or_default();
    if !inbound.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "该通知已生成质检入库单 {}，不能再改收货仓库",
            inbound.join("、")
        )));
    }

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_notices \
         SET warehouse_id = $3, \
             warehouse_name = COALESCE($4, warehouse_name), \
             updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
         RETURNING warehouse_id, warehouse_name"
    ))
    .bind(id)
    .bind(tenant)
    .bind(body.warehouse_id)
    .bind(body.warehouse_name.clone())
    .fetch_optional(&mut scope)
    .await;

    let updated = match updated {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("到货通知不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("指定收货仓库失败", e)),
    };

    let warehouse_id: Option<Uuid> = updated.try_get("warehouse_id").ok();
    let warehouse_name: Option<String> = updated.try_get("warehouse_name").ok();

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        AssignWarehouseResult {
            notice_id: id.to_string(),
            notice_number,
            warehouse_id: warehouse_id.map(|v| v.to_string()),
            warehouse_name,
        },
        "收货仓库已指定",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_without_warehouse_lists_first_steps() {
        let actions = next_actions("pending", 0, 0, 0, false);
        assert_eq!(actions.len(), 3);
        assert!(actions[0].contains("确认到货"));
        assert!(actions[1].contains("仓库"));
        assert!(actions[2].contains("检验单"));
    }

    #[test]
    fn passed_without_inbound_points_to_inbound() {
        let actions = next_actions("arrived", 2, 1, 0, true);
        assert_eq!(actions, vec!["对合格检验单执行质检入库".to_string()]);
    }

    #[test]
    fn fully_closed_notice_reports_done() {
        let actions = next_actions("arrived", 1, 1, 1, true);
        assert_eq!(actions.len(), 1);
        assert!(actions[0].contains("已闭环"));
    }
}
