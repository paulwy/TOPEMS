use crate::modules;
use crate::modules::bi::dashboard::{CreateDashboardRequest, UpdateDashboardRequest};
use crate::modules::bi::self_service_report::{CreateReportRequest, UpdateReportRequest};
use crate::modules::bi::widget::{CreateWidgetRequest, UpdateWidgetRequest};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(
        modules::bi::dashboard::list_dashboards,
        modules::bi::dashboard::create_dashboard,
        modules::bi::dashboard::get_dashboard,
        modules::bi::dashboard::update_dashboard,
        modules::bi::dashboard::delete_dashboard,
        modules::bi::widget::list_widgets,
        modules::bi::widget::create_widget,
        modules::bi::widget::get_widget,
        modules::bi::widget::update_widget,
        modules::bi::widget::delete_widget,
        modules::bi::self_service_report::list_reports,
        modules::bi::self_service_report::create_report,
        modules::bi::self_service_report::get_report,
        modules::bi::self_service_report::update_report,
        modules::bi::self_service_report::delete_report,
        modules::bi::dataset::list_datasets,
        modules::bi::dataset::create_dataset,
        modules::bi::dataset::get_dataset,
        modules::bi::dataset::update_dataset,
        modules::bi::dataset::delete_dataset,
        modules::bi::dataset::publish_dataset,
        modules::bi::dataset::refresh_dataset,
        modules::bi::dataset::get_dataset_preview,
        modules::bi::dataset::query_dataset,
        modules::bi::dataset::test_sql_query,
        modules::bi::analytics::get_rs_project_timeline,
        modules::bi::analytics::get_lims_sample_timeline,
        modules::bi::analytics::get_qms_quality_trend,
        modules::bi::analytics::get_pdm_production_trend,
        modules::bi::visualization::export_chart,
        modules::bi::analytics::get_summary_analytics,
        modules::bi::analytics::get_development_analytics,
        modules::bi::analytics::get_quality_analytics,
        modules::bi::analytics::get_production_analytics,
        modules::bi::analytics::get_laboratory_analytics,
        modules::bi::analytics::get_analytics_overview,
        modules::bi::analytics::get_module_analytics,
        modules::bi::analytics::get_rs_summary,
        modules::bi::analytics::get_rs_experiment_success_rate,
        modules::bi::analytics::get_rs_material_usage,
        modules::bi::analytics::get_rs_project_ranking,
        modules::bi::analytics::get_lims_summary,
        modules::bi::analytics::get_lims_test_pass_rate,
        modules::bi::analytics::get_lims_instrument_usage,
        modules::bi::analytics::get_lims_sample_status_distribution,
        modules::bi::analytics::get_qms_summary,
        modules::bi::analytics::get_qms_issue_distribution,
        modules::bi::analytics::get_ehs_analytics,
        modules::bi::analytics::get_ehs_risk_distribution,
        modules::bi::analytics::get_ehs_incident_trend,
        modules::bi::analytics::get_srm_analytics,
        modules::bi::analytics::get_srm_supplier_ranking,
        modules::bi::analytics::get_srm_order_timeline,
        modules::bi::analytics::get_pdm_summary,
        modules::bi::analytics::get_pdm_batch_status_distribution,
        modules::bi::comparison_analysis::list_comparisons,
        modules::bi::comparison_analysis::create_comparison,
        modules::bi::comparison_analysis::get_comparison,
        modules::bi::comparison_analysis::update_comparison,
        modules::bi::comparison_analysis::delete_comparison,
        modules::bi::comparison_analysis::run_comparison,
        modules::bi::comparison_analysis::get_comparison_result,
        modules::bi::datasource::list_datasources,
        modules::bi::datasource::create_datasource,
        modules::bi::datasource::get_datasource,
        modules::bi::datasource::update_datasource,
        modules::bi::datasource::delete_datasource,
        modules::bi::datasource::test_datasource,
        modules::bi::datasource::refresh_datasource,
        modules::bi::row_level_permission::list_permission_rules,
        modules::bi::row_level_permission::create_permission_rule,
        modules::bi::row_level_permission::get_permission_rule,
        modules::bi::row_level_permission::update_permission_rule,
        modules::bi::row_level_permission::delete_permission_rule,
        modules::bi::row_level_permission::validate_permission,
        modules::bi::row_level_permission::check_permission,
        modules::bi::sync_records::list_sync_records,
        modules::bi::sync_records::create_sync_record,
        modules::bi::sync_records::get_sync_record,
        modules::bi::sync_records::update_sync_record,
        modules::bi::sync_records::delete_sync_record,
        modules::bi::sync_records::retry_sync,
        modules::bi::visualization::update_chart_link_config,
        modules::bi::visualization::delete_chart_annotation,
        modules::bi::dashboard::crud::get_public_dashboards,
        modules::bi::dashboard::crud::get_user_dashboards,
        modules::bi::dashboard::crud::clone_dashboard,
        modules::bi::dashboard::templates::list_dashboard_templates,
        modules::bi::dashboard::templates::create_dashboard_template,
        modules::bi::dashboard::templates::get_dashboard_template,
        modules::bi::dashboard::templates::update_dashboard_template,
        modules::bi::dashboard::templates::delete_dashboard_template,
        modules::bi::dashboard::templates::create_dashboard_from_template,
        modules::bi::widget::get_widgets_by_dashboard,
        modules::bi::widget::get_widget_data,
        // === RC4a gaps: data-analysis ===
        // === RC4a gaps: reports ===
        // === RC4a gaps: templates ===
        // === RC4a gaps: report-types ===
        // === RC4a gaps: schedules ===
        // === RC4a gaps: subscriptions ===
        // === RC4a gaps: health & reports-center ===

        crate::modules::report::schedule::toggle_schedule,
        crate::modules::report::report::download_export,
        crate::routes::detailed_health,
        crate::routes::reports_center_stats,
        crate::routes::reports_center_export,
        modules::bi::data_drilldown::list_drilldown_paths,
        modules::bi::data_drilldown::create_drilldown_path,
        modules::bi::data_drilldown::get_drilldown_path,
        modules::bi::data_drilldown::update_drilldown_path,
        modules::bi::data_drilldown::delete_drilldown_path,
        modules::bi::data_drilldown::drill_down,
        modules::bi::data_drilldown::roll_up,
        modules::bi::data_drilldown::get_drilldown_history,
        modules::bi::dataset::extract_sql_tables,
        modules::bi::multidimensional_analysis::query_cube,
        modules::bi::multidimensional_analysis::slice_cube,
        modules::bi::multidimensional_analysis::dice_cube,
        modules::bi::multidimensional_analysis::pivot_table,
        modules::bi::multidimensional_analysis::rank_data,
        modules::bi::plugin::get_plugin_info,
        modules::bi::plugin::plugin_health_check,
        modules::bi::predictive_analysis::moving_average_forecast,
        modules::bi::predictive_analysis::exponential_smoothing_forecast,
        modules::bi::predictive_analysis::trend_analysis,
        modules::bi::predictive_analysis::prediction_comparison,
        modules::bi::row_level_permission::filter_data,
        modules::bi::row_level_permission::get_user_permissions,
        modules::bi::self_service_report::query_report_data,
        modules::bi::self_service_report::export_report,
        modules::bi::visualization::list_visualizations,
        modules::bi::visualization::create_visualization,
        modules::bi::visualization::get_chart_types,
        modules::bi::visualization::generate_line_chart,
        modules::bi::visualization::generate_bar_chart,
        modules::bi::visualization::generate_pie_chart,
        modules::bi::visualization::generate_gauge_chart,
        modules::bi::visualization::get_chart_link_config,
        modules::bi::visualization::get_drilldown_config,
        modules::bi::visualization::update_drilldown_config,
        modules::bi::visualization::execute_drilldown,
        modules::bi::visualization::get_chart_annotations,
        modules::bi::visualization::create_chart_annotation,
        modules::bi::visualization::get_fullscreen_chart,
        modules::bi::widget::get_widget_data_realtime,
        modules::bi::widget::invalidate_widget_cache,
        modules::bi::widget::invalidate_all_widget_cache,
        modules::bi::dashboard::crud::list_dashboards,
        modules::bi::dashboard::crud::create_dashboard,
        modules::bi::dashboard::crud::get_dashboard,
        modules::bi::dashboard::crud::update_dashboard,
        modules::bi::dashboard::crud::delete_dashboard,
        modules::bi::dashboard::crud::import_dashboard,
        modules::bi::dashboard::export::export_dashboard,
        modules::bi::dashboard::export::export_dashboard_pdf,
        modules::bi::dashboard::export::export_dashboard_excel,
        modules::bi::dashboard::realtime::query_dashboard_realtime_data,
        modules::bi::dashboard::realtime::refresh_dashboard_data,
        modules::bi::dashboard::realtime::set_auto_refresh,
        modules::bi::dashboard::share::create_share_link,
        modules::bi::dashboard::share::get_shared_dashboard,
        modules::bi::dashboard::share::list_share_links,
        modules::bi::dashboard::share::delete_share_link,
        modules::report::report::list_reports,
        modules::report::report::create_report,
        modules::report::report::create_report_from_template,
        modules::report::report::get_report,
        modules::report::report::update_report,
        modules::report::report::delete_report,
        modules::report::report::export_report,
        modules::report::report::download_export,
        modules::report::report::run_report,
        modules::report::schedule::list_schedules,
        modules::report::schedule::create_schedule,
        modules::report::schedule::get_schedule,
        modules::report::schedule::update_schedule,
        modules::report::schedule::delete_schedule,
        modules::report::schedule::execute_schedule,
        modules::report::schedule::get_execution_history,
        modules::report::schedule::toggle_schedule,
        modules::report::subscription::get_subscription,
        modules::report::subscription::list_subscriptions,
        modules::report::subscription::get_user_subscriptions,
        modules::report::subscription::create_subscription,
        modules::report::subscription::update_subscription,
        modules::report::subscription::delete_subscription,
        modules::report::subscription::toggle_subscription,
        modules::report::template::list_templates,
        modules::report::template::create_template,
        modules::report::template::get_template,
        modules::report::template::update_template,
        modules::report::template::delete_template,
        modules::report::report::list_export_jobs,
        modules::report::report::get_export_job,
        crate::openapi::_doc_api_bi_analytics_development_get,
        crate::openapi::_doc_api_bi_analytics_laboratory_get,
        crate::openapi::_doc_api_bi_analytics_overview_get,
        crate::openapi::_doc_api_bi_analytics_production_get,
        crate::openapi::_doc_api_bi_analytics_quality_get,
        crate::openapi::_doc_api_bi_analytics_summary_get,
        crate::openapi::_doc_api_bi_analytics_module_id_get,
        crate::openapi::_doc_api_bi_permission_rule_get,
        crate::openapi::_doc_api_bi_permission_rule_id_get,
        crate::openapi::_doc_api_bi_permission_validate_post,
        crate::openapi::_doc_api_bi_permissions_data_get,
        crate::openapi::_doc_api_bi_permissions_data_id_delete,
        crate::openapi::_doc_api_bi_permissions_data_id_put,
    ),
    components(
        schemas(
            CreateDashboardRequest,
            UpdateDashboardRequest,
            CreateReportRequest,
            UpdateReportRequest,
            CreateWidgetRequest,
            UpdateWidgetRequest,
        )
    ),
    tags(
        (name = "BI", description = "商业智能"),
        (name = "Analytics", description = "数据分析"),
        (name = "Report", description = "报表"),
        (name = "Dashboard", description = "仪表盘"),
        (name = "Visualization", description = "数据可视化"),
        (name = "Health", description = "健康检查"),
        (name = "BI-Compat", description = "BI 前端兼容 OpenAPI 注解"),
    ),
    info(
        title = "TOPEMS-analytics API",
        version = "1.0.0",
        description = "TOPEMS BI 数据分析服务 - 报表、仪表盘、数据可视化",
    ),
    servers(
        (url = "http://localhost:8060", description = "本地开发环境"),
    )
)]
pub struct ApiDoc;

