//! TOPEMS-ehs OpenAPI 文档聚合
//!
//! 汇总所有 HTTP handler 的路径信息，生成统一的 OpenAPI 规范。
//!
//! 注意：`home` / `health` / `detailed_health` 三个 handler 定义在 `main.rs`
//! 中（bin-only），lib 无法直接引用，因此使用占位函数承载 `#[utoipa::path]`
//! 注解（仅用于生成 OpenAPI spec，运行期不会被调用）。其余自由函数 handler
//! 的注解保留在各自模块中。

use crate::modules::training;
use utoipa::OpenApi;

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// =============================================================================

fn _home() {}

fn _health() {}

fn _detailed_health() {}

// =============================================================================
// ApiDoc: OpenApi 派生结构体
// =============================================================================

#[derive(OpenApi)]
#[openapi(
    info(
        title = "TOPEMS-ehs API",
        version = "1.0.0",
        description = "TOPEMS 环境健康安全服务 - 安全检查、隐患管理、事故报告、应急预案",
    ),
    servers(
        (url = "http://localhost:8052", description = "本地开发环境"),
    ),
    tags(
        (name = "ehs", description = "环境健康安全"),
    ),
    paths(
        // === main.rs 中的 bin-only handler（占位函数） ===
        // === ehs_plugin（公共路由） ===
        super::ehs_plugin::get_plugin_info,
        super::ehs_plugin::plugin_health_check,
        // === risk ===
        super::risk::list_risks,
        super::risk::create_risk,
        super::risk::get_risk,
        super::risk::update_risk,
        super::risk::delete_risk,
        super::risk::assess_risk,
        super::risk::list_control_measures,
        super::risk::create_control_measure,
        super::risk::update_control_measure,
        super::risk::delete_control_measure,
        // === safety ===
        super::safety::list_plans_db,
        super::safety::create_plan_db,
        super::safety::list_records_db,
        super::safety::create_record_db,
        super::safety::get_record_db,
        super::safety::update_record_db,
        super::safety::delete_record_db,
        super::safety::list_safety_checks_db,
        super::safety::get_safety_check_db,
        super::safety::update_safety_check_db,
        super::safety::delete_safety_check_db,
        // === accident ===
        super::accident::list_accidents,
        super::accident::report_accident,
        super::accident::complete_investigation,
        super::accident::complete_treatment,
        super::accident::create_review,
        // === environment ===
        super::environment::list_records,
        super::environment_indicators::list_environment_indicators,
        super::data_sync::list_sync_record_details,
        super::environment::list_environment_overview,
        super::environment::list_environment_monitors,
        super::environment::create_record,
        // === training ===
        super::training::list_trainings,
        super::training::create_training,
        super::training::list_training_plans,
        super::training::create_training_plan,
        super::training::list_training_records,
        super::training::create_training_record,
        super::training::list_certificates,
        super::training::create_certificate,
        // === health ===
        // === hazard ===
        super::hazard::list_hazards,
        super::hazard::create_hazard,
        super::hazard::get_hazard,
        super::hazard::update_hazard,
        super::hazard::delete_hazard,
        super::hazard::start_hazard_approval,
        // === data_sync ===
        super::data_sync::list_sync_records,
        super::data_sync::get_sync_record,
        super::data_sync::delete_sync_record,
        super::data_sync::retry_sync,
        super::data_sync::sync_hazard_to_qms,
        super::data_sync::sync_accident_to_lims,
        super::data_sync::list_sync_configs,
        super::data_sync::update_sync_configs,
        super::data_sync::batch_retry_sync,
        // === emergency_plan ===
        super::emergency_plan::list_plans,
        super::emergency_plan::create_plan,
        super::emergency_plan::list_plan_categories,
        super::emergency_plan::create_plan_category,
        super::emergency_plan::update_plan_category,
        super::emergency_plan::delete_plan_category,
        super::emergency_plan::get_plan,
        super::emergency_plan::update_plan,
        super::emergency_plan::delete_plan,
        super::emergency_plan::list_plan_versions,
        super::emergency_plan::create_new_version,
        // === emergency_drill ===
        super::emergency_drill::list_drill_plans,
        super::emergency_drill::create_drill_plan,
        super::emergency_drill::list_drill_records,
        super::emergency_drill::list_drills,
        super::emergency_drill::create_drill_record,
        super::emergency_drill::get_drill_record,
        super::emergency_drill::update_drill_record,
        super::emergency_drill::delete_drill_record,
        super::emergency_drill::list_drill_types,
        super::emergency_drill::get_drill_statistics,
        // === occupational_health ===
        super::occupational_health::list_exam_plans,
        super::occupational_health::create_exam_plan,
        super::occupational_health::get_exam_plan,
        super::occupational_health::update_exam_plan,
        super::occupational_health::delete_exam_plan,
        super::occupational_health::list_exam_records,
        super::occupational_health::create_exam_record,
        super::occupational_health::get_exam_record,
        super::occupational_health::update_exam_record,
        super::occupational_health::delete_exam_record,
        super::occupational_health::list_contraindications,
        super::occupational_health::create_contraindication,
        super::occupational_health::get_health_statistics,
        // === occupational_disease ===
        super::occupational_disease::list_hazard_factors,
        super::occupational_disease::create_hazard_factor,
        super::occupational_disease::get_hazard_factor,
        super::occupational_disease::update_hazard_factor,
        super::occupational_disease::delete_hazard_factor,
        super::occupational_disease::list_detection_records,
        super::occupational_disease::create_detection_record,
        super::occupational_disease::get_detection_record,
        super::occupational_disease::delete_detection_record,
        super::occupational_disease::list_disease_cases,
        super::occupational_disease::create_disease_case,
        super::occupational_disease::get_disease_case,
        super::occupational_disease::update_disease_case,
        super::occupational_disease::delete_disease_case,
        super::occupational_disease::list_protection_measures,
        super::occupational_disease::create_protection_measure,
        super::occupational_disease::get_protection_measure,
        super::occupational_disease::update_protection_measure,
        super::occupational_disease::delete_protection_measure,
        super::occupational_disease::get_disease_statistics,
        // === hazardous_material ===
        super::hazardous_material::list_materials,
        super::hazardous_material::create_material,
        super::hazardous_material::list_material_categories,
        super::hazardous_material::create_material_category,
        super::hazardous_material::get_material_statistics,
        super::hazardous_material::get_material,
        super::hazardous_material::update_material,
        super::hazardous_material::delete_material,
        super::hazardous_material::get_material_msds,
        super::hazardous_material::list_stock_records,
        super::hazardous_material::create_stock_record,
        super::hazardous_material::create_msds,
        super::hazardous_material::search_materials,
        super::hazardous_material::get_inventory_summary,
        super::hazardous_material::list_msds,
        super::hazardous_material::get_stock_record,
        // === dict_center ===
        super::dict_center::list_dicts,
        super::dict_center::list_items,
        super::dict_center::create_item,
        super::dict_center::update_item,
        super::dict_center::delete_item,
        // === environmental_compliance ===
        super::environmental_compliance::list_regulations,
        super::environmental_compliance::create_regulation,
        super::environmental_compliance::list_regulation_categories,
        super::environmental_compliance::create_regulation_category,
        super::environmental_compliance::update_regulation_category,
        super::environmental_compliance::delete_regulation_category,
        super::environmental_compliance::list_evaluations,
        super::environmental_compliance::list_assessments,
        super::environmental_compliance::create_evaluation,
        super::environmental_compliance::get_evaluation,
        super::environmental_compliance::update_evaluation,
        super::environmental_compliance::delete_evaluation,
        super::environmental_compliance::list_monitor_records,
        super::environmental_compliance::create_monitor_record,
        super::environmental_compliance::list_monitor_types,
        super::environmental_compliance::create_monitor_type,
        super::environmental_compliance::update_monitor_type,
        super::environmental_compliance::delete_monitor_type,
        super::environmental_compliance::list_permits,
        super::environmental_compliance::create_permit,
        super::environmental_compliance::list_incidents,
        super::environmental_compliance::create_incident,
        super::environmental_compliance::get_incident,
        super::environmental_compliance::update_incident,
        super::environmental_compliance::delete_incident,
        super::environmental_compliance::get_compliance_statistics,

        crate::modules::integration::create_integration_alert,
        crate::modules::dashboard::get_dashboard,
        crate::modules::integration::create_integration_hazard,

        super::accident::get_accident,
        super::accident::update_accident,
        super::accident::delete_accident,
        super::accident::start_investigation,
        super::accident::update_investigation,
        super::accident::create_treatment,
        super::accident::update_treatment_action,
        super::accident::close_accident,
        super::accident::list_incident_actions,
        super::accident::update_incident_action,
        super::dashboard::get_dashboard,
        super::data_sync::get_sync_config,
        super::emergency_drill::submit_drill_evaluation,
        super::environment::get_record,
        super::environmental_compliance::get_regulation,
        super::environmental_compliance::update_regulation,
        super::environmental_compliance::delete_regulation,
        super::environmental_compliance::update_monitor_record,
        super::environmental_compliance::get_permit,
        super::environmental_compliance::update_permit,
        super::environmental_compliance::delete_permit,
        super::hazard::close_hazard,
        super::hazard::create_rectification,
        super::hazard::submit_rectification,
        super::hazard::verify_hazard,
        super::hazard::list_safety_hazards,
        super::hazard::create_safety_hazard,
        super::hazard::get_safety_hazard,
        super::hazard::update_safety_hazard,
        super::hazard::delete_safety_hazard,
        super::hazard::list_risk_assessments_db,
        super::hazard::list_control_measures_db,
        super::hazard::create_control_measure_db,
        super::hazard::delete_control_measure_db,
        super::hazardous_material::get_msds_by_id,
        super::hazardous_material::update_material_category,
        super::health::list_records,
        super::health::get_record,
        super::health::get_statistics,
        super::integration::create_integration_hazard,
        super::integration::create_integration_alert,
        super::occupational_health::get_contraindication,
        super::occupational_health::update_contraindication,
        super::occupational_health::delete_contraindication,
        super::occupational_health::list_health_records,
        super::occupational_health::create_health_record,
        super::occupational_health::get_health_record,
        super::occupational_health::update_health_record,
        super::occupational_health::delete_health_record,
        super::risk::update_assessment,
        super::safety::create_plan_item,
        super::safety::list_plan_items,
        super::safety::delete_plan_item,
        super::safety::get_plan_db,
        super::safety::update_plan_db,
        super::safety::delete_plan_db,
        super::training::get_training,
        super::training::update_training,
        super::training::delete_training,
        super::training::get_training_plan,
        super::training::update_training_plan,
        super::training::delete_training_plan,
        super::training::get_training_record,
        super::training::update_training_record,
        super::training::delete_training_record,
        super::training::get_certificate,
        super::training::update_certificate,
        super::training::delete_certificate,
        training::get_training_statistics,
        super::accident::create_incident_action,
        super::environment::update_record,
        super::environment::delete_record,
        super::hazard::update_rectification,
        super::hazardous_material::update_stock_record,
        super::hazardous_material::delete_stock_record,
        super::hazardous_material::update_msds_by_id,
        super::hazardous_material::delete_msds_by_id,
        super::hazardous_material::delete_material_category,
        super::health::create_record,
        super::health::update_record,
        super::health::delete_record,
        super::occupational_disease::update_detection_record,
        super::safety::create_safety_check,
        super::training::get_training_statistics,
        crate::modules::openapi::_doc_api_ehs_accidents_get,
        crate::modules::openapi::_doc_api_ehs_drills_id_delete,
        crate::modules::openapi::_doc_api_ehs_drills_id_get,
        crate::modules::openapi::_doc_api_ehs_drills_id_put,
        crate::modules::openapi::_doc_api_ehs_emergency_plans_get,
        crate::modules::openapi::_doc_api_ehs_emergency_plans_post,
        crate::modules::openapi::_doc_api_ehs_environment_records_id_get,
        crate::modules::openapi::_doc_api_ehs_environmental_compliance_assessments_id_delete,
        crate::modules::openapi::_doc_api_ehs_environmental_compliance_assessments_id_get,
        crate::modules::openapi::_doc_api_ehs_environmental_compliance_assessments_id_put,
        crate::modules::openapi::_doc_api_ehs_hazardous_materials_inventory_id_delete,
        crate::modules::openapi::_doc_api_ehs_hazardous_materials_inventory_id_get,
        crate::modules::openapi::_doc_api_ehs_hazardous_materials_inventory_id_put,
        crate::modules::openapi::_doc_api_ehs_sync_get,
        crate::modules::openapi::_doc_api_ehs_sync_to_lims_post,
        crate::modules::openapi::_doc_api_ehs_sync_to_qms_post,
        _doc_gap_t215_6fa7dfd387,
        _doc_gap_t215_537a5cba31,
        _doc_gap_t215_456632ceef,
        _doc_gap_t215_f90777da8c,
        _doc_gap_t215_5b37be76d3,
        _doc_gap_t215_6eea294c9d,
        _doc_gap_t215_c4c5683d18,
        _doc_gap_t215_15dee0382e,
        _doc_gap_t215_67dc424d3f,
        _doc_gap_t215_6cbb1b2678,
),
)]
pub struct ApiDoc;

