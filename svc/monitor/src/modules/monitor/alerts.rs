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

#[derive(Debug, Serialize, Deserialize, ToSchema, Default)]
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
    #[serde(default)]
    pub config: serde_json::Value,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertRuleRequest {
    pub name: String,
    pub description: Option<String>,
    pub service_name: Option<String>,
    #[serde(default = "default_severity")]
    pub severity: String,
    #[serde(default)]
    pub condition: RuleCondition,
    #[serde(default)]
    pub actions: Vec<RuleAction>,
    pub enabled: Option<bool>,
}

fn default_severity() -> String {
    "warning".to_string()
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
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub channels: Vec<String>,
    #[serde(default)]
    pub subject_template: String,
    #[serde(default)]
    pub body_template: String,
    #[serde(default)]
    pub variables: Vec<String>,
    #[serde(default)]
    pub is_default: bool,
}

/// Alert suppression rule
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SuppressionRule {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub conditions: Vec<SuppressionCondition>,
    #[serde(default = "default_suppression_minutes")]
    pub duration_minutes: i32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_suppression_minutes() -> i32 {
    60
}

fn default_true() -> bool {
    true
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
/// 平台租户（全零 UUID），与 `topems_shared_db::PLATFORM_TENANT_ID` 一致。
/// 常量字符串便于拼入 SQL；`platform_tenant_constants_match` 单测保证两者同步。
const PLATFORM_TENANT_UUID_SQL: &str = "00000000-0000-0000-0000-000000000000";

const ALERT_ITEM_JSON: &str = "jsonb_build_object('id', id, 'tenant_id', tenant_id, 'service_name', service_name, 'severity', severity, 'status', status, 'title', title, 'message', message, 'scope', CASE WHEN tenant_id = '00000000-0000-0000-0000-000000000000'::uuid THEN 'platform' ELSE 'tenant' END, 'timestamp', created_at, 'acknowledged_at', acknowledged_at, 'acknowledged_by', acknowledged_by, 'resolved_at', resolved_at, 'resolved_by', resolved_by)";

/// 列表可见范围：本租户 + 平台级全局告警（平台行只读，写仍受 RLS 写策略限制）。
/// 统计口径不适用本过滤器——/alerts/statistics 仍只统计本租户。
const ALERT_FILTER_SQL: &str =
    "(tenant_id = $1 OR tenant_id = '00000000-0000-0000-0000-000000000000'::uuid) \
     AND deleted_at IS NULL \
     AND ($2::text IS NULL OR severity = ANY(string_to_array($2, ','))) \
     AND ($3::text IS NULL OR status = ANY(string_to_array($3, ','))) \
     AND ($4::text IS NULL OR service_name = $4)";

/// 单条读取的可见范围：本租户 + 平台级全局告警，与 `ALERT_FILTER_SQL` 的可见口径一致。
/// 列表能返回平台级告警（scope=platform），详情/历史/时间线必须同样能读到，否则
/// 前端点进去就是 404。平台行仍只读：写接口另外用超管 + `scope_with_system` 判断。
const ALERT_VISIBLE_SQL: &str =
    "id = $1 AND (tenant_id = $2 OR tenant_id = '00000000-0000-0000-0000-000000000000'::uuid) \
     AND deleted_at IS NULL";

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

    // 计数失败必须出声：42P01（表不存在）曾被 unwrap_or(0) 吞成「0 条告警」，
    // 使 public.alerts 被误删后 13 天无任何报错（2026-12-02 复盘）。
    let total: i64 = match sqlx::query_scalar(assert_sql(format!(
        "SELECT COUNT(*)::bigint FROM public.alerts WHERE {ALERT_FILTER_SQL}"
    )))
    .bind(tenant_id)
    .bind(&severity)
    .bind(&status)
    .bind(&service_name)
    .fetch_one(&mut scope)
    .await
    {
        Ok(total) => total,
        Err(e) => {
            tracing::warn!(error = %e, tenant_id = %tenant_id, "统计告警总数失败");
            return ApiResponse::from(TopemsError::internal("统计告警总数失败", e));
        }
    };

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
        "SELECT {ALERT_ITEM_JSON} AS item FROM public.alerts WHERE {ALERT_VISIBLE_SQL}"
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
    security(("BearerAuth" = ["monitor:alert:update"])),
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
        .map(str::trim)
        .map(str::to_string);
    // public.alerts.status 没有 CHECK 约束，这里不拦就会把任意字符串写进状态列，
    // 前端状态映射与 statistics 的固定计数（active/acknowledged/resolved/...）随之失真。
    if let Some(status) = status.as_deref() {
        if !matches!(
            status,
            "active" | "acknowledged" | "resolved" | "suppressed" | "escalated"
        ) {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "非法告警状态：{status}"
            )));
        }
    }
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
    // 平台级告警（全零租户）只有平台/超管能操作：超管走系统通道，普通租户仍限本租户。
    let is_super = claims.is_superuser;
    let mut scope = match if is_super {
        state.db.scope_with_system(txn).await
    } else {
        state.db.scope_with(txn).await
    } {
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
         WHERE id = $1 AND ($8::bool OR tenant_id = $2) AND deleted_at IS NULL \
         RETURNING {ALERT_ITEM_JSON} AS item"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(&status)
    .bind(&title)
    .bind(&message)
    .bind(&severity)
    .bind(&actor)
    .bind(is_super)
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
    // 同 update_alert：超管可批量处置平台告警，普通租户只能动本租户告警。
    let is_super = claims.is_superuser;
    let mut scope = match if is_super {
        state.db.scope_with_system(txn).await
    } else {
        state.db.scope_with(txn).await
    } {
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
         WHERE ($7::bool OR tenant_id = $1) AND id = ANY($2) AND deleted_at IS NULL \
         RETURNING id",
    )
    .bind(tenant_id)
    .bind(&ids)
    .bind(target_status)
    .bind(stamp_ack)
    .bind(&claims.username)
    .bind(stamp_resolve)
    .bind(is_super)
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
    security(("BearerAuth" = ["monitor:alert:update"])),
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
    security(("BearerAuth" = ["monitor:alert:update"])),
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
    // 与 update_alert 一致：超管可处置平台级告警，普通租户仍只能动本租户的行。
    let is_super = claims.is_superuser;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match if is_super {
        state.db.scope_with_system(txn).await
    } else {
        state.db.scope_with(txn).await
    } {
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
         WHERE id = $1 AND ($7::bool OR tenant_id = $2) AND deleted_at IS NULL \
         RETURNING {ALERT_ITEM_JSON} AS item"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(target_status)
    .bind(stamp_ack)
    .bind(&claims.username)
    .bind(stamp_resolve)
    .bind(is_super)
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
    security(("BearerAuth" = ["monitor:alert:update"])),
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
    security(("BearerAuth" = ["monitor:alert:update"])),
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
    security(("BearerAuth" = ["monitor:alert:update"])),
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
    security(("BearerAuth" = ["monitor:alert:update"])),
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
/// monitor.alert_rules 行的统一 JSON 投影（与 AlertRule 结构字段一一对应）
const RULE_ITEM_JSON: &str = "jsonb_build_object('id', id, 'tenant_id', tenant_id, 'name', name, 'description', description, 'service_name', service_name, 'severity', severity, 'condition', condition_json, 'actions', actions, 'enabled', enabled, 'created_at', created_at, 'updated_at', updated_at)";

fn rule_not_found() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::ResourceNotFound("告警规则不存在".to_string()))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:rule:read"])),
    path = "/api/monitor/rules",
    tag = "alert_rules",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_rules(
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
        Err(e) => return ApiResponse::from(TopemsError::internal("查询告警规则失败", e)),
    };

    let rows = sqlx::query(assert_sql(format!(
        "SELECT {RULE_ITEM_JSON} AS item FROM monitor.alert_rules \
         WHERE tenant_id = $1 AND deleted_at IS NULL ORDER BY created_at DESC"
    )))
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| r.get::<serde_json::Value, _>("item"))
                .collect();
            ApiResponse::success(serde_json::json!(items), "获取规则列表成功")
        }
        Err(e) => {
            tracing::error!("查询告警规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询告警规则失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:rule:create"])),
    path = "/api/monitor/rules",
    request_body = AlertRuleRequest,
    tag = "alert_rules",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_rule(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AlertRuleRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "规则名称不能为空".to_string(),
        ));
    }
    let condition = serde_json::to_value(&req.condition).unwrap_or_else(|_| serde_json::json!({}));
    let actions = serde_json::to_value(&req.actions).unwrap_or_else(|_| serde_json::json!([]));
    let enabled = req.enabled.unwrap_or(true);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建告警规则失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "INSERT INTO monitor.alert_rules \
           (tenant_id, name, description, service_name, severity, condition_json, actions, enabled, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
         RETURNING {RULE_ITEM_JSON} AS item"
    )))
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&req.service_name)
    .bind(&req.severity)
    .bind(&condition)
    .bind(&actions)
    .bind(enabled)
    .bind(&claims.username)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), "规则创建成功"),
        Err(e) => {
            tracing::error!("创建告警规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("创建告警规则失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:rule:read"])),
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
        Err(e) => return ApiResponse::from(TopemsError::internal("查询告警规则失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "SELECT {RULE_ITEM_JSON} AS item FROM monitor.alert_rules \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    )))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            ApiResponse::success(r.get::<serde_json::Value, _>("item"), "获取规则详情成功")
        }
        Ok(None) => rule_not_found(),
        Err(e) => {
            tracing::error!("查询告警规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询告警规则失败", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:rule:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<AlertRuleRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    // 与 create_rule 同一口径：名称必须 trim 后非空，否则 PUT 能把规则改成空名。
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "规则名称不能为空".to_string(),
        ));
    }
    let condition = serde_json::to_value(&req.condition).unwrap_or_else(|_| serde_json::json!({}));
    let actions = serde_json::to_value(&req.actions).unwrap_or_else(|_| serde_json::json!([]));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新告警规则失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "UPDATE monitor.alert_rules SET \
           name = $3, description = $4, service_name = $5, severity = $6, \
           condition_json = $7, actions = $8, enabled = COALESCE($9, enabled), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING {RULE_ITEM_JSON} AS item"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&req.service_name)
    .bind(&req.severity)
    .bind(&condition)
    .bind(&actions)
    .bind(req.enabled)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), "规则更新成功"),
        Ok(None) => rule_not_found(),
        Err(e) => {
            tracing::error!("更新告警规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新告警规则失败", e))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:rule:delete"])),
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
        Err(e) => return ApiResponse::from(TopemsError::internal("删除告警规则失败", e)),
    };

    let row = sqlx::query(
        "UPDATE monitor.alert_rules SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(_)) => {
            ApiResponse::success(serde_json::json!({ "id": id.to_string() }), "规则删除成功")
        }
        Ok(None) => rule_not_found(),
        Err(e) => {
            tracing::error!("删除告警规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("删除告警规则失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:rule:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    toggle_rule_enabled(state, claims, txn_arc, id, true, "规则已启用").await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:rule:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    toggle_rule_enabled(state, claims, txn_arc, id, false, "规则已禁用").await
}

async fn toggle_rule_enabled(
    state: AppState,
    claims: Claims,
    txn_arc: RlsTxnCell,
    id: Uuid,
    enabled: bool,
    success_msg: &'static str,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新规则状态失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "UPDATE monitor.alert_rules SET enabled = $3, updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING {RULE_ITEM_JSON} AS item"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(enabled)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), success_msg),
        Ok(None) => rule_not_found(),
        Err(e) => {
            tracing::error!("更新规则状态失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新规则状态失败", e))
        }
    }
}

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

    let row = sqlx::query(assert_sql(format!(
        "SELECT status, created_at, updated_at, acknowledged_at, acknowledged_by, resolved_at, resolved_by \
         FROM public.alerts WHERE {ALERT_VISIBLE_SQL}"
    )))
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
    let updated_at: Option<chrono::DateTime<chrono::Utc>> = r.try_get("updated_at").ok();
    if let (Some(st), Some(updated)) = (status, updated_at) {
        if !matches!(st.as_str(), "active" | "acknowledged" | "resolved") {
            // 时间取 updated_at（状态变更时刻）。旧实现用 Utc::now()，同一告警每刷新
            // 一次历史页，「当前状态」事件的时间就变成当前时刻，时间线不可信。
            let at = updated.to_rfc3339();
            events.push(serde_json::json!({
                "id": format!("{}-status", id),
                "alert_id": id.to_string(),
                "action": st,
                "event_type": "updated",
                "performed_by": null,
                "created_by": null,
                "performed_at": at,
                "created_at": at,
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

    let row = sqlx::query(assert_sql(format!(
        "SELECT status, created_at, updated_at, acknowledged_at, acknowledged_by, resolved_at, resolved_by \
         FROM public.alerts WHERE {ALERT_VISIBLE_SQL}"
    )))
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

fn default_schedule() -> serde_json::Value {
    serde_json::json!({
        "enabled": false,
        "cron_expression": serde_json::Value::Null,
        "timezone": serde_json::Value::Null,
        "window_start": serde_json::Value::Null,
        "window_end": serde_json::Value::Null
    })
}

fn default_escalation() -> serde_json::Value {
    serde_json::json!({ "enabled": false, "levels": [] })
}

fn default_routing() -> serde_json::Value {
    serde_json::json!({ "rules": [] })
}

/// 读取规则某一高级配置列（schedule / escalation / routing），列空时回默认值
async fn read_rule_config(
    state: &AppState,
    claims: &Claims,
    txn_arc: &RlsTxnCell,
    id: Uuid,
    column: &str,
    default: serde_json::Value,
) -> Result<serde_json::Value, ApiResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return Err(empty_scope_error());
    };
    let mut scope = state
        .db
        .scope_with(txn)
        .await
        .map_err(|e| ApiResponse::from(TopemsError::internal("读取规则配置失败", e)))?;

    let sql = format!(
        "SELECT COALESCE({column}, 'null'::jsonb) AS cfg FROM monitor.alert_rules \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    match row {
        Ok(Some(r)) => {
            let cfg: serde_json::Value = r.try_get("cfg").unwrap_or(serde_json::Value::Null);
            Ok(if cfg.is_null() { default } else { cfg })
        }
        Ok(None) => Err(rule_not_found()),
        Err(e) => {
            tracing::error!("读取规则配置失败: {}", e);
            Err(ApiResponse::from(TopemsError::internal(
                "读取规则配置失败",
                e,
            )))
        }
    }
}

/// 写入规则某一高级配置列，返回落库后的配置
async fn write_rule_config(
    state: &AppState,
    claims: &Claims,
    txn_arc: &RlsTxnCell,
    id: Uuid,
    column: &str,
    value: serde_json::Value,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新规则配置失败", e)),
    };

    let sql = format!(
        "UPDATE monitor.alert_rules SET {column} = $3, updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING COALESCE({column}, 'null'::jsonb) AS cfg"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(tenant_id)
        .bind(&value)
        .fetch_optional(&mut scope)
        .await;

    match row {
        Ok(Some(r)) => ApiResponse::success(r.get::<serde_json::Value, _>("cfg"), "规则配置已更新"),
        Ok(None) => rule_not_found(),
        Err(e) => {
            tracing::error!("更新规则配置失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新规则配置失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:rule:read"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    match read_rule_config(
        &state,
        &claims,
        &txn_arc,
        id,
        "schedule",
        default_schedule(),
    )
    .await
    {
        Ok(cfg) => ApiResponse::success(cfg, "获取定时触发配置成功"),
        Err(resp) => resp,
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:rule:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<ScheduledTrigger>,
) -> ApiResponse<serde_json::Value> {
    if let Some(ref cron) = req.cron_expression {
        if cron.trim().is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "cron 表达式不能为空".to_string(),
            ));
        }
    }
    let value = serde_json::to_value(&req).unwrap_or_else(|_| default_schedule());
    write_rule_config(&state, &claims, &txn_arc, id, "schedule", value).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:rule:read"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    match read_rule_config(
        &state,
        &claims,
        &txn_arc,
        id,
        "escalation",
        default_escalation(),
    )
    .await
    {
        Ok(cfg) => ApiResponse::success(cfg, "获取升级配置成功"),
        Err(resp) => resp,
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:rule:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<AlertEscalation>,
) -> ApiResponse<serde_json::Value> {
    let mut levels = req.levels;
    levels.sort_by_key(|l| l.level);
    for (idx, level) in levels.iter().enumerate() {
        let expected_level = i32::try_from(idx).unwrap_or(i32::MAX).saturating_add(1);
        if level.level != expected_level {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "升级层级必须从 1 连续编号，第 {} 项为 {}",
                expected_level, level.level
            )));
        }
        if level.delay_minutes < 0 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "升级延迟不能为负数".to_string(),
            ));
        }
    }
    let normalized = AlertEscalation {
        enabled: req.enabled,
        levels,
    };
    let value = serde_json::to_value(&normalized).unwrap_or_else(|_| default_escalation());
    write_rule_config(&state, &claims, &txn_arc, id, "escalation", value).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:rule:read"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    match read_rule_config(&state, &claims, &txn_arc, id, "routing", default_routing()).await {
        Ok(cfg) => ApiResponse::success(cfg, "获取路由配置成功"),
        Err(resp) => resp,
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:rule:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<AlertRouting>,
) -> ApiResponse<serde_json::Value> {
    for rule in &req.rules {
        if rule.action.trim().is_empty() || rule.target.trim().is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "路由规则「{}」缺少 action 或 target",
                rule.name
            )));
        }
    }
    let value = serde_json::to_value(&req).unwrap_or_else(|_| default_routing());
    write_rule_config(&state, &claims, &txn_arc, id, "routing", value).await
}

