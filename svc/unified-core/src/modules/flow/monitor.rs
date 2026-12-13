use crate::AppState;
use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_core::TopemsError;
use utoipa::ToSchema;
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::{BindTenantScope, TenantScope};
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_db::scope::ScopedTxn;

use super::instance::InstanceQueryParams;
use super::models::{ProcessLog, WorkflowInstance};

// ─── Query params ───────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = MonitorLogQueryParams)]
pub struct LogQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub level: Option<String>,
    pub action: Option<String>,
    pub workflow_id: Option<String>,
    pub instance_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = MonitorStatsQueryParams)]
pub struct StatsQueryParams {
    pub workflow_id: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub group_by: Option<String>,
}

/// 监控统计的时间/流程过滤窗口。
///
/// 这组参数在 spec 里一直声明着（`start_date` / `end_date` / `workflow_id`），但 handler
/// 之前全部写成 `Query(_params)`——前端传日期筛选，后端照旧返回全量。这里把它们收敛成
/// 一个可校验的值对象：解析失败明确 400，而不是悄悄忽略。
#[derive(Debug, Clone, Copy)]
struct MonitorWindow {
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
    workflow: Option<Uuid>,
}

impl MonitorWindow {
    fn parse(p: &StatsQueryParams) -> Result<Self, String> {
        fn ts(raw: Option<&str>, field: &str) -> Result<Option<DateTime<Utc>>, String> {
            let Some(v) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(None);
            };
            if let Ok(dt) = DateTime::parse_from_rfc3339(v) {
                return Ok(Some(dt.with_timezone(&Utc)));
            }
            if let Ok(d) = NaiveDate::parse_from_str(v, "%Y-%m-%d") {
                let naive = d
                    .and_hms_opt(0, 0, 0)
                    .ok_or_else(|| format!("{field} 无法解析为当日零点"))?;
                return Ok(Some(naive.and_utc()));
            }
            Err(format!("{field} 需为 YYYY-MM-DD 或 RFC3339 时间"))
        }

        let start = ts(p.start_date.as_deref(), "start_date")?;
        let end = ts(p.end_date.as_deref(), "end_date")?;
        if let (Some(s), Some(e)) = (start, end) {
            if s >= e {
                return Err("start_date 必须早于 end_date".to_string());
            }
        }
        let workflow = match p
            .workflow_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(v) => {
                Some(Uuid::parse_str(v).map_err(|_| "workflow_id 不是合法 UUID".to_string())?)
            }
        };
        Ok(Self {
            start,
            end,
            workflow,
        })
    }

    /// 窗口天数：给了起止就按实际跨度（至少 1 天），否则取调用方默认值。
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn window_days(&self, default_days: i64) -> f64 {
        match (self.start, self.end) {
            (Some(s), Some(e)) => ((e - s).num_seconds() as f64 / 86_400.0).max(1.0),
            _ => default_days as f64,
        }
    }
}

/// 未加表别名的窗口谓词（`$1`/`$2` 为起止时间，`$3` 为 workflow）。
///
/// 用宏而不是 `format!`：拼出来的 SQL 在编译期就是常量字面量，不需要
/// `AssertSqlSafe` 之类的运行时豁免，也不会给静态检查留下「动态 SQL」的开口。
macro_rules! window_filter {
    () => {
        "($1::timestamptz IS NULL OR created_at >= $1) \
         AND ($2::timestamptz IS NULL OR created_at < $2) \
         AND ($3::uuid IS NULL OR workflow_id = $3)"
    };
}

/// 同上，但列带 `i.` 别名（用于 `core_workflows LEFT JOIN instances`）。
macro_rules! instance_window_filter {
    () => {
        "($1::timestamptz IS NULL OR i.created_at >= $1) \
         AND ($2::timestamptz IS NULL OR i.created_at < $2) \
         AND ($3::uuid IS NULL OR i.workflow_id = $3)"
    };
}

