use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::AppState;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

// Alert Rule Types
#[derive(Debug, Serialize, Deserialize)]
pub struct AlertRule {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub service_name: Option<String>,
    pub severity: String,
    pub condition: RuleCondition,
    pub actions: Vec<RuleAction>,
    pub enabled: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RuleCondition {
    pub field: String,
    pub operator: String,
    pub value: serde_json::Value,
    pub comparison_type: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RuleAction {
    pub action_type: String,
    pub target: Option<String>,
    pub config: serde_json::Value,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertRuleRequest {
    pub name: String,
    pub description: Option<String>,
    pub service_name: Option<String>,
    pub severity: String,
    pub condition: RuleCondition,
    pub actions: Vec<RuleAction>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AlertStatistics {
    pub total_alerts: i64,
    pub active_alerts: i64,
    pub resolved_alerts: i64,
    pub critical_count: i64,
    pub error_count: i64,
    pub warning_count: i64,
    pub info_count: i64,
    pub top_services: Vec<ServiceAlertCount>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ServiceAlertCount {
    pub service_name: String,
    pub alert_count: i64,
}

// Advanced Alert Rule Types

/// Scheduled trigger configuration
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ScheduledTrigger {
    pub enabled: bool,
    pub cron_expression: Option<String>,
    pub timezone: Option<String>,
    pub window_start: Option<String>,
    pub window_end: Option<String>,
}

/// Multi-level alert escalation
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertEscalation {
    pub enabled: bool,
    pub levels: Vec<EscalationLevel>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct EscalationLevel {
    pub level: i32,
    pub name: String,
    pub delay_minutes: i32,
    pub actions: Vec<RuleAction>,
    pub notify_users: Option<Vec<String>>,
    pub auto_resolve: Option<bool>,
}

/// Alert routing configuration
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertRouting {
    pub rules: Vec<RoutingRule>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RoutingRule {
    pub id: String,
    pub name: String,
    pub conditions: Vec<RouteCondition>,
    pub action: String,
    pub target: String,
    pub priority: i32,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RouteCondition {
    pub field: String,
    pub operator: String,
    pub value: serde_json::Value,
}

/// Alert template for notifications
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertTemplate {
    pub id: String,
    pub name: String,
    pub channels: Vec<String>,
    pub subject_template: String,
    pub body_template: String,
    pub variables: Vec<String>,
}

/// Alert suppression rule
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SuppressionRule {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub conditions: Vec<SuppressionCondition>,
    pub duration_minutes: i32,
    pub enabled: bool,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SuppressionCondition {
    pub field: String,
    pub operator: String,
    pub value: serde_json::Value,
}

/// Advanced rule request
#[derive(Debug, Serialize, Deserialize)]
pub struct AdvancedRuleRequest {
    pub basic: AlertRuleRequest,
    pub scheduled_trigger: Option<ScheduledTrigger>,
    pub escalation: Option<AlertEscalation>,
    pub routing: Option<AlertRouting>,
    pub template: Option<AlertTemplate>,
    pub suppression: Option<SuppressionRule>,
}

/// Alert history entry
#[derive(Debug, Serialize, Deserialize)]
pub struct AlertHistory {
    pub id: String,
    pub alert_id: String,
    pub action: String,
    pub performed_by: Option<String>,
    pub performed_at: String,
    pub details: Option<serde_json::Value>,
}

/// Alert timeline
#[derive(Debug, Serialize, Deserialize)]
pub struct AlertTimeline {
    pub alert_id: String,
    pub events: Vec<TimelineEvent>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TimelineEvent {
    pub timestamp: String,
    pub event_type: String,
    pub description: String,
    pub actor: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Alert {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub service_name: String,
    pub severity: String,
    pub status: String,
    pub title: String,
    pub message: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub acknowledged_at: Option<chrono::DateTime<chrono::Utc>>,
    pub acknowledged_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AlertQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub severity: Option<String>,
    pub status: Option<String>,
    pub service_name: Option<String>,
}

// ==================== 纯函数（无副作用，便于单元测试） ====================

/// 生成告警去重键：metric_name + 排序后的 labels。
pub fn alert_dedup_key(
    metric_name: &str,
    labels: &std::collections::HashMap<String, String>,
) -> String {
    let mut pairs: Vec<String> = labels.iter().map(|(k, v)| format!("{}={}", k, v)).collect();
    pairs.sort();
    format!("{}|{}", metric_name, pairs.join(","))
}

/// 判断告警是否处于冷却期。
/// - last_fired_at: 上次触发时间（unix 秒），0 表示从未触发
/// - cooldown_seconds: 冷却时长（秒）
/// - now: 当前时间（unix 秒）
/// 返回 true 表示仍在冷却中（不应重复触发）。
pub fn is_alert_in_cooldown(last_fired_at: i64, cooldown_seconds: i64, now: i64) -> bool {
    if last_fired_at == 0 || cooldown_seconds <= 0 {
        return false;
    }
    now - last_fired_at < cooldown_seconds
}

/// 返回告警严重级别的数值排序（数值越大越严重）。
/// critical=4, error=3, warning=2, info=1, 未知=0
pub fn severity_rank(severity: &str) -> i32 {
    match severity {
        "critical" => 4,
        "error" => 3,
        "warning" => 2,
        "info" => 1,
        _ => 0,
    }
}

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/alerts", get(list_alerts))
        .route("/alerts/{id}", get(get_alert).post(update_alert))
        .route("/alerts/statistics", get(get_alert_statistics))
        .route("/alerts/export", get(export_alerts))
        .route("/alerts/test", post(send_test_alert))
        .route("/alerts/acknowledge", post(acknowledge_alerts))
        .route("/alerts/resolve", post(resolve_alerts))
        .route("/alerts/{id}/acknowledge", post(acknowledge_alert))
        .route("/alerts/{id}/resolve", post(resolve_alert))
        .route("/alerts/{id}/escalate", post(escalate_alert))
        .route("/alerts/{id}/dismiss", post(dismiss_alert))
        .route("/alerts/{id}/history", get(get_alert_history))
        .route("/alerts/{id}/timeline", get(get_alert_timeline))
        // Alert Rules API
        .route("/rules", get(list_rules).post(create_rule))
        .route(
            "/rules/{id}",
            get(get_rule).put(update_rule).delete(delete_rule),
        )
        .route("/rules/{id}/enable", post(enable_rule))
        .route("/rules/{id}/disable", post(disable_rule))
        .route(
            "/rules/{id}/advanced",
            get(get_advanced_rule).put(update_advanced_rule),
        )
        // Advanced Alert Configuration
        .route(
            "/rules/{id}/scheduled-trigger",
            get(get_scheduled_trigger).put(update_scheduled_trigger),
        )
        .route(
            "/rules/{id}/escalation",
            get(get_escalation).put(update_escalation),
        )
        .route("/rules/{id}/routing", get(get_routing).put(update_routing))
        .route("/templates", get(list_templates).post(create_template))
        .route(
            "/templates/{id}",
            get(get_template)
                .put(update_template)
                .delete(delete_template),
        )
        .route(
            "/suppression",
            get(list_suppression_rules).post(create_suppression_rule),
        )
        .route(
            "/suppression/{id}",
            get(get_suppression_rule)
                .put(update_suppression_rule)
                .delete(delete_suppression_rule),
        )
}

/// public.alerts 行的统一 JSON 投影（与 Alert 结构字段一一对应，timestamp 取 created_at）
const ALERT_ITEM_JSON: &str = "jsonb_build_object('id', id, 'tenant_id', tenant_id, 'service_name', service_name, 'severity', severity, 'status', status, 'title', title, 'message', message, 'timestamp', created_at, 'acknowledged_at', acknowledged_at, 'acknowledged_by', acknowledged_by, 'resolved_at', resolved_at, 'resolved_by', resolved_by)";

const ALERT_FILTER_SQL: &str = "tenant_id = $1 AND deleted_at IS NULL \
     AND ($2::text IS NULL OR severity = ANY(string_to_array($2, ','))) \
     AND ($3::text IS NULL OR status = ANY(string_to_array($3, ','))) \
     AND ($4::text IS NULL OR service_name = $4)";

fn assert_sql(sql: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(sql)
}

fn empty_scope_error() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::internal(
        "数据库事务上下文缺失：请求事务未注入",
        sqlx::Error::Protocol("RLS 事务缺失".into()),
    ))
}

fn alert_not_found() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::ResourceNotFound("告警不存在".to_string()))
}

fn parse_alert_ids(req: &serde_json::Value) -> Vec<Uuid> {
    let raw = req
        .get("ids")
        .or_else(|| req.get("alert_ids"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    raw.iter()
        .filter_map(|v| v.as_str().and_then(|s| Uuid::parse_str(s.trim()).ok()))
        .collect()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/alerts",
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_alerts(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<AlertQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let severity = params.severity.filter(|s| !s.trim().is_empty());
    let status = params.status.filter(|s| !s.trim().is_empty());
    let service_name = params.service_name.filter(|s| !s.trim().is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询告警列表失败", e)),
    };

    let total: i64 = sqlx::query_scalar(assert_sql(format!(
        "SELECT COUNT(*)::bigint FROM public.alerts WHERE {ALERT_FILTER_SQL}"
    )))
    .bind(tenant_id)
    .bind(&severity)
    .bind(&status)
    .bind(&service_name)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);

    let rows = sqlx::query(assert_sql(format!(
        "SELECT {ALERT_ITEM_JSON} AS item FROM public.alerts WHERE {ALERT_FILTER_SQL} \
         ORDER BY created_at DESC LIMIT $5 OFFSET $6"
    )))
    .bind(tenant_id)
    .bind(&severity)
    .bind(&status)
    .bind(&service_name)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| r.get::<serde_json::Value, _>("item"))
                .collect();
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取告警列表成功",
            )
        }
        Err(e) => {
            tracing::error!("查询告警列表失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询告警列表失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/alerts/{id}",
    tag = "alerts",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_alert(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询告警详情失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "SELECT {ALERT_ITEM_JSON} AS item FROM public.alerts \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    )))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            ApiResponse::success(r.get::<serde_json::Value, _>("item"), "获取告警详情成功")
        }
        Ok(None) => alert_not_found(),
        Err(e) => {
            tracing::error!("查询告警详情失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询告警详情失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/{id}",
    request_body = serde_json::Value,
    tag = "alerts",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_alert(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let status = req
        .get("status")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let title = req
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let message = req
        .get("message")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let severity = req
        .get("severity")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let actor = claims.username.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新告警失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "UPDATE public.alerts SET \
           status = COALESCE($3::text, status), \
           title = COALESCE($4::text, title), \
           message = COALESCE($5::text, message), \
           severity = COALESCE($6::text, severity), \
           acknowledged_at = CASE WHEN $3::text = 'acknowledged' AND acknowledged_at IS NULL THEN NOW() ELSE acknowledged_at END, \
           acknowledged_by = CASE WHEN $3::text = 'acknowledged' AND acknowledged_by IS NULL THEN $7::text ELSE acknowledged_by END, \
           resolved_at = CASE WHEN $3::text = 'resolved' AND resolved_at IS NULL THEN NOW() ELSE resolved_at END, \
           resolved_by = CASE WHEN $3::text = 'resolved' AND resolved_by IS NULL THEN $7::text ELSE resolved_by END, \
           updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING {ALERT_ITEM_JSON} AS item"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(&status)
    .bind(&title)
    .bind(&message)
    .bind(&severity)
    .bind(&actor)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            ApiResponse::success(r.get::<serde_json::Value, _>("item"), "告警状态更新成功")
        }
        Ok(None) => alert_not_found(),
        Err(e) => {
            tracing::error!("更新告警失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新告警失败", e))
        }
    }
}

// Alert Statistics
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/alerts/statistics",
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_alert_statistics(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("获取告警统计失败", e)),
    };

    let row = sqlx::query(
        "SELECT jsonb_build_object( \
           'total', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL), \
           'active', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND status = 'active'), \
           'acknowledged', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND status = 'acknowledged'), \
           'resolved', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND status = 'resolved'), \
           'suppressed', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND status = 'suppressed'), \
           'critical', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'critical'), \
           'error', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'error'), \
           'warning', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'warning'), \
           'info', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'info'), \
           'total_alerts', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL), \
           'active_alerts', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND status = 'active'), \
           'resolved_alerts', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND status = 'resolved'), \
           'critical_count', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'critical'), \
           'error_count', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'error'), \
           'warning_count', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'warning'), \
           'info_count', (SELECT COUNT(*) FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND severity = 'info'), \
           'avg_resolution_time_minutes', COALESCE((SELECT ROUND((AVG(EXTRACT(EPOCH FROM (resolved_at - created_at)) / 60.0))::numeric, 1) \
               FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL AND resolved_at IS NOT NULL), 0), \
           'by_service', COALESCE((SELECT jsonb_object_agg(s.service_name, s.cnt) FROM \
               (SELECT service_name, COUNT(*) AS cnt FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL GROUP BY 1) s), '{}'::jsonb), \
           'by_severity', COALESCE((SELECT jsonb_object_agg(s.severity, s.cnt) FROM \
               (SELECT severity, COUNT(*) AS cnt FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL GROUP BY 1) s), '{}'::jsonb), \
           'by_status', COALESCE((SELECT jsonb_object_agg(s.status, s.cnt) FROM \
               (SELECT status, COUNT(*) AS cnt FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL GROUP BY 1) s), '{}'::jsonb), \
           'top_services', COALESCE((SELECT jsonb_agg(jsonb_build_object('service_name', s.service_name, 'alert_count', s.cnt)) FROM \
               (SELECT service_name, COUNT(*) AS cnt FROM public.alerts WHERE tenant_id = $1 AND deleted_at IS NULL GROUP BY 1 ORDER BY 2 DESC LIMIT 5) s), '[]'::jsonb) \
         ) AS stats",
    )
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => ApiResponse::success(r.get::<serde_json::Value, _>("stats"), "获取告警统计成功"),
        Err(e) => {
            tracing::error!("获取告警统计失败: {}", e);
            ApiResponse::from(TopemsError::internal("获取告警统计失败", e))
        }
    }
}

/// 批量改状态（确认 / 解决），只接受真实存在的告警 ID
#[allow(clippy::too_many_arguments)]
async fn batch_set_alert_status(
    state: AppState,
    claims: Claims,
    txn_arc: RlsTxnCell,
    req: serde_json::Value,
    target_status: &'static str,
    stamp_ack: bool,
    stamp_resolve: bool,
    success_msg: &'static str,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let ids = parse_alert_ids(&req);
    if ids.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "ids 不能为空或格式非法".to_string(),
        ));
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("批量处理告警失败", e)),
    };