// ==================== 职业健康 exam-* 别名文档（2026-12-02）====================
// exam-plans / exam-records 是前端契约名，历史路由 check-plans / check-records 为权威实现，
// 两套并存（注释明写「保留两套别名，避免前端 404」）。注解只写了历史路径，这里补新契约名。

/// 文档用：GET /api/ehs/accidents（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/accidents",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_accidents_get() {}

/// 文档用：DELETE /api/ehs/drills/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/drills/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_drills_id_delete() {}

/// 文档用：GET /api/ehs/drills/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/drills/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_drills_id_get() {}

/// 文档用：PUT /api/ehs/drills/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/drills/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_drills_id_put() {}

/// 文档用：GET /api/ehs/emergency-plans（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/emergency-plans",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_emergency_plans_get() {}

/// 文档用：POST /api/ehs/emergency-plans（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/emergency-plans",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_emergency_plans_post() {}

/// 文档用：GET /api/ehs/environment/records/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/environment/records/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_environment_records_id_get() {}

/// 文档用：DELETE /api/ehs/environmental-compliance/assessments/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/environmental-compliance/assessments/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_environmental_compliance_assessments_id_delete() {}

/// 文档用：GET /api/ehs/environmental-compliance/assessments/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/environmental-compliance/assessments/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_environmental_compliance_assessments_id_get() {}

