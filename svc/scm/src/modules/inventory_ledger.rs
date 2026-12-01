#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::as_conversions
)]
//! 库存台账（T59）。
//!
//! `scm.wms_inventory_snapshots`（库存快照）与
//! `scm.wms_inventory_movement_snapshots`（库存流水）两张表一直有数据，
//! 但 SCM 侧没有任何页面能看到：收货、出库产生的流水没人能查，
//! 库存有多少、哪些低于安全库存也只在仪表盘上有一个数字。
//!
//! 本模块提供三个只读端点：
//! - `GET /api/scm/inventory/overview`   SKU 数 / 总数量 / 总金额 / 零库存 / 低库存 / 本月出入库
//! - `GET /api/scm/inventory/stock`      库存快照列表（带流水净额与账实差异）
//! - `GET /api/scm/inventory/movements`  库存流水分页列表
//!
//! 口径：
//! - 一律 `deleted_at IS NULL`；
//! - NUMERIC 显式 `::float8`，否则 sqlx 解码失败会被 `unwrap_or` 吞成 0；
//! - 流水净额只统计有 `item_code` 的流水（收货未匹配到 SKU 的不参与对账，
//!   由 `unlinked_count` 单独暴露）。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/inventory/overview", get(inventory_overview))
        .route("/inventory/stock", get(inventory_stock))
        .route("/inventory/movements", get(inventory_movements))
}

/// 是否低于安全库存：只有设置了安全库存（min > 0）才判定。
pub fn is_below_min(quantity: f64, min_quantity: f64) -> bool {
    min_quantity > 0.0 && quantity < min_quantity
}

/// 流水方向：入库为正、出库为负，未知类型按 0 处理（不参与净额）。
pub fn flow_sign(movement_type: &str) -> f64 {
    match movement_type {
        "purchase_in" | "inbound" | "return_in" | "stock_in" => 1.0,
        "outbound" | "sale_out" | "transfer_out" | "stock_out" => -1.0,
        _ => 0.0,
    }
}

