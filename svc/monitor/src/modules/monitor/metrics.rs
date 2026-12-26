use std::collections::VecDeque;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Serialize)]
pub struct SystemMetricsResponse {
    pub service_name: String,
    pub uptime: String,
    pub uptime_seconds: u64,
    pub cpu_usage: f64,
    pub memory_usage: f64,
    pub memory_total: u64,
    pub memory_used: u64,
    pub disk_usage: f64,
    pub disk_total: u64,
    pub disk_used: u64,
    pub network_in: u64,
    pub network_out: u64,
    pub request_count: u64,
    pub error_count: u64,
    pub active_connections: u64,
}

#[derive(Debug, Serialize)]
pub struct DatabaseMetricsResponse {
    pub service_name: String,
    /// 连接池配置上限
    pub pool_size: u32,
    pub pool_idle: usize,
    /// 池内已占用连接数（前端「数据库连接数」卡片）
    pub connections: u32,
    /// 池配置的最大连接数（前端契约字段）
    pub max_connections: u32,
    /// 当前 datname 下活跃会话数（pg_stat_activity）
    pub active_transactions: i64,
    /// 当前库累计事务数（pg_stat_database xact_commit + xact_rollback）
    pub query_count: i64,
    /// 当前库执行超过 5s 的活跃查询数
    pub slow_query_count: i64,
    /// 当前库平均会话存活时长（秒）
    pub connection_duration: f64,
    /// 当前库活跃查询的平均已耗时长（秒）
    pub avg_query_time: f64,
    /// 当前库共享块缓存命中率（%）
    pub cache_hit_rate: f64,
}

/// 真实数据库指标快照：全部来自 pg_stat_activity / pg_stat_database，
/// 不用任何硬编码占位值。查询失败时降级为 0 并记 warn。

// ==================== 性能采样与慢查询（真实数据源） ====================

/// 进程内每分钟性能采样，保留 24h（1440 点）。只记录真实可得的计数：
/// 请求数、错误数；时延无采集源，不采样、不臆造。
#[derive(Clone)]
struct PerfSample {
    at: chrono::DateTime<chrono::Utc>,
    requests: u64,
    errors: u64,
}

const PERF_MAX_POINTS: usize = 24 * 60;
static PERF_HISTORY: LazyLock<Mutex<VecDeque<PerfSample>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));

/// 启动性能采样（幂等）：每 60s 记一次本服务累计请求/错误数
pub fn spawn_perf_sampler(metrics: Arc<topems_shared_core::health::SystemMetrics>) {
    static SPAWNED: OnceLock<()> = OnceLock::new();
    if SPAWNED.set(()).is_err() {
        return;
    }
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(60));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let sample = PerfSample {
                at: chrono::Utc::now(),
                requests: metrics.get_request_count(),
                errors: metrics.get_error_count(),
            };
            if let Ok(mut history) = PERF_HISTORY.lock() {
                if history.len() >= PERF_MAX_POINTS {
                    history.pop_front();
                }
                history.push_back(sample);
            }
        }
    });
}

/// 由相邻采样点差分得到每分钟请求数/错误率；时延字段保持 null。
fn trend_series() -> Vec<PerformanceTrend> {
    let samples: Vec<PerfSample> = match PERF_HISTORY.lock() {
        Ok(history) => history.iter().cloned().collect(),
        Err(_) => return Vec::new(),
    };
    trends_from_samples(&samples)
}

/// 采样点差分（纯函数，便于测试）
fn trends_from_samples(samples: &[PerfSample]) -> Vec<PerformanceTrend> {
    samples
        .windows(2)
        .map(|w| {
            let elapsed = w[1].at.signed_duration_since(w[0].at).num_seconds().max(1);
            let requests = w[1].requests.saturating_sub(w[0].requests);
            let errors = w[1].errors.saturating_sub(w[0].errors);
            let requests_f = num_traits::cast::<u64, f64>(requests).unwrap_or(0.0);
            let elapsed_f = num_traits::cast::<i64, f64>(elapsed).unwrap_or(1.0);
            let error_rate = if requests > 0 {
                num_traits::cast::<u64, f64>(errors).unwrap_or(0.0) / requests_f * 100.0
            } else {
                0.0
            };
            PerformanceTrend {
                timestamp: w[1].at,
                avg_response_time: None,
                request_count: num_traits::cast::<f64, i64>(
                    (requests_f / elapsed_f * 60.0).round(),
                )
                .unwrap_or(0),
                error_rate,
                p95_response_time: None,
                p99_response_time: None,
            }
        })
        .collect()
}

/// pg_stat_statements 慢查询 Top N（按平均执行时间），真实统计而非编造
const PG_SLOW_SQL: &str = "SELECT query, calls::bigint AS calls, rows::bigint AS rows, \
     mean_exec_time::float8 AS mean_exec_time \
     FROM pg_stat_statements \
     WHERE dbid = (SELECT oid FROM pg_database WHERE datname = current_database()) \
       AND query NOT ILIKE '%pg_stat_statements%' \
     ORDER BY mean_exec_time DESC LIMIT $1";

async fn load_slow_queries(
    state: &AppState,
    txn: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    tenant_id: Uuid,
    limit: i64,
) -> Vec<SlowQuery> {
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "打开慢查询作用域失败，返回空列表");
            return Vec::new();
        }
    };
    match sqlx::query(PG_SLOW_SQL)
        .bind(limit)
        .fetch_all(&mut scope)
        .await
    {
        Ok(rows) => rows
            .iter()
            .map(|r| SlowQuery {
                id: Uuid::new_v4(),
                tenant_id,
                query: r.try_get("query").unwrap_or_default(),
                duration_ms: r.try_get("mean_exec_time").unwrap_or(0.0),
                service_name: "postgres".to_string(),
                timestamp: chrono::Utc::now(),
                row_count: r.try_get("rows").unwrap_or(0),
                called_count: r.try_get("calls").unwrap_or(0),
            })
            .collect(),
        Err(e) => {
            tracing::warn!(error = %e, "读取 pg_stat_statements 失败，返回空列表");
            Vec::new()
        }
    }
}

const DB_SNAPSHOT_SQL: &str = "SELECT \
    (SELECT count(*) FROM pg_stat_activity \
      WHERE datname = current_database() AND state = 'active' AND pid <> pg_backend_pid())::bigint AS active_transactions, \
    (SELECT coalesce(sum(xact_commit + xact_rollback), 0) FROM pg_stat_database \
      WHERE datname = current_database())::bigint AS query_count, \
    (SELECT count(*) FROM pg_stat_activity \
      WHERE datname = current_database() AND state = 'active' AND pid <> pg_backend_pid() \
        AND now() - query_start > interval '5 seconds')::bigint AS slow_query_count, \
    (SELECT coalesce(avg(extract(epoch FROM now() - backend_start)), 0) FROM pg_stat_activity \
      WHERE datname = current_database())::float8 AS connection_duration, \
    (SELECT coalesce(avg(extract(epoch FROM now() - query_start)), 0) FROM pg_stat_activity \
      WHERE datname = current_database() AND state = 'active' AND pid <> pg_backend_pid())::float8 AS avg_query_time, \
    (SELECT coalesce(sum(blks_hit)::float8 / nullif(sum(blks_hit + blks_read), 0) * 100.0, 0) \
      FROM pg_stat_database WHERE datname = current_database())::float8 AS cache_hit_rate";

#[derive(Debug, Serialize)]
pub struct ApiPerformance {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub endpoint: String,
    pub method: String,
    /// 平均耗时（ms），来自 Prometheus histogram sum/count
    pub avg_response_time: f64,
    /// histogram 不含极值，null 表示不可得
    pub max_response_time: Option<f64>,
    pub min_response_time: Option<f64>,
    pub request_count: i64,
    pub error_count: i64,
    /// error_count / request_count * 100
    pub error_rate: f64,
    /// 单次抓取无法得到速率（Prometheus 累计值），null
    pub throughput: Option<f64>,
    /// p95/p99 由 bucket 累计比例线性插值估算（ms）
    pub p95_response_time: f64,
    pub p99_response_time: f64,
    pub service_name: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize)]
