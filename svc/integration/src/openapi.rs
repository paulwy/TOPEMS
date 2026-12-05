// Integration 服务 OpenAPI 文档
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(
        // plugin
        crate::plugin::get_plugin_info,
        crate::plugin::plugin_health_check,
        // events
        crate::handlers::events::get_sync_stats,
        crate::handlers::events::list_events,
        crate::handlers::events::create_event,
        // lims_qms
        crate::handlers::lims_qms::list_lims_qms_sync,
        crate::handlers::lims_qms::create_lims_qms_sync,
        crate::handlers::lims_qms::get_lims_qms_sync,
        crate::handlers::lims_qms::sync_lims_qms,
        // mes_erp
        crate::handlers::mes_erp::list_mes_erp_sync,
        crate::handlers::mes_erp::create_mes_erp_sync,
        crate::handlers::mes_erp::get_mes_erp_sync,
        crate::handlers::mes_erp::sync_mes_erp,
        crate::handlers::mes_erp::sync_erp_order_to_mes,
        crate::handlers::mes_erp::sync_mes_progress_to_erp,
        crate::handlers::mes_erp::retry_mes_erp_sync,
        crate::handlers::mes_erp::get_mes_erp_sync_logs,
        crate::handlers::mes_erp::list_mes_erp_sync_records,
        // wms_scm
        crate::handlers::wms_scm::list_wms_scm_sync,
        crate::handlers::wms_scm::create_wms_scm_sync,
        crate::handlers::wms_scm::get_wms_scm_sync,
        crate::handlers::wms_scm::sync_wms_scm,
        // sync
        crate::handlers::sync::create_task,
        crate::handlers::sync::get_task,
        crate::handlers::sync::update_status,
        crate::handlers::sync::get_pending,
        crate::handlers::sync::get_statistics,
        crate::handlers::sync::retry_failed,
        crate::handlers::sync::trigger_scm_wms,
        crate::handlers::sync::trigger_wms_crm,
        crate::handlers::sync::trigger_srm_scm,
        // mes_qms
        crate::handlers::mes_qms::list_mes_qms_sync_api,
        crate::handlers::mes_qms::get_mes_qms_sync_api,
        crate::handlers::mes_qms::get_mes_qms_stats_api,
        crate::handlers::mes_qms::trigger_qms_inspection_api,
        crate::handlers::mes_qms::sync_quality_result_api,
        crate::handlers::mes_qms::sync_trace_chain_api,
        crate::handlers::mes_qms::defect_handling_api,
        crate::handlers::mes_qms::retry_mes_qms_sync_api,
        // conversion_rules
        crate::handlers::conversion_rules::list_conversion_rules_api,
        crate::handlers::conversion_rules::create_conversion_rule_api,
        crate::handlers::conversion_rules::get_conversion_rule_api,
        crate::handlers::conversion_rules::update_conversion_rule_api,
        crate::handlers::conversion_rules::delete_conversion_rule_api,
        crate::handlers::conversion_rules::get_rule_executions_api,
        crate::handlers::conversion_rules::execute_conversion_rule_api,
        crate::handlers::conversion_rules::enable_conversion_rule_api,
        crate::handlers::conversion_rules::disable_conversion_rule_api,

        crate::external_erp::integration_health,
        crate::external_erp::create_connection,
        crate::external_erp::update_connection,
        crate::external_erp::delete_connection,
        _doc_integration_external_erp_connections_id_get,
        _doc_integration_external_erp_connections_id_put,
        _doc_integration_external_erp_connections_id_delete,
        crate::handlers::erp_mappings::list_mappings,
        crate::handlers::erp_mappings::get_mapping,
        crate::handlers::erp_mappings::create_mapping,
        crate::handlers::erp_mappings::update_mapping,
        crate::handlers::erp_mappings::delete_mapping,
        // erp_connections
        crate::handlers::erp_connections::list_connections,
        crate::handlers::erp_connections::get_connection,
        crate::handlers::erp_connections::create_connection,
        crate::handlers::erp_connections::update_connection,
        crate::handlers::erp_connections::delete_connection,
        crate::handlers::erp_connections::test_connection,
        // sync
        crate::handlers::sync::get_integration_sync_stats,
        crate::handlers::sync::get_sync_history,
        crate::handlers::sync::list_endpoints,
        _doc_integration_external_erp_connections_id_company_mappings_mapping_id_delete,
        _doc_integration_external_erp_connections_id_mappings_entity_mapping_id_delete,
        _doc_integration_external_erp_connections_get,
        _doc_integration_external_erp_connections_id_preview_entity_get,
        _doc_integration_external_erp_connections_id_sync_statistics_get,
        _doc_integration_external_erp_connections_id_company_mappings_get,
        _doc_integration_external_erp_connections_id_company_mappings_post,
        _doc_integration_external_erp_connections_id_mappings_entity_get,
        _doc_integration_external_erp_connections_id_mappings_entity_post,
        _doc_integration_external_erp_export_mappings_get,
        _doc_integration_external_erp_export_sync_logs_get,
        _doc_integration_external_erp_sync_logs_get,
        _doc_integration_external_erp_sync_logs_log_id_get,
        _doc_integration_external_erp_sync_statistics_get,
        _doc_integration_external_erp_connections_post,
        _doc_integration_external_erp_connections_test_post,
        _doc_integration_external_erp_connections_id_mappings_entity_auto_match_post,
        _doc_integration_external_erp_connections_id_mappings_entity_batch_post,
        _doc_integration_external_erp_connections_id_sync_status_post,
        _doc_integration_external_erp_sync_entity_post,
        _doc_integration_external_erp_sync_log_id_cancel_post,
        _doc_integration_external_erp_connections_id_company_mappings_mapping_id_put,
        _doc_integration_external_erp_connections_id_mappings_entity_mapping_id_put,
        _doc_integration_external_erp_connections_id_toggle_put,
        crate::openapi::_doc_api_integration_conversion_rules_get,
        crate::openapi::_doc_api_integration_conversion_rules_post,
        crate::openapi::_doc_api_integration_conversion_rules_id_delete,
        crate::openapi::_doc_api_integration_conversion_rules_id_get,
        crate::openapi::_doc_api_integration_conversion_rules_id_put,
),
    tags(
        (name = "Integration", description = "集成"),
        (name = "Sync", description = "数据同步"),
        (name = "Gateway", description = "API网关"),
        (name = "MessageQueue", description = "消息队列"),
        (name = "Health", description = "健康检查"),
    ),
    info(
        title = "TOPEMS-integration API",
        version = "1.0.0",
        description = "TOPEMS 集成服务 - 数据同步、API 网关、消息队列",
    ),
    servers(
        (url = "http://localhost:8072", description = "本地开发环境"),
    )
)]
pub struct ApiDoc;

