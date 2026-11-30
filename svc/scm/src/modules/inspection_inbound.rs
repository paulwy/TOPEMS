//! 来料检验合格 → 质检入库（T72）。
//!
//! 检验单以前只有 passed/failed 两个终点：判了合格，货却没有去处——库存不动、
//! 台账不记、入库单不生成，检验数据与库存数据各说各话。
//!
//! 这里补上最后一跳：
//! 1. `GET  /incoming-inspections/{id}/inbound-preview` 先告诉前端能不能入库、入多少；
//! 2. `POST /incoming-inspections/{id}/to-inbound`     按合格数量生成质检入库单，
//!    写一条入库流水（movement_type = inbound），把库存结存加上去，并回写检验单。
//!
//! 守卫：只有 passed、合格数量 > 0、且还没有转过入库的检验单能入库；重复点击直接拒。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Serialize;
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
        .route(
            "/incoming-inspections/{id}/inbound-preview",
            get(inbound_preview),
        )
        .route("/incoming-inspections/{id}/to-inbound", post(to_inbound))
}

/// 质检入库单号：由检验单号派生，便于从入库单反查检验记录。
pub fn inspection_inbound_number(inspection_number: &str) -> String {
    format!("INB-QC-{inspection_number}")
}

/// 入库前置校验：返回 `Some(原因)` 表示不能入库。
///
/// 仓库也是硬条件：入库单和库存结存都按仓库记账，通知上没有仓库就只能记到
/// "无仓库"，按仓盘账时对不上，所以宁可拦下来先去补仓库。
pub fn block_reason(
    status: &str,
    passed_quantity: f64,
    already_inbound: bool,
    has_warehouse: bool,
) -> Option<String> {
    if already_inbound {
        return Some("该检验单已经生成过质检入库单，不能重复入库".to_string());
    }
    if !has_warehouse {
        return Some("到货通知还没有指定收货仓库，请先到「到货通知」页指定仓库".to_string());
    }
    if status != "passed" {
        return Some(format!("检验单状态是 {status}，只有检验合格的单据才能入库"));
    }
    if passed_quantity <= 0.0 {
        return Some("合格数量为 0，没有可入库的货物".to_string());
    }
    None
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboundPreview {
    pub inspection_id: String,
    pub inspection_number: String,
    pub notice_number: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub unit: Option<String>,
    pub passed_quantity: f64,
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
    pub inbound_number: String,
    /// 可以入库时为空
    pub block_reason: Option<String>,
    pub already_inbound: bool,
    pub existing_inbound_number: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToInboundResult {
    pub inspection_id: String,
    pub inspection_number: String,
    pub inbound_order_id: String,
    pub inbound_order_number: String,
    pub movement_no: String,
    pub quantity: f64,
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
}

async fn load_inspection(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    id: Uuid,
    tenant: Uuid,
) -> Result<sqlx::postgres::PgRow, TopemsError> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, inspection_number, notice_id, notice_number, material_code, material_name, \
                specification, unit, inspected_quantity::float8 AS inspected_quantity, \
                passed_quantity::float8 AS passed_quantity, status, \
                inbound_order_id, inbound_order_number \
         FROM scm.incoming_inspections \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await;

    match row {
        Ok(Some(row)) => Ok(row),
        Ok(None) => Err(TopemsError::ResourceNotFound("检验记录不存在".to_string())),
        Err(e) => Err(TopemsError::internal("查询检验记录失败", e)),
    }
}

pub async fn inbound_preview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<InboundPreview> {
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
            tracing::error!("建立检验作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = match load_inspection(&mut scope, id, tenant).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };

    let inspection_number: String = row.try_get("inspection_number").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    let passed_quantity: f64 = row.try_get("passed_quantity").unwrap_or(0.0);
    let inbound_order_id: Option<Uuid> = row.try_get("inbound_order_id").ok();
    let inbound_order_number: Option<String> = row.try_get("inbound_order_number").ok();
    let notice_id: Option<Uuid> = row.try_get("notice_id").ok();

    let mut warehouse_id: Option<Uuid> = None;
    let mut warehouse_name: Option<String> = None;
    if let Some(nid) = notice_id {
        let notice = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT warehouse_id, warehouse_name FROM scm.incoming_notices \
             WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ))
        .bind(nid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await;
        if let Ok(Some(n)) = notice {
            warehouse_id = n.try_get("warehouse_id").ok();
            warehouse_name = n.try_get("warehouse_name").ok();
        }
    }

    let already = inbound_order_id.is_some();
    let reason = block_reason(&status, passed_quantity, already, warehouse_id.is_some());

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        InboundPreview {
            inspection_id: id.to_string(),
            inspection_number: inspection_number.clone(),
            notice_number: row.try_get("notice_number").ok(),
            material_code: row.try_get("material_code").ok(),
            material_name: row.try_get("material_name").ok(),
            unit: row.try_get("unit").ok(),
            passed_quantity,
            warehouse_id: warehouse_id.map(|v| v.to_string()),
            warehouse_name,
            inbound_number: inspection_inbound_number(&inspection_number),
            block_reason: reason,
            already_inbound: already,
            existing_inbound_number: inbound_order_number,
        },
        "ok",
    )
}