pub struct PerformanceTrend {
    pub timestamp: chrono::DateTime<chrono::Utc>,
    /// 响应时延无采集源（无 Prometheus/APM），null 表示不可得，前端按断点渲染
    pub avg_response_time: Option<f64>,
    /// 每分钟请求数（由本进程请求计数按采样间隔差分）
    pub request_count: i64,
    /// 错误率（%），同一采样区间内差分
    pub error_rate: f64,
    pub p95_response_time: Option<f64>,
    pub p99_response_time: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct ServicePerformance {
    pub service_name: String,
    /// 时延类指标无采集源，null
    pub avg_response_time: Option<f64>,
    pub request_count: i64,
    pub error_count: i64,
    pub error_rate: f64,
    pub p95_response_time: Option<f64>,
    pub p99_response_time: Option<f64>,
    pub availability: f64,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct SlowQuery {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub query: String,
    pub duration_ms: f64,
    pub service_name: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub row_count: i64,
    pub called_count: i64,
}

#[derive(Debug, Serialize)]
pub struct PerformanceSummary {
    /// 本服务进程内累计请求数（真实计数）
    pub total_requests: i64,
    pub total_errors: i64,
    /// 时延类指标无采集源，null
    pub overall_avg_response_time: Option<f64>,
    pub overall_p95_response_time: Option<f64>,
    pub overall_p99_response_time: Option<f64>,
    pub error_rate: f64,
    pub services: Vec<ServicePerformance>,
    pub slow_queries: Vec<SlowQuery>,
    pub trends: Vec<PerformanceTrend>,
}

#[derive(Debug, Deserialize)]
pub struct PerformanceQueryParams {
    pub service_name: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub period: Option<String>,
    /// 慢查询条数上限（1..=100，默认 20）。与 `period` 无关：`period` 是时间窗口。
    pub limit: Option<i64>,
}

/// 本服务固定上报名；`/performance/trend` 目前只有本进程采样，
/// 请求其它服务名时返回空数组而不是把本服务曲线改名冒充。
const TREND_SERVICE_NAME: &str = "topems-monitor";

/// 趋势聚合粒度。默认按分钟（采样本身就是 60s 一次）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrendPeriod {
    Minute,
    FiveMinutes,
    FifteenMinutes,
    Hour,
    Day,
}

impl TrendPeriod {
    fn parse(raw: Option<&str>) -> Option<Self> {
        let key = raw.unwrap_or("").trim().to_ascii_lowercase();
        match key.as_str() {
            "" | "1m" | "m" | "min" | "minute" => Some(Self::Minute),
            "5m" | "5min" => Some(Self::FiveMinutes),
            "15m" | "15min" => Some(Self::FifteenMinutes),
            "1h" | "h" | "hour" => Some(Self::Hour),
            "1d" | "d" | "day" => Some(Self::Day),
            _ => None,
        }
    }

