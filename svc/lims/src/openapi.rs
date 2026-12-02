// LIMS 服务 OpenAPI 文档
//
// 说明：LIMS 模块数量众多，此处先注册 info + tags 框架。
// 后续可逐步在各模块中添加 #[derive(ToSchema)] 并在此注册 schemas。
use utoipa::OpenApi;

use crate::modules::{
    inspection_task::{CreateTaskRequest, InspectionTask},
    instrument::{CreateInstrumentRequest, Instrument},
    reagent::{CreateReagentRequest, Reagent},
    sample::{CreateSampleRequest, Sample},
};

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// =============================================================================

fn _home() {}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:read"])),
    path = "/health",
    tag = "lims",
    responses((status = 200, description = "health OK")),
)]
fn _health() {}

fn _detailed_health() {}

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::sample_barcode::update_print_config,
        crate::modules::sample::list_samples,
        crate::modules::sample::register_sample,
        crate::modules::sample::get_sample,
        crate::modules::instrument::list_instruments,
        crate::modules::instrument::create_instrument,
        crate::modules::inspection_task::list_tasks,
        crate::modules::inspection_task::create_task,
        crate::modules::inspection_task::get_task,
        crate::modules::reagent::list_reagents,
        crate::modules::reagent::list_low_stock_reagents,
        crate::modules::reagent::list_expiring_reagents,
        crate::modules::reagent::create_reagent,
        crate::modules::sample_barcode::list_barcodes,
        crate::modules::sample_barcode::get_barcode,
        crate::modules::sample_barcode::print_barcode,
        crate::modules::sample_barcode::scan_barcode,
        crate::modules::sample_barcode::get_barcode_types,
        crate::modules::sample_barcode::get_print_config,
        crate::modules::sample_barcode::get_default_print_config,
        crate::modules::sample_barcode::list_rfid_tags,
        crate::modules::sample_barcode::assign_rfid_tag,
        crate::modules::sample_barcode::unassign_rfid_tag,
        crate::modules::sample_barcode::delete_rfid_tag,
        crate::modules::sample_barcode::trace_sample_by_barcode,
        crate::modules::reagent::get_reagent,
        crate::modules::inspection_task::list_tasks_by_sample,
        crate::modules::inspection_task::complete_step,
        crate::modules::inspection_task::submit_result,
        crate::modules::audit::list_audit_logs,
        crate::modules::audit::get_audit_log,
        crate::modules::audit::export_audit_logs,
        crate::modules::proficiency_testing::list_plans,
        crate::modules::proficiency_testing::get_plan,
        crate::modules::proficiency_testing::receive_sample,
        crate::modules::proficiency_testing::list_plan_samples,
        crate::modules::proficiency_testing::list_plan_results,
        crate::modules::proficiency_testing::evaluate_result,
        crate::modules::proficiency_testing::list_plan_evaluations,
        crate::modules::proficiency_testing::create_corrective_action,
        crate::modules::proficiency_testing::update_corrective_action,
        crate::modules::proficiency_testing::list_plan_corrective_actions,
        crate::modules::test_method::list_methods,
        crate::modules::test_method::get_method,
        crate::modules::test_method::update_category,
        crate::modules::test_method::list_validations,
        crate::modules::test_method::list_method_versions,
        crate::modules::test_method::create_new_version,
        crate::modules::data_sync::list_sync_records,
        crate::modules::data_sync::get_sync_record,
        crate::modules::data_sync::sync_record_to_qms,
        crate::modules::data_sync::sync_reagent_to_ehs,
        crate::modules::data_sync::retry_sync,
        crate::modules::report::generate_report,
        crate::modules::statistics::get_statistics,
        crate::modules::instrument::get_instrument,
        crate::modules::instrument::calibrate,
        crate::modules::instrument::get_calibration_history,
        crate::modules::instrument::list_maintenance,
        crate::modules::instrument::list_all_maintenance,
        crate::modules::instrument::create_maintenance,
        crate::modules::instrument::update_maintenance,
        crate::modules::process::list_processes,
        crate::modules::process::get_process,
        crate::modules::sample::get_sample_lifecycle,
        crate::modules::sample::record_lifecycle_event,
        crate::modules::sample::transition_sample_stage,
        crate::modules::sample::get_lifecycle_stages,
        crate::modules::sample::get_lifecycle_stage,
        crate::modules::sample::get_sample_traceability,
        crate::modules::dashboard::get_dashboard,
        crate::modules::uncertainty::list_projects,
        crate::modules::uncertainty::get_project,
        crate::modules::uncertainty::list_sources,
        crate::modules::uncertainty::create_source,
        crate::modules::uncertainty::update_source,
        crate::modules::uncertainty::list_components,
        crate::modules::uncertainty::create_component,
        crate::modules::uncertainty::update_component,
        crate::modules::uncertainty::calculate_type_a,
        crate::modules::uncertainty::calculate_type_b,
        crate::modules::uncertainty::calculate_combined,
        crate::modules::inspection_record::list_records,
        crate::modules::inspection_record::get_record,
        crate::modules::lims_plugin::get_plugin_info,
        crate::modules::lims_plugin::plugin_health_check,
        crate::modules::analyte::list_analytes,
        crate::modules::analyte::get_analyte,
        crate::modules::analyte::create_analyte,
        crate::modules::analyte::update_analyte,
        crate::modules::analyte::delete_analyte,
        crate::modules::instrument_data::create_collection_task,
        crate::modules::instrument_data::update_collection_task,
        crate::modules::instrument_data::delete_collection_task,
        crate::modules::instrument_data::create_parse_rule,
        crate::modules::instrument_data::update_parse_rule,
        crate::modules::instrument_data::delete_parse_rule,
        crate::modules::instrument_data::create_instrument_data,
        crate::modules::instrument_data::update_instrument_data,
        crate::modules::instrument_data::delete_instrument_data,
        crate::modules::data_sync::delete_sync_record,
        crate::modules::health::health_check,
        crate::modules::inspection_record::list_records_by_task,
        crate::modules::instrument::delete_maintenance,
        crate::modules::proficiency_testing::submit_result,
        crate::modules::sample::batch_create_samples,
        crate::modules::sample::batch_delete_samples,
        crate::modules::sample::import_samples,
        crate::modules::sample_barcode::generate_barcode,
        crate::modules::sample_barcode::print_barcodes_batch,
        crate::modules::sample_barcode::create_rfid_tag,
        crate::modules::sample_barcode::assign_rfid_tag_by_body,
        crate::modules::test_method::list_categories,
        crate::modules::test_method::create_category,
        crate::modules::test_method::delete_category,
        crate::modules::test_method::create_validation,
        crate::modules::uncertainty::delete_source,
        crate::modules::uncertainty::delete_component,
        crate::modules::instrument_data::trigger_collection,
        crate::modules::instrument_data::list_collection_tasks,
        crate::modules::instrument_data::get_collection_task,
        crate::modules::instrument_data::parse_instrument_data,
        crate::modules::instrument_data::test_parse_data,
        crate::modules::instrument_data::list_instrument_data,
        crate::modules::instrument_data::get_instrument_data,
        crate::modules::instrument_data::list_parse_rules,
        crate::modules::instrument_data::get_parse_rule,
        crate::modules::instrument_data::get_instrument_data_statistics,
        crate::modules::inspection_record::create_record,
        crate::modules::inspection_record::delete_record,
        crate::modules::inspection_task::update_task,
        crate::modules::inspection_task::delete_task,
        crate::modules::instrument::update_instrument,
        crate::modules::instrument::delete_instrument,
        crate::modules::proficiency_testing::create_plan,
        crate::modules::proficiency_testing::update_plan,
        crate::modules::proficiency_testing::delete_plan,
        crate::modules::reagent::update_reagent,
        crate::modules::reagent::delete_reagent,
        crate::modules::sample::update_sample,
        crate::modules::sample::delete_sample,
        crate::modules::sample_barcode::update_barcode,
        crate::modules::sample_barcode::delete_barcode,
        crate::modules::test_method::create_method,
        crate::modules::test_method::update_method,
        crate::modules::test_method::delete_method,
        crate::modules::uncertainty::create_project,
        crate::modules::uncertainty::update_project,
        crate::modules::uncertainty::delete_project,
            _doc_lims_reports_list,
        _doc_lims_reports_generate,
        _doc_lims_reports_get,
        _doc_lims_reports_approve,
        _doc_lims_reports_export_pdf,
        _doc_lims_samples_lifecycle_event,
),
    components(
        schemas(
            Sample,
            CreateSampleRequest,
            Instrument,
            CreateInstrumentRequest,
            InspectionTask,
            CreateTaskRequest,
            Reagent,
            CreateReagentRequest,
        ),
    ),
    tags(
        (name = "sample", description = "样品管理 API"),
        (name = "sample_barcode", description = "样品条码 API"),
        (name = "test_method", description = "检测方法 API"),
        (name = "inspection_task", description = "检测任务 API"),
        (name = "inspection_record", description = "检测记录 API"),
        (name = "instrument", description = "仪器管理 API"),
        (name = "instrument_data", description = "仪器数据 API"),
        (name = "reagent", description = "试剂管理 API"),
        (name = "report", description = "报告管理 API"),
        (name = "process", description = "流程管理 API"),
        (name = "proficiency_testing", description = "能力验证 API"),
        (name = "uncertainty", description = "不确定度评估 API"),
        (name = "statistics", description = "统计 API"),
        (name = "audit", description = "audit 接口"),
        (name = "data_sync", description = "data_sync 接口"),
        (name = "dashboard", description = "dashboard 接口"),
        (name = "integration", description = "integration 接口"),
    ),
    info(
        title = "TOPEMS LIMS API",
        version = "1.0.0",
        description = "实验室信息管理系统 API - 包含样品、检测、仪器、试剂、报告、能力验证、不确定度等"
    )
)]
pub struct LimsApiDoc;

