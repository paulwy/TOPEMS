use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::services::list_services,
        crate::modules::todos::get_todos,
        crate::modules::todos::add_todo,
        crate::modules::todos::complete_todo,
        crate::modules::todos::delete_todo,
        crate::modules::user::get_user_info,
        crate::modules::dashboard::get_dashboard_stats,
        crate::modules::dashboard::get_cache_stats,
        crate::modules::dashboard::get_quick_access,
        crate::modules::dashboard::add_quick_access,
        crate::modules::dashboard::remove_quick_access,
        crate::modules::search::global_search,
        crate::modules::search::search_suggestions,
        crate::modules::announcements::get_announcements,
        crate::modules::announcements::create_announcement,
        crate::modules::announcements::get_announcement,
        crate::modules::announcements::update_announcement,
        crate::modules::announcements::delete_announcement,
        crate::modules::notifications::get_notifications,
        crate::modules::notifications::mark_notification_read,
        crate::modules::notifications::mark_all_notifications_read,
        crate::modules::navigation::get_navigation_menu,
        crate::modules::navigation::get_pinned_apps,
        crate::modules::navigation::add_pinned_app,
        crate::modules::monitoring::get_monitoring_services,
        crate::modules::monitoring::get_monitoring_metrics,
        crate::modules::monitoring::get_monitoring_alerts,
        crate::modules::aggregation::get_business_stats,
        crate::modules::aggregation::get_unified_todos,
        crate::modules::monitoring::acknowledge_alert,
        crate::modules::navigation::remove_pinned_app,
        crate::modules::portal_plugin::plugin_health_check,
        crate::modules::quick_actions::execute_quick_action,
        crate::modules::help::faq::list_faqs,
        crate::modules::help::faq::get_faq,
        crate::modules::help::faq::create_faq,
        crate::modules::help::faq::update_faq,
        crate::modules::help::faq::delete_faq,
        crate::modules::help::faq::get_faq_categories,
        crate::modules::help::guide::list_guides,
        crate::modules::help::guide::get_guide,
        crate::modules::help::guide::create_guide,
        crate::modules::help::guide::add_lesson,
        crate::modules::help::guide::get_guide_categories,
        crate::modules::quick_actions::get_quick_actions,
        crate::modules::quick_actions::get_favorite_actions,
        crate::modules::quick_actions::toggle_favorite_action,
        crate::modules::settings::get_user_settings,
        crate::modules::settings::update_user_settings,
        crate::modules::settings::reset_user_settings,
        crate::modules::settings::get_available_themes,
        crate::modules::settings::get_available_languages,

        _doc_portal_announcements_pinned,
        _doc_portal_announcements_pin,
        _doc_portal_navigation_pinned_reorder,
        _doc_portal_monitoring_logs,
        _doc_portal_graphql_security_field_permissions_delete,
        _doc_portal_graphql_security_masking_rules_delete,
        _doc_portal_graphql_audit_logs_get,
        _doc_portal_graphql_cache_version_get,
        _doc_portal_graphql_events_get,
        _doc_portal_graphql_ops_auto_approval_policy_get,
        _doc_portal_graphql_ops_discovered_queries_get,
        _doc_portal_graphql_ops_performance_analysis_get,
        _doc_portal_graphql_ops_performance_tuning_get,
        _doc_portal_graphql_ops_security_report_get,
        _doc_portal_graphql_ops_whitelist_health_get,
        _doc_portal_graphql_security_blacklist_get,
        _doc_portal_graphql_security_config_get,
        _doc_portal_graphql_security_data_change_audits_get,
        _doc_portal_graphql_security_events_get,
        _doc_portal_graphql_security_field_access_audits_get,
        _doc_portal_graphql_security_field_permissions_get,
        _doc_portal_graphql_security_masking_rules_get,
        _doc_portal_graphql_security_stats_get,
        _doc_portal_graphql_subscription_stats_get,
        _doc_portal_graphql_whitelist_get,
        _doc_portal_graphql_ops_auto_approval_scan_post,
        _doc_portal_graphql_ops_discovered_queries_hash_approve_post,
        _doc_portal_graphql_ops_discovered_queries_hash_reject_post,
        _doc_portal_graphql_security_blacklist_add_post,
        _doc_portal_graphql_security_blacklist_remove_post,
        _doc_portal_graphql_security_field_permissions_post,
        _doc_portal_graphql_security_masking_rules_post,
        _doc_portal_graphql_whitelist_add_post,
        _doc_portal_graphql_ops_auto_approval_policy_put,
        _doc_portal_graphql_security_config_put,
    ),
    tags(
        (name = "Portal", description = "门户"),
        (name = "Dashboard", description = "仪表盘"),
        (name = "Search", description = "全局搜索"),
        (name = "Todo", description = "待办聚合"),
        (name = "Navigation", description = "导航"),
        (name = "Monitoring", description = "监控"),
        (name = "Plugins", description = "插件"),
        (name = "QuickActions", description = "快捷操作"),
        (name = "Health", description = "健康检查"),
    ),
    info(
        title = "TOPEMS-portal API",
        version = "1.0.0",
        description = "TOPEMS 门户服务 - BFF 聚合层、仪表盘、全局搜索、待办聚合",
    ),
    servers(
        (url = "http://localhost:8063", description = "本地开发环境"),
    )
)]
pub struct ApiDoc;

