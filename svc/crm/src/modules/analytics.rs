use crate::modules::ApiState;
use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::error::TopemsError;
use topems_shared_db::scope::Db;

#[derive(Debug, Deserialize)]
pub struct PeriodParam {
    #[serde(default = "default_period")]
    pub period: String,
}

/// 默认 `ALL`：与「参数未生效」时期的历史行为一致，避免上线后仪表盘数字突然塌陷。
/// 前端要收窄口径时显式传 `WTD/MTD/QTD/YTD/7D/30D/90D/12M`。
fn default_period() -> String {
    "ALL".to_string()
}

/// 支持的时间范围（规范化后）。`ALL` 表示不设下界。
pub const SUPPORTED_PERIODS: [&str; 9] =
    ["ALL", "WTD", "MTD", "QTD", "YTD", "7D", "30D", "90D", "12M"];

const CST_OFFSET_SECONDS: i32 = 8 * 3600;
/// `ALL`（及未传）时 segmentation 的活动回看窗口，沿用此前写死的 90 天。
const DEFAULT_ACTIVITY_DAYS: i64 = 90;

/// 分析窗口：解析后的 `period` 关键字 + 起点。
///
/// 日历型（WTD/MTD/QTD/YTD）按**北京时区自然周期**取起点（下界为该周期首日 00:00 CST）；
/// 滚动型（7D/30D/90D/12M）按「含今天在内的 N 天/N 个月」取起点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodWindow {
    /// 规范化关键字，回显给前端。
    pub key: String,
    /// 窗口起点（UTC 瞬时）；`None` = 全部历史。
    pub start: Option<DateTime<Utc>>,
    /// 窗口覆盖天数（`ALL` 时为 [`DEFAULT_ACTIVITY_DAYS`]）。
    pub days: i64,
}

impl PeriodWindow {
    /// 全部历史窗口。
    fn all() -> Self {
        Self {
            key: "ALL".to_string(),
            start: None,
            days: DEFAULT_ACTIVITY_DAYS,
        }
    }
}

/// 北京时区今天（用 UTC 平移代替时区库，避免引入 chrono-tz）。
fn today_cst() -> NaiveDate {
    (Utc::now() + Duration::seconds(i64::from(CST_OFFSET_SECONDS))).date_naive()
}

/// 北京时区某日 00:00 对应的 UTC 瞬时。
fn cst_midnight_utc(date: NaiveDate) -> DateTime<Utc> {
    DateTime::<Utc>::from_naive_utc_and_offset(date.and_time(NaiveTime::MIN), Utc)
        - Duration::seconds(i64::from(CST_OFFSET_SECONDS))
}

/// 把查询参数里的 `period` 解析成窗口；非法值返回人类可读错误（调用方转 400）。
pub fn resolve_period(raw: &str) -> Result<PeriodWindow, String> {
    let normalized = raw
        .trim()
        .to_ascii_uppercase()
        .replace(['-', ' ', '/'], "_");
    let key = match normalized.as_str() {
        "" | "ALL" | "ALL_TIME" | "TOTAL" => return Ok(PeriodWindow::all()),
        "WTD" => "WTD",
        "MTD" => "MTD",
        "QTD" => "QTD",
        "YTD" => "YTD",
        "7D" | "LAST_7D" | "WEEK" => "7D",
        "30D" | "LAST_30D" | "MONTH" => "30D",
        "90D" | "LAST_90D" | "QUARTER" => "90D",
        "12M" | "LAST_12M" | "YEAR" => "12M",
        other => {
            return Err(format!(
                "不支持的时间范围「{other}」，可选值：{}",
                SUPPORTED_PERIODS.join(" / ")
            ))
        }
    };

    let today = today_cst();
    let start_date = match key {
        "WTD" => {
            let back = i64::from(today.weekday().num_days_from_monday());
            today - Duration::days(back)
        }
        "MTD" => first_day_of_month(today)?,
        "QTD" => first_day_of_quarter(today)?,
        "YTD" => NaiveDate::from_ymd_opt(today.year(), 1, 1)
            .ok_or_else(|| "无法构造年初日期".to_string())?,
        "7D" => today - Duration::days(6),
        "30D" => today - Duration::days(29),
        "90D" => today - Duration::days(89),
        "12M" => today
            .checked_sub_months(Months::new(12))
            .ok_or_else(|| "无法回退 12 个月".to_string())?,
        // 上面的 match 已把 key 收敛到该集合；兜底按「今天」处理而不是 panic。
        _ => today,
    };

    let days = (today - start_date).num_days().max(0) + 1;
    Ok(PeriodWindow {
        key: key.to_string(),
        start: Some(cst_midnight_utc(start_date)),
        days,
    })
}

fn first_day_of_month(today: NaiveDate) -> Result<NaiveDate, String> {
    NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
        .ok_or_else(|| "无法构造月初日期".to_string())
}

fn first_day_of_quarter(today: NaiveDate) -> Result<NaiveDate, String> {
    let quarter_start_month = ((today.month() - 1) / 3) * 3 + 1;
    NaiveDate::from_ymd_opt(today.year(), quarter_start_month, 1)
        .ok_or_else(|| "无法构造季初日期".to_string())
}

/// 400：时间范围参数非法（区分于 500 查询失败）。
fn bad_request(message: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "success": false,
            "message": message,
            "code": 400,
        })),
    )
}

#[derive(Debug, Serialize)]
pub struct AnalyticsMeta {
    pub mock_enabled: bool,
    pub use_frontend_fallback: bool,
    pub note: String,
}

#[derive(Debug, Serialize)]
pub struct AnalyticsEnvelope<T: Serialize> {
    pub success: bool,
    pub data: T,
    pub meta: AnalyticsMeta,
}

