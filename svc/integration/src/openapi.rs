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
        _doc_integration_external_erp_export_mappings_get,
        _doc_integration_external_erp_export_sync_logs_get,
        _doc_integration_external_erp_sync_logs_log_id_get,
        _doc_integration_external_erp_connections_test_post,
        _doc_integration_external_erp_sync_log_id_cancel_post,
        crate::openapi::_doc_api_integration_conversion_rules_get,
        crate::openapi::_doc_api_integration_conversion_rules_post,
        crate::openapi::_doc_api_integration_conversion_rules_id_delete,
        crate::openapi::_doc_api_integration_conversion_rules_id_get,
        crate::openapi::_doc_api_integration_conversion_rules_id_put,
        _doc_gap_t215_4f45f5cf29,
        _doc_gap_t215_07df6b21ac,
        _doc_gap_t215_3c13dd0193,
        _doc_gap_t215_38f580a9d6,
        _doc_gap_t215_d5e12dba28,
        _doc_gap_t215_2eb30afcf8,
        _doc_gap_t215_1f8bbc2bcb,
        _doc_gap_t215_2f87f31389,
        _doc_gap_t215_45f3cba1d0,
        _doc_gap_t215_9046041457,
        _doc_gap_t215_882c6e7ffd,
        _doc_gap_t215_72d5923290,
        _doc_gap_t215_11ef3f3fea,
        _doc_gap_t215_1370ccf73f,
        _doc_gap_t215_8773fe6573,
        _doc_gap_t215_e3940a66db,
        _doc_gap_t215_c62d2ab95a,
        _doc_gap_t215_0d3d79366b,
        _doc_gap_t215_efcca4f1bd,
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

/// 文档用：GET /api/integration/external-erp/connections/{id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:read"])),
    path = "/api/integration/external-erp/connections/{id}",
    params(("id" = String, Path, description = "ERP 连接 ID")),
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/connections/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_get() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}
#[utoipa::path(
    put,
    security(("BearerAuth" = ["integration:connection:update"])),
    path = "/api/integration/external-erp/connections/{id}",
    params(("id" = String, Path, description = "ERP 连接 ID")),
    tag = "integration",
    responses((status = 200, description = "put /api/integration/external-erp/connections/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_put() {}

/// 文档用：DELETE /api/integration/external-erp/connections/{id}
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["integration:connection:delete"])),
    path = "/api/integration/external-erp/connections/{id}",
    params(("id" = String, Path, description = "ERP 连接 ID")),
    tag = "integration",
    responses((status = 200, description = "delete /api/integration/external-erp/connections/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_id_delete() {}

/// 文档用：GET /api/integration/external-erp/export/mappings
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:mapping:read"])),
    path = "/api/integration/external-erp/export/mappings",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/export/mappings"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_export_mappings_get() {}

/// 文档用：GET /api/integration/external-erp/export/sync-logs
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:sync:read"])),
    path = "/api/integration/external-erp/export/sync-logs",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/export/sync-logs"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_export_sync_logs_get() {}

/// 文档用：GET /api/integration/external-erp/sync-logs/{log_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:sync:read"])),
    path = "/api/integration/external-erp/sync-logs/{log_id}",
    tag = "integration",
    responses((status = 200, description = "get /api/integration/external-erp/sync-logs/{log_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_sync_logs_log_id_get() {}

/// 文档用：POST /api/integration/external-erp/connections/test
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:connection:create"])),
    path = "/api/integration/external-erp/connections/test",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/connections/test"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_connections_test_post() {}

/// 文档用：POST /api/integration/external-erp/sync/{log_id}/cancel
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:sync:update"])),
    path = "/api/integration/external-erp/sync/{log_id}/cancel",
    tag = "integration",
    responses((status = 200, description = "post /api/integration/external-erp/sync/{log_id}/cancel"), (status = 500, description = "服务内部错误")),
)]
fn _doc_integration_external_erp_sync_log_id_cancel_post() {}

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

/// 文档用：DELETE /api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["integration:mapping:delete"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_4f45f5cf29() {}

/// 文档用：DELETE /api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["integration:mapping:delete"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_07df6b21ac() {}

/// 文档用：GET /api/integration/external-erp/connections（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:connection:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_3c13dd0193() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/company-mappings（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:mapping:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/company-mappings",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_38f580a9d6() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/mappings/{entity}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:mapping:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_d5e12dba28() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/preview/{entity}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:mapping:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/preview/{entity}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_2eb30afcf8() {}

/// 文档用：GET /api/integration/external-erp/connections/{id}/sync-statistics（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:connection:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/sync-statistics",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_1f8bbc2bcb() {}

/// 文档用：GET /api/integration/external-erp/sync-logs（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:sync:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/sync-logs",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_2f87f31389() {}

/// 文档用：GET /api/integration/external-erp/sync-statistics（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["integration:sync:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/sync-statistics",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_45f3cba1d0() {}

/// 文档用：POST /api/integration/external-erp/connections（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:connection:create"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_9046041457() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/company-mappings（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:mapping:create"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/company-mappings",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_882c6e7ffd() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/mappings/{entity}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:mapping:create"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_72d5923290() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/mappings/{entity}/auto-match（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:mapping:create"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/auto-match",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_11ef3f3fea() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/mappings/{entity}/batch（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:mapping:create"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/batch",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_1370ccf73f() {}

/// 文档用：POST /api/integration/external-erp/connections/{id}/sync-status（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:connection:create"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/sync-status",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_8773fe6573() {}

/// 文档用：POST /api/integration/external-erp/sync/{entity}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["integration:sync:create"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/sync/{entity}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_e3940a66db() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["integration:mapping:update"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_c62d2ab95a() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["integration:mapping:update"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_0d3d79366b() {}

/// 文档用：PUT /api/integration/external-erp/connections/{id}/toggle（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["integration:connection:update"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/integration/external-erp/connections/{id}/toggle",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_efcca4f1bd() {}