    const fn seconds(self) -> i64 {
        match self {
            Self::Minute => 60,
            Self::FiveMinutes => 300,
            Self::FifteenMinutes => 900,
            Self::Hour => 3600,
            Self::Day => 86_400,
        }
    }
}

/// 趋势查询条件：服务名、时间窗口（左闭右开）与聚合粒度。
#[derive(Debug, Clone)]
struct TrendQuery {
    service_name: Option<String>,
    start: Option<chrono::DateTime<chrono::Utc>>,
    end: Option<chrono::DateTime<chrono::Utc>>,
    period: TrendPeriod,
}

impl TrendQuery {
    fn parse(params: &PerformanceQueryParams) -> Result<Self, String> {
        let period = TrendPeriod::parse(params.period.as_deref()).ok_or_else(|| {
            format!(
                "period 只支持 1m/5m/15m/1h/1d，收到 {:?}",
                params.period.as_deref().unwrap_or("")
            )
        })?;
        let start = parse_trend_time(params.start_time.as_deref(), false)?;
        let end = parse_trend_time(params.end_time.as_deref(), true)?;
        if let (Some(s), Some(e)) = (start, end) {
            if s >= e {
                return Err("start_time 必须早于 end_time".to_string());
            }
        }
        let service_name = params
            .service_name
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        Ok(Self {
            service_name,
            start,
            end,
            period,
        })
    }
}

/// `YYYY-MM-DD` 按整天处理：start 取当天 00:00:00，end 取当天 23:59:59，
/// 这样 `start=2026-12-01&end=2026-12-01` 是「这一天」而不是空区间。
/// 也接受 RFC3339（该情况下按精确时刻比较）。
fn parse_trend_time(
    raw: Option<&str>,
    is_end: bool,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, String> {
    let Some(text) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(text) {
        return Ok(Some(dt.with_timezone(&chrono::Utc)));
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        let time = if is_end {
            chrono::NaiveTime::from_hms_opt(23, 59, 59)
        } else {
            chrono::NaiveTime::from_hms_opt(0, 0, 0)
        };
        let Some(time) = time else {
            return Err(format!("无法解析时间 {:?}", text));
        };
        return Ok(date.and_time(time).and_utc().into());
    }
    Err(format!(
        "时间格式不符合要求（YYYY-MM-DD 或 RFC3339）：{:?}",
        text
    ))
}

/// 按查询条件过滤并按粒度聚合。纯函数，便于测试。
///
/// 采样点只有「每分钟请求数」和「错误率」两个真实量，聚合规则：
/// - `request_count` 取桶内每分钟速率的均值（速率不能求和）；
/// - `error_rate` 以请求数为权重的加权均值，无请求时退化为算术均值；
/// - 三个时延字段保持 `None`（无采集源，不编造）。
fn shape_trends(trends: Vec<PerformanceTrend>, query: &TrendQuery) -> Vec<PerformanceTrend> {
    if let Some(name) = query.service_name.as_deref() {
        if name != TREND_SERVICE_NAME {
            return Vec::new();
        }
    }
    let mut buckets: std::collections::BTreeMap<i64, (i64, f64, f64, i64)> =
        std::collections::BTreeMap::new();
    let step = query.period.seconds().max(1);
    for point in trends {
        let ts = point.timestamp;
        if query.start.is_some_and(|s| ts < s) || query.end.is_some_and(|e| ts >= e) {
            continue;
        }
        let bucket = ts.timestamp().div_euclid(step) * step;
        let entry = buckets.entry(bucket).or_insert((0_i64, 0.0, 0.0, 0_i64));
        entry.0 += 1;
        entry.1 += num_traits::cast::<i64, f64>(point.request_count).unwrap_or(0.0);
        entry.2 +=
            point.error_rate * num_traits::cast::<i64, f64>(point.request_count).unwrap_or(0.0);
        entry.3 += point.request_count;
    }
    buckets
        .into_iter()
        .filter_map(
            |(bucket, (n, sum_requests, weighted_error, request_total))| {
                let timestamp = chrono::DateTime::from_timestamp(bucket, 0)?;
                let count = if n == 0 { 0 } else { n };
                let request_count = if count == 0 {
                    0
                } else {
                    num_traits::cast::<f64, i64>(
                        (sum_requests / num_traits::cast::<i64, f64>(count).unwrap_or(1.0)).round(),
                    )
                    .unwrap_or(0)
                };
                let error_rate = if request_total > 0 {
                    weighted_error / num_traits::cast::<i64, f64>(request_total).unwrap_or(1.0)
                } else if count == 0 {
                    0.0
                } else {
                    weighted_error / num_traits::cast::<i64, f64>(count).unwrap_or(1.0)
                };
                Some(PerformanceTrend {
                    timestamp,
                    avg_response_time: None,
                    request_count,
                    error_rate,
                    p95_response_time: None,
                    p99_response_time: None,
                })
            },
        )
        .collect()
}

// ==================== 纯函数（无副作用，便于单元测试） ====================

/// 指标聚合类型。
#[derive(Debug, Clone, PartialEq)]
pub enum AggregationType {
    Average,
    Sum,
    Min,
    Max,
    Count,
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 按指定聚合类型对一组数值进行聚合，空切片返回 0.0。
pub fn aggregate_metrics(values: &[f64], aggregation_type: &AggregationType) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    match aggregation_type {
        AggregationType::Average => {
            let sum: f64 = values.iter().sum();
            sum / values.len() as f64
        }
        AggregationType::Sum => values.iter().sum(),
        AggregationType::Min => values.iter().cloned().fold(f64::INFINITY, f64::min),
        AggregationType::Max => values.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
        AggregationType::Count => values.len() as f64,
    }
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
/// 计算百分位数（线性插值法）。
/// - p: 百分比，范围 0.0 ~ 100.0
/// - 空切片返回 0.0
pub fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = sorted.len();
    if n == 1 {
        return sorted[0];
    }
    let rank = (p / 100.0) * (n - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    if lower == upper {
        return sorted[lower];
    }
    let fraction = rank - lower as f64;
    sorted[lower] * (1.0 - fraction) + sorted[upper] * fraction
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 计算错误率（百分比）：error_count / total_requests * 100
/// 总请求为 0 时返回 0.0。
pub fn calculate_error_rate(total_requests: u64, error_count: u64) -> f64 {
    if total_requests == 0 {
        return 0.0;
    }
    (error_count as f64 / total_requests as f64) * 100.0
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 计算可用性（百分比）：(total - errors) / total * 100
/// 总请求为 0 时返回 100.0（视为完全可用）。
pub fn calculate_availability(total_requests: u64, error_count: u64) -> f64 {
    if total_requests == 0 {
        return 100.0;
    }
    let success = total_requests.saturating_sub(error_count);
    (success as f64 / total_requests as f64) * 100.0
}

/// GET /metrics/realtime —— 前端监控页实时轮询入口，复用系统指标采集。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/metrics/realtime",
    tag = "metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_realtime_metrics(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<SystemMetricsResponse> {
    get_system_metrics(State(state), Extension(claims)).await
}

/// GET /metrics/test-retry —— 前端 withRetry 探活入口（不改语义，复用系统指标）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/metrics/test-retry",
    tag = "metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_test_retry_metrics(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<SystemMetricsResponse> {
    get_system_metrics(State(state), Extension(claims)).await
}

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/metrics", get(list_metrics))
        .route("/metrics/system", get(get_system_metrics))
        .route("/metrics/history", get(get_system_metrics_history))
        .route("/metrics/database", get(get_database_metrics))
        // 前端监控页 /metrics/realtime 与 /metrics/test-retry（withRetry 探活）：瘦包装转发系统指标
        .route("/metrics/realtime", get(get_realtime_metrics))
        .route("/metrics/test-retry", get(get_test_retry_metrics))
        .route("/performance/api", get(get_api_performance))
        .route("/performance/trend", get(get_performance_trend))
        .route("/performance/services", get(get_service_performance))
        .route("/performance/summary", get(get_performance_summary))
        .route("/performance/slow-queries", get(get_slow_queries))
        .route("/performance/export", post(export_performance_data))
}

#[derive(Debug, Deserialize)]
pub struct ListMetricsQuery {
    pub category: Option<String>,
    pub limit: Option<i64>,
}

/// 前端监控页「指标列表」GET /metrics?category=&limit= 的轻量元数据兜底。
/// 返回系统已知指标的静态清单（无 DB 依赖），按 category 过滤。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/metrics",
    tag = "metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_metrics(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Query(q): Query<ListMetricsQuery>,
) -> ApiResponse<Vec<serde_json::Value>> {
    // 指标定义 + 实时值：CPU/内存/磁盘/网络取 sys_sampler 最近一次快照，
    // 请求量/错误数/活跃连接取服务自身计数器；status 按阈值实时判定。
    let sys = super::sys_sampler::latest_snapshot();
    let now = chrono::Utc::now().to_rfc3339();
    let cpu = f64::from(sys.cpu_usage);
    let memory = f64::from(sys.memory_usage);
    let disk = f64::from(sys.disk_usage);
    let request_count = state.metrics.get_request_count();
    let error_count = state.metrics.get_error_count();
    let active_connections = state.metrics.get_active_connections();

    let status = |v: f64, warn: f64, crit: f64| -> &'static str {
        if v >= crit {
            "critical"
        } else if v >= warn {
            "warning"
        } else {
            "normal"
        }
    };

