//! Production Kanban handlers
//!
//! 生产看板只读接口：提供看板总览、订单进度、工位状态、质量趋势、设备状态等聚合查询。
//!
//! 口径约定：
//! - 业务时区固定 `Asia/Shanghai`，「今日」按业务时区判定，不用 DB 会话时区；
//! - OEE 在库中是 0–1 小数（`numeric(5,4)`），对外统一折算成百分数（0–100）；
//! - 数量列是 `numeric`，一律用 `BigDecimal` 解码后转 f64，不能用 i64/f64 直接解。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::{BigDecimal, Uuid};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use topems_shared_db::decimal::big_decimal_to_f64;

/// 业务时区。全仓打卡/考勤已统一用 `Asia/Shanghai`，看板与之对齐。
const BUSINESS_TZ: &str = "Asia/Shanghai";

/// 订单进度默认返回条数 / 上限
const ORDER_PROGRESS_DEFAULT_LIMIT: i32 = 200;
const ORDER_PROGRESS_MAX_LIMIT: i32 = 500;

/// 质量趋势默认天数 / 上下限
const QUALITY_TREND_DEFAULT_DAYS: i32 = 7;
const QUALITY_TREND_MAX_DAYS: i32 = 90;

fn require_tenant_id(claims: &Claims) -> Result<Uuid, &'static str> {
    match claims.tenant_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match Uuid::parse_str(raw.trim()) {
            Ok(id) if !id.is_nil() => Ok(id),
            _ => Err("租户标识无效"),
        },
        _ => Err("缺少租户上下文，请重新登录"),
    }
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

// ==================== Query Types ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct OrderProgressQuery {
    /// 计划开工日期（YYYY-MM-DD）。缺省时返回最近订单。
    date: Option<NaiveDate>,
    /// 返回条数，默认 200，上限 500
    limit: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct QualityTrendQuery {
    /// 统计天数，默认 7，范围 1–90
    days: Option<i32>,
}

fn clamp_limit(raw: Option<i32>) -> i32 {
    raw.unwrap_or(ORDER_PROGRESS_DEFAULT_LIMIT)
        .clamp(1, ORDER_PROGRESS_MAX_LIMIT)
}

fn clamp_days(raw: Option<i32>) -> i32 {
    raw.unwrap_or(QUALITY_TREND_DEFAULT_DAYS)
        .clamp(1, QUALITY_TREND_MAX_DAYS)
}

/// OEE 0–1 小数 → 百分数（保留一位小数，避免 84.99999 的浮点噪声）
fn oee_to_percent(oee: Option<BigDecimal>) -> Option<f64> {
    oee.map(|v| (big_decimal_to_f64(Some(v)) * 100.0 * 10.0).round() / 10.0)
}

// ==================== Response Types ====================

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct KanbanSummary {
    pub total_orders: i64,
    pub in_progress_orders: i64,
    pub completed_orders: i64,
    pub today_output: f64,
    pub pass_rate: f64,
    /// 百分数 0–100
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
    /// 前端按 camelCase 读取；其余字段为 snake_case，保持既有契约不动
    #[serde(rename = "plannedQuantity")]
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
    /// 百分数 0–100；无 OEE 记录时为 null
    pub oee: Option<f64>,
}

// ==================== Internal Rows ====================

#[derive(Debug, FromRow)]
struct OrderStatsRow {
    total_orders: i64,
    in_progress_orders: i64,
    completed_orders: i64,
}

#[derive(Debug, FromRow)]
struct QualityStatsRow {
    total_quantity: BigDecimal,
    good_quantity: BigDecimal,
}

#[derive(Debug, FromRow)]
struct OeeAverageRow {
    avg_oee: BigDecimal,
}

#[derive(Debug, FromRow)]
struct OrderRow {
    id: Uuid,
    order_no: String,
    product_name: String,
    quantity: i64,
    completed_quantity: Option<BigDecimal>,
    status: String,
}

