use axum::{
    extract::{Extension, State},
    Router,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use super::content_status::AssetStatus;
use super::ApiState;

const ALLOWED_TABLES: &[&str] = &[
    "assets",
    "production_orders",
    "inventory_items",
    "suppliers",
    "customers",
    "vouchers",
];

fn validate_table(table: &str) -> Option<&'static str> {
    ALLOWED_TABLES.iter().find(|&&t| t == table).copied()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErpDashboardStats {
    pub total_assets: i64,
    pub active_assets: i64,
    pub total_orders: i64,
    pub pending_orders: i64,
    pub total_inventory: i64,
    pub low_stock_items: i64,
    pub total_suppliers: i64,
    pub active_suppliers: i64,
    pub total_customers: i64,
    pub active_customers: i64,
    pub total_vouchers: i64,
    pub pending_vouchers: i64,
}

async fn count_table(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    table: &str,
) -> i64 {
    let Some(table) = validate_table(table) else {
        return 0;
    };
    let Ok(mut scope) = db.scope_with(txn).await else {
        return 0;
    };
    match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {} WHERE deleted_at IS NULL",
        table
    )))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(_) => {
            match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT COUNT(*) FROM {}",
                table
            )))
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => 0,
            }
        }
    }
}

async fn count_table_with_status(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    table: &str,
    status: &str,
) -> i64 {
    let Some(table) = validate_table(table) else {
        return 0;
    };
    let Ok(mut scope) = db.scope_with(txn).await else {
        return 0;
    };
    match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {} WHERE status = $1 AND deleted_at IS NULL",
        table
    )))
    .bind(status)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(_) => {
            match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT COUNT(*) FROM {} WHERE status = $1",
                table
            )))
            .bind(status)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => 0,
            }
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/dashboard",
    tag = "ERP",
    responses((status = 200, description = "获取 ERP 仪表盘统计成功"))
)]
pub async fn get_dashboard(
    State(state): State<ApiState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ErpDashboardStats> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let total_assets = count_table(txn, &state.db, "assets").await;
    let active_assets =
        count_table_with_status(txn, &state.db, "assets", AssetStatus::InUse.as_db_str()).await;

    let total_orders = count_table(txn, &state.db, "production_orders").await;
    let pending_orders =
        count_table_with_status(txn, &state.db, "production_orders", "pending").await;

    let total_inventory = sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT COALESCE(SUM(quantity), 0) FROM erp.inventory_items"
    ))
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "total_inventory 统计失败，按 0 展示");
        0
    });

    let low_stock_items = sqlx::query_scalar(only_own_schema_query!(
        "erp",
        "SELECT COUNT(*) FROM erp.inventory_items WHERE quantity < COALESCE(reorder_point, 10)"
    ))
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "low_stock_items 统计失败，按 0 展示");
        0
    });

    let total_suppliers = count_table(txn, &state.db, "suppliers").await;
    let active_suppliers = count_table_with_status(txn, &state.db, "suppliers", "active").await;

    let total_customers = count_table(txn, &state.db, "customers").await;
    let active_customers = count_table_with_status(txn, &state.db, "customers", "active").await;

    let total_vouchers = count_table(txn, &state.db, "vouchers").await;
    let pending_vouchers = count_table_with_status(txn, &state.db, "vouchers", "draft").await;

    let stats = ErpDashboardStats {
        total_assets,
        active_assets,
        total_orders,
        pending_orders,
        total_inventory,
        low_stock_items,
        total_suppliers,
        active_suppliers,
        total_customers,
        active_customers,
        total_vouchers,
        pending_vouchers,
    };

    ApiResponse::success(stats, "查询成功")
}

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/dashboard", axum::routing::get(get_dashboard))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_erp_dashboard_stats_serialization() {
        let stats = ErpDashboardStats {
            total_assets: 1000,
            active_assets: 950,
            total_orders: 500,
            pending_orders: 50,
            total_inventory: 10000,
            low_stock_items: 20,
            total_suppliers: 100,
            active_suppliers: 80,
            total_customers: 2000,
            active_customers: 1800,
            total_vouchers: 300,
            pending_vouchers: 30,
        };
        let json = serde_json::to_value(&stats).unwrap();
        assert_eq!(json["total_assets"], 1000);
        assert_eq!(json["active_assets"], 950);
        assert_eq!(json["total_orders"], 500);
        assert_eq!(json["pending_orders"], 50);
        assert_eq!(json["total_inventory"], 10000);
        assert_eq!(json["low_stock_items"], 20);
        assert_eq!(json["total_suppliers"], 100);
        assert_eq!(json["active_suppliers"], 80);
        assert_eq!(json["total_customers"], 2000);
        assert_eq!(json["active_customers"], 1800);
        assert_eq!(json["total_vouchers"], 300);
        assert_eq!(json["pending_vouchers"], 30);
    }

    #[test]
    fn test_erp_dashboard_stats_deserialize() {
        let json = r#"{
            "total_assets": 500,
            "active_assets": 450,
            "total_orders": 200,
            "pending_orders": 20,
            "total_inventory": 5000,
            "low_stock_items": 10,
            "total_suppliers": 50,
            "active_suppliers": 40,
            "total_customers": 1000,
            "active_customers": 900,
            "total_vouchers": 150,
            "pending_vouchers": 15
        }"#;
        let stats: ErpDashboardStats = serde_json::from_str(json).unwrap();
        assert_eq!(stats.total_assets, 500);
        assert_eq!(stats.active_assets, 450);
        assert_eq!(stats.total_orders, 200);
        assert_eq!(stats.pending_orders, 20);
        assert_eq!(stats.total_inventory, 5000);
        assert_eq!(stats.low_stock_items, 10);
        assert_eq!(stats.total_suppliers, 50);
        assert_eq!(stats.active_suppliers, 40);
        assert_eq!(stats.total_customers, 1000);
        assert_eq!(stats.active_customers, 900);
        assert_eq!(stats.total_vouchers, 150);
        assert_eq!(stats.pending_vouchers, 15);
    }

    #[test]
    fn test_erp_dashboard_stats_zero() {
        let stats = ErpDashboardStats {
            total_assets: 0,
            active_assets: 0,
            total_orders: 0,
            pending_orders: 0,
            total_inventory: 0,
            low_stock_items: 0,
            total_suppliers: 0,
            active_suppliers: 0,
            total_customers: 0,
            active_customers: 0,
            total_vouchers: 0,
            pending_vouchers: 0,
        };
        let json = serde_json::to_value(&stats).unwrap();
        assert_eq!(json["total_assets"], 0);
        assert_eq!(json["active_assets"], 0);
        assert_eq!(json["total_orders"], 0);
    }
}
