//! TOPEMS-CRM OpenAPI 文档聚合
//!
//! 汇总所有 HTTP handler 的路径信息，生成统一的 OpenAPI 规范。

use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::aftersales::accept_return,
        crate::modules::aftersales::approve_return,
        crate::modules::aftersales::cancel_return,
        crate::modules::aftersales::complete_return,
        crate::modules::aftersales::confirm_return,
        crate::modules::aftersales::get_return,
        crate::modules::aftersales::get_return_finance_status,
        crate::modules::aftersales::get_return_inventory_status,
        crate::modules::aftersales::list_return_items,
        crate::modules::aftersales::list_returns,
        crate::modules::aftersales::process_return,
        crate::modules::aftersales::receive_return,
        crate::modules::aftersales::reject_return,
        crate::modules::aftersales::resolve_return,
        crate::modules::analytics::analytics_billing,
        crate::modules::analytics::analytics_forecast,
        crate::modules::analytics::analytics_funnel,
        crate::modules::analytics::analytics_recommendation,
        crate::modules::analytics::analytics_scoring,
        crate::modules::analytics::analytics_segmentation,
        crate::modules::analytics::dashboard_aggregate,
        crate::modules::analytics::dashboard_overview,
        crate::modules::audit::get_audit_log,
        crate::modules::audit::list_audit_logs,
        crate::modules::billing::get_billing_record,
        crate::modules::billing::list_billing_records,
        crate::modules::billing::mark_billing_paid,
        crate::modules::billing::send_billing_notification,
        crate::modules::contact::approve_contact,
        crate::modules::contact::batch_delete_contacts,
        crate::modules::contact::create_contact,
        crate::modules::contact::get_contact,
        crate::modules::contact::list_contacts,
        crate::modules::contact::reject_contact,
        crate::modules::contact::start_contact_approval,
        crate::modules::contract::create_contract,
        crate::modules::contract::delete_contract,
        crate::modules::contract::get_contract,
        crate::modules::contract::list_contracts,
        crate::modules::contract::update_contract,
        crate::modules::customer::approve_customer,
        crate::modules::customer::batch_delete_customers,
        crate::modules::customer::create_customer,
        crate::modules::customer::delete_customer,
        crate::modules::customer::get_customer,
        crate::modules::customer::get_customer_finance,
        crate::modules::customer::list_customers,
        crate::modules::customer::reject_customer,
        crate::modules::customer::start_customer_approval,
        crate::modules::customer::update_customer,
        crate::modules::customer::update_customer_finance,
        crate::modules::customer_profile::add_profile_tags,
        crate::modules::customer_profile::get_customer_profile,
        crate::modules::customer_profile::list_customer_profiles,
        crate::modules::customer_profile::remove_profile_tags,
        crate::modules::customer_recommendation::get_customer_recommendations,
        crate::modules::customer_recommendation::get_recommendation,
        crate::modules::customer_recommendation::list_recommendations,
        crate::modules::customer_scoring::batch_calculate,
        crate::modules::customer_scoring::get_customer_score,
        crate::modules::customer_scoring::list_customer_scores,
        crate::modules::customer_segmentation::auto_segment,
        crate::modules::customer_segmentation::delete_segment,
        crate::modules::customer_segmentation::get_segment,
        crate::modules::customer_segmentation::get_segment_customers,
        crate::modules::customer_segmentation::list_segments,
        crate::modules::forecast::evaluate,
        crate::modules::forecast::get_methods,
        crate::modules::forecast::predict_handler,
        crate::modules::interaction::batch_delete_interactions,
        crate::modules::interaction::get_interaction,
        crate::modules::interaction::list_interactions,
        crate::modules::opportunity::advance_opportunity,
        crate::modules::opportunity::batch_delete_opportunities,
        crate::modules::opportunity::create_opportunity,
        crate::modules::opportunity::get_opportunity,
        crate::modules::opportunity::get_sales_funnel,
        crate::modules::opportunity::get_opportunity_forecast,
        crate::modules::opportunity::get_opportunity_stats,
        crate::modules::opportunity::get_stage_transitions,
        crate::modules::opportunity::list_opportunities,
        crate::modules::opportunity::rollback_opportunity,
        crate::modules::rfm::analyze_rfm,
        crate::modules::rfm::get_customer_rfm,
        crate::modules::rfm::get_segments,
        crate::modules::sales_forecast::compare_sales_forecasts,
        crate::modules::sales_forecast::generate_forecast,
        crate::modules::sales_forecast::get_accuracy_report,
        crate::modules::sales_forecast::get_sales_trend,
        crate::modules::sales_forecast::list_sales_forecasts,
        crate::modules::sales_funnel::get_funnel_conversion,
        crate::modules::sales_funnel::get_funnel_data,
        crate::modules::sales_funnel::get_funnel_metrics,
        crate::modules::sales_funnel::get_funnel_trend,
        crate::modules::sales_funnel::get_stage_opportunities,
        crate::modules::tag::get_customer_tags,
        crate::modules::tag::get_tag,
        crate::modules::tag::get_tagged_customers,
        crate::modules::tag::list_tags,
        crate::modules::tag::remove_tag_from_customer,
        crate::modules::customer_segmentation::create_segment,
        crate::modules::billing::create_billing_record,
        crate::modules::billing::update_billing_record,
        crate::modules::billing::delete_billing_record,
        crate::modules::interaction::create_interaction,
        crate::modules::interaction::update_interaction,
        crate::modules::interaction::delete_interaction,
        crate::modules::crm_plugin::crm_health,
        crate::modules::contact::update_contact,
        crate::modules::contact::delete_contact,
        crate::modules::aftersales::create_return,
        crate::modules::aftersales::update_return,
        crate::modules::aftersales::delete_return,
        crate::modules::aftersales::add_return_item,
        crate::modules::tag::create_tag,
        crate::modules::tag::update_tag,
        crate::modules::tag::delete_tag,
        crate::modules::tag::add_tag_to_customer,
        crate::modules::customer_scoring::create_customer_score,
        crate::modules::customer_scoring::update_customer_score,
        crate::modules::customer_scoring::delete_customer_score,
        crate::modules::customer_recommendation::create_recommendation,
        crate::modules::opportunity::update_opportunity,
        crate::modules::opportunity::delete_opportunity,
        crate::modules::sales_forecast::get_sales_forecast,
        crate::modules::sales_forecast::create_sales_forecast,
        crate::modules::sales_forecast::update_sales_forecast,
        crate::modules::sales_forecast::delete_sales_forecast,
        crate::modules::openapi::_doc_bf_api_crm_plugins_info_get,
        _doc_crm_plugins_health_get,
        _doc_crm_sales_funnel_conversion_tail_get,
        _doc_crm_sales_funnel_metrics_tail_get,
        _doc_crm_sales_funnel_stage_stage_tail_get,
        _doc_crm_sales_funnel_trend_tail_get,
        _doc_crm_sales_funnel_tail_get,
    ),
    tags()
)]
pub struct CrmApiDoc;