#[derive(Debug, FromRow)]
struct WorkstationRow {
    work_station_id: Uuid,
    work_station_name: String,
    status: Option<String>,
    current_order: Option<String>,
    current_product: Option<String>,
    output_today: Option<BigDecimal>,
    operator_name: Option<String>,
}

#[derive(Debug, FromRow)]
struct QualityTrendRow {
    trade_date: Option<NaiveDate>,
    total_quantity: BigDecimal,
    good_quantity: BigDecimal,
}

#[derive(Debug, FromRow)]
struct EquipmentRow {
    equipment_id: Uuid,
    equipment_name: String,
    equipment_code: String,
    status: Option<String>,
    oee: Option<BigDecimal>,
}

// ==================== SQL ====================
//
// 所有聚合都显式排除 `deleted_at IS NOT NULL`；数量列一律由 Rust 侧 BigDecimal 承载，
// 因此 SQL 里必须显式 cast 到 numeric——本模块的库列类型并不统一：
// `mes.production_orders.completed_quantity` 是 **bigint**（契约 :12654），
// `mes.equipment_oee.oee` 是 **double precision**（契约 :12308），
// 直接 `SELECT` 再 `try_get::<BigDecimal>` 会 mismatched types、接口运行时 500。
// 口径：**cast 一律写在 SQL 里，struct 只收 BigDecimal**，不要靠 Rust 侧类型去猜。
// 「今日」「近 N 天」按业务时区折算，不用 DB 会话时区。

const SQL_ORDER_STATS: &str = r#"
SELECT
    COUNT(*) AS total_orders,
    COUNT(*) FILTER (WHERE status = 'in_progress') AS in_progress_orders,
    COUNT(*) FILTER (WHERE status = 'completed') AS completed_orders
FROM mes.production_orders
WHERE tenant_id = $1::uuid
  AND deleted_at IS NULL
"#;

const SQL_TODAY_OUTPUT: &str = r#"
SELECT COALESCE(SUM(completed_quantity), 0)::numeric AS today_output
FROM mes.production_records
WHERE tenant_id = $1::uuid
  AND deleted_at IS NULL
  AND (start_time AT TIME ZONE 'Asia/Shanghai')::date
      = (now() AT TIME ZONE 'Asia/Shanghai')::date
"#;

const SQL_QUALITY_STATS: &str = r#"
SELECT
    COALESCE(SUM(qr.quantity), 0)::numeric AS total_quantity,
    COALESCE(SUM(qr.qualified_quantity), 0)::numeric AS good_quantity
FROM mes.quality_records qr
WHERE qr.quality_status IN ('qualified', 'rejected')
  AND EXISTS (
      SELECT 1 FROM mes.production_orders po
      WHERE po.id = qr.order_id
        AND po.tenant_id = $1::uuid
        AND po.deleted_at IS NULL
  )
"#;

const SQL_OEE_AVERAGE: &str = r#"
SELECT COALESCE(AVG(latest.oee), 0)::numeric AS avg_oee
FROM (
    SELECT DISTINCT ON (eo.equipment_id) eo.oee
    FROM mes.equipment_oee eo
    WHERE eo.tenant_id = $1::uuid
      AND eo.deleted_at IS NULL
    ORDER BY eo.equipment_id, eo.record_date DESC
) latest
"#;

const SQL_ORDERS: &str = r#"
SELECT
    id,
    order_number AS order_no,
    product_name,
    quantity,
    completed_quantity::numeric AS completed_quantity,
    status
FROM mes.production_orders
WHERE tenant_id = $1::uuid
  AND deleted_at IS NULL
ORDER BY created_at DESC
LIMIT $2
"#;

const SQL_ORDERS_BY_DATE: &str = r#"
SELECT
    id,
    order_number AS order_no,
    product_name,
    quantity,
    completed_quantity::numeric AS completed_quantity,
    status
