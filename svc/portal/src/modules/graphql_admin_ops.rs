//! portal GraphQL 管理面/运维面 REST 端点 handler。
//!
//! 这些端点原为 `embedded.rs` 里的内联闭包，为让 utoipa 注解可挂载，
//! 在此抽出为命名 handler（闭包正文原样迁移，路由改指本模块）。
#![allow(clippy::too_many_lines)]

use axum::response::{IntoResponse, Response};

/// GraphQL JSON 数字是 i64，策略字段（次数/深度/复杂度/数量/小时）落到 i32：
/// 越界按符号饱和，避免静默截断（负数翻正、大数翻负）。
fn saturating_i32(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v.is_negative() { i32::MIN } else { i32::MAX })
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-permissions",
    tag = "Portal",
    responses((status = 200, description = "delete /api/portal/graphql/security/field-permissions"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_field_permissions_delete(
    body: axum::Json<serde_json::Value>,
) -> Response {
    let __resp = (async move {
        let entity_type = body
            .get("entity_type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let field_name = body
            .get("field_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let success =
            crate::modules::graphql_schema::remove_field_permission(&entity_type, &field_name);
        axum::Json(serde_json::json!({
            "success": success,
            "entity_type": entity_type,
            "field_name": field_name,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/masking-rules",
    tag = "Portal",
    responses((status = 200, description = "delete /api/portal/graphql/security/masking-rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_masking_rules_delete(
    body: axum::Json<serde_json::Value>,
) -> Response {
    let __resp = (async move {
        let entity_type = body
            .get("entity_type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let field_name = body
            .get("field_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let success =
            crate::modules::graphql_schema::remove_masking_rule(&entity_type, &field_name);
        axum::Json(serde_json::json!({
            "success": success,
            "entity_type": entity_type,
            "field_name": field_name,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/audit-logs",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/audit-logs"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_audit_logs_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let limit: usize = params
            .get("limit")
            .and_then(|s| s.parse().ok())
            .unwrap_or(50)
            .min(1000);
        let logs = crate::modules::graphql_schema::get_query_audit_logs(limit);
        let total = crate::modules::graphql_schema::get_audit_log_count();
        axum::Json(serde_json::json!({
            "logs": logs,
            "count": logs.len(),
            "total": total,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/cache-version",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/cache-version"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_cache_version_get() -> Response {
    let __resp = (async move {
        let version = crate::modules::graphql_schema::get_cache_version();
        (
            [(axum::http::header::CACHE_CONTROL, "no-cache")],
            axum::Json(serde_json::json!({ "cache_version": version })),
        )
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/events",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/events"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_events_get() -> Response {
    let __resp = (async move {
        axum::Json(serde_json::json!({
            "channels": [
                {
                    "name": "service_health_changed",
                    "description": "服务健康状态变化（每 30 秒推送）",
                    "filter": null,
                },
                {
                    "name": "master_data_changed",
                    "description": "主数据变更事件（客户/供应商/物料/员工等）",
                    "filter": "domain (可选)",
                },
                {
                    "name": "notification_received",
                    "description": "通知接收事件",
                    "filter": "user_id (必填)",
                },
                {
                    "name": "workflow_task_assigned",
                    "description": "工作流任务分配事件",
                    "filter": "assignee_id (必填)",
                },
                {
                    "name": "order_status_changed",
                    "description": "订单状态变更事件",
                    "filter": "order_type (可选)",
                },
            ],
            "websocket_url": "/api/portal/graphql/ws",
            "timestamp": chrono::Utc::now().to_rfc3339(),
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/auto-approval-policy",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/auto-approval-policy"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_auto_approval_policy_get() -> Response {
    let __resp = (async move {
        let policy = crate::modules::graphql_schema::get_auto_approval_policy();
        axum::Json(policy)
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/discovered-queries",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/discovered-queries"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_discovered_queries_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let status = params.get("status").cloned();
        let status_enum = status.as_deref().and_then(|s| match s {
            "new" => Some(crate::modules::graphql_schema::DiscoveryStatus::New),
            "under_review" => Some(crate::modules::graphql_schema::DiscoveryStatus::UnderReview),
            "approved" => Some(crate::modules::graphql_schema::DiscoveryStatus::Approved),
            "rejected" => Some(crate::modules::graphql_schema::DiscoveryStatus::Rejected),
            _ => None,
        });
        let queries = crate::modules::graphql_schema::get_discovered_queries(status_enum);
        axum::Json(serde_json::json!({
            "queries": queries,
            "count": queries.len(),
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/performance-analysis",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/performance-analysis"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_performance_analysis_get() -> Response {
    let __resp = (async move {
        let analysis = crate::modules::graphql_schema::get_performance_analysis();
        axum::Json(analysis)
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/performance-tuning",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/performance-tuning"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_performance_tuning_get() -> Response {
    let __resp = (async move {
        let suggestions = crate::modules::graphql_schema::get_performance_tuning_suggestions();
        axum::Json(serde_json::json!({
            "suggestions": suggestions,
            "count": suggestions.len(),
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/security-report",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/security-report"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_security_report_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let period = params
            .get("period")
            .cloned()
            .unwrap_or_else(|| "daily".to_string());
        let report = crate::modules::graphql_schema::generate_security_report(&period);
        axum::Json(report)
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/whitelist-health",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/whitelist-health"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_whitelist_health_get() -> Response {
    let __resp = (async move {
        let health = crate::modules::graphql_schema::get_whitelist_health();
        axum::Json(health)
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/blacklist",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/blacklist"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_blacklist_get() -> Response {
    let __resp = (async move {
        let list = crate::modules::graphql_schema::get_ip_blacklist();
        let size = crate::modules::graphql_schema::get_ip_blacklist_size();
        axum::Json(serde_json::json!({
            "blacklist": list,
            "size": size,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/config",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/config"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_config_get() -> Response {
    let __resp = (async move {
        let config = crate::modules::graphql_schema::get_security_config();
        axum::Json(config)
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/data-change-audits",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/data-change-audits"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_data_change_audits_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let limit = params
            .get("limit")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(100);
        let entity_type = params.get("entity_type").cloned();
        let audits =
            crate::modules::graphql_schema::get_data_change_audits(limit, entity_type.as_deref());
        let total = crate::modules::graphql_schema::get_data_change_audit_count();
        axum::Json(serde_json::json!({
            "audits": audits,
            "count": audits.len(),
            "total": total,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/events",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/events"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_events_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let limit: usize = params
            .get("limit")
            .and_then(|s| s.parse().ok())
            .unwrap_or(50)
            .min(500);
        let events = crate::modules::graphql_schema::get_security_events(limit);
        let total = crate::modules::graphql_schema::get_security_event_count();
        axum::Json(serde_json::json!({
            "events": events,
            "count": events.len(),
            "total": total,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-access-audits",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/field-access-audits"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_field_access_audits_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let limit = params
            .get("limit")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(100);
        let entity_type = params.get("entity_type").cloned();
        let audits =
            crate::modules::graphql_schema::get_field_access_audits(limit, entity_type.as_deref());
        let total = crate::modules::graphql_schema::get_field_access_audit_count();
        axum::Json(serde_json::json!({
            "audits": audits,
            "count": audits.len(),
            "total": total,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-permissions",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/field-permissions"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_field_permissions_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let entity_type = params.get("entity_type").cloned();
        let permissions =
            crate::modules::graphql_schema::get_field_permissions(entity_type.as_deref());
        axum::Json(serde_json::json!({
            "permissions": permissions,
            "count": permissions.len(),
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/masking-rules",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/masking-rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_masking_rules_get(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let __resp = (async move {
        let entity_type = params.get("entity_type").cloned();
        let rules = crate::modules::graphql_schema::get_masking_rules(entity_type.as_deref());
        axum::Json(serde_json::json!({
            "rules": rules,
            "count": rules.len(),
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/stats",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/stats"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_stats_get() -> Response {
    let __resp = (async move {
        let stats = crate::modules::graphql_schema::get_security_stats();
        axum::Json(stats)
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/subscription-stats",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/subscription-stats"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_subscription_stats_get() -> Response {
    let __resp = (async move {
        let ws_connections = crate::embedded::get_ws_connection_count();
        let active_subscriptions = crate::modules::graphql_schema::get_active_subscriptions();
        axum::Json(serde_json::json!({
            "ws_connections": ws_connections,
            "active_subscriptions": active_subscriptions,
            "timestamp": chrono::Utc::now().to_rfc3339(),
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/whitelist",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/whitelist"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_whitelist_get() -> Response {
    let __resp = (async move {
        let enabled = crate::modules::graphql_schema::is_whitelist_enabled();
        let size = crate::modules::graphql_schema::get_whitelist_size();
        let preview = crate::modules::graphql_schema::get_whitelist_preview(10);
        axum::Json(serde_json::json!({
            "enabled": enabled,
            "size": size,
            "preview": preview,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/auto-approval/scan",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/ops/auto-approval/scan"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_auto_approval_scan_post() -> Response {
    let __resp = (async move {
        let approved = crate::modules::graphql_schema::run_auto_approval_scan();
        axum::Json(serde_json::json!({
            "success": true,
            "approved_count": approved,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/discovered-queries/{hash}/approve",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/ops/discovered-queries/{hash}/approve"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_discovered_queries_hash_approve_post(
    axum::extract::Path(hash): axum::extract::Path<String>,
) -> Response {
    let __resp = (async move {
        let success =
            crate::modules::graphql_schema::approve_discovered_query(&hash, Some("admin"));
        axum::Json(serde_json::json!({
            "success": success,
            "hash": hash,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/discovered-queries/{hash}/reject",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/ops/discovered-queries/{hash}/reject"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_discovered_queries_hash_reject_post(
    axum::extract::Path(hash): axum::extract::Path<String>,
) -> Response {
    let __resp = (async move {
        let success = crate::modules::graphql_schema::reject_discovered_query(&hash, Some("admin"));
        axum::Json(serde_json::json!({
            "success": success,
            "hash": hash,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/blacklist/add",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/blacklist/add"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_blacklist_add_post(body: axum::Json<serde_json::Value>) -> Response {
    let __resp = (async move {
        let ip = body
            .get("ip")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        match ip {
            Some(ip_addr) => {
                crate::modules::graphql_schema::add_to_ip_blacklist(ip_addr.clone());
                axum::Json(serde_json::json!({
                    "success": true,
                    "ip": ip_addr,
                    "size": crate::modules::graphql_schema::get_ip_blacklist_size(),
                }))
            }
            None => axum::Json(serde_json::json!({
                "success": false,
                "error": "Missing 'ip' field in request body",
            })),
        }
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/blacklist/remove",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/blacklist/remove"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_blacklist_remove_post(
    body: axum::Json<serde_json::Value>,
) -> Response {
    let __resp = (async move {
        let ip = body
            .get("ip")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        match ip {
            Some(ip_addr) => {
                crate::modules::graphql_schema::remove_from_ip_blacklist(&ip_addr);
                axum::Json(serde_json::json!({
                    "success": true,
                    "ip": ip_addr,
                    "size": crate::modules::graphql_schema::get_ip_blacklist_size(),
                }))
            }
            None => axum::Json(serde_json::json!({
                "success": false,
                "error": "Missing 'ip' field in request body",
            })),
        }
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-permissions",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/field-permissions"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_field_permissions_post(
    body: axum::Json<serde_json::Value>,
) -> Response {
    let __resp = (async move {
        use crate::modules::graphql_schema::{set_field_permission, FieldPermission};
        let entity_type = body
            .get("entity_type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let field_name = body
            .get("field_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let allowed_roles = body
            .get("allowed_roles")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let denied_roles = body
            .get("denied_roles")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let condition = body
            .get("condition")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let perm = FieldPermission {
            entity_type,
            field_name,
            allowed_roles,
            denied_roles,
            condition,
        };
        set_field_permission(perm.clone());
        axum::Json(serde_json::json!({ "success": true, "permission": perm }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/masking-rules",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/masking-rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_masking_rules_post(body: axum::Json<serde_json::Value>) -> Response {
    let __resp = (async move {
        use crate::modules::graphql_schema::{set_masking_rule, MaskType, MaskingRule};
        let entity_type = body
            .get("entity_type")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let field_name = body
            .get("field_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mask_type = body
            .get("mask_type")
            .and_then(|v| v.as_str())
            .map(MaskType::from_str)
            .unwrap_or(MaskType::Full);
        let exempt_roles = body
            .get("exempt_roles")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let rule = MaskingRule {
            entity_type,
            field_name,
            mask_type,
            exempt_roles,
        };
        set_masking_rule(rule.clone());
        axum::Json(serde_json::json!({ "success": true, "rule": rule }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/whitelist/add",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/whitelist/add"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_whitelist_add_post(body: axum::Json<serde_json::Value>) -> Response {
    let __resp = (async move {
        let hash = body
            .get("hash")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        match hash {
            Some(h) => {
                crate::modules::graphql_schema::add_to_whitelist(h.clone());
                axum::Json(serde_json::json!({
                    "success": true,
                    "hash": h,
                    "size": crate::modules::graphql_schema::get_whitelist_size(),
                }))
            }
            None => axum::Json(serde_json::json!({
                "success": false,
                "error": "Missing 'hash' field in request body",
            })),
        }
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    put,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/auto-approval-policy",
    tag = "Portal",
    responses((status = 200, description = "put /api/portal/graphql/ops/auto-approval-policy"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_ops_auto_approval_policy_put(body: axum::Json<serde_json::Value>) -> Response {
    let __resp = (async move {
        use crate::modules::graphql_schema::AutoApprovalPolicyInput;
        let input = AutoApprovalPolicyInput {
            enabled: body.get("enabled").and_then(|v| v.as_bool()),
            min_calls_for_auto: body
                .get("min_calls_for_auto")
                .and_then(|v| v.as_i64())
                .map(saturating_i32),
            max_depth_for_auto: body
                .get("max_depth_for_auto")
                .and_then(|v| v.as_i64())
                .map(saturating_i32),
            max_complexity_for_auto: body.get("max_complexity_for_auto").and_then(|v| v.as_f64()),
            unique_sources_min: body
                .get("unique_sources_min")
                .and_then(|v| v.as_i64())
                .map(saturating_i32),
            min_age_hours: body
                .get("min_age_hours")
                .and_then(|v| v.as_i64())
                .map(saturating_i32),
        };
        let success = crate::modules::graphql_schema::update_auto_approval_policy(input);
        let policy = crate::modules::graphql_schema::get_auto_approval_policy();
        axum::Json(serde_json::json!({
            "success": success,
            "policy": policy,
        }))
    })
    .await;
    __resp.into_response()
}

// gate: admin-only —— 路由层 require_permission("portal:admin")（embedded.rs admin_ops_routes，与 graphql_ops_routes 同栈）。
#[utoipa::path(
    put,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/config",
    tag = "Portal",
    responses((status = 200, description = "put /api/portal/graphql/security/config"), (status = 500, description = "服务内部错误")),
)]
pub async fn graphql_security_config_put(body: axum::Json<serde_json::Value>) -> Response {
    let __resp = (async move {
        use crate::modules::graphql_schema::{update_security_config, SecurityConfig};
        let current = crate::modules::graphql_schema::get_security_config();
        let new_config = SecurityConfig {
            field_permissions_enabled: body
                .get("field_permissions_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(current.field_permissions_enabled),
            data_masking_enabled: body
                .get("data_masking_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(current.data_masking_enabled),
            field_audit_enabled: body
                .get("field_audit_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(current.field_audit_enabled),
            data_change_audit_enabled: body
                .get("data_change_audit_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(current.data_change_audit_enabled),
            default_deny: body
                .get("default_deny")
                .and_then(|v| v.as_bool())
                .unwrap_or(current.default_deny),
            audit_sensitive_fields_only: body
                .get("audit_sensitive_fields_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(current.audit_sensitive_fields_only),
        };
        let config = update_security_config(new_config);
        axum::Json(serde_json::json!({ "success": true, "config": config }))
    })
    .await;
    __resp.into_response()
}