// ==================== portal 4 条端点文档补齐（2026-12-02）====================
// announcements/pinned、announcements/{id}/pin、navigation/pinned/reorder、monitoring/logs
// 均为 embedded.rs 挂载的真实端点，实测 200 存活。graphiql 为 GraphQL 调试页（同 swagger UI）豁免。
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/portal/announcements/pinned",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/announcements/pinned"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_announcements_pinned() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/announcements/{id}/pin",
    tag = "Portal",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/portal/announcements/{id}/pin"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_announcements_pin() {}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/portal/navigation/pinned/reorder",
    tag = "Portal",
    responses((status = 200, description = "put /api/portal/navigation/pinned/reorder"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_navigation_pinned_reorder() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/monitoring/logs",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/monitoring/logs"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_monitoring_logs() {}

/// 文档用：DELETE /api/portal/graphql/security/field-permissions
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-permissions",
    tag = "Portal",
    responses((status = 200, description = "delete /api/portal/graphql/security/field-permissions"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_field_permissions_delete() {}

/// 文档用：DELETE /api/portal/graphql/security/masking-rules
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/masking-rules",
    tag = "Portal",
    responses((status = 200, description = "delete /api/portal/graphql/security/masking-rules"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_masking_rules_delete() {}

/// 文档用：GET /api/portal/graphql/audit-logs
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/audit-logs",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/audit-logs"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_audit_logs_get() {}

/// 文档用：GET /api/portal/graphql/cache-version
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/cache-version",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/cache-version"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_cache_version_get() {}

/// 文档用：GET /api/portal/graphql/events
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/events",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/events"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_events_get() {}

/// 文档用：GET /api/portal/graphql/ops/auto-approval-policy
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/auto-approval-policy",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/auto-approval-policy"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_auto_approval_policy_get() {}

/// 文档用：GET /api/portal/graphql/ops/discovered-queries
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/discovered-queries",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/discovered-queries"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_discovered_queries_get() {}

/// 文档用：GET /api/portal/graphql/ops/performance-analysis
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/performance-analysis",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/performance-analysis"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_performance_analysis_get() {}

/// 文档用：GET /api/portal/graphql/ops/performance-tuning
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/performance-tuning",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/performance-tuning"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_performance_tuning_get() {}

/// 文档用：GET /api/portal/graphql/ops/security-report
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/security-report",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/security-report"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_security_report_get() {}

/// 文档用：GET /api/portal/graphql/ops/whitelist-health
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/whitelist-health",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/ops/whitelist-health"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_whitelist_health_get() {}

/// 文档用：GET /api/portal/graphql/security/blacklist
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/blacklist",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/blacklist"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_blacklist_get() {}

/// 文档用：GET /api/portal/graphql/security/config
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/config",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/config"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_config_get() {}

/// 文档用：GET /api/portal/graphql/security/data-change-audits
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/data-change-audits",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/data-change-audits"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_data_change_audits_get() {}

/// 文档用：GET /api/portal/graphql/security/events
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/events",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/events"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_events_get() {}

/// 文档用：GET /api/portal/graphql/security/field-access-audits
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-access-audits",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/field-access-audits"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_field_access_audits_get() {}

/// 文档用：GET /api/portal/graphql/security/field-permissions
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-permissions",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/field-permissions"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_field_permissions_get() {}

/// 文档用：GET /api/portal/graphql/security/masking-rules
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/masking-rules",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/masking-rules"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_masking_rules_get() {}

/// 文档用：GET /api/portal/graphql/security/stats
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/stats",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/security/stats"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_stats_get() {}

/// 文档用：GET /api/portal/graphql/subscription-stats
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/subscription-stats",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/subscription-stats"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_subscription_stats_get() {}

/// 文档用：GET /api/portal/graphql/whitelist
#[utoipa::path(
    get,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/whitelist",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/graphql/whitelist"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_whitelist_get() {}

/// 文档用：POST /api/portal/graphql/ops/auto-approval/scan
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/auto-approval/scan",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/ops/auto-approval/scan"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_auto_approval_scan_post() {}

/// 文档用：POST /api/portal/graphql/ops/discovered-queries/{hash}/approve
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/discovered-queries/{hash}/approve",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/ops/discovered-queries/{hash}/approve"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_discovered_queries_hash_approve_post() {}

/// 文档用：POST /api/portal/graphql/ops/discovered-queries/{hash}/reject
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/discovered-queries/{hash}/reject",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/ops/discovered-queries/{hash}/reject"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_discovered_queries_hash_reject_post() {}

/// 文档用：POST /api/portal/graphql/security/blacklist/add
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/blacklist/add",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/blacklist/add"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_blacklist_add_post() {}

/// 文档用：POST /api/portal/graphql/security/blacklist/remove
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/blacklist/remove",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/blacklist/remove"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_blacklist_remove_post() {}

/// 文档用：POST /api/portal/graphql/security/field-permissions
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/field-permissions",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/field-permissions"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_field_permissions_post() {}

/// 文档用：POST /api/portal/graphql/security/masking-rules
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/masking-rules",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/security/masking-rules"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_masking_rules_post() {}

/// 文档用：POST /api/portal/graphql/whitelist/add
#[utoipa::path(
    post,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/whitelist/add",
    tag = "Portal",
    responses((status = 200, description = "post /api/portal/graphql/whitelist/add"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_whitelist_add_post() {}

/// 文档用：PUT /api/portal/graphql/ops/auto-approval-policy
#[utoipa::path(
    put,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/ops/auto-approval-policy",
    tag = "Portal",
    responses((status = 200, description = "put /api/portal/graphql/ops/auto-approval-policy"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_ops_auto_approval_policy_put() {}

/// 文档用：PUT /api/portal/graphql/security/config
#[utoipa::path(
    put,
    security(("BearerAuth" = ["portal:admin"])),
    path = "/api/portal/graphql/security/config",
    tag = "Portal",
    responses((status = 200, description = "put /api/portal/graphql/security/config"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_graphql_security_config_put() {}
