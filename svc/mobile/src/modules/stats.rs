use axum::{
    extract::{Extension, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use super::auth_utils::extract_user_id_from_token;
use topems_shared_auth::auth::{AuthState, Claims};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

fn tenant_filter(claims: &Claims) -> Option<Uuid> {
    if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ActivityParams {
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardStats {
    pub today_patrols: i64,
    pub today_scans: i64,
    pub pending_tasks: i64,
    pub completed_tasks: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PatrolStats {
    pub total_patrols: i64,
    pub completed_patrols: i64,
    pub in_progress_patrols: i64,
    pub today_count: i64,
    pub weekly_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskStats {
    pub total_tasks: i64,
    pub pending_tasks: i64,
    pub completed_tasks: i64,
    pub overdue_tasks: i64,
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 计算 (min, max, avg, sum)。空切片时 min/max 返回 0.0、avg 返回 0.0、sum 返回 0.0。
pub fn mobile_summary_stats(values: &[f64]) -> (f64, f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut sum = 0.0_f64;
    for v in values {
        if *v < min {
            min = *v;
        }
        if *v > max {
            max = *v;
        }
        sum += *v;
    }
    let avg = sum / values.len() as f64;
    (min, max, avg, sum)
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 计算完成率：completed / total * 100.0。total <= 0 时返回 0.0。
pub fn compute_completion_rate(completed: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    let completed = completed.min(total).max(0);
    (completed as f64 / total as f64) * 100.0
}

/// 判断给定计数是否属于"高活跃"等级（>= threshold）。
pub fn is_high_activity(count: i64, threshold: i64) -> bool {
    count >= threshold && threshold > 0
}

/// 将统计计数转换为分级字符串。
pub fn classify_count_level(count: i64) -> &'static str {
    if count <= 0 {
        "none"
    } else if count < 10 {
        "low"
    } else if count < 50 {
        "medium"
    } else if count < 100 {
        "high"
    } else {
        "critical"
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/stats/dashboard",
    tag = "task",
    responses(
        (status = 200, description = "获取统计数据成功", body = serde_json::Value),
        (status = 401, description = "未授权")
    )
)]
pub async fn get_dashboard_stats(
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    headers: HeaderMap,
    Extension(_claims): Extension<Claims>,
) -> impl IntoResponse {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let today_patrols = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid AND created_at >= CURRENT_DATE"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("today_patrols 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let today_scans = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.scan_records WHERE operator = $1 AND scanned_at >= CURRENT_DATE"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("today_scans 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let pending_tasks = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.mobile_tasks WHERE (assignee = $1 OR assignee IS NULL) AND status = 'pending'"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("pending_tasks 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let completed_tasks = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.mobile_tasks WHERE (assignee = $1 OR assignee IS NULL) AND status = 'completed'"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("completed_tasks 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let __mobile_response = {
        let stats = DashboardStats {
            today_patrols,
            today_scans,
            pending_tasks,
            completed_tasks,
        };

        (
            StatusCode::OK,
            ApiResponse::success(stats, "获取统计数据成功"),
        )
    };
    let _ = scope.commit().await;
    __mobile_response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:stats:read"])),
    path = "/stats/patrol",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "stats"
)]
pub async fn get_patrol_stats(
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    headers: HeaderMap,
    Extension(_claims): Extension<Claims>,
) -> impl IntoResponse {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let total_patrols = match sqlx::query(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*) as count FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid"
    ))
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("total_patrols 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let completed_patrols = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid AND status = 'completed'"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("completed_patrols 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let in_progress_patrols = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid AND status = 'in_progress'"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("in_progress_patrols 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let today_count = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid AND created_at >= CURRENT_DATE"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("today_count 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let weekly_count = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid AND created_at >= CURRENT_DATE - INTERVAL '7 days'"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("weekly_count 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let __mobile_response = {
        let stats = PatrolStats {
            total_patrols,
            completed_patrols,
            in_progress_patrols,
            today_count,
            weekly_count,
        };

        (
            StatusCode::OK,
            ApiResponse::success(stats, "获取巡逻统计数据成功"),
        )
    };
    let _ = scope.commit().await;
    __mobile_response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:stats:read"])),
    path = "/stats/task",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "stats"
)]
pub async fn get_task_stats(
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    headers: HeaderMap,
    Extension(_claims): Extension<Claims>,
) -> impl IntoResponse {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let total_tasks = match sqlx::query(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*) as count FROM mobile.mobile_tasks WHERE (assignee = $1 OR assignee IS NULL)"
    ))
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("total_tasks 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let pending_tasks = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.mobile_tasks WHERE (assignee = $1 OR assignee IS NULL) AND status = 'pending'"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("pending_tasks 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let completed_tasks = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.mobile_tasks WHERE (assignee = $1 OR assignee IS NULL) AND status = 'completed'"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("completed_tasks 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let overdue_tasks = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT COUNT(*) as count FROM mobile.mobile_tasks WHERE (assignee = $1 OR assignee IS NULL) AND status != 'completed' AND due_date < CURRENT_DATE"),
    )
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(r) => r.get::<Option<i64>, _>("count").unwrap_or(0),
        Err(e) => {
            tracing::error!("overdue_tasks 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let __mobile_response = {
        let stats = TaskStats {
            total_tasks,
            pending_tasks,
            completed_tasks,
            overdue_tasks,
        };

        (
            StatusCode::OK,
            ApiResponse::success(stats, "获取任务统计数据成功"),
        )
    };
    let _ = scope.commit().await;
    __mobile_response
}

/// 最近动态（前端 GET /dashboard/activities?limit=N → 聚合最近任务记录）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/activities",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_recent_activities(
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    headers: HeaderMap,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<ActivityParams>,
) -> impl IntoResponse {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let limit = params.limit.unwrap_or(10).clamp(1, 50);

    let __mobile_response = {
        let activities: Vec<serde_json::Value> = match sqlx::query(
        only_own_schema_query!("mobile", "SELECT id, title, status, updated_at FROM mobile.mobile_tasks WHERE deleted_at IS NULL AND (assignee = $1 OR assignee IS NULL) ORDER BY updated_at DESC LIMIT $2"),
    )
    .bind(&user_id)
    .bind(limit)
    .fetch_all(&mut scope)

    .await
    {
        Ok(rows) => rows
            .iter()
            .map(|r| {
                serde_json::json!({
                    "id": r.try_get::<Uuid, _>("id").ok(),
                    "title": r.try_get::<String, _>("title").ok(),
                    "status": r.try_get::<String, _>("status").ok(),
                    "time": r.try_get::<Option<DateTime<Utc>>, _>("updated_at").ok(),
                    "type": "task",
                })
            })
            .collect(),
        Err(e) => {
            tracing::error!("查询最近动态失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("获取最近动态失败"),
            );
        }
    };

        (
            StatusCode::OK,
            ApiResponse::success(activities, "获取最近动态成功"),
        )
    };
    let _ = scope.commit().await;
    __mobile_response
}

// ===== 死代码端点轻量兜底（2026-10-05，页面未调用，占位实现防 404）=====

/// 快捷操作（前端 GET /dashboard/quick-actions → 内置业务快捷入口）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/quick-actions",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_quick_actions() -> impl IntoResponse {
    let actions = serde_json::json!([
        { "id": "scan", "title": "扫码", "icon": "scan", "url": "/scan", "order": 1 },
        { "id": "task", "title": "任务", "icon": "task", "url": "/tasks", "order": 2 },
        { "id": "approval", "title": "审批", "icon": "approval", "url": "/approvals", "order": 3 },
        { "id": "attendance", "title": "打卡", "icon": "attendance", "url": "/attendance", "order": 4 },
        { "id": "inventory", "title": "库存", "icon": "inventory", "url": "/inventory", "order": 5 },
        { "id": "production", "title": "生产", "icon": "production", "url": "/production", "order": 6 }
    ]);
    (
        StatusCode::OK,
        ApiResponse::success(actions, "获取快捷操作成功"),
    )
}

#[derive(Debug, Deserialize)]
pub struct KpiParams {
    pub period: Option<String>,
}

/// KPI 统计周期。前端 `getKPIs` 的 `period` 只允许 today/week/month/year。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KpiPeriod {
    Today,
    Week,
    Month,
    Year,
}

impl KpiPeriod {
    fn parse(raw: Option<&str>) -> Result<Self, String> {
        match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            "" | "today" => Ok(Self::Today),
            "week" => Ok(Self::Week),
            "month" => Ok(Self::Month),
            "year" => Ok(Self::Year),
            other => Err(format!(
                "period 只支持 today/week/month/year，收到 {other:?}"
            )),
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Today => "今日",
            Self::Week => "近 7 天",
            Self::Month => "本月",
            Self::Year => "本年",
        }
    }
}

/// 当前窗口与等长上一窗口（左闭右开，按 UTC 自然日）。
#[derive(Debug, Clone, Copy)]
struct KpiWindow {
    start: chrono::NaiveDate,
    end: chrono::NaiveDate,
    prev_start: chrono::NaiveDate,
}

impl KpiWindow {
    fn for_period(period: KpiPeriod, today: chrono::NaiveDate) -> Self {
        let start = match period {
            KpiPeriod::Today => today,
            KpiPeriod::Week => today - chrono::Duration::days(6),
            KpiPeriod::Month => today.with_day(1).unwrap_or(today),
            KpiPeriod::Year => today.with_ordinal(1).unwrap_or(today),
        };
        let end = today + chrono::Duration::days(1);
        let span = end.signed_duration_since(start).num_days().max(1);
        Self {
            start,
            end,
            prev_start: start - chrono::Duration::days(span),
        }
    }

    fn prev_end(&self) -> chrono::NaiveDate {
        self.start
    }
}

/// 由当期/上期值算趋势：上期为 0 时，当期 >0 记 100%，否则持平。
fn kpi_trend(current: i64, previous: i64) -> (&'static str, f64) {
    if previous <= 0 {
        return if current > 0 {
            ("up", 100.0)
        } else {
            ("stable", 0.0)
        };
    }
    let delta = current - previous;
    let percent = f64::from(i32::try_from(delta).unwrap_or(i32::MAX))
        / f64::from(i32::try_from(previous).unwrap_or(i32::MAX).max(1))
        * 100.0;
    let percent = (percent * 10.0).round() / 10.0;
    if delta > 0 {
        ("up", percent)
    } else if delta < 0 {
        ("down", percent.abs())
    } else {
        ("stable", 0.0)
    }
}

/// KPI 指标（前端 GET /dashboard/kpis?period= → 本地表聚合）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/kpis",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_dashboard_kpis(
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    headers: HeaderMap,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<KpiParams>,
) -> impl IntoResponse {
    let period = match KpiPeriod::parse(params.period.as_deref()) {
        Ok(p) => p,
        Err(msg) => {
            return (StatusCode::BAD_REQUEST, ApiResponse::bad_request(&msg));
        }
    };
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    // 「今天」由数据库会话时区决定（生产会话 TZ=Asia/Shanghai），与同模块其它
    // 统计的 CURRENT_DATE 口径一致；Rust 侧按 UTC 取日期会在 UTC+8 的
    // 00:00-08:00 期间把窗口错算到前一天。
    let today: chrono::NaiveDate = match sqlx::query_scalar("SELECT CURRENT_DATE")
        .fetch_one(&mut scope)
        .await
    {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("CURRENT_DATE 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };
    let window = KpiWindow::for_period(period, today);

    // 当期与上一等长窗口的计数一次取回（FILTER 聚合），失败直接 500，
    // 不再把「查询失败」显示成 0。
    let counts = match sqlx::query(only_own_schema_query!(
        "mobile",
        "SELECT \
               (SELECT COUNT(*) FROM mobile.mobile_tasks WHERE assignee = $1 \
                  AND created_at >= $2 AND created_at < $3) AS cur_tasks, \
               (SELECT COUNT(*) FROM mobile.mobile_tasks WHERE assignee = $1 \
                  AND created_at >= $4 AND created_at < $5) AS prev_tasks, \
               (SELECT COUNT(*) FROM mobile.scan_records WHERE operator = $1 \
                  AND scanned_at >= $2 AND scanned_at < $3) AS cur_scans, \
               (SELECT COUNT(*) FROM mobile.scan_records WHERE operator = $1 \
                  AND scanned_at >= $4 AND scanned_at < $5) AS prev_scans, \
               (SELECT COUNT(*) FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid \
                  AND created_at >= $2 AND created_at < $3) AS cur_patrols, \
               (SELECT COUNT(*) FROM mobile.patrol_records WHERE checked_by = ($1::text)::uuid \
                  AND created_at >= $4 AND created_at < $5) AS prev_patrols"
    ))
    .bind(&user_id)
    .bind(window.start)
    .bind(window.end)
    .bind(window.prev_start)
    .bind(window.prev_end())
    .fetch_one(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("KPI 统计查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };

    let cur_tasks = counts.try_get::<i64, _>("cur_tasks").unwrap_or(0);
    let prev_tasks = counts.try_get::<i64, _>("prev_tasks").unwrap_or(0);
    let cur_scans = counts.try_get::<i64, _>("cur_scans").unwrap_or(0);
    let prev_scans = counts.try_get::<i64, _>("prev_scans").unwrap_or(0);
    let cur_patrols = counts.try_get::<i64, _>("cur_patrols").unwrap_or(0);
    let prev_patrols = counts.try_get::<i64, _>("prev_patrols").unwrap_or(0);

    let (tasks_trend, tasks_delta) = kpi_trend(cur_tasks, prev_tasks);
    let (scans_trend, scans_delta) = kpi_trend(cur_scans, prev_scans);
    let (patrols_trend, patrols_delta) = kpi_trend(cur_patrols, prev_patrols);
    let prefix = period.label();

    let kpis = serde_json::json!({
        "tasks": { "value": cur_tasks, "previousValue": prev_tasks, "trend": tasks_trend, "trendValue": tasks_delta, "label": format!("{prefix}任务") },
        "scans": { "value": cur_scans, "previousValue": prev_scans, "trend": scans_trend, "trendValue": scans_delta, "label": format!("{prefix}扫码") },
        "patrols": { "value": cur_patrols, "previousValue": prev_patrols, "trend": patrols_trend, "trendValue": patrols_delta, "label": format!("{prefix}巡检") }
    });

    let __mobile_response = { (StatusCode::OK, ApiResponse::success(kpis, "获取KPI成功")) };
    let _ = scope.commit().await;
    __mobile_response
}

#[derive(Debug, Deserialize)]
pub struct ChartParams {
    /// 前端 camelCase 传参（`chartType`），同时兼容 snake_case。
    #[serde(rename = "chartType", alias = "chart_type")]
    pub chart_type: Option<String>,
    pub period: Option<String>,
}

/// 图表类型 → 真实数据源（都落在 mobile schema 内）。
/// `production` 在移动端没有数据源（生产数据在 MES），显式 400 而不是拿任务数冒充。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartKind {
    Tasks,
    Attendance,
    Inventory,
}

impl ChartKind {
    fn parse(raw: Option<&str>) -> Result<Self, String> {
        match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            "" | "tasks" | "task" => Ok(Self::Tasks),
            "attendance" => Ok(Self::Attendance),
            "inventory" => Ok(Self::Inventory),
            "production" => {
                Err("移动端暂无生产数据源（生产数据在 MES），请使用 MES 生产看板".to_string())
            }
            other => Err(format!(
                "chartType 只支持 tasks/attendance/inventory，收到 {other:?}"
            )),
        }
    }

    const fn dataset_label(self) -> &'static str {
        match self {
            Self::Tasks => "任务数",
            Self::Attendance => "出勤记录数",
            Self::Inventory => "扫码数",
        }
    }
}

/// 图表时间跨度：week=7 天（默认）、month=30 天、quarter=90 天。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartWindow {
    Week,
    Month,
    Quarter,
}

impl ChartWindow {
    fn parse(raw: Option<&str>) -> Result<Self, String> {
        match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            "" | "week" | "7d" => Ok(Self::Week),
            "month" | "30d" => Ok(Self::Month),
            "quarter" | "90d" => Ok(Self::Quarter),
            other => Err(format!(
                "period 只支持 week/month/quarter（或 7d/30d/90d），收到 {other:?}"
            )),
        }
    }

    const fn days(self) -> i64 {
        match self {
            Self::Week => 7,
            Self::Month => 30,
            Self::Quarter => 90,
        }
    }
}

/// 图表数据（前端 GET /dashboard/charts → 近 7 天任务趋势）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/charts",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_dashboard_charts(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<ChartParams>,
) -> impl IntoResponse {
    let kind = match ChartKind::parse(params.chart_type.as_deref()) {
        Ok(k) => k,
        Err(msg) => {
            return (StatusCode::BAD_REQUEST, ApiResponse::bad_request(&msg));
        }
    };
    let window = match ChartWindow::parse(params.period.as_deref()) {
        Ok(w) => w,
        Err(msg) => {
            return (StatusCode::BAD_REQUEST, ApiResponse::bad_request(&msg));
        }
    };

    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::server_error("数据库作用域创建失败"),
        );
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("数据库作用域创建失败"),
            );
        }
    };

    // 同上：日界按数据库会话时区，避免 UTC 与 Asia/Shanghai 错开 8 小时。
    let today: chrono::NaiveDate = match sqlx::query_scalar("SELECT CURRENT_DATE")
        .fetch_one(&mut scope)
        .await
    {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("CURRENT_DATE 查询失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询统计数据失败"),
            );
        }
    };
    let start = today - chrono::Duration::days(window.days() - 1);
    let end = today + chrono::Duration::days(1);

    // 边界宏只接受字符串字面量，故按类型分支写三条常量 SQL。
    let rows = match kind {
        ChartKind::Tasks => {
            sqlx::query(only_own_schema_query!(
                "mobile",
                "SELECT created_at::date AS d, COUNT(*) AS count FROM mobile.mobile_tasks \
                 WHERE created_at >= $1 AND created_at < $2 GROUP BY d ORDER BY d"
            ))
            .bind(start)
            .bind(end)
            .fetch_all(&mut scope)
            .await
        }
        ChartKind::Attendance => {
            sqlx::query(only_own_schema_query!(
                "mobile",
                "SELECT created_at::date AS d, COUNT(*) AS count FROM mobile.mobile_attendance \
                 WHERE created_at >= $1 AND created_at < $2 GROUP BY d ORDER BY d"
            ))
            .bind(start)
            .bind(end)
            .fetch_all(&mut scope)
            .await
        }
        ChartKind::Inventory => {
            sqlx::query(only_own_schema_query!(
                "mobile",
                "SELECT scanned_at::date AS d, COUNT(*) AS count FROM mobile.scan_records \
                 WHERE scanned_at >= $1 AND scanned_at < $2 GROUP BY d ORDER BY d"
            ))
            .bind(start)
            .bind(end)
            .fetch_all(&mut scope)
            .await
        }
    };

    let mut daily: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    match rows {
        Ok(rows) => {
            for r in rows {
                if let (Ok(d), Ok(c)) = (
                    r.try_get::<Option<chrono::NaiveDate>, _>("d"),
                    r.try_get::<Option<i64>, _>("count"),
                ) {
                    if let (Some(d), Some(c)) = (d, c) {
                        daily.insert(d.to_string(), c);
                    }
                }
            }
        }
        Err(e) => {
            tracing::error!("图表数据查询失败（{:?}）: {}", kind, e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::server_error("查询图表数据失败"),
            );
        }
    }

    let mut labels = Vec::with_capacity(usize::try_from(window.days()).unwrap_or(0));
    let mut data = Vec::with_capacity(labels.capacity());
    for i in (0..window.days()).rev() {
        let d = today - chrono::Duration::days(i);
        let key = d.to_string();
        labels.push(key.clone());
        data.push(daily.get(&key).copied().unwrap_or(0));
    }

    let __mobile_response = {
        let chart = serde_json::json!({
            "labels": labels,
            "datasets": [ { "label": kind.dataset_label(), "data": data } ]
        });
        (
            StatusCode::OK,
            ApiResponse::success(chart, "获取图表数据成功"),
        )
    };
    let _ = scope.commit().await;
    __mobile_response
}