const TEMPLATE_ITEM_JSON: &str = "jsonb_build_object('id', id, 'name', name, 'description', description, 'channels', channels, 'subject_template', subject_template, 'body_template', body_template, 'variables', variables, 'is_default', is_default, 'enabled', enabled, 'created_at', created_at, 'updated_at', updated_at)";

const SUPPRESSION_ITEM_JSON: &str = "jsonb_build_object('id', id, 'name', name, 'description', description, 'conditions', conditions, 'duration_minutes', duration_minutes, 'enabled', enabled, 'created_at', created_at, 'updated_at', updated_at)";

fn template_not_found() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::ResourceNotFound("通知模板不存在".to_string()))
}

fn suppression_not_found() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::ResourceNotFound("抑制规则不存在".to_string()))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/templates",
    tag = "alert_templates",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_templates(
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
        Err(e) => return ApiResponse::from(TopemsError::internal("查询通知模板失败", e)),
    };

    let rows = sqlx::query(assert_sql(format!(
        "SELECT {TEMPLATE_ITEM_JSON} AS item FROM monitor.alert_templates \
         WHERE tenant_id = $1 AND deleted_at IS NULL ORDER BY is_default DESC, created_at DESC"
    )))
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| r.get::<serde_json::Value, _>("item"))
                .collect();
            ApiResponse::success(serde_json::json!(items), "获取模板列表成功")
        }
        Err(e) => {
            tracing::error!("查询通知模板失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询通知模板失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:create"])),
    path = "/api/monitor/templates",
    request_body = AlertTemplate,
    tag = "alert_templates",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AlertTemplate>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "模板名称不能为空".to_string(),
        ));
    }
    if req.channels.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "模板至少要选择一个通知渠道".to_string(),
        ));
    }
    let channels = serde_json::to_value(&req.channels).unwrap_or_else(|_| serde_json::json!([]));
    let variables = serde_json::to_value(&req.variables).unwrap_or_else(|_| serde_json::json!([]));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建通知模板失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "INSERT INTO monitor.alert_templates \
           (tenant_id, name, description, channels, subject_template, body_template, variables, is_default) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         RETURNING {TEMPLATE_ITEM_JSON} AS item"
    )))
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&channels)
    .bind(&req.subject_template)
    .bind(&req.body_template)
    .bind(&variables)
    .bind(req.is_default)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), "模板创建成功"),
        Err(e) => {
            tracing::error!("创建通知模板失败: {}", e);
            ApiResponse::from(TopemsError::internal("创建通知模板失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询通知模板失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "SELECT {TEMPLATE_ITEM_JSON} AS item FROM monitor.alert_templates \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    )))
    .bind(&id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), "获取模板成功"),
        Ok(None) => template_not_found(),
        Err(e) => {
            tracing::error!("查询通知模板失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询通知模板失败", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:alert:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<AlertTemplate>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "模板名称不能为空".to_string(),
        ));
    }
    let channels = serde_json::to_value(&req.channels).unwrap_or_else(|_| serde_json::json!([]));
    let variables = serde_json::to_value(&req.variables).unwrap_or_else(|_| serde_json::json!([]));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新通知模板失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "UPDATE monitor.alert_templates SET \
           name = $3, description = $4, channels = $5, subject_template = $6, \
           body_template = $7, variables = $8, is_default = $9, updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING {TEMPLATE_ITEM_JSON} AS item"
    )))
    .bind(&id)
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&channels)
    .bind(&req.subject_template)
    .bind(&req.body_template)
    .bind(&variables)
    .bind(req.is_default)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), "模板更新成功"),
        Ok(None) => template_not_found(),
        Err(e) => {
            tracing::error!("更新通知模板失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新通知模板失败", e))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:alert:delete"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("删除通知模板失败", e)),
    };

    let row = sqlx::query(
        "UPDATE monitor.alert_templates SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id",
    )
    .bind(&id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(_)) => ApiResponse::success(serde_json::json!({ "id": id }), "模板删除成功"),
        Ok(None) => template_not_found(),
        Err(e) => {
            tracing::error!("删除通知模板失败: {}", e);
            ApiResponse::from(TopemsError::internal("删除通知模板失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
    path = "/api/monitor/suppression",
    tag = "alert_suppression",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_suppression_rules(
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
        Err(e) => return ApiResponse::from(TopemsError::internal("查询抑制规则失败", e)),
    };

    let rows = sqlx::query(assert_sql(format!(
        "SELECT {SUPPRESSION_ITEM_JSON} AS item FROM monitor.alert_suppression_rules \
         WHERE tenant_id = $1 AND deleted_at IS NULL ORDER BY created_at DESC"
    )))
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| r.get::<serde_json::Value, _>("item"))
                .collect();
            ApiResponse::success(serde_json::json!(items), "获取抑制规则列表成功")
        }
        Err(e) => {
            tracing::error!("查询抑制规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询抑制规则失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:alert:create"])),
    path = "/api/monitor/suppression",
    request_body = SuppressionRule,
    tag = "alert_suppression",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_suppression_rule(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<SuppressionRule>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "抑制规则名称不能为空".to_string(),
        ));
    }
    if req.duration_minutes <= 0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "抑制时长必须大于 0 分钟".to_string(),
        ));
    }
    let conditions =
        serde_json::to_value(&req.conditions).unwrap_or_else(|_| serde_json::json!([]));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建抑制规则失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "INSERT INTO monitor.alert_suppression_rules \
           (tenant_id, name, description, conditions, duration_minutes, enabled) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING {SUPPRESSION_ITEM_JSON} AS item"
    )))
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&conditions)
    .bind(req.duration_minutes)
    .bind(req.enabled)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(r) => ApiResponse::success(r.get::<serde_json::Value, _>("item"), "抑制规则创建成功"),
        Err(e) => {
            tracing::error!("创建抑制规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("创建抑制规则失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:alert:read"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询抑制规则失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "SELECT {SUPPRESSION_ITEM_JSON} AS item FROM monitor.alert_suppression_rules \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    )))
    .bind(&id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            ApiResponse::success(r.get::<serde_json::Value, _>("item"), "获取抑制规则成功")
        }
        Ok(None) => suppression_not_found(),
        Err(e) => {
            tracing::error!("查询抑制规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询抑制规则失败", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:alert:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<SuppressionRule>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "抑制规则名称不能为空".to_string(),
        ));
    }
    if req.duration_minutes <= 0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "抑制时长必须大于 0 分钟".to_string(),
        ));
    }
    let conditions =
        serde_json::to_value(&req.conditions).unwrap_or_else(|_| serde_json::json!([]));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新抑制规则失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "UPDATE monitor.alert_suppression_rules SET \
           name = $3, description = $4, conditions = $5, duration_minutes = $6, \
           enabled = $7, updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING {SUPPRESSION_ITEM_JSON} AS item"
    )))
    .bind(&id)
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&conditions)
    .bind(req.duration_minutes)
    .bind(req.enabled)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            ApiResponse::success(r.get::<serde_json::Value, _>("item"), "抑制规则更新成功")
        }
        Ok(None) => suppression_not_found(),
        Err(e) => {
            tracing::error!("更新抑制规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新抑制规则失败", e))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:alert:delete"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("删除抑制规则失败", e)),
    };

    let row = sqlx::query(
        "UPDATE monitor.alert_suppression_rules SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id",
    )
    .bind(&id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(_)) => ApiResponse::success(serde_json::json!({ "id": id }), "抑制规则删除成功"),
        Ok(None) => suppression_not_found(),
        Err(e) => {
            tracing::error!("删除抑制规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("删除抑制规则失败", e))
        }
    }
}