    let rows = sqlx::query(
        "UPDATE public.alerts SET \
           status = $3, \
           acknowledged_at = CASE WHEN $4::bool AND acknowledged_at IS NULL THEN NOW() ELSE acknowledged_at END, \
           acknowledged_by = CASE WHEN $4::bool AND acknowledged_by IS NULL THEN $5::text ELSE acknowledged_by END, \
           resolved_at = CASE WHEN $6::bool AND resolved_at IS NULL THEN NOW() ELSE resolved_at END, \
           resolved_by = CASE WHEN $6::bool AND resolved_by IS NULL THEN $5::text ELSE resolved_by END, \
           updated_at = NOW() \
         WHERE tenant_id = $1 AND id = ANY($2) AND deleted_at IS NULL \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(&ids)
    .bind(target_status)
    .bind(stamp_ack)
    .bind(&claims.username)
    .bind(stamp_resolve)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let done: Vec<String> = rows
                .iter()
                .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
                .map(|u| u.to_string())
                .collect();
            ApiResponse::success(
                serde_json::json!({
                    "processed": done.len(),
                    "failed": ids.len() - done.len(),
                    "alert_ids": done
                }),
                success_msg,
            )
        }
        Err(e) => {
            tracing::error!("批量处理告警失败: {}", e);
            ApiResponse::from(TopemsError::internal("批量处理告警失败", e))
        }
    }
}