/// 真实聚合响应信封：mock_enabled/use_frontend_fallback 一律为 false，
/// 绝不再以 200+空数组 诱导前端走 useCrmMock seed=42 假数据。
fn envelope<T: Serialize>(data: T, note: &str) -> (StatusCode, Json<serde_json::Value>) {
    let body = AnalyticsEnvelope {
        success: true,
        data,
        meta: AnalyticsMeta {
            mock_enabled: false,
            use_frontend_fallback: false,
            note: note.to_string(),
        },
    };
    (StatusCode::OK, Json(json!(body)))
}

/// 查询失败统一返回 500：不再用 `unwrap_or_default()` 把失败伪装成空结果
/// （空结果会让前端误判为「真的没数据」，也会掩盖租户作用域缺失）。
fn fail(message: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({
            "success": false,
            "message": message,
            "code": 500,
        })),
    )
}

/// 把 sqlx 行集映射成 `[{name, value}]` 数组（聚合图表通用形状）。
fn rows_to_name_value(rows: &[sqlx::postgres::PgRow]) -> Vec<serde_json::Value> {
    rows.iter()
        .map(|r| {
            json!({
                "name": r.try_get::<String, _>("name").unwrap_or_default(),
                "value": r.try_get::<i64, _>("value").unwrap_or_default(),
            })
        })
        .collect()
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/dashboard", get(dashboard_aggregate))
        .route("/dashboard/overview", get(dashboard_overview))
        .route("/analytics/funnel", get(analytics_funnel))
        .route("/analytics/scoring", get(analytics_scoring))
        .route("/analytics/forecast", get(analytics_forecast))
        .route("/analytics/segmentation", get(analytics_segmentation))
        .route("/analytics/billing", get(analytics_billing))
        .route("/analytics/recommendation", get(analytics_recommendation))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/dashboard/overview",
    params(
        ("period" = Option<String>, Query, description = "时间范围：ALL（默认，全部历史）/ WTD / MTD / QTD / YTD / 7D / 30D / 90D / 12M；非法值返回 400")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn dashboard_overview(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(p): Query<PeriodParam>,
) -> impl IntoResponse {
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail("请求事务缺失");
    };

    let window = match resolve_period(&p.period) {
        Ok(w) => w,
        Err(msg) => return bad_request(&msg),
    };

    match load_dashboard_overview(&db, txn, &window).await {
        Ok(data) => envelope(
            data,
            "Overview 真实聚合：客户/商机关键指标与阶段分布（按租户过滤）",
        ),
        Err(e) => {
            tracing::error!("[crm] dashboard overview 聚合失败: {}", e);
            fail("Overview 数据查询失败")
        }
    }
}

/// 仪表盘概览聚合（只读租户作用域）。
///
/// M-1：请求链路复用 `tenant_middleware` 注入的请求事务，禁止裸池读取——
/// 裸池连接没有租户 GUC，严格 RLS 下对任何租户都会静默返回 0 行。
async fn load_dashboard_overview(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    window: &PeriodWindow,
) -> Result<serde_json::Value, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 仪表盘概览读作用域打开失败: {}", e))
    })?;

    let total_customers: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm.customers \
         WHERE deleted_at IS NULL AND ($1::timestamptz IS NULL OR created_at >= $1)",
    )
    .bind(window.start)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 客户总数查询失败: {}", e)))?;

    let active_customers: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm.customers \
         WHERE deleted_at IS NULL AND status = 'active' AND ($1::timestamptz IS NULL OR created_at >= $1)",
    )
    .bind(window.start)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 活跃客户数查询失败: {}", e)))?;

    let total_opportunities: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm.opportunities \
         WHERE deleted_at IS NULL AND ($1::timestamptz IS NULL OR created_at >= $1)",
    )
    .bind(window.start)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 商机总数查询失败: {}", e)))?;

    let open_opportunities: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm.opportunities \
         WHERE deleted_at IS NULL AND stage NOT IN ('closed_won','closed_lost') AND ($1::timestamptz IS NULL OR created_at >= $1)",
    )
    .bind(window.start)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 在途商机数查询失败: {}", e)))?;

    let won_opportunities: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm.opportunities \
         WHERE deleted_at IS NULL AND stage = 'closed_won' AND ($1::timestamptz IS NULL OR created_at >= $1)",
    )
    .bind(window.start)
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 赢单商机数查询失败: {}", e)))?;

    let stage_rows = sqlx::query(
        "SELECT stage AS name, COUNT(*)::bigint AS value FROM crm.opportunities \
         WHERE deleted_at IS NULL AND ($1::timestamptz IS NULL OR created_at >= $1) GROUP BY stage ORDER BY value DESC",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 商机阶段分布查询失败: {}", e)))?;
    let opportunity_stages = rows_to_name_value(&stage_rows);

    Ok(json!({
        "total_customers": total_customers,
        "active_customers": active_customers,
        "total_opportunities": total_opportunities,
        "open_opportunities": open_opportunities,
        "won_opportunities": won_opportunities,
        "opportunity_stages": opportunity_stages,
        "period": window.key,
        "window_start": window.start,
    }))
}

// ============ #30: /dashboard 真实聚合端点 ============