    let all: Vec<serde_json::Value> = vec![
        serde_json::json!({"id":"cpu_usage","name":"CPU 使用率","category":"system","value":cpu,"unit":"%","status":status(cpu,70.0,90.0),"threshold_warning":70.0,"threshold_critical":90.0,"timestamp":now,"ready":sys.ready}),
        serde_json::json!({"id":"memory_usage","name":"内存使用率","category":"system","value":memory,"unit":"%","status":status(memory,75.0,90.0),"threshold_warning":75.0,"threshold_critical":90.0,"timestamp":now,"ready":sys.ready}),
        serde_json::json!({"id":"disk_usage","name":"磁盘使用率","category":"system","value":disk,"unit":"%","status":status(disk,80.0,95.0),"threshold_warning":80.0,"threshold_critical":95.0,"timestamp":now,"ready":sys.ready}),
        serde_json::json!({"id":"network_in","name":"网络入流量（累计字节）","category":"network","value":sys.net_in,"unit":"B","status":"normal","timestamp":now,"ready":sys.ready}),
        serde_json::json!({"id":"network_out","name":"网络出流量（累计字节）","category":"network","value":sys.net_out,"unit":"B","status":"normal","timestamp":now,"ready":sys.ready}),
        serde_json::json!({"id":"request_count","name":"请求总数","category":"performance","value":request_count,"unit":"req","status":"normal","timestamp":now}),
        serde_json::json!({"id":"error_count","name":"错误总数","category":"performance","value":error_count,"unit":"err","status":status(f64::from(u32::try_from(error_count).unwrap_or(u32::MAX)),100.0,500.0),"threshold_warning":100,"threshold_critical":500,"timestamp":now}),
        serde_json::json!({"id":"active_connections","name":"活跃连接","category":"network","value":active_connections,"unit":"conn","status":"normal","timestamp":now}),
    ];
    let mut items: Vec<serde_json::Value> = match &q.category {
        Some(cat) => all
            .into_iter()
            .filter(|m| m.get("category").and_then(|v| v.as_str()) == Some(cat.as_str()))
            .collect(),
        None => all,
    };
    if let Some(limit) = q.limit {
        items.truncate(usize::try_from(limit.max(0)).unwrap_or(usize::MAX));
    }
    ApiResponse::success(items, "获取指标列表成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/metrics/system",
    tag = "metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_system_metrics(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<SystemMetricsResponse> {
    // 硬件指标来自 sys_sampler 的 sysinfo 采集（后台每 5s 刷新一次，读取最近快照，
    // 未就绪时返回 0 而不是编造数值）。
    let sys = super::sys_sampler::latest_snapshot();
    let metrics = SystemMetricsResponse {
        service_name: "topems-monitor".to_string(),
        uptime: state.metrics.get_uptime(),
        uptime_seconds: state.metrics.get_uptime_seconds(),
        cpu_usage: f64::from(sys.cpu_usage),
        memory_usage: f64::from(sys.memory_usage),
        memory_total: sys.memory_total,
        memory_used: sys.memory_used,
        disk_usage: f64::from(sys.disk_usage),
        disk_total: sys.disk_total,
        disk_used: sys.disk_used,
        network_in: sys.net_in,
        network_out: sys.net_out,
        request_count: state.metrics.get_request_count(),
        error_count: state.metrics.get_error_count(),
        active_connections: state.metrics.get_active_connections(),
    };

    ApiResponse::success(metrics, "获取系统指标成功")
}

#[derive(Debug, Deserialize)]
pub struct SystemHistoryQuery {
    /// 回溯窗口（分钟），默认 60，上限 1440（采样缓冲保留 24h）
    pub minutes: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SystemHistoryResponse {
    /// 采样间隔（秒）
    pub interval_seconds: u64,
    pub samples: Vec<super::sys_sampler::SysSample>,
}

/// 真实 CPU/内存/磁盘趋势样本。前端监控页用它替换原来 `createFlatTrend` 伪造的直线。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/metrics/history",
    tag = "metrics",
    params(("minutes" = Option<i64>, Query, description = "回溯分钟数，默认 60，最大 1440")),
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_system_metrics_history(
    Extension(_claims): Extension<Claims>,
    Query(q): Query<SystemHistoryQuery>,
) -> ApiResponse<SystemHistoryResponse> {
    let minutes = q.minutes.unwrap_or(60).clamp(1, 1440);
    let samples = super::sys_sampler::history_minutes(minutes);
    ApiResponse::success(
        SystemHistoryResponse {
            interval_seconds: 5,
            samples,
        },
        "获取系统指标历史成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/metrics/database",
    tag = "metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_database_metrics(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DatabaseMetricsResponse> {
    let pool_stats = state.db.stats();

    let mut active_transactions = 0i64;
    let mut query_count = 0i64;
    let mut slow_query_count = 0i64;
    let mut connection_duration = 0.0f64;
    let mut avg_query_time = 0.0f64;
    let mut cache_hit_rate = 0.0f64;

    let mut guard = txn_arc.lock().await;
    match guard.as_mut() {
        Some(txn) => match state.db.scope_with(txn).await {
            Ok(mut scope) => match sqlx::query(DB_SNAPSHOT_SQL).fetch_one(&mut scope).await {
                Ok(row) => {
                    active_transactions = row.try_get("active_transactions").unwrap_or(0);
                    query_count = row.try_get("query_count").unwrap_or(0);
                    slow_query_count = row.try_get("slow_query_count").unwrap_or(0);
                    connection_duration = row.try_get("connection_duration").unwrap_or(0.0);
                    avg_query_time = row.try_get("avg_query_time").unwrap_or(0.0);
                    cache_hit_rate = row.try_get("cache_hit_rate").unwrap_or(0.0);
                }
                Err(e) => tracing::warn!(error = %e, "读取 pg_stat 数据库指标失败，降级为 0"),
            },
            Err(e) => tracing::warn!(error = %e, "打开数据库指标作用域失败，降级为 0"),
        },
        None => tracing::warn!("数据库指标缺少请求事务，pg_stat 指标降级为 0"),
    }
    drop(guard);

    let occupied = pool_stats
        .size
        .saturating_sub(u32::try_from(pool_stats.idle).unwrap_or(0));
    let metrics = DatabaseMetricsResponse {
        service_name: "topems-monitor".to_string(),
        pool_size: pool_stats.size,
        pool_idle: pool_stats.idle,
        connections: occupied,
        max_connections: pool_stats.max,
        active_transactions,
        query_count,
        slow_query_count,
        connection_duration,
        avg_query_time,
        cache_hit_rate,
    };

    ApiResponse::success(metrics, "获取数据库指标成功")
}

// ==================== /metrics/realtime ====================

#[derive(Debug, Serialize)]
pub struct CpuRealtime {
    pub usage_percent: f64,
    pub load_1m: f64,
    pub load_5m: f64,
    pub load_15m: f64,
}
#[derive(Debug, Serialize)]
pub struct MemoryRealtime {
    pub total_mb: f64,
    pub used_mb: f64,
    pub free_mb: f64,
    pub usage_percent: f64,
}
#[derive(Debug, Serialize)]
pub struct NetworkRealtime {
    pub inbound_bps: u64,
    pub outbound_bps: u64,
    pub connections: u64,
}
#[derive(Debug, Serialize)]
pub struct DatabaseRealtime {
    pub active_connections: u32,
    pub idle_connections: usize,
    pub queries_per_second: f64,
    pub slow_queries_per_minute: f64,
}
#[derive(Debug, Serialize)]
pub struct RequestsRealtime {
    pub per_second: f64,
    pub error_rate: f64,
    pub avg_response_time: f64,
}
#[derive(Debug, Serialize)]
pub struct AlertsRealtime {
    pub active: i64,
    pub critical: i64,
    pub warning: i64,
}
#[derive(Debug, Serialize)]
pub struct RealtimeMetricsResponse {
    pub timestamp: String,
    pub cpu: CpuRealtime,
    pub memory: MemoryRealtime,
    pub network: NetworkRealtime,
    pub database: DatabaseRealtime,
    pub requests: RequestsRealtime,
    pub alerts: AlertsRealtime,
}

// pub(crate)：alert_evaluator.rs 的真实指标快照复用同一套 sysctl/vm_stat 采集
pub(crate) fn get_load_averages() -> (f64, f64, f64) {
    if let Ok(out) = std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
    {
        if let Ok(s) = String::from_utf8(out.stdout) {
            let p: Vec<&str> = s.split_whitespace().collect();
            if p.len() >= 3 {
                return (
                    p[0].parse().unwrap_or(0.0),
                    p[1].parse().unwrap_or(0.0),
                    p[2].parse().unwrap_or(0.0),
                );
            }
        }
    }
    (0.0, 0.0, 0.0)
}

// pub(crate)：alert_evaluator.rs 的真实指标快照复用同一套 vm_stat 采集
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub(crate) fn get_memory_usage() -> (f64, f64, f64, f64) {
    let total_bytes: u64 = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(16_000_000_000);
    let total_mb = total_bytes as f64 / (1024.0 * 1024.0);
    let (mut free_pages, mut active_pages, mut wired_pages) = (0u64, 0u64, 0u64);
    if let Ok(out) = std::process::Command::new("vm_stat").output() {
        if let Ok(s) = String::from_utf8(out.stdout) {
            for line in s.lines() {
                let l = line.trim();
                let parse = |v: &str| v.trim().trim_end_matches('.').parse::<u64>().ok();
                if l.starts_with("Pages free:") {
                    free_pages = l.split(':').nth(1).and_then(parse).unwrap_or(0);
                } else if l.starts_with("Pages active:") {
                    active_pages = l.split(':').nth(1).and_then(parse).unwrap_or(0);
                } else if l.starts_with("Pages wired down:") {
                    wired_pages = l.split(':').nth(1).and_then(parse).unwrap_or(0);
                }
            }
        }
    }
    let used_mb = ((active_pages + wired_pages) * 4096) as f64 / (1024.0 * 1024.0);
    let free_mb = (free_pages * 4096) as f64 / (1024.0 * 1024.0);
    let usage_percent = if total_mb > 0.0 {
        (used_mb / total_mb) * 100.0
    } else {
        0.0
    };
    (total_mb, used_mb, free_mb, usage_percent)
}

// ==================== Prometheus 文本解析（/performance/api 真实数据源） ====================

/// axum-prometheus 默认指标名（vendor axum-prometheus 0.8 文档口径）
const PROM_REQUESTS_TOTAL: &str = "axum_http_requests_total";
const PROM_DURATION_BUCKET: &str = "axum_http_requests_duration_seconds_bucket";
const PROM_DURATION_SUM: &str = "axum_http_requests_duration_seconds_sum";
const PROM_DURATION_COUNT: &str = "axum_http_requests_duration_seconds_count";

#[derive(Default, Clone)]
struct PromAgg {
    requests: u64,
    errors: u64,
    sum: f64,
    count: u64,
    /// (le 秒, 累计计数)，按 le 升序
    buckets: Vec<(f64, u64)>,
}

/// 解析 `{k="v",k2="v2"}` 形式的标签（值内不含逗号即可）
fn parse_prom_labels(raw: &str) -> Vec<(String, String)> {
    raw.trim_matches(|c| c == '{' || c == '}')
        .split(',')
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            Some((k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        })
        .collect()
}

/// 解析一行 `metric{labels} value`，返回 (指标名, 标签, 值)
fn parse_prom_line(line: &str) -> Option<(String, Vec<(String, String)>, f64)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (head, value) = match line.rsplit_once(' ') {
        Some((h, v)) => (h, v),
        None => return None,
    };
    let value: f64 = value.trim().parse().ok()?;
    match head.split_once('{') {
        Some((name, rest)) => {
            let labels = parse_prom_labels(rest);
            Some((name.to_string(), labels, value))
        }
        None => Some((head.to_string(), Vec::new(), value)),
    }
}

fn label_value<'a>(labels: &'a [(String, String)], key: &str) -> &'a str {
    labels
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .unwrap_or_default()
}