const ADVANCED_RULE_JSON: &str = r#"jsonb_build_object(
    'basic', jsonb_build_object(
        'id', id, 'tenant_id', tenant_id, 'name', name, 'description', description,
        'service_name', service_name, 'severity', severity, 'condition', condition_json,
        'actions', actions, 'enabled', enabled, 'created_at', created_at, 'updated_at', updated_at
    ),
    'scheduled_trigger', COALESCE(schedule, '{"enabled": false}'::jsonb),
    'escalation', COALESCE(escalation, '{"enabled": false, "levels": []}'::jsonb),
    'routing', COALESCE(routing, '{"rules": []}'::jsonb),
    'template', template,
    'suppression', suppression
)"#;

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:rule:read"])),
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
        Err(e) => return ApiResponse::from(TopemsError::internal("查询高级规则配置失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "SELECT {ADVANCED_RULE_JSON} AS item FROM monitor.alert_rules \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    )))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => ApiResponse::success(
            r.get::<serde_json::Value, _>("item"),
            "获取高级规则配置成功",
        ),
        Ok(None) => rule_not_found(),
        Err(e) => {
            tracing::error!("查询高级规则配置失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询高级规则配置失败", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:rule:update"])),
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
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let basic = req.get("basic").cloned().unwrap_or(serde_json::json!({}));

    let name = basic
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let description = basic
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let service_name = basic
        .get("service_name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let severity = basic
        .get("severity")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let condition = basic.get("condition").filter(|v| !v.is_null()).cloned();
    let actions = basic.get("actions").filter(|v| !v.is_null()).cloned();
    let enabled = basic.get("enabled").and_then(|v| v.as_bool());
    let schedule = req
        .get("scheduled_trigger")
        .filter(|v| !v.is_null())
        .cloned();
    let escalation = req.get("escalation").filter(|v| !v.is_null()).cloned();
    let routing = req.get("routing").filter(|v| !v.is_null()).cloned();
    let template = req.get("template").filter(|v| !v.is_null()).cloned();
    let suppression = req.get("suppression").filter(|v| !v.is_null()).cloned();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新高级规则配置失败", e)),
    };

    let row = sqlx::query(assert_sql(format!(
        "UPDATE monitor.alert_rules SET \
           name = COALESCE($3::text, name), \
           description = COALESCE($4::text, description), \
           service_name = COALESCE($5::text, service_name), \
           severity = COALESCE($6::text, severity), \
           condition_json = COALESCE($7::jsonb, condition_json), \
           actions = COALESCE($8::jsonb, actions), \
           enabled = COALESCE($9::bool, enabled), \
           schedule = COALESCE($10::jsonb, schedule), \
           escalation = COALESCE($11::jsonb, escalation), \
           routing = COALESCE($12::jsonb, routing), \
           template = COALESCE($13::jsonb, template), \
           suppression = COALESCE($14::jsonb, suppression), \
           updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
         RETURNING {ADVANCED_RULE_JSON} AS item"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(name)
    .bind(description)
    .bind(service_name)
    .bind(severity)
    .bind(condition)
    .bind(actions)
    .bind(enabled)
    .bind(schedule)
    .bind(escalation)
    .bind(routing)
    .bind(template)
    .bind(suppression)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => {
            ApiResponse::success(r.get::<serde_json::Value, _>("item"), "高级规则配置已更新")
        }
        Ok(None) => rule_not_found(),
        Err(e) => {
            tracing::error!("更新高级规则配置失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新高级规则配置失败", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    // ---- 平台租户常量 ----

    #[test]
    fn platform_tenant_constants_match() {
        // SQL 里拼的是字面量，必须与 shared-db 的常量严格一致
        assert_eq!(
            PLATFORM_TENANT_UUID_SQL,
            topems_shared_db::PLATFORM_TENANT_ID.to_string()
        );
        assert!(PLATFORM_TENANT_UUID_SQL.ends_with("0000"));
    }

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
    security(("BearerAuth" = ["monitor:alert:create"])),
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
