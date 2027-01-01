//! TOPEMS Plugin Registry（插件注册、发布、版本、元数据）最小 OpenAPI 文档骨架
use utoipa::OpenApi;

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// =============================================================================

fn _home() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:read"])),
    path = "/health",
    tag = "plugin-registry",
    responses((status = 200, description = "health OK")),
)]
fn _health() {}

fn _detailed_health() {}

// 别名路由：`/plugins/my` 与 `/plugin/tenant/my/plugins` 是同一个 handler
// （tenant_plugins::list_my_plugins），utoipa 只能声明一个 path，另一条走占位函数。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:read"])),
    path = "/api/plugins/my",
    tag = "tenant_plugins",
    responses((status = 200, description = "list_my_plugins OK"))
)]
fn _plugins_my_get() {}

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::plugin::handlers::runtime::register_plugin,
        crate::modules::plugin::handlers::runtime::update_plugin_status,
        crate::modules::plugin::handlers::runtime::get_plugin_status,
        crate::modules::plugin::handlers::runtime::unregister_plugin,
        crate::modules::plugin::handlers::runtime::list_plugins_with_status,
        crate::modules::plugin::handlers::runtime::get_navigation_config,
        crate::modules::plugin::handlers::upgrade_workflow::start_plugin_upgrade,
        crate::modules::plugin::handlers::upgrade_workflow::verify_plugin_version,
        crate::modules::plugin::handlers::upgrade_workflow::get_upgrade_task_status,
        crate::modules::plugin::handlers::upgrade_workflow::list_upgrade_tasks,
        crate::modules::plugin::handlers::versioning::compare_plugin_versions,
        crate::modules::plugin::handlers::versioning::check_plugin_updates,
        crate::modules::plugin::handlers::versioning::rollback_plugin_version,
        crate::modules::plugin::handlers::versioning::check_all_updates,
        crate::modules::plugin::handlers::reviews_stats::get_plugin_reviews_by_code,
        crate::modules::plugin::handlers::reviews_stats::get_plugin_statistics,
        crate::modules::plugin::handlers::reviews_stats::get_review_statistics,
        crate::modules::plugin::handlers::reviews_stats::get_download_history,
        crate::modules::plugin::handlers::marketplace::get_marketplace_summary,
        crate::modules::plugin::handlers::marketplace::list_plugins,
        crate::modules::plugin::handlers::marketplace::list_categories,
        crate::modules::plugin::handlers::marketplace::get_plugin,
        crate::modules::plugin::handlers::tenant_plugins::list_tenant_plugins,
        crate::modules::plugin::handlers::tenant_plugins::install_plugin,
        crate::modules::plugin::handlers::marketplace::get_plugin_reviews,
        crate::modules::plugin::handlers::marketplace::create_review,
        crate::modules::plugin::handlers::automated_upgrade::get_upgrade_schedule,
        crate::modules::plugin::handlers::automated_upgrade::configure_upgrade_schedule,
        crate::modules::plugin::handlers::automated_upgrade::get_upgrade_queue,
        crate::modules::plugin::handlers::automated_upgrade::add_to_upgrade_queue,
        crate::modules::plugin::handlers::automated_upgrade::cancel_upgrade_queue_item,
        crate::modules::plugin::handlers::automated_upgrade::batch_upgrade,
        crate::modules::plugin::handlers::automated_upgrade::get_upgrade_history,
        crate::modules::plugin::handlers::simple_api::list_installed_plugins,
        crate::modules::plugin::handlers::simple_api::get_plugin_details,
        crate::modules::plugin::handlers::simple_api::install_plugin_simple,
        crate::modules::plugin::handlers::simple_api::uninstall_plugin_simple,
        crate::modules::plugin::handlers::simple_api::list_tenant_installed_plugins,
        crate::modules::plugin::handlers::simple_api::enable_plugin_simple,
        crate::modules::plugin::handlers::simple_api::disable_plugin_simple,
        crate::modules::plugin::handlers::tenant_plugins::uninstall_plugin,
        crate::modules::plugin::handlers::tenant_plugins::uninstall_my_plugin,
        crate::modules::plugin::handlers::tenant_plugins::activate_plugin,
        crate::modules::plugin::handlers::tenant_plugins::activate_my_plugin,
        crate::modules::plugin::handlers::tenant_plugins::deactivate_plugin,
        crate::modules::plugin::handlers::tenant_plugins::deactivate_my_plugin,
        crate::modules::plugin::handlers::tenant_plugins::get_available_plugins,
        crate::modules::plugin::handlers::tenant_plugins::upload_plugin,
        crate::modules::plugin::handlers::tenant_plugins::upload_plugin_version,
        crate::modules::plugin::handlers::tenant_plugins::publish_plugin,
        crate::modules::plugin::handlers::tenant_plugins::unpublish_plugin,
        crate::modules::plugin::handlers::tenant_plugins::update_plugin,
            crate::modules::plugin::handlers::marketplace::get_plugin_versions,
        crate::modules::plugin::handlers::tenant_plugins::install_my_plugin,
        crate::modules::plugin::handlers::tenant_plugins::list_my_plugins,
        crate::openapi::_plugins_my_get,
),
    components(schemas(
        crate::modules::plugin::models::RegisterPluginRequest,
        crate::modules::plugin::models::PermissionDef,
        crate::modules::plugin::models::PluginHeartbeatRequest,
        crate::modules::plugin::models::UpgradeRequest,
        crate::modules::plugin::models::UpgradeStrategy,
        crate::modules::plugin::models::UpgradeScheduleRequest,
        crate::modules::plugin::models::BatchUpgradeRequest,
        crate::modules::plugin::models::PluginUpgradeItem,
        crate::modules::plugin::models::UploadPluginRequest,
        crate::modules::plugin::models::UploadVersionRequest,
        crate::modules::plugin::models::UpdatePluginRequest,
        crate::modules::plugin::models::UninstallRequest,
        crate::modules::plugin::models::UninstallTier,
    )),
    tags(
        (name = "plugin",      description = "插件注册/发布 API"),
        (name = "plugin_meta", description = "插件元数据与评级 API"),
        (name = "release",     description = "插件版本发布与回滚 API")
    ),
    info(
        title       = "TOPEMS Plugin Registry API",
        version     = "1.0.0",
        description = "插件市场注册中心服务 API - 包含插件注册、版本、元数据、发布"
    )
)]
pub struct PluginRegistryApiDoc;