/// 告警列表（前端 GET /dashboard/alerts → 空列表占位，告警需告警中心接入）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/alerts",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_dashboard_alerts() -> impl IntoResponse {
    (
        StatusCode::OK,
        ApiResponse::success(serde_json::json!([]), "获取告警列表成功"),
    )
}

/// 确认告警（前端 POST /dashboard/alerts/{id}/acknowledge → 占位兜底）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/dashboard/alerts/{id}/acknowledge",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn acknowledge_alert(
    State(auth_state): State<AuthState>,
    headers: HeaderMap,
    axum::extract::Path(_id): axum::extract::Path<String>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };
    (
        StatusCode::OK,
        ApiResponse::success((), "告警已确认（占位实现，待告警中心接入）"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- mobile_summary_stats ----

    #[test]
    fn test_mobile_summary_stats_empty() {
        let (min, max, avg, sum) = mobile_summary_stats(&[]);
        assert_eq!(min, 0.0);
        assert_eq!(max, 0.0);
        assert_eq!(avg, 0.0);
        assert_eq!(sum, 0.0);
    }

    #[test]
    fn test_mobile_summary_stats_single() {
        let (min, max, avg, sum) = mobile_summary_stats(&[5.0]);
        assert_eq!(min, 5.0);
        assert_eq!(max, 5.0);
        assert_eq!(avg, 5.0);
        assert_eq!(sum, 5.0);
    }

    #[test]
    fn test_mobile_summary_stats_multiple() {
        let (min, max, avg, sum) = mobile_summary_stats(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(min, 1.0);
        assert_eq!(max, 4.0);
        assert!((avg - 2.5).abs() < 1e-9);
        assert_eq!(sum, 10.0);
    }

    #[test]
    fn test_mobile_summary_stats_negative() {
        let (min, max, avg, sum) = mobile_summary_stats(&[-5.0, -1.0, -3.0]);
        assert_eq!(min, -5.0);
        assert_eq!(max, -1.0);
        assert!((avg - (-3.0)).abs() < 1e-9);
        assert_eq!(sum, -9.0);
    }

    #[test]
    fn test_mobile_summary_stats_with_zero() {
        let (min, max, avg, sum) = mobile_summary_stats(&[0.0, 0.0, 0.0]);
        assert_eq!(min, 0.0);
        assert_eq!(max, 0.0);
        assert_eq!(avg, 0.0);
        assert_eq!(sum, 0.0);
    }

    #[test]
    fn test_mobile_summary_stats_mixed_signs() {
        let (min, max, _, sum) = mobile_summary_stats(&[-10.0, 5.0, 0.0, 3.0]);
        assert_eq!(min, -10.0);
        assert_eq!(max, 5.0);
        assert!((sum - (-2.0)).abs() < 1e-9);
    }

    // ---- compute_completion_rate ----

    #[test]
    fn test_compute_completion_rate_zero_total() {
        assert_eq!(compute_completion_rate(5, 0), 0.0);
        assert_eq!(compute_completion_rate(5, -1), 0.0);
    }

    #[test]
    fn test_compute_completion_rate_full() {
        assert_eq!(compute_completion_rate(10, 10), 100.0);
    }

    #[test]
    fn test_compute_completion_rate_half() {
        assert_eq!(compute_completion_rate(5, 10), 50.0);
    }

    #[test]
    fn test_compute_completion_rate_exceeds_total_clamped() {
        // 完成数超过总数应被截断到 100%
        assert_eq!(compute_completion_rate(20, 10), 100.0);
    }

    #[test]
    fn test_compute_completion_rate_negative_completed() {
        // 负完成数应被截断到 0
        assert_eq!(compute_completion_rate(-5, 10), 0.0);
    }

    #[test]
    fn test_compute_completion_rate_none_completed() {
        assert_eq!(compute_completion_rate(0, 10), 0.0);
    }

    // ---- is_high_activity ----

    #[test]
    fn test_is_high_activity_above_threshold() {
        assert!(is_high_activity(10, 5));
        assert!(is_high_activity(5, 5));
    }

    #[test]
    fn test_is_high_activity_below_threshold() {
        assert!(!is_high_activity(4, 5));
        assert!(!is_high_activity(0, 5));
    }

    #[test]
    fn test_is_high_activity_zero_threshold() {
        assert!(!is_high_activity(100, 0));
        assert!(!is_high_activity(0, 0));
    }

    #[test]
    fn test_is_high_activity_negative_threshold() {
        assert!(!is_high_activity(100, -1));
    }

    // ---- classify_count_level ----

    #[test]
    fn test_classify_count_level_none() {
        assert_eq!(classify_count_level(0), "none");
        assert_eq!(classify_count_level(-5), "none");
    }

    #[test]
    fn test_classify_count_level_low() {
        assert_eq!(classify_count_level(1), "low");
        assert_eq!(classify_count_level(9), "low");
    }

    #[test]
    fn test_classify_count_level_medium() {
        assert_eq!(classify_count_level(10), "medium");
        assert_eq!(classify_count_level(49), "medium");
    }

    #[test]
    fn test_classify_count_level_high() {
        assert_eq!(classify_count_level(50), "high");
        assert_eq!(classify_count_level(99), "high");
    }

    #[test]
    fn test_classify_count_level_critical() {
        assert_eq!(classify_count_level(100), "critical");
        assert_eq!(classify_count_level(1000), "critical");
    }
}

/// 前端 `/dashboard/stats` 别名：GET（与 `/stats/dashboard` 同 handler）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/dashboard/stats",
    tag = "mobile",
    responses((status = 200, description = "OK")),
)]
pub async fn dashboard_stats_alias(
    State(auth_state): State<AuthState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
) -> impl IntoResponse {
    get_dashboard_stats(
        State(auth_state),
        Extension(txn_arc),
        State(db),
        headers,
        Extension(claims),
    )
    .await
}