/// 文档用：DELETE /api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}",
    tag = "integration",
    responses((status = 200, description = "delete /api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_company_mappings_mapping_id_delete() {}

/// 文档用：DELETE /api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}",
    tag = "integration",
    responses((status = 200, description = "delete /api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_mappings_entity_mapping_id_delete() {}

/// 文档用：GET /api/integration/external-erp/connections
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/connections"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_get() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}",
    params(("id" = String, Path, description = "ERP 连接 ID")),
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/connections/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_get() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}",
    params(("id" = String, Path, description = "ERP 连接 ID")),
    tag = "integration",
    responses((status = 200, description = "put /api/integration/external-erp/connections/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_put() {}

/// 文档用：DELETE /api/integration/external-erp/connections/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}",
    params(("id" = String, Path, description = "ERP 连接 ID")),
    tag = "integration",
    responses((status = 200, description = "delete /api/integration/external-erp/connections/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_delete() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/preview/{entity}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/preview/{entity}",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/connections/{id}/preview/{entity}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_preview_entity_get() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/sync-statistics
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/sync-statistics",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/connections/{id}/sync-statistics"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_sync_statistics_get() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/company-mappings
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/company-mappings",
    tag = "integration",
    responses((status = 200, description = "GET /api/integration/external-erp/connections/{id}/company-mappings"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_company_mappings_get() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/company-mappings
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/company-mappings",
    tag = "integration",
    responses((status = 200, description = "POST /api/integration/external-erp/connections/{id}/company-mappings"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_company_mappings_post() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/mappings/{entity}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}",
    tag = "integration",
    responses((status = 200, description = "GET /api/integration/external-erp/connections/{id}/mappings/{entity}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_mappings_entity_get() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/mappings/{entity}
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}",
    tag = "integration",
    responses((status = 200, description = "POST /api/integration/external-erp/connections/{id}/mappings/{entity}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_mappings_entity_post() {}

/// 文档用：GET /api/integration/external-erp/export/mappings
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/export/mappings",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/export/mappings"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_export_mappings_get() {}

/// 文档用：GET /api/integration/external-erp/export/sync-logs
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/export/sync-logs",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/export/sync-logs"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_export_sync_logs_get() {}

/// 文档用：GET /api/integration/external-erp/sync-logs
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/sync-logs",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/sync-logs"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_sync_logs_get() {}

/// 文档用：GET /api/integration/external-erp/sync-logs/{log_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/sync-logs/{log_id}",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/sync-logs/{log_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_sync_logs_log_id_get() {}

/// 文档用：GET /api/integration/external-erp/sync-statistics
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/sync-statistics",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/sync-statistics"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_sync_statistics_get() {}

/// 文档用：POST /api/integration/external-erp/connections
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/connections"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_post() {}

/// 文档用：POST /api/integration/external-erp/connections/test
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/test",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/connections/test"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_test_post() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/mappings/{entity}/auto-match
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/auto-match",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/connections/{id}/mappings/{entity}/auto-match"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_mappings_entity_auto_match_post() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/mappings/{entity}/batch
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/batch",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/connections/{id}/mappings/{entity}/batch"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_mappings_entity_batch_post() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/sync-status
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/sync-status",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/connections/{id}/sync-status"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_sync_status_post() {}

/// 文档用：POST /api/integration/external-erp/sync/{entity}
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/sync/{entity}",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/sync/{entity}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_sync_entity_post() {}

/// 文档用：POST /api/integration/external-erp/sync/{log_id}/cancel
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/sync/{log_id}/cancel",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/sync/{log_id}/cancel"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_sync_log_id_cancel_post() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}",
    tag = "integration",
    responses((status = 200, description = "put /api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_company_mappings_mapping_id_put() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}",
    tag = "integration",
    responses((status = 200, description = "put /api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_mappings_entity_mapping_id_put() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}/toggle
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/integration/external-erp/connections/{id}/toggle",
    tag = "integration",
    responses((status = 200, description = "put /api/integration/external-erp/connections/{id}/toggle"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_toggle_put() {}

/// 文档用：GET /api/integration/conversion-rules（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:read"])),
    path = "/api/integration/conversion-rules",
    tag = "integration",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_integration_conversion_rules_get() {}

/// 文档用：POST /api/integration/conversion-rules（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:read"])),
    path = "/api/integration/conversion-rules",
    tag = "integration",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_integration_conversion_rules_post() {}

/// 文档用：DELETE /api/integration/conversion-rules/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["integration:read"])),
    path = "/api/integration/conversion-rules/{id}",
    tag = "integration",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_integration_conversion_rules_id_delete() {}

/// 文档用：GET /api/integration/conversion-rules/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:read"])),
    path = "/api/integration/conversion-rules/{id}",
    tag = "integration",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_integration_conversion_rules_id_get() {}

/// 文档用：PUT /api/integration/conversion-rules/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["integration:read"])),
    path = "/api/integration/conversion-rules/{id}",
    tag = "integration",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_integration_conversion_rules_id_put() {}