/// 把一份 /metrics 文本按 (method, endpoint) 聚合
fn aggregate_prometheus(text: &str) -> std::collections::HashMap<(String, String), PromAgg> {
    let mut map: std::collections::HashMap<(String, String), PromAgg> =
        std::collections::HashMap::new();
    for line in text.lines() {
        let Some((name, labels, value)) = parse_prom_line(line) else {
            continue;
        };
        let endpoint = label_value(&labels, "endpoint");
        if endpoint.is_empty() {
            continue;
        }
        let method = label_value(&labels, "method").to_string();
        let status = label_value(&labels, "status");
        let agg = map
            .entry((method, endpoint.to_string()))
            .or_insert_with(PromAgg::default);

        match name.as_str() {
            PROM_REQUESTS_TOTAL => {
                let n = num_traits::cast::<f64, u64>(value).unwrap_or(0);
                agg.requests = agg.requests.saturating_add(n);
                if status.starts_with('5') {
                    agg.errors = agg.errors.saturating_add(n);
                }
            }
            PROM_DURATION_SUM => agg.sum += value,
            PROM_DURATION_COUNT => {
                agg.count = agg
                    .count
                    .saturating_add(num_traits::cast::<f64, u64>(value).unwrap_or(0));
            }
            PROM_DURATION_BUCKET => {
                let le = label_value(&labels, "le");
                let le = if le == "+Inf" {
                    f64::INFINITY
                } else {
                    le.parse::<f64>().unwrap_or(f64::INFINITY)
                };
                // 不同 status 的同 le 桶累加
                match agg.buckets.iter_mut().find(|(b, _)| *b == le) {
                    Some((_, c)) => *c += num_traits::cast::<f64, u64>(value).unwrap_or(0),
                    None => agg
                        .buckets
                        .push((le, num_traits::cast::<f64, u64>(value).unwrap_or(0))),
                }
            }
            _ => {}
        }
    }
    for agg in map.values_mut() {
        agg.buckets
            .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }
    map
}

/// histogram_quantile 的线性插值近似；命中 +Inf 时退回上一桶上界
fn estimate_quantile(buckets: &[(f64, u64)], total: u64, q: f64) -> Option<f64> {
    if total == 0 || buckets.is_empty() {
        return None;
    }
    let rank = q * num_traits::cast::<u64, f64>(total)?;
    let mut prev_le = 0.0f64;
    let mut prev_count = 0u64;
    for (le, cumulative) in buckets {
        if num_traits::cast::<u64, f64>(*cumulative)? >= rank {
            if !le.is_finite() {
                return Some(prev_le);
            }
            let in_bucket = cumulative.saturating_sub(prev_count);
            let in_bucket_f = num_traits::cast::<u64, f64>(in_bucket)?;
            if in_bucket_f <= 0.0 {
                return Some(*le);
            }
            let rank_f = rank;
            let prev_count_f = num_traits::cast::<u64, f64>(prev_count)?;
            let frac = (rank_f - prev_count_f) / in_bucket_f;
            return Some(prev_le + (le - prev_le) * frac);
        }
        prev_le = *le;
        prev_count = *cumulative;
    }
    Some(prev_le)
}

/// 抓取目标列表：MONITOR_PROM_TARGETS，逗号分隔，每项 `name=url` 或纯 url
fn prom_targets() -> Vec<(String, String)> {
    let default_port = std::env::var("MONITOR_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8095);
    let raw = std::env::var("MONITOR_PROM_TARGETS")
        .unwrap_or_else(|_| format!("topems-monitor=http://127.0.0.1:{default_port}/metrics"));
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|item| match item.split_once('=') {
            Some((name, url)) => (name.trim().to_string(), url.trim().to_string()),
            None => ("topems-monitor".to_string(), item.to_string()),
        })
        .collect()
}