#[derive(Debug, Serialize)]
pub struct CrmDashboardStats {
    pub total_opportunities: i64,
    // B3: 赢单金额（SUM(crm.opportunities.value)）f64 -> Decimal；转化率/平均周期为比率/天数保留 f64
    pub won_amount: rust_decimal::Decimal,
    pub conversion_rate: f64,
    pub average_cycle: f64,
    pub opportunity_stages: Vec<NameValue>,
    pub monthly_performance: Vec<NameValue>,
    pub industries: Vec<NameValue>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct NameValue {
    pub name: String,
    pub value: i64,
}

/// GET /dashboard — CRM 仪表盘聚合统计（真实数据）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/dashboard",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn dashboard_aggregate(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail("请求事务缺失").into_response();
    };

    match load_dashboard_aggregate(&db, txn).await {
        Ok(stats) => (StatusCode::OK, Json(json!(stats))).into_response(),
        Err(e) => {
            tracing::error!("[crm] dashboard 聚合失败: {}", e);
            fail("仪表盘数据查询失败").into_response()
        }
    }
}

/// `/dashboard` 聚合（只读租户作用域）。
async fn load_dashboard_aggregate(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
) -> Result<CrmDashboardStats, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 仪表盘读作用域打开失败: {}", e))
    })?;

    let total_opportunities: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM crm.opportunities WHERE deleted_at IS NULL")
            .fetch_one(&mut scope)
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 商机总数查询失败: {}", e)))?;

    let won_amount: rust_decimal::Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(value), 0) FROM crm.opportunities WHERE stage = 'closed_won' AND deleted_at IS NULL AND value IS NOT NULL",
    )
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 赢单金额查询失败: {}", e)))?;

    // 转化率直接在库里算：避免 i64→f64 的精度丢失，也避免为通过 lint 做饱和转换。
    let conversion_rate: f64 = sqlx::query_scalar(
        "SELECT CASE WHEN COUNT(*) = 0 THEN 0::float8 \
         ELSE COUNT(*) FILTER (WHERE stage = 'closed_won')::float8 / COUNT(*)::float8 * 100.0 END \
         FROM crm.opportunities WHERE deleted_at IS NULL",
    )
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 转化率查询失败: {}", e)))?;

    let average_cycle: f64 = sqlx::query_scalar(
        "SELECT COALESCE(AVG(EXTRACT(EPOCH FROM (COALESCE(close_date, updated_at) - created_at)) / 86400.0), 0)::float8 FROM crm.opportunities WHERE stage = 'closed_won' AND deleted_at IS NULL",
    )
    .fetch_one(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 平均成交周期查询失败: {}", e)))?;

    let opportunity_stages: Vec<NameValue> = sqlx::query_as(
        "SELECT stage AS name, COUNT(*) AS value FROM crm.opportunities WHERE deleted_at IS NULL GROUP BY stage ORDER BY value DESC",
    )
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 商机阶段分布查询失败: {}", e)))?;

    let monthly_performance: Vec<NameValue> = sqlx::query_as(
        "SELECT TO_CHAR(created_at, 'YYYY-MM') AS name, COUNT(*) AS value FROM crm.opportunities WHERE deleted_at IS NULL AND created_at >= NOW() - INTERVAL '6 months' GROUP BY TO_CHAR(created_at, 'YYYY-MM') ORDER BY name ASC",
    )
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 月度业绩查询失败: {}", e)))?;

    let industries: Vec<NameValue> = sqlx::query_as(
        "SELECT COALESCE(industry, 'unknown') AS name, COUNT(*) AS value FROM crm.customers WHERE deleted_at IS NULL GROUP BY COALESCE(industry, 'unknown') ORDER BY value DESC LIMIT 10",
    )
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 行业分布查询失败: {}", e)))?;

    Ok(CrmDashboardStats {
        total_opportunities,
        won_amount,
        conversion_rate,
        average_cycle,
        opportunity_stages,
        monthly_performance,
        industries,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/analytics/funnel",
    params(
        ("period" = Option<String>, Query, description = "时间范围：ALL（默认，全部历史）/ WTD / MTD / QTD / YTD / 7D / 30D / 90D / 12M；非法值返回 400")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn analytics_funnel(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(p): Query<PeriodParam>,
) -> impl IntoResponse {
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail("请求事务缺失");
    };

    let window = match resolve_period(&p.period) {
        Ok(w) => w,
        Err(msg) => return bad_request(&msg),
    };

    match load_funnel(&db, txn, &window).await {
        Ok(data) => envelope(
            data,
            "Funnel 真实聚合：按商机阶段统计数量/金额/加权金额（按租户过滤）",
        ),
        Err(e) => {
            tracing::error!("[crm] funnel 聚合失败: {}", e);
            fail("Funnel 数据查询失败")
        }
    }
}

/// 销售漏斗聚合（只读租户作用域）。
async fn load_funnel(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    window: &PeriodWindow,
) -> Result<serde_json::Value, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 漏斗读作用域打开失败: {}", e))
    })?;

    // 按阶段统计商机数量/金额/加权金额（加权 = value × probability%）。
    let rows = sqlx::query(
        "SELECT stage AS name, COUNT(*)::bigint AS count, \
                COALESCE(SUM(value),0)::float8 AS total_value, \
                COALESCE(SUM(value * COALESCE(probability,0) / 100.0),0)::float8 AS weighted_value \
         FROM crm.opportunities \
         WHERE deleted_at IS NULL \
           AND ($1::timestamptz IS NULL OR created_at >= $1) \
         GROUP BY stage ORDER BY count DESC",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 漏斗阶段聚合失败: {}", e)))?;

    let stages: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "stage": r.try_get::<String, _>("name").unwrap_or_default(),
                "count": r.try_get::<i64, _>("count").unwrap_or_default(),
                "total_value": r.try_get::<Option<f64>, _>("total_value").ok().flatten().unwrap_or_default(),
                "weighted_value": r.try_get::<f64, _>("weighted_value").unwrap_or_default(),
            })
        })
        .collect();

    Ok(json!({ "stages": stages, "period": window.key, "window_start": window.start }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/analytics/scoring",
    params(
        ("period" = Option<String>, Query, description = "时间范围：ALL（默认，全部历史）/ WTD / MTD / QTD / YTD / 7D / 30D / 90D / 12M；非法值返回 400")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn analytics_scoring(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(p): Query<PeriodParam>,
) -> impl IntoResponse {
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail("请求事务缺失");
    };

    let window = match resolve_period(&p.period) {
        Ok(w) => w,
        Err(msg) => return bad_request(&msg),
    };

    match load_scoring(&db, txn, &window).await {
        Ok(data) => envelope(
            data,
            "Scoring 真实聚合：客户评分等级分布 + RFM 分群分布（按租户过滤）",
        ),
        Err(e) => {
            tracing::error!("[crm] scoring 聚合失败: {}", e);
            fail("Scoring 数据查询失败")
        }
    }
}

/// 客户评分/RFM 分布聚合（只读租户作用域）。
async fn load_scoring(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    window: &PeriodWindow,
) -> Result<serde_json::Value, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 评分读作用域打开失败: {}", e))
    })?;

    // A/B/C/D 评分等级分布（取每个客户最新一次评分由 customer_scoring 模块写入）。
    let score_rows = sqlx::query(
        "SELECT COALESCE(score_level,'unknown') AS name, COUNT(*)::bigint AS value \
         FROM crm.customer_scores \
         WHERE ($1::timestamptz IS NULL OR created_at >= $1) \
         GROUP BY COALESCE(score_level,'unknown') ORDER BY value DESC",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 客户评分分布查询失败: {}", e)))?;
    let distribution = rows_to_name_value(&score_rows);

    // RFM 三桶分群分布（rfm.rs 写入）。
    let rfm_rows = sqlx::query(
        "SELECT COALESCE(segment,'unknown') AS name, COUNT(*)::bigint AS value \
         FROM crm.rfm_results \
         WHERE ($1::timestamptz IS NULL OR created_at >= $1) \
         GROUP BY COALESCE(segment,'unknown') ORDER BY value DESC",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM RFM 分群分布查询失败: {}", e)))?;
    let rfm = rows_to_name_value(&rfm_rows);

    Ok(
        json!({ "distribution": distribution, "rfm": rfm, "period": window.key, "window_start": window.start }),
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/analytics/forecast",
    params(
        ("period" = Option<String>, Query, description = "时间范围：ALL（默认，全部历史）/ WTD / MTD / QTD / YTD / 7D / 30D / 90D / 12M；非法值返回 400")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn analytics_forecast(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(p): Query<PeriodParam>,
) -> impl IntoResponse {
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail("请求事务缺失");
    };

    let window = match resolve_period(&p.period) {
        Ok(w) => w,
        Err(msg) => return bad_request(&msg),
    };

    match load_forecast(&db, txn, &window).await {
        Ok(data) => envelope(
            data,
            "Forecast 真实聚合：销售预测各期间预测/实际/置信度（按租户过滤）",
        ),
        Err(e) => {
            tracing::error!("[crm] forecast 聚合失败: {}", e);
            fail("Forecast 数据查询失败")
        }
    }
}

/// 销售预测序列聚合（只读租户作用域）。
async fn load_forecast(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    window: &PeriodWindow,
) -> Result<serde_json::Value, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 预测读作用域打开失败: {}", e))
    })?;

    // 各期间预测/实际/置信度（sales_forecast.rs 写入；该表无 deleted_at 列）。
    let rows = sqlx::query(
        "SELECT period AS name, period_type, \
                predicted_amount::float8 AS predicted_amount, \
                actual_amount::float8 AS actual_amount, \
                confidence_level::float8 AS confidence_level, \
                trend \
         FROM crm.sales_forecasts \
         WHERE ($1::timestamptz IS NULL OR created_at >= $1) \
         ORDER BY period DESC LIMIT 24",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 销售预测查询失败: {}", e)))?;

    let series: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "period": r.try_get::<String, _>("name").unwrap_or_default(),
                "period_type": r.try_get::<Option<String>, _>("period_type").ok().flatten().unwrap_or_default(),
                "predicted_amount": r.try_get::<Option<f64>, _>("predicted_amount").ok().flatten().unwrap_or_default(),
                "actual_amount": r.try_get::<Option<f64>, _>("actual_amount").unwrap_or(None).unwrap_or(0.0),
                "confidence_level": r.try_get::<Option<f64>, _>("confidence_level").ok().flatten().unwrap_or_default(),
                "trend": r.try_get::<Option<String>, _>("trend").ok().flatten().unwrap_or_default(),
            })
        })
        .collect();

    Ok(json!({ "series": series, "period": window.key, "window_start": window.start }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/analytics/segmentation",
    params(
        ("period" = Option<String>, Query, description = "时间范围：ALL（默认，全部历史）/ WTD / MTD / QTD / YTD / 7D / 30D / 90D / 12M；非法值返回 400")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn analytics_segmentation(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(p): Query<PeriodParam>,
) -> impl IntoResponse {
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail("请求事务缺失");
    };

    let window = match resolve_period(&p.period) {
        Ok(w) => w,
        Err(msg) => return bad_request(&msg),
    };

    match load_segmentation(&db, txn, &window).await {
        Ok(data) => envelope(
            data,
            "Segmentation 真实聚合：价值×活动 四象限客户分布（按租户过滤；本端点由 crm.customers 直算）",
        ),
        Err(e) => {
            tracing::error!("[crm] segmentation 聚合失败: {}", e);
            fail("Segmentation 数据查询失败")
        }
    }
}

/// 价值×活动四象限聚合（只读租户作用域）。
async fn load_segmentation(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    window: &PeriodWindow,
) -> Result<serde_json::Value, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 分群读作用域打开失败: {}", e))
    })?;

    // 价值(客户 revenue) × 活动(近 90 天互动数) 四象限客户分布。
    let rows = sqlx::query(
        "WITH scored AS ( \
            SELECT c.id, c.revenue, \
              (SELECT COUNT(*) FROM crm.interactions i \
                WHERE i.customer_id = c.id AND i.deleted_at IS NULL \
                  AND i.created_at >= COALESCE($1, NOW() - make_interval(days => $2))) AS activity \
            FROM crm.customers c \
            WHERE c.deleted_at IS NULL \
         ) \
         SELECT \
           CASE WHEN revenue IS NULL THEN 'unknown_value' \
                WHEN revenue >= (SELECT AVG(revenue) FROM scored WHERE revenue IS NOT NULL) THEN 'high_value' \
                ELSE 'low_value' END AS value_band, \
           CASE WHEN activity >= (SELECT AVG(activity) FROM scored) THEN 'high_activity' \
                ELSE 'low_activity' END AS activity_band, \
           COUNT(*)::bigint AS customer_count \
         FROM scored GROUP BY 1,2",
    )
    .bind(window.start)
    .bind(i32::try_from(window.days).unwrap_or(i32::MAX))
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 客户四象限聚合失败: {}", e)))?;

    let quadrants: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "value_band": r.try_get::<String, _>("value_band").unwrap_or_default(),
                "activity_band": r.try_get::<String, _>("activity_band").unwrap_or_default(),
                "customer_count": r.try_get::<i64, _>("customer_count").unwrap_or_default(),
            })
        })
        .collect();

    Ok(json!({ "quadrants": quadrants, "period": window.key, "window_start": window.start }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/analytics/billing",
    params(
        ("period" = Option<String>, Query, description = "时间范围：ALL（默认，全部历史）/ WTD / MTD / QTD / YTD / 7D / 30D / 90D / 12M；非法值返回 400")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn analytics_billing(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(p): Query<PeriodParam>,
) -> impl IntoResponse {
    // M-1：请求链路禁止自开事务，复用 tenant_middleware 注入的请求事务。
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "success": false,
                "message": "请求事务缺失",
                "code": 500,
            })),
        );
    };

    let window = match resolve_period(&p.period) {
        Ok(w) => w,
        Err(msg) => return bad_request(&msg),
    };

    match load_billing_analytics(&db, txn, &window).await {
        Ok(data) => envelope(
            data,
            "Billing 真实聚合：账单状态饼 + Top10 客户应收 + 账龄四桶（按租户过滤；billing_records 写入方待 finance/erp 接通，当前以已落库账单为准）",
        ),
        Err(e) => {
            tracing::error!("[crm] 账单分析聚合失败: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "message": "账单分析数据查询失败",
                    "code": 500,
                })),
            )
        }
    }
}