#[cfg(test)]
mod chart_param_tests {
    use super::{ChartKind, ChartWindow};

    #[test]
    fn chart_kind_accepts_real_sources_only() {
        assert_eq!(ChartKind::parse(None), Ok(ChartKind::Tasks));
        assert_eq!(ChartKind::parse(Some("TASKS")), Ok(ChartKind::Tasks));
        assert_eq!(
            ChartKind::parse(Some("attendance")),
            Ok(ChartKind::Attendance)
        );
        assert_eq!(
            ChartKind::parse(Some("inventory")),
            Ok(ChartKind::Inventory)
        );
        assert!(ChartKind::parse(Some("production")).is_err());
        assert!(ChartKind::parse(Some("revenue")).is_err());
    }

    #[test]
    fn chart_window_maps_to_day_counts() {
        assert_eq!(ChartWindow::parse(None), Ok(ChartWindow::Week));
        assert_eq!(ChartWindow::parse(Some("7d")), Ok(ChartWindow::Week));
        assert_eq!(ChartWindow::parse(Some("month")), Ok(ChartWindow::Month));
        assert_eq!(ChartWindow::parse(Some("90d")), Ok(ChartWindow::Quarter));
        assert!(ChartWindow::parse(Some("year")).is_err());
        assert_eq!(ChartWindow::Week.days(), 7);
        assert_eq!(ChartWindow::Month.days(), 30);
        assert_eq!(ChartWindow::Quarter.days(), 90);
    }
}