// Batch acknowledge alerts
#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/acknowledge",
    request_body = serde_json::Value,
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn acknowledge_alerts(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    batch_set_alert_status(
        state,
        claims,
        txn_arc,
        req,
        "acknowledged",
        true,
        false,
        "告警确认成功",
    )
    .await
}

// Batch resolve alerts
#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/resolve",
    request_body = serde_json::Value,
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn resolve_alerts(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    batch_set_alert_status(
        state,
        claims,
        txn_arc,
        req,
        "resolved",
        true,
        true,
        "告警已解决",
    )
    .await
}

/// 单条改状态（确认 / 解决 / 升级 / 忽略），返回更新后的告警
#[allow(clippy::too_many_arguments)]
async fn set_alert_status(
    state: AppState,
    claims: Claims,
    txn_arc: RlsTxnCell,
    id: Uuid,
    target_status: &'static str,
    stamp_ack: bool,
    stamp_resolve: bool,
    success_msg: &'static str,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("处理告警失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "UPDATE public.alerts SET \
           status = $3, \
           acknowledged_at = CASE WHEN $4::bool AND acknowledged_at IS NULL THEN NOW() ELSE acknowledged_at END, \
           acknowledged_by = CASE WHEN $4::bool AND acknowledged_by IS NULL THEN $5::text ELSE acknowledged_by END, \
           resolved_at = CASE WHEN $6::bool AND resolved_at IS NULL THEN NOW() ELSE resolved_at END, \
           resolved_by = CASE WHEN $6::bool AND resolved_by IS NULL THEN $5::text ELSE resolved_by END, \
           updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING {ALERT_ITEM_JSON} AS item"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(target_status)
    .bind(stamp_ack)
    .bind(&claims.username)
    .bind(stamp_resolve)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), success_msg),
        Ok(None) => alert_not_found(),
        Err(e) => {
            tracing::error!("处理告警失败: {}", e);
            ApiResponse::from(TopemsError::internal("处理告警失败", e))
        }
    }
}

// Single alert acknowledge（前端 acknowledgeAlert(id) → POST /alerts/{id}/acknowledge）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/{id}/acknowledge",
    request_body = serde_json::Value,
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn acknowledge_alert(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    set_alert_status(
        state,
        claims,
        txn_arc,
        id,
        "acknowledged",
        true,
        false,
        "告警已确认",
    )
    .await
}

// Single alert resolve（前端 resolveAlert(id) → POST /alerts/{id}/resolve）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/{id}/resolve",
    request_body = serde_json::Value,
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn resolve_alert(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    set_alert_status(
        state,
        claims,
        txn_arc,
        id,
        "resolved",
        true,
        true,
        "告警已解决",
    )
    .await
}