/// 文档用：PUT /api/ehs/environmental-compliance/assessments/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/environmental-compliance/assessments/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_environmental_compliance_assessments_id_put() {}

/// 文档用：DELETE /api/ehs/hazardous-materials/inventory/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/inventory/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_hazardous_materials_inventory_id_delete() {}

/// 文档用：GET /api/ehs/hazardous-materials/inventory/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/inventory/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_hazardous_materials_inventory_id_get() {}

/// 文档用：PUT /api/ehs/hazardous-materials/inventory/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/inventory/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_hazardous_materials_inventory_id_put() {}

/// 文档用：GET /api/ehs/sync（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_sync_get() {}

/// 文档用：POST /api/ehs/sync/to-lims（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync/to-lims",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_sync_to_lims_post() {}

/// 文档用：POST /api/ehs/sync/to-qms（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync/to-qms",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_ehs_sync_to_qms_post() {}

/// 文档用：DELETE /api/ehs/occupational-health/exam-plans/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_6fa7dfd387() {}

/// 文档用：DELETE /api/ehs/occupational-health/exam-records/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_537a5cba31() {}

/// 文档用：GET /api/ehs/occupational-health/exam-plans（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_456632ceef() {}

/// 文档用：GET /api/ehs/occupational-health/exam-plans/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_f90777da8c() {}

/// 文档用：GET /api/ehs/occupational-health/exam-records（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_5b37be76d3() {}

/// 文档用：GET /api/ehs/occupational-health/exam-records/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:plan:read"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_6eea294c9d() {}

/// 文档用：POST /api/ehs/occupational-health/exam-plans（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_c4c5683d18() {}

/// 文档用：POST /api/ehs/occupational-health/exam-records（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_15dee0382e() {}

/// 文档用：PUT /api/ehs/occupational-health/exam-plans/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-plans/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_67dc424d3f() {}

/// 文档用：PUT /api/ehs/occupational-health/exam-records/{id}（handler 已实现但缺 utoipa 注解，T215 补登记）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:plan:write"])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/ehs/occupational-health/exam-records/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
fn _doc_gap_t215_6cbb1b2678() {}