#[cfg(test)]
mod kpi_window_tests {
    use super::{kpi_trend, KpiPeriod, KpiWindow};

    fn day(d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(2026, 12, d).unwrap_or_default()
    }

    #[test]
    fn period_parsing_is_strict_and_defaults_to_today() {
        assert_eq!(KpiPeriod::parse(None), Ok(KpiPeriod::Today));
        assert_eq!(KpiPeriod::parse(Some(" ")), Ok(KpiPeriod::Today));
        assert_eq!(KpiPeriod::parse(Some("WEEK")), Ok(KpiPeriod::Week));
        assert_eq!(KpiPeriod::parse(Some("month")), Ok(KpiPeriod::Month));
        assert_eq!(KpiPeriod::parse(Some("year")), Ok(KpiPeriod::Year));
        assert!(KpiPeriod::parse(Some("quarter")).is_err());
        assert!(KpiPeriod::parse(Some("7d")).is_err());
    }

    #[test]
    fn today_window_is_single_day_and_previous_is_yesterday() {
        let w = KpiWindow::for_period(KpiPeriod::Today, day(14));
        assert_eq!(w.start, day(14));
        assert_eq!(w.end, day(15));
        assert_eq!(w.prev_start, day(13));
        assert_eq!(w.prev_end(), day(14));
    }