// Single alert escalate（前端 escalateAlert(id) → POST /alerts/{id}/escalate）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/{id}/escalate",
    request_body = serde_json::Value,
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn escalate_alert(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    set_alert_status(
        state,
        claims,
        txn_arc,
        id,
        "escalated",
        false,
        false,
        "告警已升级",
    )
    .await
}

// Single alert dismiss（前端 dismissAlert(id) → POST /alerts/{id}/dismiss）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/{id}/dismiss",
    request_body = serde_json::Value,
    tag = "alerts",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn dismiss_alert(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    set_alert_status(
        state,
        claims,
        txn_arc,
        id,
        "suppressed",
        false,
        false,
        "告警已忽略",
    )
    .await
}

// Alert Rules API
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/rules",
    tag = "alert_rules",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_rules(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<AlertRule>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let rules = vec![
        AlertRule {
            id: Uuid::new_v4(),
            tenant_id,
            name: "响应时间告警规则".to_string(),
            description: Some("当服务响应时间超过阈值时触发告警".to_string()),
            service_name: Some("topems-pm".to_string()),
            severity: "warning".to_string(),
            condition: RuleCondition {
                field: "response_time".to_string(),
                operator: "gt".to_string(),
                value: serde_json::json!(150),
                comparison_type: Some("milliseconds".to_string()),
            },
            actions: vec![
                RuleAction {
                    action_type: "notification".to_string(),
                    target: Some("admin".to_string()),
                    config: serde_json::json!({ "channel": "email" }),
                },
                RuleAction {
                    action_type: "webhook".to_string(),
                    target: None,
                    config: serde_json::json!({ "url": "https://example.com/webhook" }),
                },
            ],
            enabled: true,
            created_at: chrono::Utc::now() - chrono::Duration::days(7),
            updated_at: chrono::Utc::now() - chrono::Duration::days(1),
        },
        AlertRule {
            id: Uuid::new_v4(),
            tenant_id,
            name: "数据库连接池告警".to_string(),
            description: Some("当数据库连接池使用率超过80%时触发告警".to_string()),
            service_name: None,
            severity: "error".to_string(),
            condition: RuleCondition {
                field: "connection_pool_usage".to_string(),
                operator: "gt".to_string(),
                value: serde_json::json!(80),
                comparison_type: Some("percentage".to_string()),
            },
            actions: vec![RuleAction {
                action_type: "notification".to_string(),
                target: Some("dba-team".to_string()),
                config: serde_json::json!({ "channel": "slack" }),
            }],
            enabled: true,
            created_at: chrono::Utc::now() - chrono::Duration::days(14),
            updated_at: chrono::Utc::now(),
        },
        AlertRule {
            id: Uuid::new_v4(),
            tenant_id,
            name: "库存预警规则".to_string(),
            description: Some("当物料库存低于安全库存时触发告警".to_string()),
            service_name: Some("topems-wms".to_string()),
            severity: "info".to_string(),
            condition: RuleCondition {
                field: "stock_level".to_string(),
                operator: "lt".to_string(),
                value: serde_json::json!(500),
                comparison_type: None,
            },
            actions: vec![RuleAction {
                action_type: "notification".to_string(),
                target: Some("warehouse-manager".to_string()),
                config: serde_json::json!({ "channel": "sms" }),
            }],
            enabled: false,
            created_at: chrono::Utc::now() - chrono::Duration::days(30),
            updated_at: chrono::Utc::now() - chrono::Duration::days(10),
        },
    ];

    ApiResponse::success(rules, "获取规则列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:write"])),
    path = "/api/monitor/rules",
    request_body = AlertRuleRequest,
    tag = "alert_rules",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_rule(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AlertRuleRequest>,
) -> ApiResponse<AlertRule> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let rule = AlertRule {
        id: Uuid::new_v4(),
        tenant_id,
        name: req.name,
        description: req.description,
        service_name: req.service_name,
        severity: req.severity,
        condition: req.condition,
        actions: req.actions,
        enabled: req.enabled.unwrap_or(true),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };

    ApiResponse::success(rule, "规则创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/rules/{id}",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_rule(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<AlertRule> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let rule = AlertRule {
        id,
        tenant_id,
        name: "响应时间告警规则".to_string(),
        description: Some("当服务响应时间超过阈值时触发告警".to_string()),
        service_name: Some("topems-pm".to_string()),
        severity: "warning".to_string(),
        condition: RuleCondition {
            field: "response_time".to_string(),
            operator: "gt".to_string(),
            value: serde_json::json!(150),
            comparison_type: Some("milliseconds".to_string()),
        },
        actions: vec![RuleAction {
            action_type: "notification".to_string(),
            target: Some("admin".to_string()),
            config: serde_json::json!({ "channel": "email" }),
        }],
        enabled: true,
        created_at: chrono::Utc::now() - chrono::Duration::days(7),
        updated_at: chrono::Utc::now(),
    };

    ApiResponse::success(rule, "获取规则详情成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:update"])),
    path = "/api/monitor/rules/{id}",
    request_body = AlertRuleRequest,
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_rule(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<AlertRuleRequest>,
) -> ApiResponse<AlertRule> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let rule = AlertRule {
        id,
        tenant_id,
        name: req.name,
        description: req.description,
        service_name: req.service_name,
        severity: req.severity,
        condition: req.condition,
        actions: req.actions,
        enabled: req.enabled.unwrap_or(true),
        created_at: chrono::Utc::now() - chrono::Duration::days(7),
        updated_at: chrono::Utc::now(),
    };

    ApiResponse::success(rule, "规则更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:delete"])),
    path = "/api/monitor/rules/{id}",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_rule(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::success(serde_json::json!({ "id": id.to_string() }), "规则删除成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:write"])),
    path = "/api/monitor/rules/{id}/enable",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn enable_rule(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<AlertRule> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let rule = AlertRule {
        id,
        tenant_id,
        name: "响应时间告警规则".to_string(),
        description: Some("当服务响应时间超过阈值时触发告警".to_string()),
        service_name: Some("topems-pm".to_string()),
        severity: "warning".to_string(),
        condition: RuleCondition {
            field: "response_time".to_string(),
            operator: "gt".to_string(),
            value: serde_json::json!(150),
            comparison_type: Some("milliseconds".to_string()),
        },
        actions: vec![],
        enabled: true,
        created_at: chrono::Utc::now() - chrono::Duration::days(7),
        updated_at: chrono::Utc::now(),
    };

    ApiResponse::success(rule, "规则已启用")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:write"])),
    path = "/api/monitor/rules/{id}/disable",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn disable_rule(
    State(_state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<AlertRule> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let rule = AlertRule {
        id,
        tenant_id,
        name: "响应时间告警规则".to_string(),
        description: Some("当服务响应时间超过阈值时触发告警".to_string()),
        service_name: Some("topems-pm".to_string()),
        severity: "warning".to_string(),
        condition: RuleCondition {
            field: "response_time".to_string(),
            operator: "gt".to_string(),
            value: serde_json::json!(150),
            comparison_type: Some("milliseconds".to_string()),
        },
        actions: vec![],
        enabled: false,
        created_at: chrono::Utc::now() - chrono::Duration::days(7),
        updated_at: chrono::Utc::now(),
    };

    ApiResponse::success(rule, "规则已禁用")
}

// Advanced Alert Rule Handlers

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/alerts/{id}/history",
    tag = "alerts",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_alert_history(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("获取告警历史失败", e)),
    };

    let row = sqlx::query(
        "SELECT status, created_at, acknowledged_at, acknowledged_by, resolved_at, resolved_by \
         FROM public.alerts WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let r = match row {
        Ok(Some(r)) => r,
        Ok(None) => return alert_not_found(),
        Err(e) => return ApiResponse::from(TopemsError::internal("获取告警历史失败", e)),
    };

    let mut events: Vec<serde_json::Value> = Vec::new();
    if let Ok(created) = r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at") {
        events.push(serde_json::json!({
            "id": format!("{}-created", id),
            "alert_id": id.to_string(),
            "action": "created",
            "event_type": "created",
            "performed_by": "system",
            "created_by": "system",
            "performed_at": created.to_rfc3339(),
            "created_at": created.to_rfc3339(),
            "message": "告警被创建",
            "details": { "source": "monitoring" }
        }));
    }
    if let Ok(Some(acked)) =
        r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("acknowledged_at")
    {
        let by: Option<String> = r.try_get("acknowledged_by").ok();
        events.push(serde_json::json!({
            "id": format!("{}-acknowledged", id),
            "alert_id": id.to_string(),
            "action": "acknowledged",
            "event_type": "acknowledged",
            "performed_by": by,
            "created_by": by,
            "performed_at": acked.to_rfc3339(),
            "created_at": acked.to_rfc3339(),
            "message": "告警被确认",
            "details": { "acknowledged_at": acked.to_rfc3339() }
        }));
    }
    if let Ok(Some(resolved)) = r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("resolved_at")
    {
        let by: Option<String> = r.try_get("resolved_by").ok();
        events.push(serde_json::json!({
            "id": format!("{}-resolved", id),
            "alert_id": id.to_string(),
            "action": "resolved",
            "event_type": "resolved",
            "performed_by": by,
            "created_by": by,
            "performed_at": resolved.to_rfc3339(),
            "created_at": resolved.to_rfc3339(),
            "message": "告警被解决",
            "details": { "resolved_at": resolved.to_rfc3339() }
        }));
    }
    let status: Option<String> = r.try_get("status").ok();
    if let Some(st) = status {
        if !matches!(st.as_str(), "active" | "acknowledged" | "resolved") {
            let now = chrono::Utc::now().to_rfc3339();
            events.push(serde_json::json!({
                "id": format!("{}-status", id),
                "alert_id": id.to_string(),
                "action": st,
                "event_type": "updated",
                "performed_by": null,
                "created_by": null,
                "performed_at": now,
                "created_at": now,
                "message": format!("当前状态：{}", st),
                "details": { "status": st }
            }));
        }
    }

    ApiResponse::success(serde_json::json!(events), "获取告警历史成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/alerts/{id}/timeline",
    tag = "alerts",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_alert_timeline(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("获取告警时间线失败", e)),
    };

    let row = sqlx::query(
        "SELECT status, created_at, acknowledged_at, acknowledged_by, resolved_at, resolved_by \
         FROM public.alerts WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let r = match row {
        Ok(Some(r)) => r,
        Ok(None) => return alert_not_found(),
        Err(e) => return ApiResponse::from(TopemsError::internal("获取告警时间线失败", e)),
    };

    let mut events: Vec<serde_json::Value> = Vec::new();
    if let Ok(created) = r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at") {
        events.push(serde_json::json!({
            "timestamp": created.to_rfc3339(),
            "event_type": "alert_created",
            "description": "告警被创建",
            "actor": "system"
        }));
    }
    if let Ok(Some(acked)) =
        r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("acknowledged_at")
    {
        let by: Option<String> = r.try_get("acknowledged_by").ok();
        events.push(serde_json::json!({
            "timestamp": acked.to_rfc3339(),
            "event_type": "alert_acknowledged",
            "description": "告警已被确认",
            "actor": by
        }));
    }
    if let Ok(Some(resolved)) = r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("resolved_at")
    {
        let by: Option<String> = r.try_get("resolved_by").ok();
        events.push(serde_json::json!({
            "timestamp": resolved.to_rfc3339(),
            "event_type": "alert_resolved",
            "description": "告警已被解决",
            "actor": by
        }));
    }

    ApiResponse::success(
        serde_json::json!({ "alert_id": id.to_string(), "events": events }),
        "获取告警时间线成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/rules/{id}/scheduled-trigger",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_scheduled_trigger(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<Uuid>,
) -> ApiResponse<ScheduledTrigger> {
    let trigger = ScheduledTrigger {
        enabled: true,
        cron_expression: Some("0 */5 * * * *".to_string()),
        timezone: Some("Asia/Shanghai".to_string()),
        window_start: Some("09:00".to_string()),
        window_end: Some("18:00".to_string()),
    };

    ApiResponse::success(trigger, "获取定时触发配置成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:update"])),
    path = "/api/monitor/rules/{id}/scheduled-trigger",
    request_body = ScheduledTrigger,
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_scheduled_trigger(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<Uuid>,
    Json(req): Json<ScheduledTrigger>,
) -> ApiResponse<ScheduledTrigger> {
    ApiResponse::success(req, "定时触发配置已更新")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/rules/{id}/escalation",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_escalation(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<Uuid>,
) -> ApiResponse<AlertEscalation> {
    let escalation = AlertEscalation {
        enabled: true,
        levels: vec![
            EscalationLevel {
                level: 1,
                name: "Level 1 - 通知".to_string(),
                delay_minutes: 15,
                actions: vec![RuleAction {
                    action_type: "notification".to_string(),
                    target: Some("on_call".to_string()),
                    config: serde_json::json!({"channel": "email"}),
                }],
                notify_users: Some(vec!["on_call@company.com".to_string()]),
                auto_resolve: Some(false),
            },
            EscalationLevel {
                level: 2,
                name: "Level 2 - 升级".to_string(),
                delay_minutes: 30,
                actions: vec![RuleAction {
                    action_type: "notification".to_string(),
                    target: Some("manager".to_string()),
                    config: serde_json::json!({"channel": "sms"}),
                }],
                notify_users: Some(vec!["manager@company.com".to_string()]),
                auto_resolve: Some(false),
            },
            EscalationLevel {
                level: 3,
                name: "Level 3 - 紧急".to_string(),
                delay_minutes: 60,
                actions: vec![RuleAction {
                    action_type: "webhook".to_string(),
                    target: None,
                    config: serde_json::json!({"url": "https://emergency.company.com/webhook"}),
                }],
                notify_users: Some(vec!["cto@company.com".to_string()]),
                auto_resolve: Some(false),
            },
        ],
    };

    ApiResponse::success(escalation, "获取告警升级配置成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:update"])),
    path = "/api/monitor/rules/{id}/escalation",
    request_body = AlertEscalation,
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_escalation(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<Uuid>,
    Json(req): Json<AlertEscalation>,
) -> ApiResponse<AlertEscalation> {
    ApiResponse::success(req, "告警升级配置已更新")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/rules/{id}/routing",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_routing(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<Uuid>,
) -> ApiResponse<AlertRouting> {
    let routing = AlertRouting {
        rules: vec![
            RoutingRule {
                id: "1".to_string(),
                name: "严重告警路由".to_string(),
                conditions: vec![RouteCondition {
                    field: "severity".to_string(),
                    operator: "eq".to_string(),
                    value: serde_json::json!("critical"),
                }],
                action: "route".to_string(),
                target: "emergency-channel".to_string(),
                priority: 1,
            },
            RoutingRule {
                id: "2".to_string(),
                name: "性能告警路由".to_string(),
                conditions: vec![RouteCondition {
                    field: "service_type".to_string(),
                    operator: "eq".to_string(),
                    value: serde_json::json!("performance"),
                }],
                action: "route".to_string(),
                target: "performance-team".to_string(),
                priority: 2,
            },
        ],
    };

    ApiResponse::success(routing, "获取告警路由配置成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:update"])),
    path = "/api/monitor/rules/{id}/routing",
    request_body = AlertRouting,
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_routing(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<Uuid>,
    Json(req): Json<AlertRouting>,
) -> ApiResponse<AlertRouting> {
    ApiResponse::success(req, "告警路由配置已更新")
}