// ─── Response models ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MonitorStatistics {
    pub total_instances: i64,
    pub running_instances: i64,
    pub completed_instances: i64,
    pub rejected_instances: i64,
    pub suspended_instances: i64,
    pub error_instances: i64,
    pub avg_duration_seconds: f64,
    pub completion_rate: f64,
    pub by_status: Vec<StatusCount>,
    pub by_workflow: Vec<WorkflowCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct StatusCount {
    pub status: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct WorkflowCount {
    pub workflow_id: String,
    pub workflow_name: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WorkflowAnalysis {
    pub workflow_id: String,
    pub workflow_name: String,
    pub total_instances: i64,
    pub completed_instances: i64,
    pub running_instances: i64,
    pub avg_duration_seconds: f64,
    pub completion_rate: f64,
    pub node_stats: Vec<NodeStat>,
    pub bottlenecks: Vec<Bottleneck>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct NodeStat {
    pub node_id: String,
    pub node_name: Option<String>,
    pub instance_count: i64,
    pub avg_duration_seconds: f64,
    pub error_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Bottleneck {
    pub node_id: String,
    pub node_name: Option<String>,
    pub avg_wait_seconds: f64,
    pub pending_count: i64,
    pub severity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EfficiencyAnalysis {
    pub total_instances: i64,
    pub avg_duration_seconds: f64,
    pub median_duration_seconds: f64,
    pub p95_duration_seconds: f64,
    pub completion_rate: f64,
    pub auto_approval_rate: f64,
    pub by_workflow: Vec<WorkflowEfficiency>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct WorkflowEfficiency {
    pub workflow_id: String,
    pub workflow_name: String,
    pub instance_count: i64,
    pub avg_duration_seconds: f64,
    pub completion_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct TrendData {
    pub date: NaiveDate,
    pub instances_started: i64,
    pub instances_completed: i64,
    pub avg_duration_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct UserWorkflowStat {
    pub user_id: String,
    pub user_name: Option<String>,
    pub initiated_count: i64,
    pub completed_count: i64,
    pub avg_duration_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct DepartmentWorkflowStat {
    pub department: String,
    pub instance_count: i64,
    pub avg_duration_seconds: f64,
    pub completion_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RealtimeStats {
    pub active_instances: i64,
    pub pending_tasks: i64,
    pub completed_today: i64,
    pub error_count: i64,
    pub avg_response_ms: f64,
    pub throughput_per_min: f64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MonitorDashboard {
    pub overview: MonitorStatistics,
    pub realtime: RealtimeStats,
    pub recent_instances: Vec<WorkflowInstance>,
    pub sla_summary: SlaSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PerformanceMetrics {
    pub total_instances: i64,
    pub avg_duration_seconds: f64,
    pub p50_duration_seconds: f64,
    pub p90_duration_seconds: f64,
    pub p99_duration_seconds: f64,
    pub throughput_per_day: f64,
    pub error_rate: f64,
    pub by_workflow: Vec<WorkflowPerformance>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct WorkflowPerformance {
    pub workflow_id: String,
    pub workflow_name: String,
    pub instance_count: i64,
    pub avg_duration_seconds: f64,
    pub error_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SlaSummary {
    pub total_instances: i64,
    pub sla_compliant: i64,
    pub sla_violated: i64,
    pub compliance_rate: f64,
    pub avg_overdue_minutes: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SlaCompliance {
    pub summary: SlaSummary,
    pub by_workflow: Vec<WorkflowSla>,
    pub by_status: Vec<StatusCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct WorkflowSla {
    pub workflow_id: String,
    pub workflow_name: String,
    pub total_instances: i64,
    pub compliant_count: i64,
    pub violated_count: i64,
    pub compliance_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkipNodeRequest {
    pub node_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForceActionRequest {
    pub reason: Option<String>,
}

// ─── Handlers: Instance lists by status ─────────────────────────────────────

/// GET /monitor/instances — delegate to list_instances
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/instances"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_monitor_instances(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    super::instance::list_instances(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Query(params),
    )
    .await
}

/// GET /monitor/instances/running
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/running",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/running"), (status = 500, description = "服务内部错误")),
)]
pub async fn running_instances(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    let mut params = params;
    params.status = Some("running".to_string());
    super::instance::list_instances(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Query(params),
    )
    .await
}

/// GET /monitor/instances/completed
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/completed",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/completed"), (status = 500, description = "服务内部错误")),
)]
pub async fn completed_instances(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    let mut params = params;
    params.status = Some("completed".to_string());
    super::instance::list_instances(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Query(params),
    )
    .await
}

/// GET /monitor/instances/rejected
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/rejected",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/rejected"), (status = 500, description = "服务内部错误")),
)]
pub async fn rejected_instances(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    let mut params = params;
    params.status = Some("rejected".to_string());
    super::instance::list_instances(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Query(params),
    )
    .await
}

/// GET /monitor/instances/suspended
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/suspended",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/instances/suspended"), (status = 500, description = "服务内部错误")),
)]
pub async fn suspended_instances(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InstanceQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowInstance>> {
    let mut params = params;
    params.status = Some("suspended".to_string());
    super::instance::list_instances(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Query(params),
    )
    .await
}

// ─── Handlers: Statistics ────────────────────────────────────────────────────

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// GET /monitor/statistics
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/statistics",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/statistics"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_monitor_statistics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<MonitorStatistics> {
    let window = match MonitorWindow::parse(&params) {
        Ok(w) => w,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };

    // 一次聚合代替 8 次 COUNT：同一窗口、同一口径，少 7 次往返，也不会出现
    // 「总量查成功、某个状态查失败就当 0」的偏差。查询失败即 5xx，不再静默归零。
    let sql = concat!(
        r#"SELECT
             COUNT(*) AS total,
             COUNT(*) FILTER (WHERE status IN ('running','pending')) AS running,
             COUNT(*) FILTER (WHERE status = 'completed') AS completed,
             COUNT(*) FILTER (WHERE status = 'rejected') AS rejected,
             COUNT(*) FILTER (WHERE status = 'suspended') AS suspended,
             COUNT(*) FILTER (WHERE status = 'error') AS error,
             COALESCE(AVG(EXTRACT(EPOCH FROM (completed_at - started_at))), 0)::float8 AS avg_duration
           FROM public.core_workflow_instances
           WHERE "#,
        window_filter!()
    );
    let (
        total_instances,
        running_instances,
        completed_instances,
        rejected_instances,
        suspended_instances,
        error_instances,
        avg_duration,
    ): (i64, i64, i64, i64, i64, i64, f64) = match sqlx::query_as(sql)
        .bind(window.start)
        .bind(window.end)
        .bind(window.workflow)
        .fetch_one(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("statistics 聚合查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("统计数据查询失败".to_string()));
        }
    };

    let by_status: Vec<StatusCount> = match sqlx::query_as(concat!(
        r#"SELECT status, COUNT(*) as count FROM public.core_workflow_instances
           WHERE "#,
        window_filter!(),
        r#" GROUP BY status ORDER BY count DESC"#
    ))
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("by_status 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("按状态统计查询失败".to_string()));
        }
    };

    // 窗口条件放在 JOIN 上：没有实例的流程仍以 0 出现（筛的是实例，不是流程目录）。
    let by_workflow: Vec<WorkflowCount> = match sqlx::query_as(
        r#"SELECT w.id::text as workflow_id, w.name as workflow_name, COUNT(i.id) as count
           FROM public.core_workflows w
           LEFT JOIN public.core_workflow_instances i
             ON i.workflow_id = w.id
            AND ($1::timestamptz IS NULL OR i.created_at >= $1)
            AND ($2::timestamptz IS NULL OR i.created_at < $2)
           WHERE ($3::uuid IS NULL OR w.id = $3)
           GROUP BY w.id, w.name ORDER BY count DESC LIMIT 20"#,
    )
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("by_workflow 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("按流程统计查询失败".to_string()));
        }
    };

    let completion_rate = if total_instances > 0 {
        (completed_instances as f64 / total_instances as f64) * 100.0
    } else {
        0.0
    };

    ApiResponse::success(
        MonitorStatistics {
            total_instances,
            running_instances,
            completed_instances,
            rejected_instances,
            suspended_instances,
            error_instances,
            avg_duration_seconds: avg_duration,
            completion_rate,
            by_status,
            by_workflow,
        },
        "查询成功",
    )
}

// ─── Handlers: Analysis ──────────────────────────────────────────────────────

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// GET /monitor/analysis/{workflow_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/analysis/{id}",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/analysis"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_workflow_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(workflow_id): Path<Uuid>,
) -> ApiResponse<WorkflowAnalysis> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let wf_name: Option<String> =
        sqlx::query_scalar("SELECT name FROM public.core_workflows WHERE id = $1")
            .bind(workflow_id)
            .fetch_one(&mut db_scope)
            .await
            .ok();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE workflow_id = $1",
    )
    .bind(workflow_id)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total", "工作流监控按 0 计");
        0
    });

    let completed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE workflow_id = $1 AND status = 'completed'",
    )
    .bind(workflow_id)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "completed", "工作流监控按 0 计");
        0
    });

    let running: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE workflow_id = $1 AND status IN ('running','pending')",
    )
    .bind(workflow_id)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "running", "工作流监控按 0 计");
        0
    });

    let avg_duration: f64 = sqlx::query_scalar(
        r#"SELECT COALESCE(AVG(EXTRACT(EPOCH FROM (completed_at - started_at))), 0)::float8
           FROM public.core_workflow_instances WHERE workflow_id = $1 AND completed_at IS NOT NULL"#,
    )
    .bind(workflow_id)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "avg_duration", "工作流监控按 0 计");
        0.0
    });

    let completion_rate = if total > 0 {
        (completed as f64 / total as f64) * 100.0
    } else {
        0.0
    };

    let node_stats: Vec<NodeStat> = sqlx::query_as(
        r#"SELECT t.node_id, NULL as node_name, COUNT(DISTINCT t.instance_id) as instance_count,
                  COALESCE(AVG(EXTRACT(EPOCH FROM (COALESCE(t.completed_at, NOW()) - t.created_at))), 0)::float8 as avg_duration_seconds,
                  COUNT(*) FILTER (WHERE t.status = 'error') as error_count
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           WHERE i.workflow_id = $1
           GROUP BY t.node_id ORDER BY instance_count DESC LIMIT 20"#,
    )
    .bind(workflow_id)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "node_stats", "工作流监控按空列表返回");
        Vec::new()
    });

    let bottlenecks: Vec<Bottleneck> = node_stats
        .iter()
        .filter(|n| n.avg_duration_seconds > 3600.0)
        .map(|n| Bottleneck {
            node_id: n.node_id.clone(),
            node_name: n.node_name.clone(),
            avg_wait_seconds: n.avg_duration_seconds,
            pending_count: n.instance_count,
            severity: if n.avg_duration_seconds > 86400.0 {
                "high".to_string()
            } else {
                "medium".to_string()
            },
        })
        .collect();

    ApiResponse::success(
        WorkflowAnalysis {
            workflow_id: workflow_id.to_string(),
            workflow_name: wf_name.unwrap_or_else(|| "未知流程".to_string()),
            total_instances: total,
            completed_instances: completed,
            running_instances: running,
            avg_duration_seconds: avg_duration,
            completion_rate,
            node_stats,
            bottlenecks,
        },
        "查询成功",
    )
}

