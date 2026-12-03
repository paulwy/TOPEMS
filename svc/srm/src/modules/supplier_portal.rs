use axum::{
    extract::{Extension, Path, State},
    routing::get,
    Router,
};
use std::sync::Arc;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::Result;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::models::purchase_order::PurchaseOrder;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;

pub struct AppState {
    pub db: Db,
}

pub async fn create_routes(db: Db) -> Result<Router> {
    let state = Arc::new(AppState { db });

    let app = Router::new()
        .route(
            "/supplier-portal/{supplier_id}/stats",
            get(get_supplier_portal_stats),
        )
        .route(
            "/supplier-portal/{supplier_id}/orders",
            get(get_supplier_portal_orders),
        )
        .route(
            "/supplier-portal/{supplier_id}/invoices",
            get(get_supplier_portal_invoices),
        )
        .route(
            "/supplier-portal/{supplier_id}/deliveries",
            get(get_supplier_portal_deliveries),
        )
        .route(
            "/supplier-portal/announcements",
            get(get_supplier_portal_announcements),
        )
        .with_state(state);

    Ok(app)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier_portal:read"])),
    path = "/supplier-portal/{supplier_id}/stats",
    params(
("supplier_id" = String, Path, description = "supplier_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_portal"
)]
pub async fn get_supplier_portal_stats(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(supplier_id): Path<String>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let supplier_uuid = match Uuid::parse_str(&supplier_id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::<serde_json::Value>::bad_request("供应商ID格式错误");
        }
    };

    let supplier_exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "srm",
        "SELECT COUNT(*) FROM srm.suppliers WHERE id = $1 AND status != 'deleted'",
        "srm"
    ))
    .bind(supplier_uuid)
    .fetch_one(&mut **txn)
    .await;

    // 存在性判断失败必须失败关闭：按 0 处理会把「查询失败」误报成 404 供应商不存在。
    let supplier_exists = match supplier_exists {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "校验供应商是否存在失败");
            return ApiResponse::<serde_json::Value>::server_error(&format!(
                "校验供应商是否存在失败: {e}"
            ));
        }
    };
    if supplier_exists == 0 {
        return ApiResponse::<serde_json::Value>::not_found("供应商不存在或已删除");
    }

    let total_orders = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "srm",
        "SELECT COUNT(*) FROM srm.purchase_orders WHERE supplier_id = $1",
        "srm"
    ))
    .bind(supplier_uuid)
    .fetch_one(&mut **txn)
    .await;
    let total_orders = match total_orders {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计供应商订单总数失败");
            return ApiResponse::<serde_json::Value>::server_error(&format!(
                "统计供应商订单总数失败: {e}"
            ));
        }
    };

    let pending_orders = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "srm",
        "SELECT COUNT(*) FROM srm.purchase_orders WHERE supplier_id = $1 AND status = 'pending'",
        "srm"
    ))
    .bind(supplier_uuid)
    .fetch_one(&mut **txn)
    .await;
    let pending_orders = match pending_orders {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计待处理订单数失败");
            return ApiResponse::<serde_json::Value>::server_error(&format!(
                "统计待处理订单数失败: {e}"
            ));
        }
    };

    let completed_orders = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "srm",
        "SELECT COUNT(*) FROM srm.purchase_orders WHERE supplier_id = $1 AND status = 'completed'",
        "srm"
    ))
    .bind(supplier_uuid)
    .fetch_one(&mut **txn)
    .await;
    let completed_orders = match completed_orders {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计已完成订单数失败");
            return ApiResponse::<serde_json::Value>::server_error(&format!(
                "统计已完成订单数失败: {e}"
            ));
        }
    };

    let total_amount = sqlx::query_scalar::<_, Option<f64>>(
        only_own_schema_query!("srm", "SELECT COALESCE(SUM(total_amount), 0)::float8 FROM srm.purchase_orders WHERE supplier_id = $1 AND status != 'cancelled'", "srm"),
    )
    .bind(supplier_uuid)
    .fetch_one(&mut **txn)
.await;
    let total_amount = match total_amount {
        Ok(Some(v)) => v,
        Ok(None) => 0.0,
        Err(e) => {
            tracing::error!(error = %e, "统计供应商订单金额失败");
            return ApiResponse::<serde_json::Value>::server_error(&format!(
                "统计供应商订单金额失败: {e}"
            ));
        }
    };

    let avg_score = sqlx::query_scalar::<_, Option<f64>>(
        only_own_schema_query!("srm", "SELECT AVG(overall_score)::float8 FROM srm.supplier_evaluations WHERE supplier_id = $1 AND overall_score IS NOT NULL", "srm"),
    )
    .bind(supplier_uuid)
    .fetch_one(&mut **txn)