pub async fn to_inbound(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_body): Json<serde_json::Value>,
) -> ApiResponse<ToInboundResult> {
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
            tracing::error!("建立检验作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = match load_inspection(&mut scope, id, tenant).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };

    let inspection_number: String = row.try_get("inspection_number").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    let passed_quantity: f64 = row.try_get("passed_quantity").unwrap_or(0.0);
    let inbound_order_id: Option<Uuid> = row.try_get("inbound_order_id").ok();
    let notice_id: Option<Uuid> = row.try_get("notice_id").ok();
    let material_code: Option<String> = row.try_get("material_code").ok();
    let material_name: Option<String> = row.try_get("material_name").ok();
    let unit: Option<String> = row.try_get("unit").ok();

    // 仓库与供应商来自到货通知。入账必须落到具体仓库，所以先查仓库再校验。
    let mut warehouse_id: Option<Uuid> = None;
    let mut warehouse_name: Option<String> = None;
    let mut supplier_id: Option<Uuid> = None;
    let mut purchase_order_number: Option<String> = None;
    if let Some(nid) = notice_id {
        let notice = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT warehouse_id, warehouse_name, supplier_id, purchase_order_number \
             FROM scm.incoming_notices WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ))
        .bind(nid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await;
        if let Ok(Some(n)) = notice {
            warehouse_id = n.try_get("warehouse_id").ok();
            warehouse_name = n.try_get("warehouse_name").ok();
            supplier_id = n.try_get("supplier_id").ok();
            purchase_order_number = n.try_get("purchase_order_number").ok();
        }
    }

    if let Some(reason) = block_reason(
        &status,
        passed_quantity,
        inbound_order_id.is_some(),
        warehouse_id.is_some(),
    ) {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    let now = Utc::now();
    let inbound_number = inspection_inbound_number(&inspection_number);

    // 入库单：采购订单号只做展示回填，purchase_order_id 留空——
    // 质检入库是物料级入库，不能占用「一张采购订单只能有一张入库单」的唯一约束。
    let inbound = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.wms_inbound_order_snapshots \
         (order_number, warehouse_id, supplier_id, order_type, status, \
          purchase_order_id, purchase_order_number, total_quantity, received_at, \
          tenant_id, synced_at, created_at, updated_at) \
         VALUES ($1, $2, $3, 'quality_inspection', 'received', NULL, $4, $5, $6, \
                 $7::uuid, $6, $6, $6) \
         RETURNING id"
    ))
    .bind(&inbound_number)
    .bind(warehouse_id)
    .bind(supplier_id)
    .bind(purchase_order_number)
    .bind(passed_quantity)
    .bind(now)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let inbound_id: Uuid = match inbound {
        Ok(Some(r)) => r.try_get("id").unwrap_or_default(),
        Ok(None) => return ApiResponse::server_error("生成质检入库单失败：无返回行"),
        Err(e) => {
            tracing::error!("生成质检入库单失败: {}", e);
            return ApiResponse::server_error("生成质检入库单失败");
        }
    };

    // 入库流水：movement_type 用 inbound（台账与总览的入库口径都认它）。
    let movement_no = format!("MV-{inbound_number}");
    let movement = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.wms_inventory_movement_snapshots \
         (movement_no, movement_type, warehouse_id, item_code, item_name, quantity, unit, \
          total_value, reference_type, reference_id, movement_date, tenant_id, synced_at, created_at) \
         VALUES ($1, 'inbound', $2, $3, $4, $5, $6, 0, 'incoming_inspection', $7, $8, \
                 $9::uuid, $8, $8)"
    ))
    .bind(&movement_no)
    .bind(warehouse_id)
    .bind(material_code.clone())
    .bind(material_name.clone())
    .bind(passed_quantity)
    .bind(unit.clone())
    .bind(id)
    .bind(now)
    .bind(tenant)
    .execute(&mut scope)
    .await;

    if let Err(e) = movement {
        tracing::error!("写质检入库流水失败: {}", e);
        return ApiResponse::server_error("写库存流水失败");
    }

    // 结存：按「仓库 + 物料编码」累加。没有现成行就新建一条，
    // 让质检合格的货能在库存台账/结存里看到，而不是只留一条流水。
    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.wms_inventory_snapshots SET \
            quantity = quantity + $3, available_quantity = available_quantity + $3, \
            updated_at = $4 \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
           AND warehouse_id IS NOT DISTINCT FROM $2 \
           AND item_code IS NOT DISTINCT FROM $5"
    ))
    .bind(tenant)
    .bind(warehouse_id)
    .bind(passed_quantity)
    .bind(now)
    .bind(material_code.clone())
    .execute(&mut scope)
    .await;

    match updated {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            let inserted = sqlx::query(only_own_schema_query!(
                "scm",
                "INSERT INTO scm.wms_inventory_snapshots \
                 (warehouse_id, warehouse_name, item_code, item_name, specification, unit, \
                  quantity, available_quantity, min_quantity, total_value, \
                  tenant_id, snapshot_date, synced_at, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $7, 0, 0, $8::uuid, CURRENT_DATE, $9, $9, $9)"
            ))
            .bind(warehouse_id)
            .bind(warehouse_name.clone())
            .bind(material_code.clone())
            .bind(material_name.clone())
            .bind(
                row.try_get::<Option<String>, _>("specification")
                    .ok()
                    .flatten(),
            )
            .bind(unit.clone())
            .bind(passed_quantity)
            .bind(tenant)
            .bind(now)
            .execute(&mut scope)
            .await;
            if let Err(e) = inserted {
                tracing::error!("新建库存结存失败: {}", e);
                return ApiResponse::server_error("更新库存结存失败");
            }
        }
        Err(e) => {
            tracing::error!("更新库存结存失败: {}", e);
            return ApiResponse::server_error("更新库存结存失败");
        }
    }

    // 回写检验单：记下入库单与入库时间，这单不会再被重复入库。
    let written = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_inspections SET \
            inbound_order_id = $3, inbound_order_number = $4, inbound_at = $5, updated_at = $5 \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
           AND inbound_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .bind(inbound_id)
    .bind(&inbound_number)
    .bind(now)
    .execute(&mut scope)
    .await;

    match written {
        Ok(r) if r.rows_affected() == 0 => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "检验单已被其他操作转过入库，请刷新后重试".to_string(),
            ))
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("回写检验单失败: {}", e);
            return ApiResponse::server_error("回写检验单失败");
        }
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        ToInboundResult {
            inspection_id: id.to_string(),
            inspection_number,
            inbound_order_id: inbound_id.to_string(),
            inbound_order_number: inbound_number,
            movement_no,
            quantity: passed_quantity,
            warehouse_id: warehouse_id.map(|v| v.to_string()),
            warehouse_name,
        },
        "质检入库成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbound_number_follows_inspection_number() {
        assert_eq!(
            inspection_inbound_number("QC-20261130001"),
            "INB-QC-QC-20261130001"
        );
    }

    #[test]
    fn only_passed_with_quantity_and_once() {
        assert!(block_reason("pending", 10.0, false, true).is_some());
        assert!(block_reason("failed", 10.0, false, true).is_some());
        assert!(block_reason("passed", 0.0, false, true).is_some());
        assert!(block_reason("passed", 10.0, true, true).is_some());
        assert!(block_reason("passed", 10.0, false, true).is_none());
        // 没有仓库同样不放行：否则入库单和结存会记到"无仓库"
        let no_house = block_reason("passed", 10.0, false, false).unwrap_or_default();
        assert!(no_house.contains("仓库"));
    }
}