/// GET /monitor/analysis/{workflow_id}/nodes
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/analysis/{id}/nodes",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/analysis/nodes"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_node_statistics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(workflow_id): Path<Uuid>,
) -> ApiResponse<Vec<NodeStat>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let nodes: Vec<NodeStat> = match sqlx::query_as(
        r#"SELECT t.node_id, NULL as node_name, COUNT(DISTINCT t.instance_id) as instance_count,
                  COALESCE(AVG(EXTRACT(EPOCH FROM (COALESCE(t.completed_at, NOW()) - t.created_at))), 0)::float8 as avg_duration_seconds,
                  COUNT(*) FILTER (WHERE t.status = 'error') as error_count
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           WHERE i.workflow_id = $1
           GROUP BY t.node_id ORDER BY instance_count DESC"#,
    )
    .bind(workflow_id)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("nodes 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "nodes 查询失败".to_string(),
            ));
        }
    };

    ApiResponse::success(nodes, "查询成功")
}

/// GET /monitor/analysis/{workflow_id}/bottlenecks
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/analysis/{id}/bottlenecks",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/analysis/bottleneck"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_bottleneck_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(workflow_id): Path<Uuid>,
) -> ApiResponse<Vec<Bottleneck>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let nodes: Vec<NodeStat> = match sqlx::query_as(
        r#"SELECT t.node_id, NULL as node_name, COUNT(DISTINCT t.instance_id) as instance_count,
                  COALESCE(AVG(EXTRACT(EPOCH FROM (COALESCE(t.completed_at, NOW()) - t.created_at))), 0)::float8 as avg_duration_seconds,
                  COUNT(*) FILTER (WHERE t.status = 'error') as error_count
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           WHERE i.workflow_id = $1
           GROUP BY t.node_id HAVING AVG(EXTRACT(EPOCH FROM (COALESCE(t.completed_at, NOW()) - t.created_at))) > 3600
           ORDER BY avg_duration_seconds DESC"#,
    )
    .bind(workflow_id)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("nodes 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "nodes 查询失败".to_string(),
            ));
        }
    };

    let bottlenecks: Vec<Bottleneck> = nodes
        .into_iter()
        .map(|n| Bottleneck {
            node_id: n.node_id,
            node_name: n.node_name,
            avg_wait_seconds: n.avg_duration_seconds,
            pending_count: n.instance_count,
            severity: if n.avg_duration_seconds > 86400.0 {
                "high".to_string()
            } else {
                "medium".to_string()
            },
        })
        .collect();

    ApiResponse::success(bottlenecks, "查询成功")
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// GET /monitor/analysis/efficiency
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/analysis/efficiency",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/analysis/efficiency"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_efficiency_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<EfficiencyAnalysis> {
    let window = match MonitorWindow::parse(&params) {
        Ok(w) => w,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };

    // 中位数与 P95 由 `percentile_cont` 真算。此前是 `avg * 0.8` / `avg * 2.5` 编出来的
    // 数——两条曲线只是平均值的缩放，任何一次「P95 超标」的告警都没有数据支撑。
    // `auto_approval_rate` 取「完成且全程没有生成过任务」的占比（真正的免人工处理）。
    let sql = concat!(
        r#"SELECT
             COUNT(*) AS total,
             COUNT(*) FILTER (WHERE completed_at IS NOT NULL) AS completed,
             COALESCE(AVG(EXTRACT(EPOCH FROM (completed_at - started_at))), 0)::float8 AS avg_duration,
             COALESCE(percentile_cont(0.5) WITHIN GROUP (
                 ORDER BY EXTRACT(EPOCH FROM (completed_at - started_at))
             ), 0)::float8 AS median_duration,
             COALESCE(percentile_cont(0.95) WITHIN GROUP (
                 ORDER BY EXTRACT(EPOCH FROM (completed_at - started_at))
             ), 0)::float8 AS p95_duration,
             COUNT(*) FILTER (
                 WHERE completed_at IS NOT NULL AND NOT EXISTS (
                     SELECT 1 FROM public.core_workflow_tasks t
                     WHERE t.instance_id = i.id AND t.deleted_at IS NULL
                 )
             ) AS auto_completed
           FROM public.core_workflow_instances i
           WHERE "#,
        window_filter!()
    );
    let (total, completed, avg_duration, median_duration, p95_duration, auto_completed): (
        i64,
        i64,
        f64,
        f64,
        f64,
        i64,
    ) = match sqlx::query_as(sql)
        .bind(window.start)
        .bind(window.end)
        .bind(window.workflow)
        .fetch_one(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("efficiency 聚合查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("效率统计查询失败".to_string()));
        }
    };

    let completion_rate = if total > 0 {
        (completed as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    let auto_approval_rate = if completed > 0 {
        (auto_completed as f64 / completed as f64) * 100.0
    } else {
        0.0
    };

    let by_workflow: Vec<WorkflowEfficiency> = match sqlx::query_as(
        r#"SELECT w.id::text as workflow_id, w.name as workflow_name,
                  COUNT(i.id) as instance_count,
                  COALESCE(AVG(EXTRACT(EPOCH FROM (i.completed_at - i.started_at))), 0)::float8 as avg_duration_seconds,
                  CASE WHEN COUNT(i.id) > 0
                       THEN ROUND((COUNT(*) FILTER (WHERE i.status = 'completed')::numeric / COUNT(i.id)::numeric) * 100, 2)
                       ELSE 0 END as completion_rate
           FROM public.core_workflows w
           LEFT JOIN public.core_workflow_instances i
             ON i.workflow_id = w.id
            AND ($1::timestamptz IS NULL OR i.created_at >= $1)
            AND ($2::timestamptz IS NULL OR i.created_at < $2)
           WHERE ($3::uuid IS NULL OR w.id = $3)
           GROUP BY w.id, w.name ORDER BY instance_count DESC LIMIT 20"#,
    )
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("efficiency by_workflow 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("效率统计查询失败".to_string()));
        }
    };

    ApiResponse::success(
        EfficiencyAnalysis {
            total_instances: total,
            avg_duration_seconds: avg_duration,
            median_duration_seconds: median_duration,
            p95_duration_seconds: p95_duration,
            completion_rate,
            auto_approval_rate,
            by_workflow,
        },
        "查询成功",
    )
}

/// GET /monitor/analysis/trend
/// GET /monitor/analysis/trend（B 套路径，复用 [`get_trend_data`]；A 套 `/monitor/trends`）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/analysis/trend",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/analysis/trend"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_trend_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<Vec<TrendData>> {
    get_trend_data(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/trends",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/trends"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_trend_data(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<Vec<TrendData>> {
    let window = match MonitorWindow::parse(&params) {
        Ok(w) => w,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };

    // 日期轴跟随入参：给了 start/end 就按窗口铺天；没给仍是最近 30 天（保持旧默认）。
    // 此前窗口写死 30 天，前端换日期段后曲线一动不动。
    let trends: Vec<TrendData> = match sqlx::query_as(
        r#"SELECT d.date as date,
                  COALESCE(s.count, 0) as instances_started,
                  COALESCE(c.count, 0) as instances_completed,
                  COALESCE(c.avg_dur, 0)::float8 as avg_duration_seconds
           FROM (
               SELECT generate_series(
                   date_trunc('day', COALESCE($1::timestamptz, CURRENT_DATE - INTERVAL '29 days')),
                   date_trunc('day', COALESCE($2::timestamptz, CURRENT_DATE)),
                   INTERVAL '1 day')::date as date
           ) d
           LEFT JOIN (
               SELECT started_at::date as dt, COUNT(*) as count
               FROM public.core_workflow_instances
               WHERE started_at IS NOT NULL
                 AND ($1::timestamptz IS NULL OR started_at >= $1)
                 AND ($2::timestamptz IS NULL OR started_at < $2)
                 AND ($3::uuid IS NULL OR workflow_id = $3)
               GROUP BY started_at::date
           ) s ON s.dt = d.date
           LEFT JOIN (
               SELECT completed_at::date as dt, COUNT(*) as count,
                      AVG(EXTRACT(EPOCH FROM (completed_at - started_at))) as avg_dur
               FROM public.core_workflow_instances
               WHERE completed_at IS NOT NULL
                 AND ($1::timestamptz IS NULL OR completed_at >= $1)
                 AND ($2::timestamptz IS NULL OR completed_at < $2)
                 AND ($3::uuid IS NULL OR workflow_id = $3)
               GROUP BY completed_at::date
           ) c ON c.dt = d.date
           ORDER BY d.date"#,
    )
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("trends 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("趋势数据查询失败".to_string()));
        }
    };

    ApiResponse::success(trends, "查询成功")
}

/// GET /monitor/analysis/users
/// GET /monitor/analysis/users（B 套路径，复用 [`get_user_stats`]；A 套 `/monitor/users`）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/analysis/users",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/analysis/users"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_user_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<Vec<UserWorkflowStat>> {
    get_user_stats(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/users",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/users"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_user_stats(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<Vec<UserWorkflowStat>> {
    let window = match MonitorWindow::parse(&params) {
        Ok(w) => w,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    // `initiator_id IS NOT NULL`：没有发起人的历史行会聚成一个 user_id 为 null 的桶，
    // 前端拿它渲染就是一行空白用户。
    let stats: Vec<UserWorkflowStat> = match sqlx::query_as(
        r#"SELECT i.initiator_id::text as user_id, NULL as user_name,
                  COUNT(*) as initiated_count,
                  COUNT(*) FILTER (WHERE i.status = 'completed') as completed_count,
                  COALESCE(AVG(EXTRACT(EPOCH FROM (i.completed_at - i.started_at))), 0)::float8 as avg_duration_seconds
           FROM public.core_workflow_instances i
           WHERE i.initiator_id IS NOT NULL
             AND ($1::timestamptz IS NULL OR i.created_at >= $1)
             AND ($2::timestamptz IS NULL OR i.created_at < $2)
             AND ($3::uuid IS NULL OR i.workflow_id = $3)
           GROUP BY i.initiator_id ORDER BY initiated_count DESC LIMIT 20"#,
    )
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("user stats 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("用户统计查询失败".to_string()));
        }
    };

    ApiResponse::success(stats, "查询成功")
}

/// GET /monitor/analysis/departments
/// GET /monitor/analysis/departments（B 套路径，复用 [`get_department_stats`]；A 套 `/monitor/departments`）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/analysis/departments",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/analysis/departments"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_department_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<Vec<DepartmentWorkflowStat>> {
    get_department_stats(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/departments",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/departments"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_department_stats(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<Vec<DepartmentWorkflowStat>> {
    let window = match MonitorWindow::parse(&params) {
        Ok(w) => w,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    // 实例表没有部门列，按流程维度聚合（字段名沿用 department，语义见本注释与 spec 说明）。
    let stats: Vec<DepartmentWorkflowStat> = match sqlx::query_as(
        r#"SELECT w.name as department,
                  COUNT(i.id) as instance_count,
                  COALESCE(AVG(EXTRACT(EPOCH FROM (i.completed_at - i.started_at))), 0)::float8 as avg_duration_seconds,
                  CASE WHEN COUNT(i.id) > 0
                       THEN ROUND((COUNT(*) FILTER (WHERE i.status = 'completed')::numeric / COUNT(i.id)::numeric) * 100, 2)
                       ELSE 0 END as completion_rate
           FROM public.core_workflows w
           LEFT JOIN public.core_workflow_instances i
             ON i.workflow_id = w.id
            AND ($1::timestamptz IS NULL OR i.created_at >= $1)
            AND ($2::timestamptz IS NULL OR i.created_at < $2)
           WHERE ($3::uuid IS NULL OR w.id = $3)
           GROUP BY w.name ORDER BY instance_count DESC LIMIT 20"#,
    )
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("department stats 查询失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "部门统计查询失败".to_string(),
            ));
        }
    };

    ApiResponse::success(stats, "查询成功")
}

// ─── Handlers: Logs ──────────────────────────────────────────────────────────

/// GET /monitor/logs — query from public.core_workflow_tasks as process log proxy
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/logs",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/logs"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_logs(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<LogQueryParams>,
) -> ApiResponse<PaginatedResponse<ProcessLog>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.list_logs",
        "core_workflow_tasks",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks t WHERE {}",
        scope.sql_predicate("t.tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total", "工作流监控按 0 计");
        0
    });

    let items: Vec<ProcessLog> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT t.id, t.tenant_id as tenant_id,
                  t.instance_id as workflow_instance_id,
                  i.workflow_id, w.name as workflow_name,
                  t.node_id, NULL as node_name,
                  t.status as action, 'task' as action_type,
                  t.assignee_id as actor_id, NULL as actor_name,
                  t.comment, NULL as data,
                  NULL as duration, t.created_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           JOIN public.core_workflows w ON w.id = i.workflow_id
           WHERE {}
           ORDER BY t.created_at DESC LIMIT $1 OFFSET $2"#,
        scope.sql_predicate("t.tenant_id", "$3")
    )))
    .bind(page_size)
    .bind(offset)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "items", "工作流监控按空列表返回");
        Vec::new()
    });

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