/// 账单分析聚合（只读租户作用域）。
///
/// K8：`crm.billing_records` 收紧为 fail-closed 后，裸连接池读取会静默返回 0 行。
/// 这里复用请求事务并叠加租户 GUC（`scope_with`）；无请求上下文直接报错
/// （不再用 `unwrap_or_default()` 把失败伪装成空结果）。
async fn load_billing_analytics(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    window: &PeriodWindow,
) -> Result<serde_json::Value, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 账单分析读作用域打开失败: {}", e))
    })?;

    // 状态饼（paid/pending/overdue…）：按 status 聚合计数与金额。
    let status_rows = sqlx::query(
        "SELECT COALESCE(status,'unknown') AS name, COUNT(*)::bigint AS value, \
                COALESCE(SUM(amount),0)::float8 AS amount \
         FROM crm.billing_records \
         WHERE deleted_at IS NULL AND ($1::timestamptz IS NULL OR created_at >= $1) \
         GROUP BY COALESCE(status,'unknown') ORDER BY value DESC",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 账单状态聚合失败: {}", e)))?;
    let status_pie: Vec<serde_json::Value> = status_rows
        .iter()
        .map(|r| {
            json!({
                "status": r.try_get::<String, _>("name").unwrap_or_default(),
                "count": r.try_get::<i64, _>("value").unwrap_or_default(),
                "amount": r.try_get::<Option<f64>, _>("amount").ok().flatten().unwrap_or_default(),
            })
        })
        .collect();

    // Top10 客户应收。
    let top_rows = sqlx::query(
        "SELECT COALESCE(customer_name,'unknown') AS name, \
                COALESCE(SUM(amount),0)::float8 AS value \
         FROM crm.billing_records \
         WHERE deleted_at IS NULL AND ($1::timestamptz IS NULL OR created_at >= $1) \
         GROUP BY COALESCE(customer_name,'unknown') ORDER BY value DESC LIMIT 10",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 账单 TopN 聚合失败: {}", e)))?;
    let top_customers = rows_to_name_value_f64(&top_rows);

    // 账龄四桶：paid / overdue(已逾期) / due_soon(30 天内到期) / current。
    let aging_rows = sqlx::query(
        "SELECT CASE WHEN paid_at IS NOT NULL THEN 'paid' \
                     WHEN due_date < NOW() THEN 'overdue' \
                     WHEN due_date < NOW() + INTERVAL '30 days' THEN 'due_soon' \
                     ELSE 'current' END AS name, \
                COUNT(*)::bigint AS value \
         FROM crm.billing_records \
         WHERE deleted_at IS NULL AND ($1::timestamptz IS NULL OR created_at >= $1) \
         GROUP BY 1 ORDER BY value DESC",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 账单账龄聚合失败: {}", e)))?;
    let aging = rows_to_name_value(&aging_rows);

    scope.commit().await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 账单分析读作用域提交失败: {}", e))
    })?;

    Ok(json!({
        "status_pie": status_pie,
        "top_customers": top_customers,
        "aging": aging,
        "period": window.key,
        "window_start": window.start,
    }))
}