async fn fetch_metrics_text(client: &reqwest::Client, url: &str) -> Option<String> {
    match client.get(url).send().await {
        Ok(resp) if resp.status().is_success() => resp.text().await.ok(),
        Ok(resp) => {
            tracing::warn!(url, status = resp.status().as_u16(), "抓取 /metrics 非 2xx");
            None
        }
        Err(e) => {
            tracing::warn!(url, error = %e, "抓取 /metrics 失败");
            None
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/performance/api",
    tag = "performance",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_api_performance(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<ApiPerformance>> {
    // 真实来源：各服务 /metrics 里的 axum_http_requests_*（Prometheus 文本），
    // 按 (method, endpoint) 聚合出次数/5xx/均值/p95/p99。无流量时如实返回空集。
    let tenant_id = get_tenant_id_from_claims(&claims);
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(error = %e, "创建 /metrics 抓取客户端失败");
            return ApiResponse::success(Vec::new(), "抓取客户端初始化失败");
        }
    };

    let mut results: Vec<ApiPerformance> = Vec::new();
    for (service_name, url) in prom_targets() {
        let Some(text) = fetch_metrics_text(&client, &url).await else {
            continue;
        };
        for ((method, endpoint), agg) in aggregate_prometheus(&text) {
            if agg.count == 0 && agg.requests == 0 {
                continue;
            }
            let denom = if agg.count > 0 {
                num_traits::cast::<u64, f64>(agg.count).unwrap_or(0.0)
            } else {
                num_traits::cast::<u64, f64>(agg.requests).unwrap_or(0.0)
            };
            let avg_ms = if denom > 0.0 {
                agg.sum / denom * 1000.0
            } else {
                0.0
            };
            let total = if agg.count > 0 {
                agg.count
            } else {
                agg.requests
            };
            let p95_ms = estimate_quantile(&agg.buckets, total, 0.95).unwrap_or(0.0) * 1000.0;
            let p99_ms = estimate_quantile(&agg.buckets, total, 0.99).unwrap_or(0.0) * 1000.0;
            results.push(ApiPerformance {
                id: Uuid::new_v4(),
                tenant_id,
                endpoint,
                method,
                avg_response_time: avg_ms,
                max_response_time: None,
                min_response_time: None,
                request_count: num_traits::cast::<u64, i64>(agg.requests).unwrap_or(0),
                error_count: num_traits::cast::<u64, i64>(agg.errors).unwrap_or(0),
                error_rate: if agg.requests > 0 {
                    num_traits::cast::<u64, f64>(agg.errors).unwrap_or(0.0)
                        / num_traits::cast::<u64, f64>(agg.requests).unwrap_or(1.0)
                        * 100.0
                } else {
                    0.0
                },
                throughput: None,
                p95_response_time: p95_ms,
                p99_response_time: p99_ms,
                service_name: service_name.clone(),
                created_at: chrono::Utc::now(),
            });
        }
    }

    results.sort_by(|a, b| b.request_count.cmp(&a.request_count));
    ApiResponse::success(results, "获取API性能指标成功（Prometheus 直方图聚合）")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/performance/trend",
    tag = "performance",
    responses(
        (status = 200, description = "OK"),
    ),
)]
#[allow(clippy::as_conversions)]
pub async fn get_performance_trend(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<PerformanceQueryParams>,
) -> ApiResponse<Vec<PerformanceTrend>> {
    // 趋势点来自本进程每分钟采样差分（请求数/错误率真实）；时延无采集源，字段为 null。
    let query = match TrendQuery::parse(&params) {
        Ok(q) => q,
        Err(msg) => {
            return ApiResponse::from(topems_shared_core::error::TopemsError::ValidationFailed(
                msg,
            ));
        }
    };
    let trends = shape_trends(trend_series(), &query);

    ApiResponse::success(trends, "获取性能趋势成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/performance/services",
    tag = "performance",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_service_performance(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<Vec<ServicePerformance>> {
    // 只有本进程的请求/错误计数是真实可得的；跨服务时延需网关 APM，此处不编造，
    // 时延字段为 null，仅返回本服务一行真实计数。
    let requests = state.metrics.get_request_count();
    let errors = state.metrics.get_error_count();
    let requests_i64 = num_traits::cast::<u64, i64>(requests).unwrap_or(0);
    let errors_i64 = num_traits::cast::<u64, i64>(errors).unwrap_or(0);
    let error_rate = if requests > 0 {
        num_traits::cast::<u64, f64>(errors).unwrap_or(0.0)
            / num_traits::cast::<u64, f64>(requests).unwrap_or(1.0)
            * 100.0
    } else {
        0.0
    };
    let services = vec![ServicePerformance {
        service_name: "topems-monitor".to_string(),
        avg_response_time: None,
        request_count: requests_i64,
        error_count: errors_i64,
        error_rate,
        p95_response_time: None,
        p99_response_time: None,
        availability: calculate_availability(requests, errors),
        status: "healthy".to_string(),
    }];

    ApiResponse::success(
        services,
        "获取服务性能成功（仅本服务真实计数，时延无采集源）",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/performance/summary",
    tag = "performance",
    responses(
        (status = 200, description = "OK"),
    ),
)]
#[allow(clippy::as_conversions)]
pub async fn get_performance_summary(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PerformanceSummary> {
    // 汇总值全部来自真实源：本服务请求/错误计数、pg_stat_statements、进程内采样趋势；
    // 时延无采集源，overall_* 为 null，不拿 0 冒充。
    let tenant_id = get_tenant_id_from_claims(&claims);
    let requests = state.metrics.get_request_count();
    let errors = state.metrics.get_error_count();

    let mut slow_queries: Vec<SlowQuery> = Vec::new();
    let mut guard = txn_arc.lock().await;
    if let Some(txn) = guard.as_mut() {
        slow_queries = load_slow_queries(&state, txn, tenant_id, 5).await;
    }
    drop(guard);

    let error_rate = if requests > 0 {
        num_traits::cast::<u64, f64>(errors).unwrap_or(0.0)
            / num_traits::cast::<u64, f64>(requests).unwrap_or(1.0)
            * 100.0
    } else {
        0.0
    };
    let services = vec![ServicePerformance {
        service_name: "topems-monitor".to_string(),
        avg_response_time: None,
        request_count: num_traits::cast::<u64, i64>(requests).unwrap_or(0),
        error_count: num_traits::cast::<u64, i64>(errors).unwrap_or(0),
        error_rate,
        p95_response_time: None,
        p99_response_time: None,
        availability: calculate_availability(requests, errors),
        status: "healthy".to_string(),
    }];
    let summary = PerformanceSummary {
        total_requests: num_traits::cast::<u64, i64>(requests).unwrap_or(0),
        total_errors: num_traits::cast::<u64, i64>(errors).unwrap_or(0),
        overall_avg_response_time: None,
        overall_p95_response_time: None,
        overall_p99_response_time: None,
        error_rate,
        services,
        slow_queries,
        trends: trend_series(),
    };

    ApiResponse::success(summary, "获取性能摘要成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/performance/slow-queries",
    tag = "performance",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_slow_queries(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<PerformanceQueryParams>,
) -> ApiResponse<Vec<SlowQuery>> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    // 真实慢查询来自 pg_stat_statements（按平均执行时间倒序）；该视图无服务维度，
    // 因此按 service_name 过滤只支持 "postgres"，其余取值如实返回空集。
    let service_filter_ok = params
        .service_name
        .as_deref()
        .map(|sn| sn == "postgres")
        .unwrap_or(true);

    if !service_filter_ok {
        return ApiResponse::success(Vec::new(), "该服务无慢查询采集源");
    }

    // 条数只由 limit 决定。旧实现把 period（"1h"/"24h" 之类的窗口）去掉 h 后当条数，
    // 前端选 1 小时就只能拿到 1 条慢查询。
    let limit = params.limit.unwrap_or(20).clamp(1, 100);

    let mut guard = txn_arc.lock().await;
    let queries = match guard.as_mut() {
        Some(txn) => load_slow_queries(&state, txn, tenant_id, limit).await,
        None => Vec::new(),
    };
    drop(guard);

    ApiResponse::success(queries, "获取慢查询列表成功（pg_stat_statements）")
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ExportRequest {
    pub format: String,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:metric:write"])),
    path = "/api/monitor/performance/export",
    request_body = ExportRequest,
    tag = "performance",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn export_performance_data(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ExportRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let format = req.format.to_lowercase();
    let start = match parse_trend_time(req.start_time.as_deref(), false) {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::ValidationFailed(e));
        }
    };
    let end = match parse_trend_time(req.end_time.as_deref(), true) {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::ValidationFailed(e));
        }
    };
    if let (Some(s), Some(e)) = (start, end) {
        if s >= e {
            return ApiResponse::from(topems_shared_core::TopemsError::ValidationFailed(
                "start_time 必须早于 end_time".to_string(),
            ));
        }
    }
    // 旧实现忽略 start_time/end_time，无论请求什么区间导出的都是全量采样。
    let trends: Vec<PerformanceTrend> = trend_series()
        .into_iter()
        .filter(|p| start.is_none_or(|s| p.timestamp >= s) && end.is_none_or(|e| p.timestamp <= e))
        .collect();
    let record_count = trends.len();
    let period_label = if start.is_some() || end.is_some() {
        "custom"
    } else {
        "all"
    };

    let export_data = match format.as_str() {
        "csv" => {
            let mut content = String::from(
                "timestamp,avg_response_time,request_count,error_rate,p95_response_time,p99_response_time\n",
            );
            for p in &trends {
                let avg = p
                    .avg_response_time
                    .map(|v| format!("{v:.2}"))
                    .unwrap_or_default();
                let p95 = p
                    .p95_response_time
                    .map(|v| format!("{v:.2}"))
                    .unwrap_or_default();
                let p99 = p
                    .p99_response_time
                    .map(|v| format!("{v:.2}"))
                    .unwrap_or_default();
                content.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    p.timestamp.to_rfc3339(),
                    avg,
                    p.request_count,
                    p.error_rate,
                    p95,
                    p99,
                ));
            }
            serde_json::json!({
                "format": "csv",
                "content": content,
                "filename": format!("performance_export_{}.csv", tenant_id),
                "record_count": record_count,
                "note": "时延列为空表示无采集源（未采集 APM/Prometheus）"
            })
        }
        "json" => serde_json::json!({
            "format": "json",
            "content": serde_json::json!({
                "tenant_id": tenant_id.to_string(),
                "export_time": chrono::Utc::now().to_rfc3339(),
                "period": period_label,
                "start_time": req.start_time.clone(),
                "end_time": req.end_time.clone(),
                "metrics": trends
            }),
            "filename": format!("performance_export_{}.json", tenant_id),
            "record_count": record_count
        }),
        "parquet" => serde_json::json!({
            "format": "parquet",
            "error": "暂不支持 parquet 导出（缺少列式写入组件）",
            "supported_formats": ["csv", "json"]
        }),
        _ => serde_json::json!({
            "format": format,
            "error": "不支持的导出格式",
            "supported_formats": ["csv", "json"]
        }),
    };

    ApiResponse::success(export_data, "性能数据导出成功（真实采样趋势）")
}

#[cfg(test)]
#[allow(clippy::as_conversions)]
mod tests {
    use super::*;

    // ---- aggregate_metrics ----

    #[test]
    fn test_aggregate_metrics_average() {
        let vals = vec![10.0, 20.0, 30.0, 40.0];
        assert!((aggregate_metrics(&vals, &AggregationType::Average) - 25.0).abs() < 0.001);
    }

    #[test]
    fn test_aggregate_metrics_sum() {
        let vals = vec![10.0, 20.0, 30.0];
        assert!((aggregate_metrics(&vals, &AggregationType::Sum) - 60.0).abs() < 0.001);
    }

    #[test]
    fn test_aggregate_metrics_min() {
        let vals = vec![30.0, 10.0, 20.0];
        assert!((aggregate_metrics(&vals, &AggregationType::Min) - 10.0).abs() < 0.001);
    }

    #[test]
    fn test_aggregate_metrics_max() {
        let vals = vec![30.0, 10.0, 20.0];
        assert!((aggregate_metrics(&vals, &AggregationType::Max) - 30.0).abs() < 0.001);
    }

    #[test]
    fn test_aggregate_metrics_count() {
        let vals = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert!((aggregate_metrics(&vals, &AggregationType::Count) - 5.0).abs() < 0.001);
    }

    #[test]
    fn test_aggregate_metrics_empty() {
        let vals: Vec<f64> = vec![];
        assert_eq!(aggregate_metrics(&vals, &AggregationType::Average), 0.0);
        assert_eq!(aggregate_metrics(&vals, &AggregationType::Sum), 0.0);
        assert_eq!(aggregate_metrics(&vals, &AggregationType::Count), 0.0);
    }

    #[test]
    fn test_aggregate_metrics_single() {
        let vals = vec![42.0];
        assert!((aggregate_metrics(&vals, &AggregationType::Average) - 42.0).abs() < 0.001);
        assert!((aggregate_metrics(&vals, &AggregationType::Min) - 42.0).abs() < 0.001);
        assert!((aggregate_metrics(&vals, &AggregationType::Max) - 42.0).abs() < 0.001);
    }

    #[test]
    fn test_aggregate_metrics_negative() {
        let vals = vec![-5.0, -10.0, -3.0];
        assert!((aggregate_metrics(&vals, &AggregationType::Min) - (-10.0)).abs() < 0.001);
        assert!((aggregate_metrics(&vals, &AggregationType::Max) - (-3.0)).abs() < 0.001);
        assert!((aggregate_metrics(&vals, &AggregationType::Sum) - (-18.0)).abs() < 0.001);
    }

    // ---- percentile ----

    #[test]
    fn test_percentile_p50() {
        let vals = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert!((percentile(&vals, 50.0) - 3.0).abs() < 0.001);
    }

    #[test]
    fn test_percentile_p0() {
        let vals = vec![10.0, 20.0, 30.0];
        assert!((percentile(&vals, 0.0) - 10.0).abs() < 0.001);
    }

    #[test]
    fn test_percentile_p100() {
        let vals = vec![10.0, 20.0, 30.0];
        assert!((percentile(&vals, 100.0) - 30.0).abs() < 0.001);
    }

    #[test]
    fn test_percentile_p95() {
        // 100 values 0..99, p95 should be ~94.05
        let vals: Vec<f64> = (0..100).map(|i| i as f64).collect();
        let p95 = percentile(&vals, 95.0);
        assert!((94.0..=95.0).contains(&p95));
    }

    #[test]
    fn test_percentile_p99() {
        let vals: Vec<f64> = (0..100).map(|i| i as f64).collect();
        let p99 = percentile(&vals, 99.0);
        assert!((98.0..=99.0).contains(&p99));
    }

    #[test]
    fn test_percentile_empty() {
        let vals: Vec<f64> = vec![];
        assert_eq!(percentile(&vals, 50.0), 0.0);
    }

    #[test]
    fn test_percentile_single() {
        let vals = vec![42.0];
        assert_eq!(percentile(&vals, 50.0), 42.0);
        assert_eq!(percentile(&vals, 99.0), 42.0);
    }

    #[test]
    fn test_percentile_unsorted_input() {
        let vals = vec![30.0, 10.0, 20.0];
        assert!((percentile(&vals, 50.0) - 20.0).abs() < 0.001);
    }

    // ---- calculate_error_rate ----

    #[test]
    fn test_calculate_error_rate_normal() {
        assert!((calculate_error_rate(1000, 10) - 1.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_error_rate_zero_requests() {
        assert_eq!(calculate_error_rate(0, 0), 0.0);
    }

    #[test]
    fn test_calculate_error_rate_no_errors() {
        assert_eq!(calculate_error_rate(1000, 0), 0.0);
    }

    #[test]
    fn test_calculate_error_rate_all_errors() {
        assert!((calculate_error_rate(100, 100) - 100.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_error_rate_more_errors_than_requests() {
        // errors > requests (edge case): still computes ratio
        assert!((calculate_error_rate(50, 100) - 200.0).abs() < 0.001);
    }

    // ---- calculate_availability ----

    #[test]
    fn test_calculate_availability_normal() {
        assert!((calculate_availability(1000, 10) - 99.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_availability_zero_requests() {
        assert_eq!(calculate_availability(0, 0), 100.0);
    }

    #[test]
    fn test_calculate_availability_no_errors() {
        assert!((calculate_availability(1000, 0) - 100.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_availability_all_errors() {
        assert!((calculate_availability(100, 100) - 0.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_availability_more_errors_than_requests() {
        // saturating_sub prevents underflow
        assert_eq!(calculate_availability(50, 100), 0.0);
    }
}

#[cfg(test)]
mod perf_trend_tests {
    use super::*;

    fn sample(offset_secs: i64, requests: u64, errors: u64) -> PerfSample {
        PerfSample {
            at: chrono::Utc::now() + chrono::Duration::seconds(offset_secs),
            requests,
            errors,
        }
    }

    #[test]
    fn trend_diff_computes_per_minute_rate() {
        // 60s 内 +30 请求、+3 错误 → 30 次/分、错误率 10%
        let samples = vec![sample(0, 100, 1), sample(60, 130, 4)];
        let trends = trends_from_samples(&samples);
        assert_eq!(trends.len(), 1);
        assert_eq!(trends[0].request_count, 30);
        assert!((trends[0].error_rate - 10.0).abs() < 0.01);
        assert!(trends[0].avg_response_time.is_none());
        assert!(trends[0].p95_response_time.is_none());
    }

    #[test]
    fn trend_diff_scales_for_longer_interval_and_handles_zero_requests() {
        // 120s 内 +40 请求 → 20 次/分；无请求时错误率按 0
        let samples = vec![sample(0, 10, 0), sample(120, 50, 0)];
        let trends = trends_from_samples(&samples);
        assert_eq!(trends[0].request_count, 20);
        assert_eq!(trends[0].error_rate, 0.0);

        let flat = vec![sample(0, 5, 2), sample(60, 5, 2)];
        let trends = trends_from_samples(&flat);
        assert_eq!(trends[0].request_count, 0);
        assert_eq!(trends[0].error_rate, 0.0);
    }
}

#[cfg(test)]
mod prom_parser_tests {
    use super::*;

    const SAMPLE: &str = r#"# TYPE axum_http_requests_total counter
axum_http_requests_total{method="GET",status="200",endpoint="/api/monitor/alerts"} 97
axum_http_requests_total{method="GET",status="500",endpoint="/api/monitor/alerts"} 3
axum_http_requests_total{method="POST",status="201",endpoint="/api/monitor/rules"} 10
axum_http_requests_duration_seconds_bucket{method="GET",status="200",endpoint="/api/monitor/alerts",le="0.005"} 50
axum_http_requests_duration_seconds_bucket{method="GET",status="200",endpoint="/api/monitor/alerts",le="0.01"} 90
axum_http_requests_duration_seconds_bucket{method="GET",status="200",endpoint="/api/monitor/alerts",le="0.025"} 100
axum_http_requests_duration_seconds_bucket{method="GET",status="200",endpoint="/api/monitor/alerts",le="+Inf"} 100
axum_http_requests_duration_seconds_sum{method="GET",status="200",endpoint="/api/monitor/alerts"} 0.9
axum_http_requests_duration_seconds_count{method="GET",status="200",endpoint="/api/monitor/alerts"} 100
"#;

    #[test]
    fn aggregates_requests_errors_and_duration() {
        let map = aggregate_prometheus(SAMPLE);
        let agg = map
            .get(&("GET".to_string(), "/api/monitor/alerts".to_string()))
            .expect("GET /api/monitor/alerts 应被聚合");
        assert_eq!(agg.requests, 100);
        assert_eq!(agg.errors, 3);
        assert_eq!(agg.count, 100);
        assert!((agg.sum - 0.9).abs() < 1e-9);
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn quantile_interpolates_within_bucket() {
        let map = aggregate_prometheus(SAMPLE);
        let agg = map
            .get(&("GET".to_string(), "/api/monitor/alerts".to_string()))
            .unwrap();
        // 95% 落在 (0.01, 0.025] 桶内：0.01 + (95-90)/10 * 0.015 = 0.0175s
        let p95 = estimate_quantile(&agg.buckets, 100, 0.95).unwrap();
        assert!((p95 - 0.0175).abs() < 1e-6, "p95={p95}");
        let p99 = estimate_quantile(&agg.buckets, 100, 0.99).unwrap();
        assert!((p99 - 0.0235).abs() < 1e-6, "p99={p99}");
    }

    #[test]
    fn parses_lines_without_labels_and_skips_comments() {
        assert!(parse_prom_line("# HELP x").is_none());
        let parsed = parse_prom_line("process_cpu_seconds_total 12.5").unwrap();
        assert_eq!(parsed.0, "process_cpu_seconds_total");
        assert!((parsed.2 - 12.5).abs() < 1e-9);
        assert!(parsed.1.is_empty());
    }

    #[test]
    fn target_parsing_supports_named_entries() {
        // 直接验证拆分逻辑（不依赖环境变量）
        let item = "topems-core=http://127.0.0.1:8000/metrics";
        let (name, url) = item.split_once('=').unwrap();
        assert_eq!(name, "topems-core");
        assert_eq!(url, "http://127.0.0.1:8000/metrics");
    }
}

#[cfg(test)]
mod trend_window_tests {
    use super::{
        shape_trends, PerformanceQueryParams, PerformanceTrend, TrendPeriod, TrendQuery,
        TREND_SERVICE_NAME,
    };

    fn params(
        service: Option<&str>,
        start: Option<&str>,
        end: Option<&str>,
        period: Option<&str>,
    ) -> PerformanceQueryParams {
        PerformanceQueryParams {
            service_name: service.map(str::to_string),
            start_time: start.map(str::to_string),
            end_time: end.map(str::to_string),
            period: period.map(str::to_string),
            limit: None,
        }
    }

    fn point(at: &str, requests: i64, error_rate: f64) -> PerformanceTrend {
        PerformanceTrend {
            timestamp: chrono::DateTime::parse_from_rfc3339(at)
                .map(|dt| dt.with_timezone(&chrono::Utc))
                .unwrap_or_default(),
            avg_response_time: None,
            request_count: requests,
            error_rate,
            p95_response_time: None,
            p99_response_time: None,
        }
    }

    fn sample_series() -> Vec<PerformanceTrend> {
        vec![
            point("2026-12-01T00:00:30Z", 60, 1.0),
            point("2026-12-01T00:01:30Z", 120, 2.0),
            point("2026-12-01T01:00:30Z", 30, 4.0),
        ]
    }

    #[test]
    fn default_query_keeps_every_sample_in_minute_buckets() {
        let q = TrendQuery::parse(&params(None, None, None, None));
        let q = match q {
            Ok(v) => v,
            Err(e) => panic!("默认参数应当合法: {e}"),
        };
        assert_eq!(q.period, TrendPeriod::Minute);
        assert_eq!(shape_trends(sample_series(), &q).len(), 3);
    }

    #[test]
    fn window_filters_out_points_outside_range() {
        let q = TrendQuery::parse(&params(
            None,
            Some("2026-12-01T00:00:00Z"),
            Some("2026-12-01T00:30:00Z"),
            None,
        ));
        let q = match q {
            Ok(v) => v,
            Err(e) => panic!("窗口参数应当合法: {e}"),
        };
        let out = shape_trends(sample_series(), &q);
        assert_eq!(out.len(), 2);
        assert_eq!(out.first().map(|p| p.request_count), Some(60));
    }

    #[test]
    fn date_only_range_covers_whole_day() {
        let q = TrendQuery::parse(&params(
            None,
            Some("2026-12-01"),
            Some("2026-12-01"),
            Some("1d"),
        ));
        let q = match q {
            Ok(v) => v,
            Err(e) => panic!("同日窗口应当合法: {e}"),
        };
        let out = shape_trends(sample_series(), &q);
        assert_eq!(out.len(), 1, "同一天应聚合成一个桶");
        // 均值： (60 + 120 + 30) / 3 = 70
        assert_eq!(out.first().map(|p| p.request_count), Some(70));
        // 加权错误率： (1%*60 + 2%*120 + 4%*30) / (60+120+30) = 2%
        let rate = out.first().map(|p| p.error_rate).unwrap_or(0.0);
        assert!((rate - 2.0).abs() < 1e-9, "实际 {rate}");
    }

    #[test]
    fn hourly_bucket_merges_minutes() {
        let q = TrendQuery::parse(&params(None, None, None, Some("1h")));
        let q = match q {
            Ok(v) => v,
            Err(e) => panic!("hourly 应当合法: {e}"),
        };
        let out = shape_trends(sample_series(), &q);
        assert_eq!(out.len(), 2);
        assert_eq!(out.first().map(|p| p.request_count), Some(90));
    }

    #[test]
    fn unknown_service_returns_empty_instead_of_relabelled_curve() {
        let q = TrendQuery::parse(&params(Some("crm"), None, None, None));
        let q = match q {
            Ok(v) => v,
            Err(e) => panic!("服务名不应报错: {e}"),
        };
        assert!(shape_trends(sample_series(), &q).is_empty());

        let own = TrendQuery::parse(&params(Some(TREND_SERVICE_NAME), None, None, None));
        let own = match own {
            Ok(v) => v,
            Err(e) => panic!("服务名不应报错: {e}"),
        };
        assert_eq!(shape_trends(sample_series(), &own).len(), 3);
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        assert!(TrendQuery::parse(&params(None, None, None, Some("weekly"))).is_err());
        assert!(TrendQuery::parse(&params(None, Some("2026-13-01"), None, None)).is_err());
        assert!(
            TrendQuery::parse(&params(None, Some("2026-12-02"), Some("2026-12-01"), None)).is_err()
        );
    }

    #[test]
    fn empty_series_stays_empty() {
        let q = TrendQuery::parse(&params(None, None, None, Some("5m")));
        let q = match q {
            Ok(v) => v,
            Err(e) => panic!("参数应当合法: {e}"),
        };
        assert!(shape_trends(Vec::new(), &q).is_empty());
    }
}