/// GET /monitor/logs/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/logs/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/core/flow/monitor/logs/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_log(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ProcessLog> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_log",
        "core_workflow_tasks",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let log: Result<ProcessLog, _> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT t.id, t.tenant_id as tenant_id,
                  t.instance_id as workflow_instance_id,
                  i.workflow_id, w.name as workflow_name,
                  t.node_id, NULL as node_name,
                  t.status as action, 'task' as action_type,
                  t.assignee_id as actor_id, NULL as actor_name,
                  t.comment, NULL as data,
                  NULL as duration, t.created_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           JOIN public.core_workflows w ON w.id = i.workflow_id
           WHERE t.id = $1 AND {}"#,
        scope.sql_predicate("t.tenant_id", "$2")
    )))
    .bind(id)
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await;

    match log {
        Ok(v) => ApiResponse::success(v, "查询成功"),
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                ApiResponse::from(TopemsError::ResourceNotFound("日志不存在".to_string()))
            } else {
                tracing::error!("查询流程日志失败: {}", e);
                ApiResponse::from(TopemsError::Internal("查询流程日志失败".to_string()))
            }
        }
    }
}

/// GET /monitor/logs/instance/{instance_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/logs/instance/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/core/flow/monitor/logs/instance/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_logs_by_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(instance_id): Path<Uuid>,
    Query(params): Query<LogQueryParams>,
) -> ApiResponse<PaginatedResponse<ProcessLog>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_logs_by_instance",
        "core_workflow_tasks",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks t WHERE t.instance_id = $1 AND {}",
        scope.sql_predicate("t.tenant_id", "$2")
    )))
    .bind(instance_id)
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total", "工作流监控按 0 计");
        0
    });

    let items: Vec<ProcessLog> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT t.id, t.tenant_id as tenant_id,
                  t.instance_id as workflow_instance_id,
                  i.workflow_id, w.name as workflow_name,
                  t.node_id, NULL as node_name,
                  t.status as action, 'task' as action_type,
                  t.assignee_id as actor_id, NULL as actor_name,
                  t.comment, NULL as data,
                  NULL as duration, t.created_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           JOIN public.core_workflows w ON w.id = i.workflow_id
           WHERE t.instance_id = $1 AND {}
           ORDER BY t.created_at DESC LIMIT $2 OFFSET $3"#,
        scope.sql_predicate("t.tenant_id", "$4")
    )))
    .bind(instance_id)
    .bind(page_size)
    .bind(offset)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "items", "工作流监控按空列表返回");
        Vec::new()
    });

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