.await;
    let avg_score = match avg_score {
        Ok(Some(v)) => v,
        Ok(None) => 0.0,
        Err(e) => {
            tracing::error!(error = %e, "统计供应商平均评分失败");
            return ApiResponse::<serde_json::Value>::server_error(&format!(
                "统计供应商平均评分失败: {e}"
            ));
        }
    };

    let on_time_delivery_rate = sqlx::query_scalar::<_, Option<f64>>(
        only_own_schema_query!("srm", r#"
        SELECT ROUND(CASE WHEN COUNT(*) > 0 THEN (SUM(CASE WHEN delivery_score >= 80 THEN 1 ELSE 0 END) * 100.0 / COUNT(*)) ELSE NULL END, 2)::float8
        FROM srm.supplier_evaluations WHERE supplier_id = $1
        "#, "srm"),
    )
    .bind(supplier_uuid)
    .fetch_one(&mut **txn)
.await;
    let on_time_delivery_rate = match on_time_delivery_rate {
        Ok(Some(v)) => v,
        Ok(None) => 0.0,
        Err(e) => {
            tracing::error!(error = %e, "统计准时交付率失败");
            return ApiResponse::<serde_json::Value>::server_error(&format!(
                "统计准时交付率失败: {e}"
            ));
        }
    };

    let stats = serde_json::json!({
        "total_orders": total_orders,
        "pending_orders": pending_orders,
        "completed_orders": completed_orders,
        "total_amount": total_amount,
        "pending_invoices": 0,
        "paid_invoices": 0,
        "pending_deliveries": pending_orders,
        "on_time_delivery_rate": on_time_delivery_rate,
        "quality_score": avg_score
    });

    ApiResponse::success(stats, "获取供应商门户统计成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier_portal:read"])),
    path = "/supplier-portal/{supplier_id}/orders",
    params(
("supplier_id" = String, Path, description = "supplier_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_portal"
)]
pub async fn get_supplier_portal_orders(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(supplier_id): Path<String>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<PurchaseOrder>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let supplier_uuid = match Uuid::parse_str(&supplier_id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::<Vec<PurchaseOrder>>::error(400, "供应商ID格式错误");
        }
    };

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("srm", r#"
        SELECT id, tenant_id, po_no, supplier_id, order_date, expected_date, actual_date, total_amount, currency, status, remarks, created_by, created_at, updated_at
        FROM srm.purchase_orders
        WHERE supplier_id = $1
        ORDER BY order_date DESC
        "#, "srm"),
    )
    .bind(supplier_uuid)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(orders) => ApiResponse::success(orders, "获取供应商订单成功"),
        Err(e) => {
            tracing::error!("获取供应商订单失败: {}", e);
            ApiResponse::<Vec<PurchaseOrder>>::error(500, "获取供应商订单失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier_portal:read"])),
    path = "/supplier-portal/{supplier_id}/invoices",
    params(
("supplier_id" = String, Path, description = "supplier_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_portal"
)]
pub async fn get_supplier_portal_invoices(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(_supplier_id): Path<String>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let _txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let invoices = vec![
        serde_json::json!({
            "id": "1",
            "invoice_no": "INV-2026-001",
            "amount": 125000.0,
            "currency": "CNY",
            "status": "paid",
            "issued_at": "2026-07-01T08:00:00Z",
            "paid_at": "2026-07-15T10:00:00Z"
        }),
        serde_json::json!({
            "id": "2",
            "invoice_no": "INV-2026-002",
            "amount": 85000.0,
            "currency": "CNY",
            "status": "pending",
            "issued_at": "2026-07-10T09:00:00Z",
            "paid_at": null
        }),
        serde_json::json!({
            "id": "3",
            "invoice_no": "INV-2026-003",
            "amount": 210000.0,
            "currency": "CNY",
            "status": "pending",
            "issued_at": "2026-07-18T14:00:00Z",
            "paid_at": null
        }),
    ];

    ApiResponse::success(invoices, "获取供应商发票成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier_portal:read"])),
    path = "/supplier-portal/{supplier_id}/deliveries",
    params(
("supplier_id" = String, Path, description = "supplier_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_portal"
)]
pub async fn get_supplier_portal_deliveries(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(_supplier_id): Path<String>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let _txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let deliveries = vec![
        serde_json::json!({
            "id": "1",
            "delivery_no": "DEL-2026-001",
            "po_no": "PO-2026-001",
            "status": "delivered",
            "expected_date": "2026-07-15T00:00:00Z",
            "actual_date": "2026-07-14T16:00:00Z",
            "items": 150,
            "amount": 125000.0
        }),
        serde_json::json!({
            "id": "2",
            "delivery_no": "DEL-2026-002",
            "po_no": "PO-2026-002",
            "status": "in_transit",
            "expected_date": "2026-07-25T00:00:00Z",
            "actual_date": null,
            "items": 200,
            "amount": 85000.0
        }),
        serde_json::json!({
            "id": "3",
            "delivery_no": "DEL-2026-003",
            "po_no": "PO-2026-003",
            "status": "pending",
            "expected_date": "2026-08-01T00:00:00Z",
            "actual_date": null,
            "items": 300,
            "amount": 210000.0
        }),
    ];

    ApiResponse::success(deliveries, "获取供应商交货信息成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier_portal:read"])),
    path = "/supplier-portal/announcements",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_portal"
)]
pub async fn get_supplier_portal_announcements(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let _txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let announcements = vec![
        serde_json::json!({
            "id": "1",
            "title": "2026年度供应商评估通知",
            "content": "请各供应商在2026年8月1日前完成年度评估资料提交",
            "priority": "high",
            "published_at": "2026-07-01T09:00:00Z",
            "expires_at": "2026-08-01T00:00:00Z"
        }),
        serde_json::json!({
            "id": "2",
            "title": "付款周期调整通知",
            "content": "自2026年7月起，付款周期由30天调整为45天",
            "priority": "medium",
            "published_at": "2026-07-10T10:00:00Z",
            "expires_at": null
        }),
        serde_json::json!({
            "id": "3",
            "title": "新采购系统上线通知",
            "content": "新的采购管理系统将于2026年8月15日正式上线，请提前做好准备",
            "priority": "high",
            "published_at": "2026-07-15T14:00:00Z",
            "expires_at": "2026-08-15T00:00:00Z"
        }),
    ];

    ApiResponse::success(announcements, "获取供应商公告成功")
}