/// 文档用：GET /api/crm/plugins/info
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/crm/plugins/info",
    tag = "CRM",
    responses((status = 200, description = "get /api/crm/plugins/info"), (status = 500, description = "服务内部错误")),
)]
fn _doc_bf_api_crm_plugins_info_get() {}

/// 文档用：GET /api/crm/plugins/health
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/crm/plugins/health",
    tag = "CRM",
    responses((status = 200, description = "get /api/crm/plugins/health"), (status = 500, description = "服务内部错误")),
)]
fn _doc_crm_plugins_health_get() {}

/// 文档用：GET /api/crm/sales-funnel/conversion/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/crm/sales-funnel/conversion/{tail}",
    tag = "CRM",
    responses((status = 200, description = "get /api/crm/sales-funnel/conversion/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_crm_sales_funnel_conversion_tail_get() {}

/// 文档用：GET /api/crm/sales-funnel/metrics/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/crm/sales-funnel/metrics/{tail}",
    tag = "CRM",
    responses((status = 200, description = "get /api/crm/sales-funnel/metrics/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_crm_sales_funnel_metrics_tail_get() {}

/// 文档用：GET /api/crm/sales-funnel/stage/{stage}/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/crm/sales-funnel/stage/{stage}/{tail}",
    tag = "CRM",
    responses((status = 200, description = "get /api/crm/sales-funnel/stage/{stage}/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_crm_sales_funnel_stage_stage_tail_get() {}

/// 文档用：GET /api/crm/sales-funnel/trend/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/crm/sales-funnel/trend/{tail}",
    tag = "CRM",
    responses((status = 200, description = "get /api/crm/sales-funnel/trend/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_crm_sales_funnel_trend_tail_get() {}

/// 文档用：GET /api/crm/sales-funnel/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/crm/sales-funnel/{tail}",
    tag = "CRM",
    responses((status = 200, description = "get /api/crm/sales-funnel/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_crm_sales_funnel_tail_get() {}