/// GET /monitor/logs/workflow/{workflow_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/logs/workflow/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/core/flow/monitor/logs/workflow/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_logs_by_workflow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workflow_id): Path<Uuid>,
    Query(params): Query<LogQueryParams>,
) -> ApiResponse<PaginatedResponse<ProcessLog>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_logs_by_workflow",
        "core_workflow_tasks",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"SELECT COUNT(*) FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           WHERE i.workflow_id = $1 AND {}"#,
        scope.sql_predicate("t.tenant_id", "$2")
    )))
    .bind(workflow_id)
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total", "工作流监控按 0 计");
        0
    });

    let items: Vec<ProcessLog> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT t.id, t.tenant_id as tenant_id,
                  t.instance_id as workflow_instance_id,
                  i.workflow_id, w.name as workflow_name,
                  t.node_id, NULL as node_name,
                  t.status as action, 'task' as action_type,
                  t.assignee_id as actor_id, NULL as actor_name,
                  t.comment, NULL as data,
                  NULL as duration, t.created_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           JOIN public.core_workflows w ON w.id = i.workflow_id
           WHERE i.workflow_id = $1 AND {}
           ORDER BY t.created_at DESC LIMIT $2 OFFSET $3"#,
        scope.sql_predicate("t.tenant_id", "$4")
    )))
    .bind(workflow_id)
    .bind(page_size)
    .bind(offset)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "items", "工作流监控按空列表返回");
        Vec::new()
    });

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

/// GET /monitor/logs/node/{workflow_id}/{node_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/logs/node/{workflow_id}/{node_id}",
    tag = "Auto-Backfill",
    params(
        ("workflow_id" = Uuid, Path, description = "工作流 ID"),
        ("node_id" = String, Path, description = "节点 ID"),
    ),
    responses((status = 200, description = "get /api/core/flow/monitor/logs/node/{workflow_id}/{node_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_logs_by_node(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((workflow_id, node_id)): Path<(Uuid, String)>,
    Query(params): Query<LogQueryParams>,
) -> ApiResponse<PaginatedResponse<ProcessLog>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_logs_by_node",
        "core_workflow_tasks",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"SELECT COUNT(*) FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           WHERE i.workflow_id = $1 AND t.node_id = $2 AND {}"#,
        scope.sql_predicate("t.tenant_id", "$3")
    )))
    .bind(workflow_id)
    .bind(&node_id)
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total", "工作流监控按 0 计");
        0
    });

    let items: Vec<ProcessLog> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT t.id, t.tenant_id as tenant_id,
                  t.instance_id as workflow_instance_id,
                  i.workflow_id, w.name as workflow_name,
                  t.node_id, NULL as node_name,
                  t.status as action, 'task' as action_type,
                  t.assignee_id as actor_id, NULL as actor_name,
                  t.comment, NULL as data,
                  NULL as duration, t.created_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           JOIN public.core_workflows w ON w.id = i.workflow_id
           WHERE i.workflow_id = $1 AND t.node_id = $2 AND {}
           ORDER BY t.created_at DESC LIMIT $3 OFFSET $4"#,
        scope.sql_predicate("t.tenant_id", "$5")
    )))
    .bind(workflow_id)
    .bind(&node_id)
    .bind(page_size)
    .bind(offset)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "items", "工作流监控按空列表返回");
        Vec::new()
    });

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

/// GET /monitor/logs/user/{user_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/logs/user/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/core/flow/monitor/logs/user/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_logs_by_user(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(user_id): Path<Uuid>,
    Query(params): Query<LogQueryParams>,
) -> ApiResponse<PaginatedResponse<ProcessLog>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_logs_by_user",
        "core_workflow_tasks",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks t WHERE t.assignee_id = $1 AND {}",
        scope.sql_predicate("t.tenant_id", "$2")
    )))
    .bind(user_id)
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total", "工作流监控按 0 计");
        0
    });

    let items: Vec<ProcessLog> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT t.id, t.tenant_id as tenant_id,
                  t.instance_id as workflow_instance_id,
                  i.workflow_id, w.name as workflow_name,
                  t.node_id, NULL as node_name,
                  t.status as action, 'task' as action_type,
                  t.assignee_id as actor_id, NULL as actor_name,
                  t.comment, NULL as data,
                  NULL as duration, t.created_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON i.id = t.instance_id
           JOIN public.core_workflows w ON w.id = i.workflow_id
           WHERE t.assignee_id = $1 AND {}
           ORDER BY t.created_at DESC LIMIT $2 OFFSET $3"#,
        scope.sql_predicate("t.tenant_id", "$4")
    )))
    .bind(user_id)
    .bind(page_size)
    .bind(offset)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "items", "工作流监控按空列表返回");
        Vec::new()
    });

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

// ─── Handlers: Realtime / Dashboard / Performance / SLA ─────────────────────

