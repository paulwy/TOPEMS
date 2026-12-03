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
    security(("BearerAuth" = [])),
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
    security(("BearerAuth" = [])),
    path = "/api/portal/monitoring/logs",
    tag = "Portal",
    responses((status = 200, description = "get /api/portal/monitoring/logs"), (status = 500, description = "服务内部错误")),
)]
fn _doc_portal_monitoring_logs() {}