/// 账实差异：快照库存 - 流水净额。为 0 表示流水能解释全部库存。
pub fn variance_of(quantity: f64, flow_net: f64) -> f64 {
    quantity - flow_net
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct InventoryOverview {
    pub sku_count: i64,
    pub total_quantity: f64,
    pub total_value: f64,
    pub zero_stock_count: i64,
    pub below_min_count: i64,
    pub below_min_value: f64,
    /// 本月流水单数
    pub month_movement_count: i64,
    pub month_inbound_quantity: f64,
    pub month_outbound_quantity: f64,
    /// 未匹配到 SKU 的流水条数（对账缺口）
    pub unlinked_count: i64,
    /// 快照与流水净额不一致的 SKU 数
    pub variance_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StockLine {
    pub item_code: Option<String>,
    pub item_name: Option<String>,
    pub warehouse_name: Option<String>,
    pub quantity: f64,
    pub available_quantity: f64,
    pub min_quantity: f64,
    pub total_value: f64,
    pub unit: Option<String>,
    pub snapshot_date: Option<String>,
    pub flow_net: f64,
    pub variance: f64,
    pub below_min: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StockResult {
    pub items: Vec<StockLine>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MovementLine {
    pub movement_no: String,
    pub movement_type: String,
    pub quantity: f64,
    pub unit: Option<String>,
    pub item_code: Option<String>,
    pub item_name: Option<String>,
    pub reference_type: Option<String>,
    pub total_value: f64,
    pub movement_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MovementResult {
    pub items: Vec<MovementLine>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MovementQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub movement_type: Option<String>,
    pub keyword: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/inventory/overview",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inventory-ledger"
)]
pub async fn inventory_overview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:inventory-ledger:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut out = InventoryOverview::default();

    let stock = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8 AS sku_count,
               COALESCE(SUM(quantity), 0)::float8 AS total_quantity,
               COALESCE(SUM(total_value), 0)::float8 AS total_value,
               COUNT(*) FILTER (WHERE quantity <= 0)::int8 AS zero_stock,
               COUNT(*) FILTER (WHERE min_quantity > 0 AND quantity < min_quantity)::int8
                   AS below_min,
               COALESCE(SUM(total_value) FILTER (WHERE min_quantity > 0 AND quantity < min_quantity), 0)::float8
                   AS below_min_value
        FROM scm.wms_inventory_snapshots
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    if let Ok(row) = stock {
        out.sku_count = row.try_get("sku_count").unwrap_or(0);
        out.total_quantity = row.try_get("total_quantity").unwrap_or(0.0);
        out.total_value = row.try_get("total_value").unwrap_or(0.0);
        out.zero_stock_count = row.try_get("zero_stock").unwrap_or(0);
        out.below_min_count = row.try_get("below_min").unwrap_or(0);
        out.below_min_value = row.try_get("below_min_value").unwrap_or(0.0);
    }

    let movements = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8 AS month_count,
               COALESCE(SUM(quantity) FILTER (
                   WHERE movement_type IN ('purchase_in', 'inbound', 'return_in', 'stock_in')
               ), 0)::float8 AS month_in,
               COALESCE(SUM(quantity) FILTER (
                   WHERE movement_type IN ('outbound', 'sale_out', 'transfer_out', 'stock_out')
               ), 0)::float8 AS month_out,
               COUNT(*) FILTER (WHERE item_code IS NULL)::int8 AS unlinked
        FROM scm.wms_inventory_movement_snapshots
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND movement_date >= date_trunc('month', CURRENT_DATE)
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    if let Ok(row) = movements {
        out.month_movement_count = row.try_get("month_count").unwrap_or(0);
        out.month_inbound_quantity = row.try_get("month_in").unwrap_or(0.0);
        out.month_outbound_quantity = row.try_get("month_out").unwrap_or(0.0);
        out.unlinked_count = row.try_get("unlinked").unwrap_or(0);
    }

    let variance = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8
        FROM scm.wms_inventory_snapshots s
        LEFT JOIN (
            SELECT item_code,
                   SUM(CASE WHEN movement_type IN ('purchase_in', 'inbound', 'return_in', 'stock_in')
                            THEN quantity ELSE -quantity END) AS net
            FROM scm.wms_inventory_movement_snapshots
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND item_code IS NOT NULL
            GROUP BY item_code
        ) m ON m.item_code = s.item_code
        WHERE s.tenant_id = $1::uuid AND s.deleted_at IS NULL
          AND ABS(s.quantity - COALESCE(m.net, 0)) > 0.0001
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    out.variance_count = variance.unwrap_or(0);

    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "获取库存概况成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/inventory/stock",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inventory-ledger"
)]
pub async fn inventory_stock(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:inventory-ledger:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.item_code,
               s.item_name,
               s.warehouse_name,
               COALESCE(s.quantity, 0)::float8 AS quantity,
               COALESCE(s.available_quantity, 0)::float8 AS available_quantity,
               COALESCE(s.min_quantity, 0)::float8 AS min_quantity,
               COALESCE(s.total_value, 0)::float8 AS total_value,
               s.unit,
               to_char(s.snapshot_date, 'YYYY-MM-DD') AS snapshot_date,
               COALESCE(m.net, 0)::float8 AS flow_net
        FROM scm.wms_inventory_snapshots s
        LEFT JOIN (
            SELECT item_code,
                   SUM(CASE WHEN movement_type IN ('purchase_in', 'inbound', 'return_in', 'stock_in')
                            THEN quantity ELSE -quantity END) AS net
            FROM scm.wms_inventory_movement_snapshots
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND item_code IS NOT NULL
            GROUP BY item_code
        ) m ON m.item_code = s.item_code
        WHERE s.tenant_id = $1::uuid AND s.deleted_at IS NULL
        ORDER BY s.total_value DESC, s.item_code
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    let mut items = Vec::new();
    if let Ok(rows) = rows {
        for row in rows {
            let quantity: f64 = row.try_get("quantity").unwrap_or(0.0);
            let min_quantity: f64 = row.try_get("min_quantity").unwrap_or(0.0);
            let flow_net: f64 = row.try_get("flow_net").unwrap_or(0.0);
            items.push(StockLine {
                item_code: row.try_get("item_code").ok(),
                item_name: row.try_get("item_name").ok(),
                warehouse_name: row.try_get("warehouse_name").ok(),
                quantity,
                available_quantity: row.try_get("available_quantity").unwrap_or(0.0),
                min_quantity,
                total_value: row.try_get("total_value").unwrap_or(0.0),
                unit: row.try_get("unit").ok(),
                snapshot_date: row.try_get("snapshot_date").ok(),
                flow_net,
                variance: variance_of(quantity, flow_net),
                below_min: is_below_min(quantity, min_quantity),
            });
        }
    }

    let total = i64::try_from(items.len()).unwrap_or(i64::MAX);
    let out = StockResult { items, total };
    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "获取库存快照成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/inventory/movements",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inventory-ledger"
)]
pub async fn inventory_movements(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<MovementQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:inventory-ledger:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let page = q.page.unwrap_or(1).clamp(1, 100_000);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let movement_type = q.movement_type.filter(|s| !s.is_empty());
    let keyword = q.keyword.filter(|s| !s.trim().is_empty());

    let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8
        FROM scm.wms_inventory_movement_snapshots
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND ($2::text IS NULL OR movement_type = $2::text)
          AND (
                $3::text IS NULL
                OR movement_no ILIKE '%' || $3::text || '%'
                OR COALESCE(item_code, '') ILIKE '%' || $3::text || '%'
                OR COALESCE(item_name, '') ILIKE '%' || $3::text || '%'
              )
        "#
    ))
    .bind(tenant_bind)
    .bind(movement_type.clone())
    .bind(keyword.clone())
    .fetch_one(&mut **txn)
    .await
    .unwrap_or(0);

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT movement_no,
               movement_type,
               COALESCE(quantity, 0)::float8 AS quantity,
               unit,
               item_code,
               item_name,
               reference_type,
               COALESCE(total_value, 0)::float8 AS total_value,
               to_char(movement_date, 'YYYY-MM-DD HH24:MI') AS movement_at
        FROM scm.wms_inventory_movement_snapshots
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND ($2::text IS NULL OR movement_type = $2::text)
          AND (
                $3::text IS NULL
                OR movement_no ILIKE '%' || $3::text || '%'
                OR COALESCE(item_code, '') ILIKE '%' || $3::text || '%'
                OR COALESCE(item_name, '') ILIKE '%' || $3::text || '%'
              )
        ORDER BY movement_date DESC, movement_no DESC
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(tenant_bind)
    .bind(movement_type)
    .bind(keyword)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    let mut items = Vec::new();
    if let Ok(rows) = rows {
        for row in rows {
            items.push(MovementLine {
                movement_no: row.try_get("movement_no").unwrap_or_default(),
                movement_type: row.try_get("movement_type").unwrap_or_default(),
                quantity: row.try_get("quantity").unwrap_or(0.0),
                unit: row.try_get("unit").ok(),
                item_code: row.try_get("item_code").ok(),
                item_name: row.try_get("item_name").ok(),
                reference_type: row.try_get("reference_type").ok(),
                total_value: row.try_get("total_value").unwrap_or(0.0),
                movement_at: row.try_get("movement_at").ok(),
            });
        }
    }

    let out = MovementResult {
        items,
        total,
        page,
        page_size,
    };
    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "获取库存流水成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_min_only_when_threshold_set() {
        assert!(is_below_min(5.0, 10.0));
        assert!(!is_below_min(10.0, 10.0));
        assert!(!is_below_min(0.0, 0.0));
        assert!(!is_below_min(-1.0, 0.0));
    }

    #[test]
    fn flow_sign_maps_directions() {
        assert_eq!(flow_sign("purchase_in"), 1.0);
        assert_eq!(flow_sign("inbound"), 1.0);
        assert_eq!(flow_sign("outbound"), -1.0);
        assert_eq!(flow_sign("unknown"), 0.0);
    }

    #[test]
    fn variance_is_stock_minus_flow() {
        assert_eq!(variance_of(100.0, 100.0), 0.0);
        assert_eq!(variance_of(120.0, 100.0), 20.0);
        assert_eq!(variance_of(80.0, 100.0), -20.0);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