/// GET /monitor/realtime
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/realtime",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/realtime"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_realtime_stats(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<RealtimeStats> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_realtime_stats",
        "core_workflow_instances",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let active: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE status IN ('running','pending') AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "active", "工作流监控按 0 计");
        0
    });

    let pending_tasks: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks WHERE status = 'pending' AND completed_at IS NULL AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "pending_tasks", "工作流监控按 0 计");
        0
    });

    let completed_today: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE completed_at >= CURRENT_DATE AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "completed_today", "工作流监控按 0 计");
        0
    });

    let error_count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE status = 'error' AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "error_count", "工作流监控按 0 计");
        0
    });

    ApiResponse::success(
        RealtimeStats {
            active_instances: active,
            pending_tasks,
            completed_today,
            error_count,
            avg_response_ms: 0.0,
            throughput_per_min: 0.0,
            updated_at: Utc::now(),
        },
        "查询成功",
    )
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// GET /monitor/dashboard
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/dashboard",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/dashboard"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_dashboard_data(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<MonitorDashboard> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_dashboard_data",
        "core_workflow_instances",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    // Reuse statistics logic inline
    let total_instances: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total_instances", "工作流监控按 0 计");
        0
    });
    let running: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE status IN ('running','pending') AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "running", "工作流监控按 0 计");
        0
    });
    let completed: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE status = 'completed' AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "completed", "工作流监控按 0 计");
        0
    });
    let rejected: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE status = 'rejected' AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "rejected", "工作流监控按 0 计");
        0
    });
    let suspended: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE status = 'suspended' AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "suspended", "工作流监控按 0 计");
        0
    });
    let error: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE status = 'error' AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "error", "工作流监控按 0 计");
        0
    });

    let avg_duration: f64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"SELECT COALESCE(AVG(EXTRACT(EPOCH FROM (completed_at - started_at))), 0)::float8
           FROM public.core_workflow_instances WHERE completed_at IS NOT NULL AND {}"#,
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "avg_duration", "工作流监控按 0 计");
        0.0
    });

    let completion_rate = if total_instances > 0 {
        (completed as f64 / total_instances as f64) * 100.0
    } else {
        0.0
    };

    let by_status: Vec<StatusCount> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT status, COUNT(*) as count FROM public.core_workflow_instances WHERE {} GROUP BY status ORDER BY count DESC",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "by_status", "工作流监控按空列表返回");
        Vec::new()
    });

    let by_workflow: Vec<WorkflowCount> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT w.id::text as workflow_id, w.name as workflow_name, COUNT(i.id) as count
           FROM public.core_workflows w
           LEFT JOIN public.core_workflow_instances i ON i.workflow_id = w.id AND {instance_pred}
           WHERE {workflow_pred}
           GROUP BY w.id, w.name ORDER BY count DESC LIMIT 10"#,
        instance_pred = scope.sql_predicate("i.tenant_id", "$1"),
        workflow_pred = scope.sql_predicate("w.tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "by_workflow", "工作流监控按空列表返回");
        Vec::new()
    });

    let recent: Vec<WorkflowInstance> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT id, tenant_id,
                  workflow_id, title, initiator_id, current_node_id, status, variables,
                  started_at, completed_at, created_at, updated_at
           FROM public.core_workflow_instances WHERE {}
           ORDER BY created_at DESC LIMIT 10"#,
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "recent", "工作流监控按空列表返回");
        Vec::new()
    });

    let pending_tasks: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_tasks WHERE status = 'pending' AND completed_at IS NULL AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "pending_tasks", "工作流监控按 0 计");
        0
    });

    let completed_today: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE completed_at >= CURRENT_DATE AND {}",
        scope.sql_predicate("tenant_id", "$1")
    )))
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "completed_today", "工作流监控按 0 计");
        0
    });

    ApiResponse::success(
        MonitorDashboard {
            overview: MonitorStatistics {
                total_instances,
                running_instances: running,
                completed_instances: completed,
                rejected_instances: rejected,
                suspended_instances: suspended,
                error_instances: error,
                avg_duration_seconds: avg_duration,
                completion_rate,
                by_status,
                by_workflow,
            },
            realtime: RealtimeStats {
                active_instances: running,
                pending_tasks,
                completed_today,
                error_count: error,
                avg_response_ms: 0.0,
                throughput_per_min: 0.0,
                updated_at: Utc::now(),
            },
            recent_instances: recent,
            sla_summary: SlaSummary {
                total_instances,
                sla_compliant: completed,
                sla_violated: error + rejected,
                compliance_rate: completion_rate,
                avg_overdue_minutes: 0.0,
            },
        },
        "查询成功",
    )
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// GET /monitor/performance
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/performance",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/performance"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_performance_metrics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<PerformanceMetrics> {
    let window = match MonitorWindow::parse(&params) {
        Ok(w) => w,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_performance_metrics",
        "core_workflow_instances",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    // 窗口参数占 $1..$3，租户谓词顺延到 $4：`bind_tenant_scope` 只在租户通道追加一个
    // 末位参数，系统通道走 GUC 谓词不占位，两种通道的编号都不会错位。
    let win = window_filter!();
    let tenant_pred = scope.sql_predicate("tenant_id", "$4");

    // 分位数用 percentile_cont 实算：此前 p50/p90/p99 = avg * 0.8 / 1.8 / 3.0，
    // 三条线只是平均值的缩放，没有任何分布信息。
    let summary_sql = format!(
        r#"SELECT
             COUNT(*) AS total,
             COALESCE(AVG(EXTRACT(EPOCH FROM (completed_at - started_at))), 0)::float8 AS avg_dur,
             COALESCE(percentile_cont(0.5) WITHIN GROUP (
                 ORDER BY EXTRACT(EPOCH FROM (completed_at - started_at))
             ), 0)::float8 AS p50,
             COALESCE(percentile_cont(0.9) WITHIN GROUP (
                 ORDER BY EXTRACT(EPOCH FROM (completed_at - started_at))
             ), 0)::float8 AS p90,
             COALESCE(percentile_cont(0.99) WITHIN GROUP (
                 ORDER BY EXTRACT(EPOCH FROM (completed_at - started_at))
             ), 0)::float8 AS p99,
             COUNT(*) FILTER (WHERE status = 'error') AS errors
           FROM public.core_workflow_instances
           WHERE completed_at IS NOT NULL AND {win} AND {tenant_pred}"#,
    );
    let (total, avg_duration, p50, p90, p99, error_count): (i64, f64, f64, f64, f64, i64) =
        match sqlx::query_as(sqlx::AssertSqlSafe(summary_sql))
            .bind(window.start)
            .bind(window.end)
            .bind(window.workflow)
            .bind_tenant_scope(&scope)
            .fetch_one(&mut db_scope)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "performance metrics 聚合查询失败");
                return ApiResponse::from(TopemsError::Internal("性能指标查询失败".to_string()));
            }
        };

    let total_all: i64 = match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM public.core_workflow_instances WHERE {win} AND {tenant_pred}"
    )))
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "performance metrics 总量查询失败");
            return ApiResponse::from(TopemsError::Internal("性能指标查询失败".to_string()));
        }
    };

    let by_workflow: Vec<WorkflowPerformance> = match sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT w.id::text as workflow_id, w.name as workflow_name,
                  COUNT(i.id) as instance_count,
                  COALESCE(AVG(EXTRACT(EPOCH FROM (i.completed_at - i.started_at))), 0)::float8 as avg_duration_seconds,
                  CASE WHEN COUNT(i.id) > 0
                       THEN ROUND((COUNT(*) FILTER (WHERE i.status = 'error')::numeric / COUNT(i.id)::numeric) * 100, 2)
                       ELSE 0 END as error_rate
           FROM public.core_workflows w
           LEFT JOIN public.core_workflow_instances i
             ON i.workflow_id = w.id
            AND ({win_inst})
           WHERE {workflow_pred}
           GROUP BY w.id, w.name ORDER BY instance_count DESC LIMIT 20"#,
        win_inst = instance_window_filter!(),
        workflow_pred = scope.sql_predicate("w.tenant_id", "$4"),
    )))
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "performance metrics by_workflow 查询失败");
            return ApiResponse::from(TopemsError::Internal("性能指标查询失败".to_string()));
        }
    };

    let error_rate = if total_all > 0 {
        (error_count as f64 / total_all as f64) * 100.0
    } else {
        0.0
    };
    // 吞吐按窗口天数算；未指定窗口时沿用旧默认的 30 天，不再写死 `total / 30`。
    let days = window.window_days(30);
    let throughput_per_day = total as f64 / days;

    ApiResponse::success(
        PerformanceMetrics {
            total_instances: total,
            avg_duration_seconds: avg_duration,
            p50_duration_seconds: p50,
            p90_duration_seconds: p90,
            p99_duration_seconds: p99,
            throughput_per_day,
            error_rate,
            by_workflow,
        },
        "查询成功",
    )
}

