use axum::{
    extract::{Extension, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use topems_shared_auth::auth::Claims;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/dashboard/overview", get(overview))
        .route(
            "/dashboard/purchase-inbound-outbound",
            get(purchase_inbound_outbound_stats),
        )
        .route("/dashboard/supplier-performance", get(supplier_performance))
        .route("/dashboard/real-time-status", get(real_time_status))
        .route(
            "/dashboard/replenishment-snapshots",
            post(generate_replenishment_snapshots),
        )
}

#[derive(Debug, Clone, Deserialize)]
pub struct DashboardQueryParams {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub warehouse_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:dashboard:read"])),
    path = "/dashboard/overview",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/dashboard"
)]
pub async fn overview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DashboardQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:dashboard:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let start_date = params.start_date.unwrap_or_else(|| {
        let now = chrono::Utc::now();
        let start = now - chrono::Duration::days(30);
        start.format("%Y-%m-%d").to_string()
    });
    let end_date = params
        .end_date
        .unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());

    let purchase_stats = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 
            COUNT(*) as total_orders,
            COUNT(*) FILTER (WHERE status = 'pending') as pending_orders,
            COUNT(*) FILTER (WHERE status = 'approved') as approved_orders,
            COUNT(*) FILTER (WHERE status = 'rejected') as rejected_orders,
            COUNT(*) FILTER (WHERE status = 'completed') as completed_orders,
            COALESCE(SUM(total_amount)::float8, 0) as total_amount,
            COALESCE(AVG(total_amount)::float8, 0) as avg_order_amount
        FROM scm.purchase_orders
        WHERE created_at >= $1::timestamptz
          AND created_at < ($2::timestamptz + INTERVAL '1 day')
          AND tenant_id = $3::uuid
        "#
    ))
    .bind(&start_date)
    .bind(&end_date)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let supplier_stats = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FROM scm.suppliers WHERE status = 'active'
          AND tenant_id = $1::uuid
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let inventory_stats = sqlx::query(
        only_own_schema_query!("scm", r#"
        SELECT 
            COUNT(*) as total_skus,
            COALESCE(SUM(quantity)::float8, 0) as total_quantity,
            COALESCE(SUM(total_value)::float8, 0) as total_value,
            COUNT(*) FILTER (WHERE available_quantity < COALESCE(min_quantity, 0)) as low_stock_count
        FROM scm.wms_inventory_snapshots
        WHERE ($1::uuid IS NULL OR warehouse_id = $1)
          AND tenant_id = $2::uuid
        "#),
    )
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let inbound_stats = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 
            COUNT(*) as total_inbound,
            COALESCE(SUM(total_quantity)::float8, 0) as total_inbound_quantity,
            COUNT(*) FILTER (WHERE status = 'pending') as pending_inbound,
            COUNT(*) FILTER (WHERE status = 'completed' OR status = 'received') as completed_inbound
        FROM scm.wms_inbound_order_snapshots
        WHERE created_at >= $1::timestamptz
          AND created_at < ($2::timestamptz + INTERVAL '1 day')
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND tenant_id = $4::uuid
          AND deleted_at IS NULL
        "#
    ))
    .bind(&start_date)
    .bind(&end_date)
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let outbound_stats = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 
            COUNT(*) as total_outbound,
            COALESCE(SUM(total_quantity)::float8, 0) as total_outbound_quantity,
            COUNT(*) FILTER (WHERE status = 'pending') as pending_outbound,
            COUNT(*) FILTER (WHERE status = 'completed' OR status = 'shipped') as completed_outbound
        FROM scm.wms_outbound_order_snapshots
        WHERE created_at >= $1::timestamptz
          AND created_at < ($2::timestamptz + INTERVAL '1 day')
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND tenant_id = $4::uuid
          AND deleted_at IS NULL
        "#
    ))
    .bind(&start_date)
    .bind(&end_date)
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let mut overview_data = serde_json::json!({
        "period": {
            "start_date": start_date,
            "end_date": end_date
        }
    });

    if let Ok(row) = purchase_stats {
        overview_data["purchase"] = serde_json::json!({
            "total_orders": row.try_get::<i64, _>("total_orders").unwrap_or(0),
            "pending_orders": row.try_get::<i64, _>("pending_orders").unwrap_or(0),
            "approved_orders": row.try_get::<i64, _>("approved_orders").unwrap_or(0),
            "rejected_orders": row.try_get::<i64, _>("rejected_orders").unwrap_or(0),
            "completed_orders": row.try_get::<i64, _>("completed_orders").unwrap_or(0),
            "total_amount": row.try_get::<Option<f64>, _>("total_amount").ok().flatten().unwrap_or(0.0),
            "avg_order_amount": row.try_get::<Option<f64>, _>("avg_order_amount").ok().flatten().unwrap_or(0.0),
        });
    }

    overview_data["suppliers"] = serde_json::json!({
        "active_count": supplier_stats.unwrap_or(0)
    });

    if let Ok(row) = inventory_stats {
        overview_data["inventory"] = serde_json::json!({
            "total_skus": row.try_get::<i64, _>("total_skus").unwrap_or(0),
            "total_quantity": row.try_get::<f64, _>("total_quantity").unwrap_or(0.0),
            "total_value": row.try_get::<f64, _>("total_value").unwrap_or(0.0),
            "low_stock_count": row.try_get::<i64, _>("low_stock_count").unwrap_or(0),
        });
    }

    if let Ok(row) = inbound_stats {
        overview_data["inbound"] = serde_json::json!({
            "total_orders": row.try_get::<i64, _>("total_inbound").unwrap_or(0),
            "total_quantity": row.try_get::<f64, _>("total_inbound_quantity").unwrap_or(0.0),
            "pending_count": row.try_get::<i64, _>("pending_inbound").unwrap_or(0),
            "completed_count": row.try_get::<i64, _>("completed_inbound").unwrap_or(0),
        });
    }

    if let Ok(row) = outbound_stats {
        overview_data["outbound"] = serde_json::json!({
            "total_orders": row.try_get::<i64, _>("total_outbound").unwrap_or(0),
            "total_quantity": row.try_get::<f64, _>("total_outbound_quantity").unwrap_or(0.0),
            "pending_count": row.try_get::<i64, _>("pending_outbound").unwrap_or(0),
            "completed_count": row.try_get::<i64, _>("completed_outbound").unwrap_or(0),
        });
    }

    ApiResponse::success(overview_data, "获取供应链概览数据成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:dashboard:read"])),
    path = "/dashboard/purchase-inbound-outbound",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/dashboard"
)]
pub async fn purchase_inbound_outbound_stats(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DashboardQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:dashboard:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let start_date = params.start_date.unwrap_or_else(|| {
        let now = chrono::Utc::now();
        let start = now - chrono::Duration::days(90);
        start.format("%Y-%m-%d").to_string()
    });
    let end_date = params
        .end_date
        .unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());

    let purchase_trend = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 
            DATE_TRUNC('day', created_at) as date,
            COUNT(*) as order_count,
            COALESCE(SUM(total_amount)::float8, 0) as total_amount
        FROM scm.purchase_orders
        WHERE created_at >= $1::timestamptz
          AND created_at < ($2::timestamptz + INTERVAL '1 day')
          AND tenant_id = $3::uuid
        GROUP BY DATE_TRUNC('day', created_at)
        ORDER BY date
        "#
    ))
    .bind(&start_date)
    .bind(&end_date)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    let inbound_trend = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 
            DATE_TRUNC('day', created_at) as date,
            COUNT(*) as order_count,
            COALESCE(SUM(total_quantity)::float8, 0) as total_quantity
        FROM scm.wms_inbound_order_snapshots
        WHERE created_at >= $1::timestamptz
          AND created_at < ($2::timestamptz + INTERVAL '1 day')
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND tenant_id = $4::uuid
          AND deleted_at IS NULL
        GROUP BY DATE_TRUNC('day', created_at)
        ORDER BY date
        "#
    ))
    .bind(&start_date)
    .bind(&end_date)
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    let outbound_trend = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 
            DATE_TRUNC('day', created_at) as date,
            COUNT(*) as order_count,
            COALESCE(SUM(total_quantity)::float8, 0) as total_quantity
        FROM scm.wms_outbound_order_snapshots
        WHERE created_at >= $1::timestamptz
          AND created_at < ($2::timestamptz + INTERVAL '1 day')
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND tenant_id = $4::uuid
          AND deleted_at IS NULL
        GROUP BY DATE_TRUNC('day', created_at)
        ORDER BY date
        "#
    ))
    .bind(&start_date)
    .bind(&end_date)
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    let format_trend = |rows: Result<Vec<sqlx::postgres::PgRow>, sqlx::Error>,
                        amount_field: &str|
     -> Vec<serde_json::Value> {
        match rows {
            Ok(rows) => rows
                .iter()
                .filter_map(|row| {
                    let date: Option<chrono::DateTime<chrono::Utc>> = row.try_get("date").ok();
                    let Some(date) = date else {
                        tracing::warn!("趋势数据缺少 date 列值，跳过该行");
                        return None;
                    };
                    let order_count: i64 = row.try_get("order_count").unwrap_or(0);
                    let amount: f64 = row.try_get(amount_field).unwrap_or(0.0);
                    Some(serde_json::json!({
                        "date": date.format("%Y-%m-%d").to_string(),
                        "order_count": order_count,
                        "amount": amount
                    }))
                })
                .collect(),
            Err(e) => {
                tracing::error!("查询趋势数据失败: {}", e);
                vec![]
            }
        }
    };

    let purchase_data = format_trend(purchase_trend, "total_amount");
    let inbound_data = format_trend(inbound_trend, "total_quantity");
    let outbound_data = format_trend(outbound_trend, "total_quantity");

    ApiResponse::success(
        serde_json::json!({
            "period": {
                "start_date": start_date,
                "end_date": end_date
            },
            "purchase_trend": purchase_data,
            "inbound_trend": inbound_data,
            "outbound_trend": outbound_data,
        }),
        "获取采购-入库-出库全链路统计成功",
    )
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SupplierPerformanceItem {
    pub id: Uuid,
    pub name: String,
    pub code: Option<String>,
    pub category: Option<String>,
    pub total_orders: i64,
    pub total_amount: f64,
    pub on_time_delivery_rate: f64,
    pub quality_pass_rate: f64,
    pub avg_response_time_hours: f64,
    pub overall_score: f64,
    pub level: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:dashboard:read"])),
    path = "/dashboard/supplier-performance",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/dashboard"
)]
pub async fn supplier_performance(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DashboardQueryParams>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:dashboard:read") {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let start_date = params.start_date.unwrap_or_else(|| {
        let now = chrono::Utc::now();
        let start = now - chrono::Duration::days(90);
        start.format("%Y-%m-%d").to_string()
    });
    let end_date = params
        .end_date
        .unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 
            s.id,
            CASE WHEN $4='en' THEN COALESCE(s.name_en, s.name) ELSE s.name END AS name,
            s.code,
            s.category,
            COUNT(po.id) as total_orders,
            COALESCE(SUM(po.total_amount)::float8, 0) as total_amount,
            COALESCE(AVG(CASE 
                WHEN po.delivery_date IS NOT NULL AND po.updated_at <= po.delivery_date THEN 100
                WHEN po.delivery_date IS NOT NULL THEN 50
                ELSE 70
            END)::float8, 0) as on_time_delivery_rate,
            COALESCE(AVG(CASE 
                WHEN EXISTS (
                    SELECT 1 FROM scm.incoming_inspections ii
                    WHERE ii.notice_id IN (
                        SELECT id FROM scm.incoming_notices 
                        WHERE purchase_order_id = po.id
                    ) AND ii.status = 'passed'
                ) THEN 100
                WHEN EXISTS (
                    SELECT 1 FROM scm.incoming_inspections ii
                    WHERE ii.notice_id IN (
                        SELECT id FROM scm.incoming_notices 
                        WHERE purchase_order_id = po.id
                    ) AND ii.status = 'failed'
                ) THEN 60
                ELSE 85
            END)::float8, 0) as quality_pass_rate,
            COALESCE(AVG(
                EXTRACT(EPOCH FROM (po.created_at - s.created_at)) / 3600
            )::float8, 0) as avg_response_time_hours,
            COALESCE(se.total_score::float8, 0) as overall_score,
            s.level
        FROM scm.suppliers s
        LEFT JOIN scm.purchase_orders po 
            ON po.supplier_id = s.id
            AND po.created_at >= $1::timestamptz
            AND po.created_at < ($2::timestamptz + INTERVAL '1 day')
            AND po.tenant_id = $3::uuid
        LEFT JOIN (
            SELECT supplier_id, MAX(total_score) as total_score
            FROM scm.supplier_evaluations
            WHERE created_at >= $1::timestamptz
              AND created_at < ($2::timestamptz + INTERVAL '1 day')
              AND tenant_id = $3::uuid
            GROUP BY supplier_id
        ) se ON s.id = se.supplier_id
        WHERE s.status = 'active'
          AND s.tenant_id = $3::uuid
        GROUP BY s.id, s.code, s.category, se.total_score, s.level, CASE WHEN $4='en' THEN COALESCE(s.name_en, s.name) ELSE s.name END
        ORDER BY overall_score DESC
        LIMIT 10
        "#
    ))
    .bind(&start_date)
    .bind(&end_date)
    .bind(tenant_bind)
    .bind(locale)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let suppliers_result: Result<Vec<SupplierPerformanceItem>, sqlx::Error> = rows
                .iter()
                .map(|row| {
                    Ok(SupplierPerformanceItem {
                        id: row.try_get("id")?,
                        name: row.try_get("name")?,
                        code: row.try_get("code")?,
                        category: row.try_get("category")?,
                        total_orders: row.try_get("total_orders")?,
                        total_amount: row.try_get("total_amount")?,
                        on_time_delivery_rate: row.try_get("on_time_delivery_rate")?,
                        quality_pass_rate: row.try_get("quality_pass_rate")?,
                        avg_response_time_hours: row.try_get("avg_response_time_hours")?,
                        overall_score: row.try_get("overall_score")?,
                        level: row.try_get("level")?,
                    })
                })
                .collect();

            let suppliers = match suppliers_result {
                Ok(suppliers) => suppliers,
                Err(e) => {
                    tracing::error!("解析供应商绩效排行失败: {}", e);
                    return ApiResponse::from(TopemsError::internal("解析供应商绩效排行失败", e));
                }
            };

            let category_distribution = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT 
                    category,
                    COUNT(*) as supplier_count,
                    COALESCE(SUM(total_amount), 0) as total_purchase_amount
                FROM (
                    SELECT 
                        s.category,
                        s.id,
                        COALESCE(SUM(po.total_amount)::float8, 0) as total_amount
                    FROM scm.suppliers s
                    LEFT JOIN scm.purchase_orders po 
                        ON po.supplier_id = s.id
                        AND po.created_at >= $1::timestamptz
                        AND po.created_at < ($2::timestamptz + INTERVAL '1 day')
                        AND po.tenant_id = $3::uuid
                    WHERE s.status = 'active'
                      AND s.tenant_id = $3::uuid
                    GROUP BY s.category, s.id
                ) sub
                GROUP BY category
                ORDER BY supplier_count DESC
                "#
            ))
            .bind(&start_date)
            .bind(&end_date)
            .bind(tenant_bind)
            .fetch_all(&mut **txn)
            .await;

            let category_stats: Vec<serde_json::Value> = match category_distribution {
                Ok(rows) => rows
                    .iter()
                    .map(|row| {
                        serde_json::json!({
                            "category": row.try_get::<Option<String>, _>("category").unwrap_or(Some("未分类".to_string())).unwrap_or_else(|| "未分类".to_string()),
                            "supplier_count": row.try_get::<i64, _>("supplier_count").unwrap_or(0),
                            "total_purchase_amount": row.try_get::<f64, _>("total_purchase_amount").unwrap_or(0.0),
                        })
                    })
                    .collect(),
                Err(e) => {
                    tracing::error!("查询供应商分类统计失败: {}", e);
                    vec![]
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "period": {
                        "start_date": start_date,
                        "end_date": end_date
                    },
                    "top_suppliers": suppliers,
                    "category_distribution": category_stats,
                }),
                "获取供应商绩效概览成功",
            )
        }
        Err(e) => {
            tracing::error!("获取供应商绩效概览失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取供应商绩效概览失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:dashboard:read"])),
    path = "/dashboard/real-time-status",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/dashboard"
)]
pub async fn real_time_status(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DashboardQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:dashboard:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let pending_purchase = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_orders WHERE status = 'pending'
          AND tenant_id = $1::uuid"
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "pending_purchase 统计失败，按 0 展示，看板数字可能偏低");
        0
    });

    let pending_inbound = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FROM scm.wms_inbound_order_snapshots 
        WHERE status = 'pending'
          AND ($1::uuid IS NULL OR warehouse_id = $1)
          AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#
    ))
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "pending_inbound 统计失败，按 0 展示，看板数字可能偏低");
        0
    });

    let pending_outbound = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FROM scm.wms_outbound_order_snapshots 
        WHERE status = 'pending'
          AND ($1::uuid IS NULL OR warehouse_id = $1)
          AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#
    ))
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "pending_outbound 统计失败，按 0 展示，看板数字可能偏低");
        0
    });

    let low_stock_count = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FROM scm.wms_inventory_snapshots
        WHERE available_quantity < COALESCE(min_quantity, 0)
          AND ($1::uuid IS NULL OR warehouse_id = $1)
          AND tenant_id = $2::uuid
        "#
    ))
    .bind(params.warehouse_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "low_stock_count 统计失败，按 0 展示，看板数字可能偏低");
        0
    });

    let pending_inspection = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.incoming_inspections WHERE status = 'pending'
          AND tenant_id = $1::uuid"
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "pending_inspection 统计失败，按 0 展示，看板数字可能偏低");
        0
    });

    let replenishment_suggestions = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FROM scm.wms_replenishment_suggestion_snapshots WHERE status = 'draft'
          AND tenant_id = $1::uuid
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "replenishment_suggestions 统计失败，按 0 展示，看板数字可能偏低");
        0
    });

    let mrp_suggestions = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.mrp_suggestions WHERE status = 'draft'
          AND tenant_id = $1::uuid"
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "mrp_suggestions 统计失败，按 0 展示，看板数字可能偏低");
        0
    });

    ApiResponse::success(
        serde_json::json!({
            "pending_purchase_orders": pending_purchase,
            "pending_inbound_orders": pending_inbound,
            "pending_outbound_orders": pending_outbound,
            "low_stock_items": low_stock_count,
            "pending_inspections": pending_inspection,
            "pending_replenishment_suggestions": replenishment_suggestions,
            "pending_mrp_suggestions": mrp_suggestions,
            "timestamp": chrono::Utc::now().to_rfc3339(),
        }),
        "获取实时状态成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:dashboard:write"])),
    path = "/dashboard/replenishment-snapshots",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/dashboard"
)]
pub async fn generate_replenishment_snapshots(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:dashboard:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("开启请求事务作用域失败: {}", e);
            return ApiResponse::server_error("生成补货建议快照失败");
        }
    };

    // 当天草稿快照整体重算，保证重复调用幂等
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        DELETE FROM scm.wms_replenishment_suggestion_snapshots
        WHERE tenant_id = $1::uuid
          AND status = 'draft'
          AND synced_at::date = CURRENT_DATE
        "#
    ))
    .bind(tenant_bind)
    .execute(&mut scope)
    .await
    {
        tracing::error!("清理当日补货快照失败: {}", e);
        drop(scope);
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::server_error("生成补货建议快照失败");
    }

    let insert_result = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.wms_replenishment_suggestion_snapshots
            (suggestion_number, warehouse_id, item_id, item_code, item_name,
             suggested_quantity, unit, status, tenant_id, synced_at, created_at, updated_at)
        SELECT
            'RPL-' || to_char(CURRENT_DATE, 'YYYYMMDD') || '-'
                || LPAD(ROW_NUMBER() OVER (ORDER BY x.item_code, x.warehouse_id)::text, 4, '0'),
            x.warehouse_id, x.item_id, x.item_code, x.item_name,
            GREATEST(x.min_quantity - x.available_quantity, 0), x.unit,
            'draft', $1::uuid, NOW(), NOW(), NOW()
        FROM (
            SELECT DISTINCT ON (item_code, warehouse_id)
                item_code, warehouse_id, item_id, item_name, unit,
                available_quantity, min_quantity
            FROM scm.wms_inventory_snapshots
            WHERE tenant_id = $1::uuid
              AND deleted_at IS NULL
            ORDER BY item_code, warehouse_id, snapshot_date DESC, created_at DESC
        ) x
        WHERE x.available_quantity < x.min_quantity
        "#
    ))
    .bind(tenant_bind)
    .execute(&mut scope)
    .await;

    let generated = match insert_result {
        Ok(result) => result.rows_affected(),
        Err(e) => {
            tracing::error!("生成补货建议快照失败: {}", e);
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::server_error("生成补货建议快照失败");
        }
    };
    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({"generated": generated}),
        "生成补货建议快照成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_query_params_defaults_via_serde() {
        let q: DashboardQueryParams = serde_json::from_str("{}").expect("deserialize empty");
        assert!(q.start_date.is_none());
        assert!(q.end_date.is_none());
        assert!(q.warehouse_id.is_none());
    }

    #[test]
    fn dashboard_query_params_roundtrip_preserves_fields() {
        let warehouse_id = Uuid::new_v4();
        let json = serde_json::json!({
            "start_date": "2026-01-01",
            "end_date": "2026-01-31",
            "warehouse_id": warehouse_id,
        });
        let q: DashboardQueryParams = serde_json::from_value(json).expect("deserialize");
        assert_eq!(q.start_date.as_deref(), Some("2026-01-01"));
        assert_eq!(q.end_date.as_deref(), Some("2026-01-31"));
        assert_eq!(q.warehouse_id, Some(warehouse_id));
    }

    #[test]
    fn dashboard_query_params_partial_population() {
        let json = r#"{"start_date": "2026-02-01"}"#;
        let q: DashboardQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.start_date.as_deref(), Some("2026-02-01"));
        assert!(q.end_date.is_none());
    }

    #[test]
    fn dashboard_query_params_ignores_unknown_fields() {
        let json = r#"{"end_date": "2026-03-01", "extra": "ignored"}"#;
        let q: DashboardQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.end_date.as_deref(), Some("2026-03-01"));
    }

    #[test]
    fn supplier_performance_item_serde_roundtrip_preserves_fields() {
        let item = SupplierPerformanceItem {
            id: Uuid::new_v4(),
            name: "Acme".to_string(),
            code: Some("SUP-001".to_string()),
            category: Some("raw".to_string()),
            total_orders: 42,
            total_amount: 12345.67,
            on_time_delivery_rate: 95.5,
            quality_pass_rate: 98.2,
            avg_response_time_hours: 12.5,
            overall_score: 88.0,
            level: Some("A".to_string()),
        };
        let json = serde_json::to_string(&item).expect("serialize");
        let back: SupplierPerformanceItem = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.id, item.id);
        assert_eq!(back.name, item.name);
        assert_eq!(back.code, item.code);
        assert_eq!(back.category, item.category);
        assert_eq!(back.total_orders, item.total_orders);
        assert_eq!(back.total_amount, item.total_amount);
        assert_eq!(back.on_time_delivery_rate, item.on_time_delivery_rate);
        assert_eq!(back.quality_pass_rate, item.quality_pass_rate);
        assert_eq!(back.avg_response_time_hours, item.avg_response_time_hours);
        assert_eq!(back.overall_score, item.overall_score);
        assert_eq!(back.level, item.level);
    }

    #[test]
    fn supplier_performance_item_handles_optional_none_fields() {
        let json = r#"{
            "id": "00000000-0000-0000-0000-000000000000",
            "name": "Supplier",
            "code": null,
            "category": null,
            "total_orders": 0,
            "total_amount": 0.0,
            "on_time_delivery_rate": 0.0,
            "quality_pass_rate": 0.0,
            "avg_response_time_hours": 0.0,
            "overall_score": 0.0,
            "level": null
        }"#;
        let item: SupplierPerformanceItem = serde_json::from_str(json).expect("deserialize");
        assert_eq!(item.name, "Supplier");
        assert!(item.code.is_none());
        assert!(item.category.is_none());
        assert!(item.level.is_none());
        assert_eq!(item.total_orders, 0);
    }

    #[test]
    fn supplier_performance_item_clone_is_equal() {
        let item = SupplierPerformanceItem {
            id: Uuid::new_v4(),
            name: "X".to_string(),
            code: None,
            category: None,
            total_orders: 1,
            total_amount: 1.0,
            on_time_delivery_rate: 1.0,
            quality_pass_rate: 1.0,
            avg_response_time_hours: 1.0,
            overall_score: 1.0,
            level: None,
        };
        let cloned = item.clone();
        assert_eq!(cloned.id, item.id);
        assert_eq!(cloned.name, item.name);
        assert_eq!(cloned.total_orders, item.total_orders);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }
}