// Template Management
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/templates",
    tag = "alert_templates",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_templates(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<Vec<AlertTemplate>> {
    let templates = vec![
        AlertTemplate {
            id: "1".to_string(),
            name: "邮件告警模板".to_string(),
            channels: vec!["email".to_string()],
            subject_template: "[{{severity}}] {{service_name}} - {{title}}".to_string(),
            body_template: "告警详情:\n服务: {{service_name}}\n严重程度: {{severity}}\n描述: {{message}}\n时间: {{timestamp}}".to_string(),
            variables: vec!["severity".to_string(), "service_name".to_string(), "title".to_string(), "message".to_string(), "timestamp".to_string()],
        },
        AlertTemplate {
            id: "2".to_string(),
            name: "Slack告警模板".to_string(),
            channels: vec!["slack".to_string()],
            subject_template: "".to_string(),
            body_template: ":warning: *{{severity}} Alert*\n*Service:* {{service_name}}\n{{message}}".to_string(),
            variables: vec!["severity".to_string(), "service_name".to_string(), "message".to_string()],
        },
    ];

    ApiResponse::success(templates, "获取告警模板列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:write"])),
    path = "/api/monitor/templates",
    request_body = AlertTemplate,
    tag = "alert_templates",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_template(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Json(req): Json<AlertTemplate>,
) -> ApiResponse<AlertTemplate> {
    ApiResponse::success(req, "告警模板创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/templates/{id}",
    tag = "alert_templates",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_template(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<AlertTemplate> {
    let template = AlertTemplate {
        id,
        name: "邮件告警模板".to_string(),
        channels: vec!["email".to_string()],
        subject_template: "[{{severity}}] {{service_name}} - {{title}}".to_string(),
        body_template: "告警详情:\n服务: {{service_name}}\n严重程度: {{severity}}\n描述: {{message}}\n时间: {{timestamp}}".to_string(),
        variables: vec!["severity".to_string(), "service_name".to_string(), "title".to_string(), "message".to_string(), "timestamp".to_string()],
    };

    ApiResponse::success(template, "获取告警模板成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:update"])),
    path = "/api/monitor/templates/{id}",
    request_body = AlertTemplate,
    tag = "alert_templates",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_template(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<String>,
    Json(req): Json<AlertTemplate>,
) -> ApiResponse<AlertTemplate> {
    ApiResponse::success(req, "告警模板更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:delete"])),
    path = "/api/monitor/templates/{id}",
    tag = "alert_templates",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_template(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::success(serde_json::json!({"id": id}), "告警模板删除成功")
}

// Suppression Rules
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/suppression",
    tag = "alert_suppression",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_suppression_rules(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<Vec<SuppressionRule>> {
    let rules = vec![SuppressionRule {
        id: "1".to_string(),
        name: "计划内维护窗口".to_string(),
        description: Some("在计划维护期间抑制相关告警".to_string()),
        conditions: vec![SuppressionCondition {
            field: "maintenance_window".to_string(),
            operator: "eq".to_string(),
            value: serde_json::json!(true),
        }],
        duration_minutes: 120,
        enabled: true,
    }];

    ApiResponse::success(rules, "获取抑制规则列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:write"])),
    path = "/api/monitor/suppression",
    request_body = SuppressionRule,
    tag = "alert_suppression",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_suppression_rule(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Json(req): Json<SuppressionRule>,
) -> ApiResponse<SuppressionRule> {
    ApiResponse::success(req, "抑制规则创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/suppression/{id}",
    tag = "alert_suppression",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_suppression_rule(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<SuppressionRule> {
    let rule = SuppressionRule {
        id,
        name: "计划内维护窗口".to_string(),
        description: Some("在计划维护期间抑制相关告警".to_string()),
        conditions: vec![SuppressionCondition {
            field: "maintenance_window".to_string(),
            operator: "eq".to_string(),
            value: serde_json::json!(true),
        }],
        duration_minutes: 120,
        enabled: true,
    };

    ApiResponse::success(rule, "获取抑制规则成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:update"])),
    path = "/api/monitor/suppression/{id}",
    request_body = SuppressionRule,
    tag = "alert_suppression",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_suppression_rule(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<String>,
    Json(req): Json<SuppressionRule>,
) -> ApiResponse<SuppressionRule> {
    ApiResponse::success(req, "抑制规则更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:delete"])),
    path = "/api/monitor/suppression/{id}",
    tag = "alert_suppression",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_suppression_rule(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::success(serde_json::json!({"id": id}), "抑制规则删除成功")
}

// Advanced Rule Handler
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/rules/{id}/advanced",
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_advanced_rule(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let advanced = serde_json::json!({
        "basic": {
            "id": id.to_string(),
            "name": "响应时间告警规则",
            "description": "当服务响应时间超过阈值时触发告警",
            "severity": "warning",
            "enabled": true
        },
        "scheduled_trigger": {
            "enabled": true,
            "cron_expression": "0 */5 * * * *",
            "timezone": "Asia/Shanghai",
            "window_start": "09:00",
            "window_end": "18:00"
        },
        "escalation": {
            "enabled": true,
            "levels": [
                {
                    "level": 1,
                    "name": "通知",
                    "delay_minutes": 15,
                    "actions": [{"action_type": "notification", "target": "on_call"}]
                },
                {
                    "level": 2,
                    "name": "升级",
                    "delay_minutes": 30,
                    "actions": [{"action_type": "notification", "target": "manager"}]
                }
            ]
        }
    });

    ApiResponse::success(advanced, "获取高级规则配置成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:update"])),
    path = "/api/monitor/rules/{id}/advanced",
    request_body = serde_json::Value,
    tag = "alert_rules",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_advanced_rule(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(_id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::success(req, "高级规则配置已更新")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    // ---- alert_dedup_key ----

    #[test]
    fn test_alert_dedup_key_empty_labels() {
        let labels = HashMap::new();
        assert_eq!(alert_dedup_key("cpu_usage", &labels), "cpu_usage|");
    }

    #[test]
    fn test_alert_dedup_key_single_label() {
        let mut labels = HashMap::new();
        labels.insert("host".to_string(), "server1".to_string());
        assert_eq!(
            alert_dedup_key("cpu_usage", &labels),
            "cpu_usage|host=server1"
        );
    }

    #[test]
    fn test_alert_dedup_key_multiple_labels_sorted() {
        let mut labels = HashMap::new();
        labels.insert("host".to_string(), "server1".to_string());
        labels.insert("env".to_string(), "prod".to_string());
        // sorted: env, host
        assert_eq!(
            alert_dedup_key("cpu_usage", &labels),
            "cpu_usage|env=prod,host=server1"
        );
    }

    #[test]
    fn test_alert_dedup_key_same_labels_same_key() {
        let mut labels1 = HashMap::new();
        labels1.insert("a".to_string(), "1".to_string());
        labels1.insert("b".to_string(), "2".to_string());
        let mut labels2 = HashMap::new();
        labels2.insert("b".to_string(), "2".to_string());
        labels2.insert("a".to_string(), "1".to_string());
        assert_eq!(
            alert_dedup_key("metric", &labels1),
            alert_dedup_key("metric", &labels2)
        );
    }

    #[test]
    fn test_alert_dedup_key_different_metric_different_key() {
        let labels = HashMap::new();
        assert_ne!(
            alert_dedup_key("cpu", &labels),
            alert_dedup_key("memory", &labels)
        );
    }

    #[test]
    fn test_alert_dedup_key_empty_metric_name() {
        let labels = HashMap::new();
        assert_eq!(alert_dedup_key("", &labels), "|");
    }

    // ---- is_alert_in_cooldown ----

    #[test]
    fn test_is_alert_in_cooldown_within_cooldown() {
        // fired 30s ago, cooldown 60s, now => still in cooldown
        assert!(is_alert_in_cooldown(1000, 60, 1030));
    }

    #[test]
    fn test_is_alert_in_cooldown_expired() {
        // fired 60s ago, cooldown 60s, now => not in cooldown
        assert!(!is_alert_in_cooldown(1000, 60, 1060));
    }

    #[test]
    fn test_is_alert_in_cooldown_never_fired() {
        assert!(!is_alert_in_cooldown(0, 60, 1000));
    }

    #[test]
    fn test_is_alert_in_cooldown_zero_cooldown() {
        assert!(!is_alert_in_cooldown(1000, 0, 1001));
    }

    #[test]
    fn test_is_alert_in_cooldown_negative_cooldown() {
        assert!(!is_alert_in_cooldown(1000, -10, 1001));
    }

    #[test]
    fn test_is_alert_in_cooldown_just_expired() {
        // fired 59s ago, cooldown 60s => still in cooldown (59 < 60)
        assert!(is_alert_in_cooldown(1000, 60, 1059));
    }

    #[test]
    fn test_is_alert_in_cooldown_boundary() {
        // fired exactly cooldown_seconds ago => not in cooldown
        assert!(!is_alert_in_cooldown(1000, 60, 1060));
    }

    // ---- severity_rank ----

    #[test]
    fn test_severity_rank_critical() {
        assert_eq!(severity_rank("critical"), 4);
    }

    #[test]
    fn test_severity_rank_error() {
        assert_eq!(severity_rank("error"), 3);
    }

    #[test]
    fn test_severity_rank_warning() {
        assert_eq!(severity_rank("warning"), 2);
    }

    #[test]
    fn test_severity_rank_info() {
        assert_eq!(severity_rank("info"), 1);
    }

    #[test]
    fn test_severity_rank_unknown() {
        assert_eq!(severity_rank("unknown"), 0);
        assert_eq!(severity_rank(""), 0);
    }

    #[test]
    fn test_severity_rank_ordering() {
        assert!(severity_rank("critical") > severity_rank("error"));
        assert!(severity_rank("error") > severity_rank("warning"));
        assert!(severity_rank("warning") > severity_rank("info"));
        assert!(severity_rank("info") > severity_rank("unknown"));
    }
}

// ==================== 告警导出 / 测试告警（V91 补齐前端契约） ====================

fn csv_field(v: &str) -> String {
    if v.contains(',') || v.contains('"') || v.contains('\n') || v.contains('\r') {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

fn csv_response(body: String, filename: &str) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", filename),
            ),
        ],
        body,
    )
        .into_response()
}