/// GET /monitor/sla-compliance（B 套路径，复用 [`get_sla_compliance`]；A 套 `/monitor/sla`）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/sla-compliance",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/sla-compliance"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_sla_compliance_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<SlaCompliance> {
    get_sla_compliance(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(params),
    )
    .await
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// GET /monitor/sla-compliance
#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/sla",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/core/flow/monitor/sla"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_sla_compliance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResponse<SlaCompliance> {
    let window = match MonitorWindow::parse(&params) {
        Ok(w) => w,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化监控事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "初始化监控事务作用域失败".to_string(),
            ));
        }
    };
    let scope = match TenantScope::from_claims(
        &claims,
        "unified-core.flow.monitor.get_sla_compliance",
        "core_workflow_instances",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };

    let win = window_filter!();
    let tenant_pred = scope.sql_predicate("tenant_id", "$4");

    // 一次聚合代替 4 次 COUNT；失败即 5xx，不再「按 0 计」。
    let summary_sql = format!(
        r#"SELECT
             COUNT(*) AS total,
             COUNT(*) FILTER (WHERE status = 'completed') AS completed,
             COUNT(*) FILTER (WHERE status = 'error') AS errors,
             COUNT(*) FILTER (WHERE status = 'rejected') AS rejected
           FROM public.core_workflow_instances
           WHERE {win} AND {tenant_pred}"#,
    );
    let (total, completed, error, rejected): (i64, i64, i64, i64) =
        match sqlx::query_as(sqlx::AssertSqlSafe(summary_sql))
            .bind(window.start)
            .bind(window.end)
            .bind(window.workflow)
            .bind_tenant_scope(&scope)
            .fetch_one(&mut db_scope)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "sla 汇总查询失败");
                return ApiResponse::from(TopemsError::Internal("SLA 统计查询失败".to_string()));
            }
        };

    let compliance_rate = if total > 0 {
        (completed as f64 / total as f64) * 100.0
    } else {
        0.0
    };

    // 平均超时分钟：完成时间晚于截止时间的任务，超过部分取平均（窗口按任务创建时间）。
    let avg_overdue_minutes: f64 = match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"SELECT COALESCE(AVG(EXTRACT(EPOCH FROM (completed_at - due_time)) / 60), 0)::float8
           FROM public.core_workflow_tasks
           WHERE completed_at IS NOT NULL AND due_time IS NOT NULL
             AND completed_at > due_time
             AND ($1::timestamptz IS NULL OR created_at >= $1)
             AND ($2::timestamptz IS NULL OR created_at < $2)
             AND {tenant_pred}"#,
    )))
    .bind(window.start)
    .bind(window.end)
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "sla 超时统计查询失败");
            return ApiResponse::from(TopemsError::Internal("SLA 统计查询失败".to_string()));
        }
    };

    let by_workflow: Vec<WorkflowSla> = match sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"SELECT w.id::text as workflow_id, w.name as workflow_name,
                  COUNT(i.id) as total_instances,
                  COUNT(*) FILTER (WHERE i.status = 'completed') as compliant_count,
                  COUNT(*) FILTER (WHERE i.status IN ('error','rejected')) as violated_count,
                  CASE WHEN COUNT(i.id) > 0
                       THEN ROUND((COUNT(*) FILTER (WHERE i.status = 'completed')::numeric / COUNT(i.id)::numeric) * 100, 2)
                       ELSE 0 END as compliance_rate
           FROM public.core_workflows w
           LEFT JOIN public.core_workflow_instances i
             ON i.workflow_id = w.id
            AND ({win_inst})
           WHERE {workflow_pred}
           GROUP BY w.id, w.name ORDER BY total_instances DESC LIMIT 20"#,
        win_inst = instance_window_filter!(),
        workflow_pred = scope.sql_predicate("w.tenant_id", "$4"),
    )))
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "sla by_workflow 查询失败");
            return ApiResponse::from(TopemsError::Internal("SLA 统计查询失败".to_string()));
        }
    };

    let by_status: Vec<StatusCount> = match sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT status, COUNT(*) as count FROM public.core_workflow_instances
          WHERE {win} AND {tenant_pred} GROUP BY status ORDER BY count DESC"
    )))
    .bind(window.start)
    .bind(window.end)
    .bind(window.workflow)
    .bind_tenant_scope(&scope)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "sla by_status 查询失败");
            return ApiResponse::from(TopemsError::Internal("SLA 统计查询失败".to_string()));
        }
    };

    ApiResponse::success(
        SlaCompliance {
            summary: SlaSummary {
                total_instances: total,
                sla_compliant: completed,
                sla_violated: error + rejected,
                compliance_rate,
                avg_overdue_minutes,
            },
            by_workflow,
            by_status,
        },
        "查询成功",
    )
}

// ─── Handlers: Instance actions (skip / force-complete / force-terminate) ───

/// 强制干预流程必须留痕：与实例更新同事务写入 public.audit_logs。
async fn insert_force_audit(
    tx: &mut ScopedTxn<'_>,
    tenant: Uuid,
    claims: &Claims,
    action: &str,
    instance: &WorkflowInstance,
    request_details: serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"INSERT INTO public.audit_logs
               (tenant_id, user_id, user_name, action, entity_type, entity_id,
                request_details, response_details, status)
           VALUES ($1, $2, $3, $4, 'workflow_instance', $5, $6, $7, 'success')"#,
    )
    .bind(tenant)
    .bind(claims.user_id().ok())
    .bind(&claims.username)
    .bind(action)
    .bind(instance.id)
    .bind(request_details)
    .bind(serde_json::json!({
        "status": instance.status,
        "current_node_id": instance.current_node_id,
    }))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// POST /monitor/instances/{id}/skip
#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/monitor/instances/{id}/skip",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/core/flow/monitor/instances/{id}/skip"), (status = 500, description = "服务内部错误")),
)]
pub async fn skip_node(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<SkipNodeRequest>,
) -> ApiResponse<WorkflowInstance> {
    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };
    let Some(tenant) = tenant_scope.tenant_id() else {
        return ApiResponse::bad_request("缺少租户上下文");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化跳过节点事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("跳过节点失败".to_string()));
        }
    };

    let instance = sqlx::query_as::<_, WorkflowInstance>(
        r#"UPDATE public.core_workflow_instances
           SET current_node_id = CASE WHEN current_node_id = $2 THEN NULL ELSE current_node_id END,
               updated_at = NOW()
           WHERE id = $1 AND tenant_id = $3::uuid
           RETURNING id, tenant_id,
                     workflow_id, title, initiator_id, current_node_id, status, variables,
                     started_at, completed_at, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&payload.node_id)
    .bind(tenant)
    .fetch_one(&mut db_scope)
    .await;

    match instance {
        Ok(v) => {
            let audit = insert_force_audit(
                &mut db_scope,
                tenant,
                &claims,
                "skip_node",
                &v,
                serde_json::json!({ "node_id": payload.node_id }),
            )
            .await;
            if let Err(e) = audit {
                tracing::error!("跳过节点审计写入失败: {}", e);
                drop(db_scope);
                if let Some(txn) = guard.take() {
                    let _ = txn.rollback().await;
                }
                return ApiResponse::from(TopemsError::Internal("跳过节点失败".to_string()));
            }
            ApiResponse::success(v, "跳过节点成功")
        }
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                ApiResponse::from(TopemsError::ResourceNotFound(
                    "工作流实例不存在".to_string(),
                ))
            } else {
                tracing::error!("跳过节点失败: {}", e);
                ApiResponse::from(TopemsError::Internal("跳过节点失败".to_string()))
            }
        }
    }
}