    #[test]
    fn week_window_covers_7_days_and_previous_7_days() {
        let w = KpiWindow::for_period(KpiPeriod::Week, day(14));
        assert_eq!(w.start, day(8));
        assert_eq!(w.end, day(15));
        assert_eq!(w.prev_start, day(1));
        assert_eq!(w.prev_end(), day(8));
    }

    #[test]
    fn month_window_starts_at_first_day_of_month() {
        let w = KpiWindow::for_period(KpiPeriod::Month, day(14));
        assert_eq!(w.start, day(1));
        assert_eq!(w.end, day(15));
        // 12-01 往前推 14 天 = 11-17
        assert_eq!(
            w.prev_start,
            chrono::NaiveDate::from_ymd_opt(2026, 11, 17).unwrap_or_default()
        );
    }

    #[test]
    fn year_window_starts_at_jan_1() {
        let w = KpiWindow::for_period(KpiPeriod::Year, day(14));
        assert_eq!(
            w.start,
            chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or_default()
        );
        assert_eq!(w.end, day(15));
    }

    #[test]
    fn trend_handles_growth_decline_flat_and_zero_base() {
        assert_eq!(kpi_trend(12, 10), ("up", 20.0));
        assert_eq!(kpi_trend(8, 10), ("down", 20.0));
        assert_eq!(kpi_trend(10, 10), ("stable", 0.0));
        assert_eq!(kpi_trend(5, 0), ("up", 100.0));
        assert_eq!(kpi_trend(0, 0), ("stable", 0.0));
        assert_eq!(kpi_trend(3, 2), ("up", 50.0));
        // 33.3% 的舍入
        assert_eq!(kpi_trend(4, 3), ("up", 33.3));
    }
}