/// 文档用：GET /api/bi/analytics/development（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/analytics/development",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_analytics_development_get() {}

/// 文档用：GET /api/bi/analytics/laboratory（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/analytics/laboratory",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_analytics_laboratory_get() {}

/// 文档用：GET /api/bi/analytics/overview（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/analytics/overview",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_analytics_overview_get() {}

/// 文档用：GET /api/bi/analytics/production（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/analytics/production",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_analytics_production_get() {}

/// 文档用：GET /api/bi/analytics/quality（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/analytics/quality",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_analytics_quality_get() {}

/// 文档用：GET /api/bi/analytics/summary（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/analytics/summary",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_analytics_summary_get() {}

/// 文档用：GET /api/bi/analytics/{module_id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/analytics/{module_id}",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_analytics_module_id_get() {}

/// 文档用：GET /api/bi/permission/rule（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/permission/rule",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_permission_rule_get() {}

/// 文档用：GET /api/bi/permission/rule/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/permission/rule/{id}",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_permission_rule_id_get() {}

/// 文档用：POST /api/bi/permission/validate（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/permission/validate",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_permission_validate_post() {}

/// 文档用：GET /api/bi/permissions/data（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/permissions/data",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_permissions_data_get() {}

/// 文档用：DELETE /api/bi/permissions/data/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/permissions/data/{id}",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_permissions_data_id_delete() {}

/// 文档用：PUT /api/bi/permissions/data/{id}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["bi:analytics:read"])),
    path = "/api/bi/permissions/data/{id}",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_bi_permissions_data_id_put() {}