FROM mes.production_orders
WHERE tenant_id = $1::uuid
  AND deleted_at IS NULL
  AND ($2::date IS NULL OR planned_start_date = $2::date)
ORDER BY created_at DESC
LIMIT $3
"#;

const SQL_WORKSTATION_STATUS: &str = r#"
SELECT
    ws.id              AS work_station_id,
    ws.station_name    AS work_station_name,
    ws.status          AS status,
    po.order_number    AS current_order,
    po.product_name    AS current_product,
    today_stats.output_today AS output_today,
    pr.operator_name   AS operator_name
FROM mes.work_stations ws
LEFT JOIN LATERAL (
    SELECT order_id, "operator" AS operator_name
    FROM mes.production_records
    WHERE work_station_id = ws.id
      AND status = 'in_progress'
      AND tenant_id = $1::uuid
      AND deleted_at IS NULL
    ORDER BY start_time DESC
    LIMIT 1
) pr ON true
LEFT JOIN mes.production_orders po ON pr.order_id = po.id
    AND po.tenant_id = $1::uuid
    AND po.deleted_at IS NULL
LEFT JOIN LATERAL (
    SELECT COALESCE(SUM(completed_quantity), 0)::numeric AS output_today
    FROM mes.production_records
    WHERE work_station_id = ws.id
      AND tenant_id = $1::uuid
      AND deleted_at IS NULL
      AND (start_time AT TIME ZONE 'Asia/Shanghai')::date
          = (now() AT TIME ZONE 'Asia/Shanghai')::date
) today_stats ON true
WHERE ws.tenant_id = $1::uuid
  AND ws.deleted_at IS NULL
ORDER BY ws.station_name
"#;

const SQL_QUALITY_TREND: &str = r#"
SELECT
    (qr.created_at AT TIME ZONE 'Asia/Shanghai')::date AS trade_date,
    COALESCE(SUM(qr.quantity), 0)::numeric AS total_quantity,
    COALESCE(SUM(qr.qualified_quantity), 0)::numeric AS good_quantity
FROM mes.quality_records qr
WHERE qr.quality_status IN ('qualified', 'rejected')
  AND (qr.created_at AT TIME ZONE 'Asia/Shanghai')::date
      >= (now() AT TIME ZONE 'Asia/Shanghai')::date - ($2::int - 1)
  AND EXISTS (
      SELECT 1 FROM mes.production_orders po
      WHERE po.id = qr.order_id
        AND po.tenant_id = $1::uuid
        AND po.deleted_at IS NULL
  )
GROUP BY (qr.created_at AT TIME ZONE 'Asia/Shanghai')::date
ORDER BY trade_date DESC
LIMIT $2
"#;

const SQL_EQUIPMENT_STATUS: &str = r#"
SELECT
    e.id             AS equipment_id,
    e.equipment_name AS equipment_name,
    e.equipment_code AS equipment_code,
    e.status         AS status,
    latest_oee.oee::numeric AS oee
FROM mes.equipment e
LEFT JOIN LATERAL (
    SELECT eo.oee
    FROM mes.equipment_oee eo
    WHERE eo.equipment_id = e.id
      AND eo.tenant_id = $1::uuid
      AND eo.deleted_at IS NULL
    ORDER BY eo.record_date DESC
    LIMIT 1
) latest_oee ON true
WHERE e.tenant_id = $1::uuid
  AND e.deleted_at IS NULL
ORDER BY e.equipment_name
"#;

// ==================== Mappers ====================

#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
fn map_order_row(r: OrderRow) -> OrderProgressResponse {
    let planned = r.quantity as f64;
    let completed = r
        .completed_quantity
        .as_ref()
        .map(|v| big_decimal_to_f64(Some(v.clone())))
        .unwrap_or(0.0);
    let progress = if planned > 0.0 {
        (completed / planned) * 100.0
    } else {
        0.0
    };
    OrderProgressResponse {
        order_id: r.id.to_string(),
        order_number: r.order_no,
        product_name: r.product_name,
        planned_quantity: planned,
        completed_quantity: completed,
        progress,
        status: r.status,
    }
}