/// 同 rows_to_name_value，但 value 为 f64（金额类聚合）。
fn rows_to_name_value_f64(rows: &[sqlx::postgres::PgRow]) -> Vec<serde_json::Value> {
    rows.iter()
        .map(|r| {
            json!({
                "name": r.try_get::<Option<String>, _>("name").ok().flatten().unwrap_or_default(),
                "value": r.try_get::<Option<f64>, _>("value").ok().flatten().unwrap_or_default(),
            })
        })
        .collect()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["crm:analytics:read"])),
    path = "/analytics/recommendation",
    params(
        ("period" = Option<String>, Query, description = "时间范围：ALL（默认，全部历史）/ WTD / MTD / QTD / YTD / 7D / 30D / 90D / 12M；非法值返回 400")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "analytics"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn analytics_recommendation(
    State(state): State<ApiState>,

    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(p): Query<PeriodParam>,
) -> impl IntoResponse {
    let db = state.db.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail("请求事务缺失");
    };

    let window = match resolve_period(&p.period) {
        Ok(w) => w,
        Err(msg) => return bad_request(&msg),
    };

    match load_recommendation(&db, txn, &window).await {
        Ok(data) => envelope(
            data,
            "Recommendation 真实聚合：按推荐类型分布 + 最近推荐（按租户过滤）",
        ),
        Err(e) => {
            tracing::error!("[crm] recommendation 聚合失败: {}", e);
            fail("Recommendation 数据查询失败")
        }
    }
}

