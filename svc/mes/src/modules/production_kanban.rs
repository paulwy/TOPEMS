//! Production Kanban handlers
//!
//! 生产看板只读接口：提供看板总览、订单进度、工位状态、质量趋势、设备状态等聚合查询。

use axum::{extract::Extension, extract::State, routing::get, Router};
use chrono::NaiveDate;
use serde::Serialize;
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use topems_shared_db::decimal::big_decimal_to_f64;

fn get_tenant_id(claims: &Claims) -> Uuid {
    claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or(Uuid::nil())
}

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/kanban/dashboard", get(get_dashboard))
        .route("/kanban/order-progress", get(get_order_progress))
        .route("/kanban/workstation-status", get(get_workstation_status))
        .route("/kanban/quality-trend", get(get_quality_trend))
        .route("/kanban/equipment-status", get(get_equipment_status))
        // 前端契约兜底：模板带可选路径段 — 待上游支持
        .route(
            "/kanban/order-progress/{_id}",
            get(get_order_progress_alias),
        )
        .route("/kanban/quality-trend/{_id}", get(get_quality_trend_alias))
        .route("/kanban/dashboard/{_id}", get(get_dashboard_alias))
        .route(
            "/kanban/equipment-status/{_id}",
            get(get_equipment_status_alias),
        )
}