fn map_workstation_row(r: WorkstationRow) -> WorkstationStatusResponse {
    WorkstationStatusResponse {
        work_station_id: r.work_station_id.to_string(),
        work_station_name: r.work_station_name,
        // work_stations.status 的默认值是 available，旧实现在这里兜底成 'active'（不是该列的值集）
        status: r.status.unwrap_or_else(|| "available".to_string()),
        current_order: r.current_order,
        current_product: r.current_product,
        output_today: Some(
            r.output_today
                .map(|v| big_decimal_to_f64(Some(v)))
                .unwrap_or(0.0),
        ),
        operator: r.operator_name,
    }
}

fn map_quality_trend_row(r: QualityTrendRow) -> QualityTrendResponse {
    let total = big_decimal_to_f64(Some(r.total_quantity));
    let good = big_decimal_to_f64(Some(r.good_quantity));
    let pass_rate = if total > 0.0 {
        (good / total) * 100.0
    } else {
        0.0
    };
    QualityTrendResponse {
        date: r
            .trade_date
            .map(|d| d.to_string())
            .unwrap_or_else(|| Utc::now().date_naive().to_string()),
        pass_rate,
        total_quantity: total,
        good_quantity: good,
    }
}

fn map_equipment_row(r: EquipmentRow) -> EquipmentStatusResponse {
    EquipmentStatusResponse {
        equipment_id: r.equipment_id.to_string(),
        equipment_name: r.equipment_name,
        equipment_code: r.equipment_code,
        status: r.status.unwrap_or_else(|| "available".to_string()),
        oee: oee_to_percent(r.oee),
    }
}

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
pub async fn get_dashboard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<DashboardResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_id = match require_tenant_id(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::unauthorized(msg),
    };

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

    // 1. 订单统计
    let order_stats = match sqlx::query_as::<_, OrderStatsRow>(SQL_ORDER_STATS)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch order stats: {}", e);
            return ApiResponse::server_error("获取看板总览失败");
        }
    };

    // 2. 今日产量（业务时区）
    let today_output = match sqlx::query_scalar::<_, BigDecimal>(SQL_TODAY_OUTPUT)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(v) => big_decimal_to_f64(Some(v)),
        Err(e) => {
            tracing::error!("Failed to fetch today output: {}", e);
            0.0
        }
    };

    // 3. 质量合格率（只算已判定记录，与 quality-trend 同口径）
    let quality_stats = match sqlx::query_as::<_, QualityStatsRow>(SQL_QUALITY_STATS)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch quality stats: {}", e);
            return ApiResponse::server_error("获取看板总览失败");
        }
    };
    let total_qty = big_decimal_to_f64(Some(quality_stats.total_quantity));
    let good_qty = big_decimal_to_f64(Some(quality_stats.good_quantity));
    let pass_rate = if total_qty > 0.0 {
        (good_qty / total_qty) * 100.0
    } else {
        0.0
    };

    // 4. 设备 OEE 平均值（0–1 → 百分数）
    let oee_avg = match sqlx::query_as::<_, OeeAverageRow>(SQL_OEE_AVERAGE)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => (big_decimal_to_f64(Some(r.avg_oee)) * 100.0 * 10.0).round() / 10.0,
        Err(e) => {
            tracing::error!("Failed to fetch equipment OEE: {}", e);
            0.0
        }
    };

    let summary = KanbanSummary {
        total_orders: order_stats.total_orders,
        in_progress_orders: order_stats.in_progress_orders,
        completed_orders: order_stats.completed_orders,
        today_output,
        pass_rate,
        oee: oee_avg,
    };

    // 5. 订单进度（近 10 条）
    let order_progress: Vec<OrderProgressResponse> = match sqlx::query_as::<_, OrderRow>(SQL_ORDERS)
        .bind(tenant_id)
        .bind(10_i64)
        .fetch_all(&mut scope)
        .await
    {
        Ok(rows) => rows.into_iter().map(map_order_row).collect(),
        Err(e) => {
            tracing::error!("Failed to fetch order progress: {}", e);
            vec![]
        }
    };

    // 6. 工位状态
    let workstation_status: Vec<WorkstationStatusResponse> =
        match sqlx::query_as::<_, WorkstationRow>(SQL_WORKSTATION_STATUS)
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await
        {
            Ok(rows) => rows.into_iter().map(map_workstation_row).collect(),
            Err(e) => {
                tracing::error!("Failed to fetch workstation status: {}", e);
                vec![]
            }
        };

    // 7. 质量趋势（近 7 天）
    let quality_trend: Vec<QualityTrendResponse> =
        match sqlx::query_as::<_, QualityTrendRow>(SQL_QUALITY_TREND)
            .bind(tenant_id)
            .bind(QUALITY_TREND_DEFAULT_DAYS)
            .fetch_all(&mut scope)
            .await
        {
            Ok(rows) => rows.into_iter().map(map_quality_trend_row).collect(),
            Err(e) => {
                tracing::error!("Failed to fetch quality trend: {}", e);
                vec![]
            }
        };

    // 8. 设备状态
    let equipment_status: Vec<EquipmentStatusResponse> =
        match sqlx::query_as::<_, EquipmentRow>(SQL_EQUIPMENT_STATUS)
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await
        {
            Ok(rows) => rows.into_iter().map(map_equipment_row).collect(),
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

/// GET /api/mes/kanban/order-progress?date=&limit=
///
/// 订单进度列表：progress = completed_quantity / quantity * 100
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/order-progress",
    tag = "ProductionKanban",
    params(
        ("date" = Option<String>, Query, description = "计划开工日期 YYYY-MM-DD"),
        ("limit" = Option<i32>, Query, description = "返回条数，默认 200，上限 500"),
    ),
    responses(
        (status = 200, description = "订单进度", body = ApiResponse<Vec<OrderProgressResponse>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_order_progress(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<OrderProgressQuery>,
) -> ApiResponse<Vec<OrderProgressResponse>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_id = match require_tenant_id(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::unauthorized(msg),
    };
    let limit = clamp_limit(params.limit);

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

    // 旧实现忽略前端传入的 date 参数，且不设上限整表返回
    let result = sqlx::query_as::<_, OrderRow>(SQL_ORDERS_BY_DATE)
        .bind(tenant_id)
        .bind(params.date)
        .bind(limit)
        .fetch_all(&mut scope)
        .await;

    match result {
        Ok(rows) => ApiResponse::success(
            rows.into_iter().map(map_order_row).collect(),
            "获取订单进度成功",
        ),
        Err(e) => {
            tracing::error!("Failed to fetch order progress: {}", e);
            ApiResponse::server_error("获取订单进度失败")
        }
    }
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
        (status = 200, description = "工位状态", body = ApiResponse<Vec<WorkstationStatusResponse>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_workstation_status(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<WorkstationStatusResponse>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_id = match require_tenant_id(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::unauthorized(msg),
    };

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

    match sqlx::query_as::<_, WorkstationRow>(SQL_WORKSTATION_STATUS)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
    {
        Ok(rows) => ApiResponse::success(
            rows.into_iter().map(map_workstation_row).collect(),
            "获取工位状态成功",
        ),
        Err(e) => {
            tracing::error!("Failed to fetch workstation status: {}", e);
            ApiResponse::server_error("获取工位状态失败")
        }
    }
}

/// GET /api/mes/kanban/quality-trend?days=
///
/// 质量趋势：按天聚合 quality_records，计算合格率与数量。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/quality-trend",
    tag = "ProductionKanban",
    params(("days" = Option<i32>, Query, description = "统计天数，默认 7，范围 1–90")),
    responses(
        (status = 200, description = "质量趋势", body = ApiResponse<Vec<QualityTrendResponse>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_quality_trend(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<QualityTrendQuery>,
) -> ApiResponse<Vec<QualityTrendResponse>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_id = match require_tenant_id(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::unauthorized(msg),
    };
    let days = clamp_days(params.days);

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

    match sqlx::query_as::<_, QualityTrendRow>(SQL_QUALITY_TREND)
        .bind(tenant_id)
        .bind(days)
        .fetch_all(&mut scope)
        .await
    {
        Ok(rows) => ApiResponse::success(
            rows.into_iter().map(map_quality_trend_row).collect(),
            "获取质量趋势成功",
        ),
        Err(e) => {
            tracing::error!("Failed to fetch quality trend: {}", e);
            ApiResponse::server_error("获取质量趋势失败")
        }
    }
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
        (status = 200, description = "设备状态", body = ApiResponse<Vec<EquipmentStatusResponse>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_equipment_status(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<EquipmentStatusResponse>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_id = match require_tenant_id(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::unauthorized(msg),
    };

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

    match sqlx::query_as::<_, EquipmentRow>(SQL_EQUIPMENT_STATUS)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
    {
        Ok(rows) => ApiResponse::success(
            rows.into_iter().map(map_equipment_row).collect(),
            "获取设备状态成功",
        ),
        Err(e) => {
            tracing::error!("Failed to fetch equipment status: {}", e);
            ApiResponse::server_error("获取设备状态失败")
        }
    }
}

// ==================== Aliases ====================
//
// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/dashboard/{_id}",
    tag = "ProductionKanban",
    responses((status = 200, description = "看板总览"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_dashboard_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<DashboardResponse> {
    get_dashboard(State(state), Extension(txn_arc), Extension(claims)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/equipment-status/{_id}",
    tag = "ProductionKanban",
    responses((status = 200, description = "设备状态"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_equipment_status_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<EquipmentStatusResponse>> {
    get_equipment_status(State(state), Extension(txn_arc), Extension(claims)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/order-progress/{_id}",
    tag = "ProductionKanban",
    responses((status = 200, description = "订单进度"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_order_progress_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<OrderProgressResponse>> {
    get_order_progress(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(OrderProgressQuery {
            date: None,
            limit: None,
        }),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/kanban/quality-trend/{_id}",
    tag = "ProductionKanban",
    responses((status = 200, description = "质量趋势"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_quality_trend_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<QualityTrendResponse>> {
    get_quality_trend(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(QualityTrendQuery { days: None }),
    )
    .await
}

// ==================== Tests ====================

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn clamp_limit_applies_default_and_bounds() {
        assert_eq!(clamp_limit(None), ORDER_PROGRESS_DEFAULT_LIMIT);
        assert_eq!(clamp_limit(Some(0)), 1);
        assert_eq!(clamp_limit(Some(-5)), 1);
        assert_eq!(clamp_limit(Some(50)), 50);
        assert_eq!(clamp_limit(Some(10_000)), ORDER_PROGRESS_MAX_LIMIT);
    }

    #[test]
    fn clamp_days_applies_default_and_bounds() {
        assert_eq!(clamp_days(None), QUALITY_TREND_DEFAULT_DAYS);
        assert_eq!(clamp_days(Some(0)), 1);
        assert_eq!(clamp_days(Some(365)), QUALITY_TREND_MAX_DAYS);
        assert_eq!(clamp_days(Some(30)), 30);
    }

    #[test]
    fn oee_percent_scales_fraction_to_hundred() {
        let v = BigDecimal::from_str("0.8500").unwrap();
        assert_eq!(oee_to_percent(Some(v)), Some(85.0));
        assert_eq!(oee_to_percent(None), None);
        let zero = BigDecimal::from_str("0").unwrap();
        assert_eq!(oee_to_percent(Some(zero)), Some(0.0));
    }

    #[test]
    fn order_progress_uses_numeric_completed_quantity() {
        // completed_quantity 库里是 bigint，SQL 里显式 `::numeric` 后由 BigDecimal 承载；
        // 若哪天把 SQL 的 cast 去掉，这条会以 mismatched types 先崩在这里。
        let row = OrderRow {
            id: Uuid::nil(),
            order_no: "PO-1".to_string(),
            product_name: "P".to_string(),
            quantity: 200,
            completed_quantity: Some(BigDecimal::from_str("50.50").unwrap()),
            status: "in_progress".to_string(),
        };
        let mapped = map_order_row(row);
        assert_eq!(mapped.planned_quantity, 200.0);
        assert!((mapped.completed_quantity - 50.5).abs() < 1e-9);
        assert!((mapped.progress - 25.25).abs() < 1e-9);
    }

    #[test]
    fn order_progress_zero_planned_does_not_divide() {
        let row = OrderRow {
            id: Uuid::nil(),
            order_no: "PO-2".to_string(),
            product_name: "P".to_string(),
            quantity: 0,
            completed_quantity: None,
            status: "created".to_string(),
        };
        let mapped = map_order_row(row);
        assert_eq!(mapped.progress, 0.0);
        assert_eq!(mapped.completed_quantity, 0.0);
    }

    #[test]
    fn workstation_status_falls_back_to_available() {
        let row = WorkstationRow {
            work_station_id: Uuid::nil(),
            work_station_name: "WS-1".to_string(),
            status: None,
            current_order: None,
            current_product: None,
            output_today: None,
            operator_name: None,
        };
        let mapped = map_workstation_row(row);
        // work_stations.status 默认值是 available，'active' 不在该列值集里
        assert_eq!(mapped.status, "available");
        assert_eq!(mapped.output_today, Some(0.0));
    }

    #[test]
    fn equipment_without_oee_returns_none() {
        let row = EquipmentRow {
            equipment_id: Uuid::nil(),
            equipment_name: "EQ".to_string(),
            equipment_code: "EQ-1".to_string(),
            status: None,
            oee: None,
        };
        let mapped = map_equipment_row(row);
        assert_eq!(mapped.oee, None);
        assert_eq!(mapped.status, "available");
    }

    #[test]
    fn equipment_oee_matches_summary_scale() {
        // summary.oee 与 equipment_status[].oee 必须同为百分数，否则同页差 100 倍
        let v = BigDecimal::from_str("0.9").unwrap();
        assert_eq!(oee_to_percent(Some(v)), Some(90.0));
    }

    #[test]
    fn quality_trend_pass_rate() {
        let row = QualityTrendRow {
            trade_date: NaiveDate::from_ymd_opt(2026, 12, 30),
            total_quantity: BigDecimal::from_str("200").unwrap(),
            good_quantity: BigDecimal::from_str("190").unwrap(),
        };
        let mapped = map_quality_trend_row(row);
        assert_eq!(mapped.date, "2026-12-30");
        assert!((mapped.pass_rate - 95.0).abs() < 1e-9);
    }

    #[test]
    fn sql_fragments_filter_soft_deleted() {
        for sql in [
            SQL_ORDER_STATS,
            SQL_TODAY_OUTPUT,
            SQL_OEE_AVERAGE,
            SQL_ORDERS,
            SQL_ORDERS_BY_DATE,
            SQL_WORKSTATION_STATUS,
            SQL_EQUIPMENT_STATUS,
        ] {
            assert!(sql.contains("deleted_at IS NULL"), "{sql}");
        }
    }

    #[test]
    fn sql_fragments_use_business_timezone() {
        for sql in [SQL_TODAY_OUTPUT, SQL_WORKSTATION_STATUS, SQL_QUALITY_TREND] {
            assert!(sql.contains(BUSINESS_TZ), "{sql}");
        }
        assert!(!SQL_TODAY_OUTPUT.contains("CURRENT_DATE"));
    }
}