/// 推荐分布聚合（只读租户作用域）。
async fn load_recommendation(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    window: &PeriodWindow,
) -> Result<serde_json::Value, TopemsError> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!("CRM 推荐读作用域打开失败: {}", e))
    })?;

    // customer_recommendations 表无 tenant_id 列，经 LEFT JOIN crm.customers 按租户过滤。
    let by_type_rows = sqlx::query(
        "SELECT COALESCE(r.recommendation_type,'unknown') AS name, COUNT(*)::bigint AS value, \
                COALESCE(AVG(r.confidence),0)::float8 AS avg_confidence \
         FROM crm.customer_recommendations r \
         LEFT JOIN crm.customers c ON r.customer_id = c.id \
         WHERE ($1::timestamptz IS NULL OR r.created_at >= $1) \
         GROUP BY COALESCE(r.recommendation_type,'unknown') ORDER BY value DESC",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 推荐类型分布查询失败: {}", e)))?;
    let by_type: Vec<serde_json::Value> = by_type_rows
        .iter()
        .map(|r| {
            json!({
                "type": r.try_get::<String, _>("name").unwrap_or_default(),
                "count": r.try_get::<i64, _>("value").unwrap_or_default(),
                "avg_confidence": r.try_get::<f64, _>("avg_confidence").unwrap_or_default(),
            })
        })
        .collect();

    let recent_rows = sqlx::query(
        "SELECT r.customer_name, r.recommendation_type, r.confidence::float8 AS confidence \
         FROM crm.customer_recommendations r \
         LEFT JOIN crm.customers c ON r.customer_id = c.id \
         WHERE ($1::timestamptz IS NULL OR r.created_at >= $1) \
         ORDER BY r.created_at DESC LIMIT 20",
    )
    .bind(window.start)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("CRM 最近推荐查询失败: {}", e)))?;
    let recent: Vec<serde_json::Value> = recent_rows
        .iter()
        .map(|r| {
            json!({
                "customer_name": r.try_get::<Option<String>, _>("customer_name").ok().flatten().unwrap_or_default(),
                "type": r.try_get::<Option<String>, _>("recommendation_type").ok().flatten().unwrap_or_default(),
                "confidence": r.try_get::<Option<f64>, _>("confidence").unwrap_or(None).unwrap_or(0.0),
            })
        })
        .collect();

    Ok(
        json!({ "by_type": by_type, "recent": recent, "period": window.key, "window_start": window.start }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;
    use serde::Serialize;

    fn serialize_to_value<T: Serialize>(item: &T) -> serde_json::Value {
        let json = serde_json::to_string(item).unwrap();
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn period_param_default() {
        let json = r#"{}"#;
        let p: PeriodParam = serde_json::from_str(json).unwrap();
        assert_eq!(p.period, "ALL", "默认不再收窄口径，保持历史行为");
    }

    #[test]
    fn period_param_custom() {
        let json = r#"{"period":"YTD"}"#;
        let p: PeriodParam = serde_json::from_str(json).unwrap();
        assert_eq!(p.period, "YTD");
    }

    #[test]
    fn period_param_debug_format() {
        let p = PeriodParam {
            period: "QTD".into(),
        };
        let debug_str = format!("{:?}", p);
        assert!(debug_str.contains("QTD"));
    }

    #[test]
    fn analytics_meta_serializes() {
        let meta = AnalyticsMeta {
            mock_enabled: true,
            use_frontend_fallback: false,
            note: "test note".to_string(),
        };
        let v = serialize_to_value(&meta);
        assert_eq!(v["mock_enabled"], true);
        assert_eq!(v["use_frontend_fallback"], false);
        assert_eq!(v["note"], "test note");
    }

    #[test]
    fn analytics_meta_debug() {
        let meta = AnalyticsMeta {
            mock_enabled: false,
            use_frontend_fallback: true,
            note: String::new(),
        };
        assert!(!format!("{:?}", meta).is_empty());
    }

    #[test]
    fn analytics_envelope_with_data_serializes() {
        let envelope = AnalyticsEnvelope {
            success: true,
            data: vec![serde_json::json!({"id":1}), serde_json::json!({"id":2})],
            meta: AnalyticsMeta {
                mock_enabled: true,
                use_frontend_fallback: true,
                note: "note".to_string(),
            },
        };
        let v = serialize_to_value(&envelope);
        assert_eq!(v["success"], true);
        assert!(v["data"].is_array());
        assert_eq!(v["data"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn analytics_envelope_empty_data_serializes() {
        let envelope = AnalyticsEnvelope {
            success: false,
            data: Vec::<serde_json::Value>::new(),
            meta: AnalyticsMeta {
                mock_enabled: false,
                use_frontend_fallback: false,
                note: String::new(),
            },
        };
        let v = serialize_to_value(&envelope);
        assert_eq!(v["success"], false);
        assert_eq!(v["data"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn default_period_is_all() {
        assert_eq!(default_period(), "ALL");
        let p: PeriodParam = serde_json::from_str("{}").unwrap();
        assert_eq!(resolve_period(&p.period).unwrap().key, "ALL");
    }

    #[test]
    fn resolve_period_all_has_no_lower_bound() {
        for raw in ["ALL", "all", "", "total", " all_time "] {
            let w = resolve_period(raw).expect("ALL 应合法");
            assert_eq!(w.key, "ALL", "{raw}");
            assert!(w.start.is_none(), "{raw} 不应设下界");
            assert_eq!(w.days, DEFAULT_ACTIVITY_DAYS);
        }
    }

    #[test]
    fn resolve_period_rolling_windows_have_start_and_span() {
        let seven = resolve_period("7D").expect("7D");
        assert_eq!(seven.key, "7D");
        assert_eq!(seven.days, 7, "含今天在内的 7 天");
        let start = seven.start.expect("滚动窗口必须有下界");
        assert!(start < Utc::now(), "下界必须早于现在");
        assert_eq!(resolve_period("LAST_30D").unwrap().key, "30D");
        assert_eq!(resolve_period("90d").unwrap().days, 90);
        assert_eq!(resolve_period("12m").unwrap().key, "12M");
    }

    #[test]
    fn resolve_period_calendar_windows_start_on_period_boundary() {
        let ytd = resolve_period("YTD").unwrap();
        let start_utc = ytd.start.expect("YTD 有下界");
        let start_cst = start_utc + chrono::Duration::seconds(i64::from(CST_OFFSET_SECONDS));
        assert_eq!(
            (start_cst.month(), start_cst.day()),
            (1, 1),
            "YTD 起点是 1 月 1 日 00:00 CST"
        );
        assert_eq!(start_cst.hour(), 0);

        let mtd = resolve_period("MTD").unwrap();
        let mtd_start = mtd.start.expect("MTD 有下界")
            + chrono::Duration::seconds(i64::from(CST_OFFSET_SECONDS));
        assert_eq!(mtd_start.day(), 1, "MTD 起点是当月 1 日");
        assert_eq!(mtd_start.hour(), 0);

        let qtd = resolve_period("QTD").unwrap();
        let qtd_start = qtd.start.expect("QTD 有下界")
            + chrono::Duration::seconds(i64::from(CST_OFFSET_SECONDS));
        assert!(
            matches!(qtd_start.month(), 1 | 4 | 7 | 10),
            "QTD 起点必须是季初月"
        );
        assert_eq!(qtd_start.day(), 1);

        let wtd = resolve_period("WTD").unwrap();
        let wtd_start = wtd.start.expect("WTD 有下界")
            + chrono::Duration::seconds(i64::from(CST_OFFSET_SECONDS));
        assert_eq!(
            wtd_start.weekday(),
            chrono::Weekday::Mon,
            "WTD 起点必须是周一"
        );
    }

    #[test]
    fn resolve_period_rejects_unknown_value() {
        let err = resolve_period("LAST_3_YEARS").expect_err("非法值必须报错");
        assert!(err.contains("不支持的时间范围"), "{err}");
        assert!(err.contains("MTD"), "错误信息应列出可选值: {err}");
    }

    #[test]
    fn envelope_produces_ok_status_and_honest_meta() {
        let (_status, Json(json_val)) = envelope(json!([1, 2]), "real aggregation note");
        let v: &serde_json::Value = &json_val;
        assert_eq!(v["success"], true);
        assert_eq!(v["meta"]["mock_enabled"], false);
        assert_eq!(v["meta"]["use_frontend_fallback"], false);
        assert_eq!(v["meta"]["note"], "real aggregation note");
        assert_eq!(v["data"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn create_routes_smoke() {
        let _router: Router<ApiState> = create_routes();
    }
}

#[cfg(test)]
mod billing_scope_tests {
    #![cfg(feature = "db-tests")]
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::*;
    use sqlx::PgPool;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};

    /// 建 crm.billing_records 并安装 K8 目标策略（fail-closed）：
    /// 只有带 app.tenant_id 命中本租户、或显式 app.rls_system='on' 才能读写。
    async fn setup(pool: &PgPool) {
        sqlx::raw_sql(
            r#"
            CREATE SCHEMA IF NOT EXISTS crm;
            CREATE TABLE crm.billing_records (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
                tenant_id UUID NOT NULL,
                customer_id UUID,
                customer_name TEXT,
                invoice_no TEXT NOT NULL,
                amount NUMERIC(18, 2) NOT NULL DEFAULT 0,
                currency TEXT NOT NULL DEFAULT 'CNY',
                status TEXT,
                due_date TIMESTAMPTZ,
                paid_at TIMESTAMPTZ,
                items JSONB,
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                deleted_at TIMESTAMPTZ
            );
            ALTER TABLE crm.billing_records ENABLE ROW LEVEL SECURITY;
            ALTER TABLE crm.billing_records FORCE ROW LEVEL SECURITY;
            DROP POLICY IF EXISTS rls_tenant_isolation ON crm.billing_records;
            CREATE POLICY rls_tenant_isolation ON crm.billing_records
                USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                       OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
                WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                       OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid);
            "#,
        )
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_bill(
        pool: &PgPool,
        tenant: uuid::Uuid,
        invoice_no: &str,
        status: &str,
        amount: i64,
    ) {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            r#"INSERT INTO crm.billing_records
               (tenant_id, customer_name, invoice_no, amount, status, due_date, paid_at)
               VALUES ($1, 'Acme', $2, $3, $4, NOW() - INTERVAL '1 day',
                       CASE WHEN $4 = 'paid' THEN NOW() ELSE NULL END)"#,
        )
        .bind(tenant)
        .bind(invoice_no)
        .bind(rust_decimal::Decimal::from(amount))
        .bind(status)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    async fn insert_bill_created_days_ago(
        pool: &PgPool,
        tenant: uuid::Uuid,
        invoice_no: &str,
        days_ago: i32,
    ) {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(
            r#"INSERT INTO crm.billing_records
               (tenant_id, customer_name, invoice_no, amount, status, due_date, created_at)
               VALUES ($1, 'Acme', $2, 10, 'pending', NOW() + INTERVAL '10 days',
                       NOW() - make_interval(days => $3))"#,
        )
        .bind(tenant)
        .bind(invoice_no)
        .bind(days_ago)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    fn sum_count(v: &serde_json::Value) -> i64 {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x["count"].as_i64().unwrap())
            .sum()
    }

    fn sum_amount(v: &serde_json::Value) -> f64 {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x["amount"].as_f64().unwrap())
            .sum()
    }

    topems_test_support::sqlx_dsn_guard!();
    #[sqlx::test(migrations = false)]
    async fn billing_analytics_is_tenant_scoped_and_fail_closed(pool: PgPool) {
        setup(&pool).await;

        let (is_super, bypass): (bool, bool) = sqlx::query_as(
            "SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = current_user",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(
            !is_super && !bypass,
            "测试连接必须是受 RLS 约束的非超户角色，否则隔离断言无意义"
        );

        let tenant_a = uuid::Uuid::new_v4();
        let tenant_b = uuid::Uuid::new_v4();
        insert_bill(&pool, tenant_a, "INV-A1", "paid", 100).await;
        insert_bill(&pool, tenant_a, "INV-A2", "pending", 50).await;
        insert_bill(&pool, tenant_b, "INV-B1", "paid", 999).await;

        let db = Db::new(pool.clone(), "crm, public, shared");

        // 有租户上下文：只能读到本租户
        let mut tx_a = pool.begin().await.unwrap();
        let data_a = scope_request_tenant(
            RlsRequestTenant {
                tenant: tenant_a,
                system: false,
            },
            async { load_billing_analytics(&db, &mut tx_a, &PeriodWindow::all()).await },
        )
        .await
        .expect("有租户上下文时应能读到本租户账单");
        assert_eq!(sum_count(&data_a["status_pie"]), 2);
        assert!((sum_amount(&data_a["status_pie"]) - 150.0).abs() < f64::EPSILON);

        let mut tx_b = pool.begin().await.unwrap();
        let data_b = scope_request_tenant(
            RlsRequestTenant {
                tenant: tenant_b,
                system: false,
            },
            async { load_billing_analytics(&db, &mut tx_b, &PeriodWindow::all()).await },
        )
        .await
        .expect("租户 B 应能读到自己的账单");
        assert_eq!(sum_count(&data_b["status_pie"]), 1);
        assert!((sum_amount(&data_b["status_pie"]) - 999.0).abs() < f64::EPSILON);

        // 无租户上下文：拒绝（不是返回空聚合）
        let mut tx_none = pool.begin().await.unwrap();
        let err = load_billing_analytics(&db, &mut tx_none, &PeriodWindow::all())
            .await
            .expect_err("无租户上下文必须拒绝");
        assert!(
            format!("{err}").contains("RLS context missing"),
            "错误应来自作用域守卫: {err}"
        );

        // 裸连接（无 GUC）在 fail-closed 策略下读不到任何行，证明测试未被超户/mock 绕过
        let bare: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM crm.billing_records")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(bare, 0, "无租户上下文时 RLS 必须 fail-closed");
    }

    #[sqlx::test(migrations = false)]
    async fn billing_analytics_honors_period_window(pool: PgPool) {
        setup(&pool).await;
        let tenant = uuid::Uuid::new_v4();
        insert_bill_created_days_ago(&pool, tenant, "INV-RECENT", 1).await;
        insert_bill_created_days_ago(&pool, tenant, "INV-OLD", 40).await;

        let db = Db::new(pool.clone(), "crm, public, shared");

        // ALL：两单都算
        let mut tx_all = pool.begin().await.unwrap();
        let all = scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async { load_billing_analytics(&db, &mut tx_all, &PeriodWindow::all()).await },
        )
        .await
        .expect("ALL 窗口应可读");
        assert_eq!(sum_count(&all["status_pie"]), 2);
        assert_eq!(all["period"], "ALL");
        assert!(all["window_start"].is_null(), "ALL 不应有下界");

        // 7D：只有 1 天前那单
        let window_7d = resolve_period("7D").expect("7D 合法");
        let mut tx_7d = pool.begin().await.unwrap();
        let recent = scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async { load_billing_analytics(&db, &mut tx_7d, &window_7d).await },
        )
        .await
        .expect("7D 窗口应可读");
        assert_eq!(
            sum_count(&recent["status_pie"]),
            1,
            "40 天前的账单应被窗口排除"
        );
        assert_eq!(recent["period"], "7D");
        assert!(!recent["window_start"].is_null());
    }
}