#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:sample:write"])),
    path = "/api/lims/samples/lifecycle-event",
    tag = "sample",
    responses((status = 200, description = "post /api/lims/samples/lifecycle-event"), (status = 500, description = "服务内部错误")),
)]
fn _doc_lims_samples_lifecycle_event() {}


// ==================== 检测报告文档补齐（2026-12-02）====================
// report.rs 的 5 个 handler 无注解；generate_report 另挂 GET /uncertainty-projects/{id}/report。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports",
    tag = "report",
    responses((status = 200, description = "get /api/lims/reports"), (status = 500, description = "服务内部错误")),
)]
fn _doc_lims_reports_list() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/generate",
    tag = "report",
    responses((status = 200, description = "post /api/lims/reports/generate"), (status = 500, description = "服务内部错误")),
)]
fn _doc_lims_reports_generate() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/{id}",
    tag = "report",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/lims/reports/{id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_lims_reports_get() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/{id}/approve",
    tag = "report",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/lims/reports/{id}/approve"), (status = 500, description = "服务内部错误")),
)]
fn _doc_lims_reports_approve() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["lims:report:read"])),
    path = "/api/lims/reports/{id}/export-pdf",
    tag = "report",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/lims/reports/{id}/export-pdf"), (status = 500, description = "服务内部错误")),
)]
fn _doc_lims_reports_export_pdf() {}