/// POST /monitor/instances/{id}/force-complete（B 套路径，复用 [`force_complete`]；A 套 `/monitor/instances/{id}/complete`）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/monitor/instances/{id}/force-complete",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/core/flow/monitor/instances/{id}/force-complete"), (status = 500, description = "服务内部错误")),
)]
pub async fn force_complete_instance(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<Option<ForceActionRequest>>,
) -> ApiResponse<WorkflowInstance> {
    force_complete(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Path(id),
        Json(payload),
    )
    .await
}

/// POST /monitor/instances/{id}/force-complete
#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/monitor/instances/{id}/complete",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/core/flow/monitor/instances/{id}/complete"), (status = 500, description = "服务内部错误")),
)]
pub async fn force_complete(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<Option<ForceActionRequest>>,
) -> ApiResponse<WorkflowInstance> {
    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };
    let Some(tenant) = tenant_scope.tenant_id() else {
        return ApiResponse::bad_request("缺少租户上下文");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化强制完成事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("强制完成失败".to_string()));
        }
    };

    let instance = sqlx::query_as::<_, WorkflowInstance>(
        r#"UPDATE public.core_workflow_instances
           SET status = 'completed', completed_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND tenant_id = $2::uuid
           RETURNING id, tenant_id,
                     workflow_id, title, initiator_id, current_node_id, status, variables,
                     started_at, completed_at, created_at, updated_at"#,
    )
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut db_scope)
    .await;

    match instance {
        Ok(v) => {
            let reason = payload.and_then(|p| p.reason);
            let audit = insert_force_audit(
                &mut db_scope,
                tenant,
                &claims,
                "force_complete",
                &v,
                serde_json::json!({ "reason": reason }),
            )
            .await;
            if let Err(e) = audit {
                tracing::error!("强制完成审计写入失败: {}", e);
                drop(db_scope);
                if let Some(txn) = guard.take() {
                    let _ = txn.rollback().await;
                }
                return ApiResponse::from(TopemsError::Internal("强制完成失败".to_string()));
            }
            ApiResponse::success(v, "强制完成成功")
        }
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                ApiResponse::from(TopemsError::ResourceNotFound(
                    "工作流实例不存在".to_string(),
                ))
            } else {
                tracing::error!("强制完成失败: {}", e);
                ApiResponse::from(TopemsError::Internal("强制完成失败".to_string()))
            }
        }
    }
}

/// POST /monitor/instances/{id}/force-terminate（B 套路径，复用 [`force_terminate`]；A 套 `/monitor/instances/{id}/terminate`）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/monitor/instances/{id}/force-terminate",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/core/flow/monitor/instances/{id}/force-terminate"), (status = 500, description = "服务内部错误")),
)]
pub async fn force_terminate_instance(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<Option<ForceActionRequest>>,
) -> ApiResponse<WorkflowInstance> {
    force_terminate(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        Path(id),
        Json(payload),
    )
    .await
}

/// POST /monitor/instances/{id}/force-terminate
#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/monitor/instances/{id}/terminate",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/core/flow/monitor/instances/{id}/terminate"), (status = 500, description = "服务内部错误")),
)]
pub async fn force_terminate(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<Option<ForceActionRequest>>,
) -> ApiResponse<WorkflowInstance> {
    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => return ApiResponse::bad_request(&message),
    };
    let Some(tenant) = tenant_scope.tenant_id() else {
        return ApiResponse::bad_request("缺少租户上下文");
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut db_scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化强制终止事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("强制终止失败".to_string()));
        }
    };

    let instance = sqlx::query_as::<_, WorkflowInstance>(
        r#"UPDATE public.core_workflow_instances
           SET status = 'terminated', completed_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND tenant_id = $2::uuid
           RETURNING id, tenant_id,
                     workflow_id, title, initiator_id, current_node_id, status, variables,
                     started_at, completed_at, created_at, updated_at"#,
    )
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut db_scope)
    .await;

    match instance {
        Ok(v) => {
            let reason = payload.and_then(|p| p.reason);
            let audit = insert_force_audit(
                &mut db_scope,
                tenant,
                &claims,
                "force_terminate",
                &v,
                serde_json::json!({ "reason": reason }),
            )
            .await;
            if let Err(e) = audit {
                tracing::error!("强制终止审计写入失败: {}", e);
                drop(db_scope);
                if let Some(txn) = guard.take() {
                    let _ = txn.rollback().await;
                }
                return ApiResponse::from(TopemsError::Internal("强制终止失败".to_string()));
            }
            ApiResponse::success(v, "强制终止成功")
        }
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                ApiResponse::from(TopemsError::ResourceNotFound(
                    "工作流实例不存在".to_string(),
                ))
            } else {
                tracing::error!("强制终止失败: {}", e);
                ApiResponse::from(TopemsError::Internal("强制终止失败".to_string()))
            }
        }
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;

    fn params(start: Option<&str>, end: Option<&str>, wf: Option<&str>) -> StatsQueryParams {
        StatsQueryParams {
            workflow_id: wf.map(str::to_string),
            start_date: start.map(str::to_string),
            end_date: end.map(str::to_string),
            group_by: None,
        }
    }

    fn parse_ok(p: &StatsQueryParams) -> MonitorWindow {
        match MonitorWindow::parse(p) {
            Ok(w) => w,
            Err(e) => panic!("应解析成功，实际报错: {e}"),
        }
    }

    fn expect_ts(v: Option<DateTime<Utc>>, field: &str) -> String {
        match v {
            Some(ts) => ts.to_rfc3339(),
            None => panic!("{field} 不应为空"),
        }
    }

    #[test]
    fn empty_params_mean_no_filter() {
        let w = parse_ok(&params(None, None, None));
        assert!(w.start.is_none() && w.end.is_none() && w.workflow.is_none());
    }

    #[test]
    fn date_only_is_midnight_utc() {
        let w = parse_ok(&params(Some("2026-12-01"), Some("2026-12-08"), None));
        assert_eq!(expect_ts(w.start, "start"), "2026-12-01T00:00:00+00:00");
        assert_eq!(expect_ts(w.end, "end"), "2026-12-08T00:00:00+00:00");
    }

    #[test]
    fn rfc3339_keeps_instant() {
        let w = parse_ok(&params(Some("2026-12-01T08:30:00+08:00"), None, None));
        assert_eq!(expect_ts(w.start, "start"), "2026-12-01T00:30:00+00:00");
    }

    #[test]
    fn reversed_range_is_rejected() {
        let err = match MonitorWindow::parse(&params(Some("2026-12-08"), Some("2026-12-01"), None))
        {
            Ok(_) => panic!("起止颠倒应报错"),
            Err(e) => e,
        };
        assert!(err.contains("start_date"), "错误应指明字段: {err}");
    }

    #[test]
    fn window_days_follows_range_with_floor() {
        let w = parse_ok(&params(Some("2026-12-01"), Some("2026-12-11"), None));
        assert!((w.window_days(30) - 10.0).abs() < 1e-9, "应为 10 天跨度");
        let same_day = parse_ok(&params(Some("2026-12-01"), None, None));
        assert!(
            (same_day.window_days(30) - 30.0).abs() < 1e-9,
            "缺一端时取默认值"
        );
        let one = parse_ok(&params(
            Some("2026-12-01"),
            Some("2026-12-01T06:00:00Z"),
            None,
        ));
        assert!((one.window_days(30) - 1.0).abs() < 1e-9, "不足一天按 1 天");
    }

    #[test]
    fn garbage_date_and_uuid_are_rejected() {
        assert!(MonitorWindow::parse(&params(Some("12/01/2026"), None, None)).is_err());
        assert!(MonitorWindow::parse(&params(None, None, Some("not-a-uuid"))).is_err());
    }
}