fn export_failure(msg: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(
            header::CONTENT_TYPE,
            "application/json; charset=utf-8".to_string(),
        )],
        format!("{{\"code\":500,\"message\":\"{}\"}}", msg),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct TestAlertRequest {
    pub service_name: Option<String>,
    pub severity: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
    pub channel: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/alerts/export",
    tag = "alerts",
    params(
        ("severity" = Option<String>, Query, description = "严重级别过滤"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("service_name" = Option<String>, Query, description = "服务名过滤")
    ),
    responses((status = 200, description = "告警 CSV 导出", content_type = "text/csv")),
)]
pub async fn export_alerts(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<AlertQueryParams>,
) -> Response {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return export_failure("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("打开告警导出作用域失败: {}", e);
            return export_failure("导出告警失败");
        }
    };

    let fetched = sqlx::query(
        r#"
        SELECT id, service_name, severity, status, title, message,
               acknowledged_at, acknowledged_by, resolved_at, resolved_by, created_at
        FROM public.alerts
        WHERE tenant_id = $1 AND deleted_at IS NULL
          AND ($2::text IS NULL OR severity = $2)
          AND ($3::text IS NULL OR status = $3)
          AND ($4::text IS NULL OR service_name = $4)
        ORDER BY created_at DESC
        LIMIT 10000
        "#,
    )
    .bind(tenant_id)
    .bind(&params.severity)
    .bind(&params.status)
    .bind(&params.service_name)
    .fetch_all(&mut scope)
    .await;

    match fetched {
        Ok(rows) => {
            let mut out = String::from("\u{feff}告警ID,服务,级别,状态,标题,内容,创建时间,确认时间,确认人,解决时间,解决人\n");
            for r in &rows {
                let created: Option<chrono::DateTime<chrono::Utc>> = r.try_get("created_at").ok();
                let acked: Option<chrono::DateTime<chrono::Utc>> =
                    r.try_get("acknowledged_at").ok();
                let resolved: Option<chrono::DateTime<chrono::Utc>> = r.try_get("resolved_at").ok();
                let id: Option<Uuid> = r.try_get("id").ok();
                out.push_str(&format!(
                    "{},{},{},{},{},{},{},{},{},{},{}\n",
                    csv_field(&id.map(|v| v.to_string()).unwrap_or_default()),
                    csv_field(
                        r.try_get::<Option<String>, _>("service_name")
                            .ok()
                            .flatten()
                            .as_deref()
                            .unwrap_or("")
                    ),
                    csv_field(
                        r.try_get::<Option<String>, _>("severity")
                            .ok()
                            .flatten()
                            .as_deref()
                            .unwrap_or("")
                    ),
                    csv_field(
                        r.try_get::<Option<String>, _>("status")
                            .ok()
                            .flatten()
                            .as_deref()
                            .unwrap_or("")
                    ),
                    csv_field(
                        r.try_get::<Option<String>, _>("title")
                            .ok()
                            .flatten()
                            .as_deref()
                            .unwrap_or("")
                    ),
                    csv_field(
                        r.try_get::<Option<String>, _>("message")
                            .ok()
                            .flatten()
                            .as_deref()
                            .unwrap_or("")
                    ),
                    csv_field(&created.map(|v| v.to_rfc3339()).unwrap_or_default()),
                    csv_field(&acked.map(|v| v.to_rfc3339()).unwrap_or_default()),
                    csv_field(
                        r.try_get::<Option<String>, _>("acknowledged_by")
                            .ok()
                            .flatten()
                            .as_deref()
                            .unwrap_or("")
                    ),
                    csv_field(&resolved.map(|v| v.to_rfc3339()).unwrap_or_default()),
                    csv_field(
                        r.try_get::<Option<String>, _>("resolved_by")
                            .ok()
                            .flatten()
                            .as_deref()
                            .unwrap_or("")
                    ),
                ));
            }
            csv_response(out, "alerts.csv")
        }
        Err(e) => {
            tracing::error!("导出告警失败: {}", e);
            export_failure("导出告警失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:write"])),
    path = "/api/monitor/alerts/test",
    tag = "alerts",
    request_body = serde_json::Value,
    responses((status = 200, description = "OK", body = serde_json::Value)),
)]
pub async fn send_test_alert(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<TestAlertRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let severity = req
        .severity
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| matches!(s.as_str(), "info" | "warning" | "error" | "critical"))
        .unwrap_or_else(|| "info".to_string());
    let service_name = req
        .service_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("topems-monitor")
        .to_string();
    let title = req
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("测试告警")
        .to_string();
    let message = req
        .message
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("这是一条由告警测试按钮生成的测试告警，用于验证告警链路。")
        .to_string();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::internal(
            "数据库事务上下文缺失：请求事务未注入",
            sqlx::Error::Protocol("RLS 事务缺失".into()),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("发送测试告警失败", e)),
    };

    let inserted = sqlx::query(
        r#"
        INSERT INTO public.alerts (tenant_id, service_name, severity, status, title, message)
        VALUES ($1, $2, $3, 'active', $4, $5)
        RETURNING id, created_at
        "#,
    )
    .bind(tenant_id)
    .bind(&service_name)
    .bind(&severity)
    .bind(&title)
    .bind(&message)
    .fetch_one(&mut scope)
    .await;

    match inserted {
        Ok(row) => {
            let id: Uuid = row.try_get("id").unwrap_or_default();
            let created_at: Option<chrono::DateTime<chrono::Utc>> = row.try_get("created_at").ok();
            ApiResponse::success(
                serde_json::json!({
                    "alertId": id,
                    "persisted": true,
                    "delivered": false,
                    "channel": req.channel,
                    "createdAt": created_at,
                    "note": "测试告警已落库（public.alerts）；当前未配置邮件/IM 通知渠道，故未投递外部消息"
                }),
                "测试告警已生成",
            )
        }
        Err(e) => ApiResponse::from(TopemsError::internal("发送测试告警失败", e)),
    }
}