// ==================== Response Types ====================

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct KanbanSummary {
    pub total_orders: i64,
    pub in_progress_orders: i64,
    pub completed_orders: i64,
    pub today_output: f64,
    pub pass_rate: f64,
    pub oee: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DashboardResponse {
    pub summary: KanbanSummary,
    pub order_progress: Vec<OrderProgressResponse>,
    pub workstation_status: Vec<WorkstationStatusResponse>,
    pub quality_trend: Vec<QualityTrendResponse>,
    pub equipment_status: Vec<EquipmentStatusResponse>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OrderProgressResponse {
    pub order_id: String,
    pub order_number: String,
    pub product_name: String,
    #[serde(alias = "planned_quantity", rename = "plannedQuantity")]
    pub planned_quantity: f64,
    pub completed_quantity: f64,
    pub progress: f64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WorkstationStatusResponse {
    pub work_station_id: String,
    pub work_station_name: String,
    pub status: String,
    pub current_order: Option<String>,
    pub current_product: Option<String>,
    pub output_today: Option<f64>,
    pub operator: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct QualityTrendResponse {
    pub date: String,
    pub pass_rate: f64,
    pub total_quantity: f64,
    pub good_quantity: f64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EquipmentStatusResponse {
    pub equipment_id: String,
    pub equipment_name: String,
    pub equipment_code: String,
    pub status: String,
    pub oee: Option<f64>,
}

// ==================== Helper Functions ====================

// ==================== Handlers ====================

/// GET /api/mes/kanban/dashboard
///
/// 看板总览：聚合返回 summary、订单进度、工位状态、质量趋势、设备状态。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/dashboard",
    tag = "ProductionKanban",
    responses(
        (status = 200, description = "看板总览", body = ApiResponse<DashboardResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
pub async fn get_dashboard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<DashboardResponse> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取看板总览失败");
        }
    };

    // 1. Summary: 订单统计 + 今日产量 + 合格率 + OEE
    let order_stats = sqlx::query(
        r#"
        SELECT
            COUNT(*) as total_orders,
            COUNT(*) FILTER (WHERE status = 'in_progress') as in_progress_orders,
            COUNT(*) FILTER (WHERE status = 'completed') as completed_orders,
            COALESCE(SUM(completed_quantity), 0) as total_output
        FROM mes.production_orders
        WHERE tenant_id = $1::uuid
        "#,
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let order_stats = match order_stats {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch order stats: {}", e);
            return ApiResponse::server_error("获取看板总览失败");
        }
    };

    // 今日产量
    let today_output = sqlx::query(
        r#"
        SELECT COALESCE(SUM(completed_quantity), 0) as today_output
        FROM mes.production_records
        WHERE start_time::date = CURRENT_DATE
          AND tenant_id = $1::uuid
        "#,
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let today_output_val = match today_output {
        Ok(r) => r
            .try_get::<Option<BigDecimal>, _>("today_output")
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_string()
            .parse::<f64>()
            .unwrap_or(0.0),
        Err(e) => {
            tracing::error!("Failed to fetch today output: {}", e);
            0.0
        }
    };

    // 质量合格率
    let quality_stats = sqlx::query(
        r#"
        SELECT
            COALESCE(SUM(quantity), 0) as total_quantity,
            COALESCE(SUM(qualified_quantity), 0) as good_quantity
        FROM mes.quality_records qr
        WHERE qr.quality_status IN ('qualified', 'rejected')
          AND EXISTS (
                   SELECT 1 FROM mes.production_orders po
                   WHERE po.id = qr.order_id AND po.tenant_id = $1::uuid
               )
        "#,
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let quality_stats = match quality_stats {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch quality stats: {}", e);
            return ApiResponse::server_error("获取看板总览失败");
        }
    };

    let total_qty = big_decimal_to_f64(
        quality_stats
            .try_get::<Option<BigDecimal>, _>("total_quantity")
            .ok()
            .flatten(),
    );
    let good_qty = big_decimal_to_f64(
        quality_stats
            .try_get::<Option<BigDecimal>, _>("good_quantity")
            .ok()
            .flatten(),
    );
    let pass_rate = if total_qty > 0.0 {
        (good_qty / total_qty) * 100.0
    } else {
        0.0
    };

    // 设备 OEE 平均值
    let oee_stats = sqlx::query(
        r#"
        SELECT COALESCE(AVG(oee), 0) as avg_oee
        FROM (
            SELECT DISTINCT ON (equipment_id) oee
            FROM mes.equipment_oee
            WHERE tenant_id = $1::uuid
            ORDER BY equipment_id, record_date DESC
        ) latest
        "#,
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let oee_avg = match oee_stats {
        Ok(r) => {
            r.try_get::<Option<f64>, _>("avg_oee")
                .ok()
                .flatten()
                .unwrap_or(0.0)
                * 100.0
        }
        Err(e) => {
            tracing::error!("Failed to fetch equipment OEE: {}", e);
            0.0
        }
    };

    let summary = KanbanSummary {
        total_orders: order_stats
            .try_get::<Option<i64>, _>("total_orders")
            .ok()
            .flatten()
            .unwrap_or(0),
        in_progress_orders: order_stats
            .try_get::<Option<i64>, _>("in_progress_orders")
            .ok()
            .flatten()
            .unwrap_or(0),
        completed_orders: order_stats
            .try_get::<Option<i64>, _>("completed_orders")
            .ok()
            .flatten()
            .unwrap_or(0),
        today_output: today_output_val,
        pass_rate,
        oee: oee_avg,
    };

    // 2. 订单进度
    let orders = sqlx::query(
        r#"
        SELECT
            id, order_number AS order_no, product_name, quantity, completed_quantity, status
        FROM mes.production_orders
        WHERE tenant_id = $1::uuid
        ORDER BY created_at DESC
        LIMIT 10
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let order_progress: Vec<OrderProgressResponse> = match orders {
        Ok(rows) => rows
            .into_iter()
            .map(|r| {
                let planned = r
                    .try_get::<Option<i64>, _>("quantity")
                    .ok()
                    .flatten()
                    .unwrap_or_default() as f64;
                let completed = r
                    .try_get::<Option<i64>, _>("completed_quantity")
                    .ok()
                    .flatten()
                    .unwrap_or_default() as f64;
                let progress = if planned > 0.0 {
                    (completed / planned) * 100.0
                } else {
                    0.0
                };
                OrderProgressResponse {
                    order_id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
                    order_number: r.try_get::<String, _>("order_no").unwrap_or_default(),
                    product_name: r.try_get::<String, _>("product_name").unwrap_or_default(),
                    planned_quantity: planned,
                    completed_quantity: completed,
                    progress,
                    status: r
                        .try_get::<Option<String>, _>("status")
                        .ok()
                        .flatten()
                        .unwrap_or_default(),
                }
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch order progress: {}", e);
            vec![]
        }
    };

    // 3. 工位状态
    let ws_rows = sqlx::query(
        r#"
        SELECT
            ws.id           AS work_station_id,
            ws.station_name         AS work_station_name,
            ws.status       AS status,
            po.order_number     AS current_order,
            po.product_name AS current_product,
            today_stats.output_today AS output_today,
            pr.operator_id  AS operator
        FROM mes.work_stations ws
        LEFT JOIN LATERAL (
            SELECT order_id, operator_id
            FROM mes.production_records
            WHERE work_station_id = ws.id AND status = 'in_progress'
              AND tenant_id = $1::uuid
            ORDER BY start_time DESC
            LIMIT 1
        ) pr ON true
        LEFT JOIN mes.production_orders po ON pr.order_id = po.id
            AND po.tenant_id = $1::uuid
        LEFT JOIN LATERAL (
            SELECT COALESCE(SUM(completed_quantity), 0) AS output_today
            FROM mes.production_records
            WHERE work_station_id = ws.id
              AND start_time::date = CURRENT_DATE
              AND tenant_id = $1::uuid
        ) today_stats ON true
        WHERE ws.tenant_id = $1::uuid
        ORDER BY ws.station_name
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let workstation_status: Vec<WorkstationStatusResponse> = match ws_rows {
        Ok(rows) => rows
            .into_iter()
            .map(|r| WorkstationStatusResponse {
                work_station_id: r
                    .try_get::<Uuid, _>("work_station_id")
                    .unwrap_or_default()
                    .to_string(),
                work_station_name: r
                    .try_get::<String, _>("work_station_name")
                    .unwrap_or_default(),
                status: r
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "active".to_string()),
                current_order: r
                    .try_get::<Option<String>, _>("current_order")
                    .ok()
                    .flatten(),
                current_product: r
                    .try_get::<Option<String>, _>("current_product")
                    .ok()
                    .flatten(),
                output_today: Some(big_decimal_to_f64(
                    r.try_get::<Option<BigDecimal>, _>("output_today")
                        .ok()
                        .flatten(),
                )),
                operator: r
                    .try_get::<Option<Uuid>, _>("operator")
                    .ok()
                    .flatten()
                    .map(|u| u.to_string()),
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch workstation status: {}", e);
            vec![]
        }
    };

    // 4. 质量趋势（近7天）
    let qt_rows = sqlx::query(
        r#"
        SELECT
            DATE(created_at) AS date,
            COALESCE(SUM(quantity), 0) AS total_quantity,
            COALESCE(SUM(qualified_quantity), 0) AS good_quantity
        FROM mes.quality_records qr
        WHERE qr.created_at >= CURRENT_DATE - INTERVAL '7 days'
          AND EXISTS (
                   SELECT 1 FROM mes.production_orders po
                   WHERE po.id = qr.order_id AND po.tenant_id = $1::uuid
               )
        GROUP BY DATE(qr.created_at)
        ORDER BY date DESC
        LIMIT 7
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let quality_trend: Vec<QualityTrendResponse> = match qt_rows {
        Ok(rows) => rows
            .into_iter()
            .map(|r| {
                let date = r
                    .try_get::<Option<NaiveDate>, _>("date")
                    .ok()
                    .flatten()
                    .map(|d| d.to_string())
                    .unwrap_or_default();
                let total = big_decimal_to_f64(
                    r.try_get::<Option<BigDecimal>, _>("total_quantity")
                        .ok()
                        .flatten(),
                );
                let good = big_decimal_to_f64(
                    r.try_get::<Option<BigDecimal>, _>("good_quantity")
                        .ok()
                        .flatten(),
                );
                let pass_rate = if total > 0.0 {
                    (good / total) * 100.0
                } else {
                    0.0
                };
                QualityTrendResponse {
                    date,
                    pass_rate,
                    total_quantity: total,
                    good_quantity: good,
                }
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch quality trend: {}", e);
            vec![]
        }
    };

    // 5. 设备状态
    let eq_rows = sqlx::query(
        r#"
        SELECT
            e.id            AS equipment_id,
            e.equipment_name AS equipment_name,
            e.equipment_code AS equipment_code,
            e.status        AS status,
            latest_oee.oee  AS oee
        FROM mes.equipment e
        LEFT JOIN LATERAL (
            SELECT oee
            FROM mes.equipment_oee
            WHERE equipment_id = e.id
              AND tenant_id = $1::uuid
            ORDER BY record_date DESC
            LIMIT 1
        ) latest_oee ON true
        WHERE e.tenant_id = $1::uuid
        ORDER BY e.equipment_name
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let equipment_status: Vec<EquipmentStatusResponse> = match eq_rows {
        Ok(rows) => rows
            .into_iter()
            .map(|r| EquipmentStatusResponse {
                equipment_id: r
                    .try_get::<Uuid, _>("equipment_id")
                    .unwrap_or_default()
                    .to_string(),
                equipment_name: r.try_get::<String, _>("equipment_name").unwrap_or_default(),
                equipment_code: r.try_get::<String, _>("equipment_code").unwrap_or_default(),
                status: r
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "normal".to_string()),
                oee: Some(
                    r.try_get::<Option<f64>, _>("oee")
                        .ok()
                        .flatten()
                        .unwrap_or(0.0),
                ),
            })
            .collect(),
        Err(e) => {
            tracing::error!("Failed to fetch equipment status: {}", e);
            vec![]
        }
    };

    ApiResponse::success(
        DashboardResponse {
            summary,
            order_progress,
            workstation_status,
            quality_trend,
            equipment_status,
        },
        "获取看板总览成功",
    )
}

/// GET /api/mes/kanban/order-progress
///
/// 订单进度列表：progress = completed_quantity / quantity * 100
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/order-progress",
    tag = "ProductionKanban",
    responses(
        (status = 200, description = "订单进度", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
pub async fn get_order_progress(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<OrderProgressResponse>> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取订单进度失败");
        }
    };

    let result = sqlx::query(
        r#"
        SELECT
            id, order_number AS order_no, product_name, quantity, completed_quantity, status
        FROM mes.production_orders
        WHERE tenant_id = $1::uuid
        ORDER BY created_at DESC
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let orders = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch order progress: {}", e);
            return ApiResponse::server_error("获取订单进度失败");
        }
    };

    let list: Vec<OrderProgressResponse> = orders
        .into_iter()
        .map(|r| {
            let planned = r
                .try_get::<Option<i64>, _>("quantity")
                .ok()
                .flatten()
                .unwrap_or_default() as f64;
            let completed = r
                .try_get::<Option<i64>, _>("completed_quantity")
                .ok()
                .flatten()
                .unwrap_or_default() as f64;
            let progress = if planned > 0.0 {
                (completed / planned) * 100.0
            } else {
                0.0
            };
            OrderProgressResponse {
                order_id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
                order_number: r.try_get::<String, _>("order_no").unwrap_or_default(),
                product_name: r.try_get::<String, _>("product_name").unwrap_or_default(),
                planned_quantity: planned,
                completed_quantity: completed,
                progress,
                status: r
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            }
        })
        .collect();

    ApiResponse::success(list, "获取订单进度成功")
}

/// GET /api/mes/kanban/workstation-status
///
/// 工位状态：每台工位关联当前在制生产记录及当日产出。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/workstation-status",
    tag = "ProductionKanban",
    responses(
        (status = 200, description = "工位状态", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_workstation_status(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<WorkstationStatusResponse>> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工位状态失败");
        }
    };

    let result = sqlx::query(
        r#"
        SELECT
            ws.id           AS work_station_id,
            ws.station_name         AS work_station_name,
            ws.status       AS status,
            po.order_number     AS current_order,
            po.product_name AS current_product,
            today_stats.output_today AS output_today,
            pr.operator_id  AS operator
        FROM mes.work_stations ws
        LEFT JOIN LATERAL (
            SELECT order_id, operator_id
            FROM mes.production_records
            WHERE work_station_id = ws.id AND status = 'in_progress'
              AND tenant_id = $1::uuid
            ORDER BY start_time DESC
            LIMIT 1
        ) pr ON true
        LEFT JOIN mes.production_orders po ON pr.order_id = po.id
            AND po.tenant_id = $1::uuid
        LEFT JOIN LATERAL (
            SELECT COALESCE(SUM(completed_quantity), 0) AS output_today
            FROM mes.production_records
            WHERE work_station_id = ws.id
              AND start_time::date = CURRENT_DATE
              AND tenant_id = $1::uuid
        ) today_stats ON true
        WHERE ws.tenant_id = $1::uuid
        ORDER BY ws.station_name
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let rows = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch workstation status: {}", e);
            return ApiResponse::server_error("获取工位状态失败");
        }
    };

    let list: Vec<WorkstationStatusResponse> = rows
        .into_iter()
        .map(|r| WorkstationStatusResponse {
            work_station_id: r
                .try_get::<Uuid, _>("work_station_id")
                .unwrap_or_default()
                .to_string(),
            work_station_name: r
                .try_get::<String, _>("work_station_name")
                .unwrap_or_default(),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "active".to_string()),
            current_order: r
                .try_get::<Option<String>, _>("current_order")
                .ok()
                .flatten(),
            current_product: r
                .try_get::<Option<String>, _>("current_product")
                .ok()
                .flatten(),
            output_today: Some(big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("output_today")
                    .ok()
                    .flatten(),
            )),
            operator: r
                .try_get::<Option<Uuid>, _>("operator")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
        })
        .collect();

    ApiResponse::success(list, "获取工位状态成功")
}

/// GET /api/mes/kanban/quality-trend
///
/// 质量趋势：按天聚合 quality_records，计算合格率与数量。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/quality-trend",
    tag = "ProductionKanban",
    responses(
        (status = 200, description = "质量趋势", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_quality_trend(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<QualityTrendResponse>> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取质量趋势失败");
        }
    };

    let result = sqlx::query(
        r#"
        SELECT
            DATE(qr.created_at) AS date,
            COALESCE(SUM(qr.quantity), 0) AS total_quantity,
            COALESCE(SUM(qr.qualified_quantity), 0) AS good_quantity
        FROM mes.quality_records qr
        WHERE EXISTS (
                   SELECT 1 FROM mes.production_orders po
                   WHERE po.id = qr.order_id AND po.tenant_id = $1::uuid
               )
        GROUP BY DATE(qr.created_at)
        ORDER BY date DESC
        LIMIT 30
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let rows = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch quality trend: {}", e);
            return ApiResponse::server_error("获取质量趋势失败");
        }
    };

    let list: Vec<QualityTrendResponse> = rows
        .into_iter()
        .map(|r| {
            let date = r
                .try_get::<Option<NaiveDate>, _>("date")
                .ok()
                .flatten()
                .map(|d| d.to_string())
                .unwrap_or_default();
            let total = big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("total_quantity")
                    .ok()
                    .flatten(),
            );
            let good = big_decimal_to_f64(
                r.try_get::<Option<BigDecimal>, _>("good_quantity")
                    .ok()
                    .flatten(),
            );
            let pass_rate = if total > 0.0 {
                (good / total) * 100.0
            } else {
                0.0
            };
            QualityTrendResponse {
                date,
                pass_rate,
                total_quantity: total,
                good_quantity: good,
            }
        })
        .collect();

    ApiResponse::success(list, "获取质量趋势成功")
}

/// GET /api/mes/kanban/equipment-status
///
/// 设备状态：每台设备关联最新 OEE 记录。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/equipment-status",
    tag = "ProductionKanban",
    responses(
        (status = 200, description = "设备状态", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_equipment_status(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<EquipmentStatusResponse>> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取设备状态失败");
        }
    };

    let result = sqlx::query(
        r#"
        SELECT
            e.id            AS equipment_id,
            e.equipment_name AS equipment_name,
            e.equipment_code AS equipment_code,
            e.status        AS status,
            latest_oee.oee  AS oee
        FROM mes.equipment e
        LEFT JOIN LATERAL (
            SELECT oee
            FROM mes.equipment_oee
            WHERE equipment_id = e.id
              AND tenant_id = $1::uuid
            ORDER BY record_date DESC
            LIMIT 1
        ) latest_oee ON true
        WHERE e.tenant_id = $1::uuid
        ORDER BY e.equipment_name
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let rows = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch equipment status: {}", e);
            return ApiResponse::server_error("获取设备状态失败");
        }
    };

    let list: Vec<EquipmentStatusResponse> = rows
        .into_iter()
        .map(|r| EquipmentStatusResponse {
            equipment_id: r
                .try_get::<Uuid, _>("equipment_id")
                .unwrap_or_default()
                .to_string(),
            equipment_name: r.try_get::<String, _>("equipment_name").unwrap_or_default(),
            equipment_code: r.try_get::<String, _>("equipment_code").unwrap_or_default(),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "normal".to_string()),
            oee: Some(
                r.try_get::<Option<f64>, _>("oee")
                    .ok()
                    .flatten()
                    .unwrap_or(0.0),
            ),
        })
        .collect();

    ApiResponse::success(list, "获取设备状态成功")
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/dashboard/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/dashboard/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_dashboard_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<DashboardResponse> {
    get_dashboard(State(state), Extension(txn_arc), Extension(claims)).await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/equipment-status/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/equipment-status/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_equipment_status_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<EquipmentStatusResponse>> {
    get_equipment_status(State(state), Extension(txn_arc), Extension(claims)).await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/order-progress/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/order-progress/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_order_progress_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<OrderProgressResponse>> {
    get_order_progress(State(state), Extension(txn_arc), Extension(claims)).await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/quality-trend/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/quality-trend/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_quality_trend_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<QualityTrendResponse>> {
    get_quality_trend(State(state), Extension(txn_arc), Extension(claims)).await
}
