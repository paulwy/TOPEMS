// MES 服务 OpenAPI 文档
//
// V72 fix: 导入实际模块类型（而非占位符），注册 paths 使 extract_openapi_spec
// 能生成包含全部 MES 路径的完整 OpenAPI spec。
use utoipa::OpenApi;

// Re-export handler modules' public types for schema registration
use crate::modules::equipment::{
    CreateEquipmentRequest, CreateInspectionRequest, CreateMaintenanceRecord, EquipmentResponse,
    ListEquipmentResponse, MaintenanceRecord, UpdateEquipmentRequest, UpdateMaintenanceStatus,
};
use crate::modules::equipment_oee::{
    CreateOeeRecordRequest, EquipmentEfficiencyAnalysis, ListOeeRecordsResponse, OeeRecordResponse,
    OeeStatisticsResponse, UpdateOeeRecordRequest,
};
use crate::modules::production_kanban::DashboardResponse;
use crate::modules::production_order::{
    CreateFromErpRequest, CreateProductionOrderRequest, ErpSalesOrderInfo,
    ListProductionOrdersResponse, ProductionOrderResponse, ProductionOrderSource,
    UpdateProductionOrderRequest,
};
use crate::modules::production_scheduling::{
    AdjustScheduleRequest, CreateProductionScheduleRequest, GanttDataResponse,
    ListProductionSchedulesResponse, ProductionScheduleResponse, UpdateProductionScheduleRequest,
};
use crate::modules::wip::{
    CreateWipRequest, CreateWipTransferRequest, ListWipResponse, UpdateWipRequest, WipResponse,
    WipStatisticsResponse, WipTransferResponse,
};
use crate::modules::work_order::{
    CreateWorkOrderRequest, UpdateWorkOrderRequest, WorkOrderResponse,
};
use crate::modules::work_report::{
    CreateWorkReportRequest, RejectWorkReportRequest, UpdateWorkReportRequest, WorkReportResponse,
};

// =============================================================================
// 占位函数：为 main.rs 中的 bin-only handler 承载 utoipa::path 注解
// （home 定义在 main.rs，lib 无法直接引用，仅用于生成 OpenAPI spec）
// =============================================================================

fn _home() {}

#[derive(OpenApi)]
#[openapi(
    paths(
        // ── Work Order ──────────────────────────────────────────────
        crate::modules::work_order::list_work_orders,
        crate::modules::work_order::list_work_stations,
        crate::modules::work_order::create_work_order,
        crate::modules::work_order::get_work_order,
        crate::modules::work_order::update_work_order,
        crate::modules::work_order::delete_work_order,
        crate::modules::work_order::start_work_order,
        crate::modules::work_order::complete_work_order,
        crate::modules::work_order::cancel_work_order,
        crate::modules::work_order::pause_work_order,
        crate::modules::work_order::resume_work_order,
        // ── Work Report ─────────────────────────────────────────────
        crate::modules::work_report::list_work_reports,
        crate::modules::work_report::create_work_report,
        crate::modules::work_report::get_work_report,
        crate::modules::work_report::update_work_report,
        crate::modules::work_report::delete_work_report,
        crate::modules::work_report::approve_work_report,
        crate::modules::work_report::reject_work_report,
        // ── Production Order ────────────────────────────────────────
        crate::modules::production_order::list_production_orders,
        crate::modules::production_order::create_production_order,
        crate::modules::production_order::get_production_order,
        crate::modules::production_order::update_production_order,
        crate::modules::production_order::delete_production_order,
        crate::modules::production_order::create_order_from_erp,
        crate::modules::production_order::release_production_order,
        crate::modules::production_order::start_production_order,
        crate::modules::production_order::pause_production_order,
        crate::modules::production_order::resume_production_order,
        crate::modules::production_order::complete_production_order,
        crate::modules::production_order::cancel_production_order,
        // ── Equipment ───────────────────────────────────────────────
        crate::modules::equipment::list_equipment,
        crate::modules::equipment::create_equipment,
        crate::modules::equipment::get_equipment,
        crate::modules::equipment::update_equipment,
        crate::modules::equipment::delete_equipment,
        crate::modules::equipment::maintenance_equipment,
        crate::modules::equipment::get_equipment_statistics,
        crate::modules::equipment::list_inspections,
        crate::modules::equipment::create_inspection,
        crate::modules::equipment::list_maintenances,
        crate::modules::equipment::create_maintenance,
        crate::modules::equipment::update_maintenance_status,
        // ── Equipment OEE ───────────────────────────────────────────
        crate::modules::equipment_oee::list_oee_records,
        crate::modules::equipment_oee::create_oee_record,
        crate::modules::equipment_oee::get_oee_record,
        crate::modules::equipment_oee::update_oee_record,
        crate::modules::equipment_oee::delete_oee_record,
        crate::modules::equipment_oee::get_oee_statistics,
        crate::modules::equipment_oee::get_equipment_efficiency_analysis,
        // ── Production Scheduling ───────────────────────────────────
        crate::modules::production_scheduling::list_production_schedules,
        crate::modules::production_scheduling::create_production_schedule,
        crate::modules::production_scheduling::get_production_schedule,
        crate::modules::production_scheduling::update_production_schedule,
        crate::modules::production_scheduling::delete_production_schedule,
        crate::modules::production_scheduling::adjust_schedule,
        crate::modules::production_scheduling::get_gantt_data,
        // ── WIP ─────────────────────────────────────────────────────
        crate::modules::wip::list_wips,
        crate::modules::wip::create_wip,
        crate::modules::wip::get_wip,
        crate::modules::wip::update_wip,
        crate::modules::wip::delete_wip,
        crate::modules::wip::transfer_wip,
        crate::modules::wip::list_wip_transfers,
        crate::modules::wip::list_all_wip_transfers,
        crate::modules::wip::get_wip_statistics,
        // ── Production Kanban ───────────────────────────────────────
        crate::modules::production_kanban::get_dashboard,
        crate::modules::production_kanban::get_order_progress,
        crate::modules::production_kanban::get_workstation_status,
        crate::modules::production_kanban::get_quality_trend,
        crate::modules::production_kanban::get_equipment_status,
        crate::modules::aps_scheduling::execute_aps_schedule,
        crate::modules::aps_scheduling::simulate_aps_schedule,
        crate::modules::aps_scheduling::check_schedule_constraints,
        crate::modules::aps_scheduling::get_optimization_report,
        crate::modules::aps_scheduling::get_bottleneck_analysis,
        crate::modules::aps_scheduling::check_order_feasibility,
        crate::modules::team::list_teams,
        crate::modules::team::get_team,
        crate::modules::team::get_team_members,
        crate::modules::team::remove_team_member,
        crate::modules::audit::list_audit_logs,
        crate::modules::audit::get_audit_log,
        crate::modules::process_flow::list_process_flows,
        crate::modules::process_flow::get_process_flow,
        crate::modules::process_flow::get_flow_steps,
        crate::modules::process_flow::update_flow_step,
        crate::modules::process_flow::reorder_flow_steps,
        crate::modules::process_flow::analyze_capacity,
        crate::modules::production_plan::list_plans,
        crate::modules::production_plan::get_plan,
        crate::modules::production_plan::submit_plan,
        crate::modules::production_plan::approve_plan,
        crate::modules::production_plan::reject_plan,
        crate::modules::material_plan::list_material_plans,
        crate::modules::material_plan::get_material_plan,
        crate::modules::material_plan::submit_material_plan,
        crate::modules::material_plan::requisition_material_plan,
        crate::modules::material_plan::cancel_material_plan,
        crate::modules::process_route::list_process_routes,
        crate::modules::process_route::get_process_route,
        crate::modules::process_route::get_route_steps,
        crate::modules::process_route::update_route_step,
        crate::modules::process_route::reorder_route_steps,
        crate::modules::demand_forecast::list_forecasts,
        crate::modules::demand_forecast::get_forecast,
        crate::modules::demand_forecast::calculate_forecast,
        crate::modules::demand_forecast::validate_forecast,
        crate::modules::demand_forecast::adopt_forecast,
        crate::modules::capacity::list_capacities,
        crate::modules::capacity::get_capacity,
        crate::modules::capacity::allocate_capacity,
        crate::modules::capacity::release_capacity,
        crate::modules::capacity::maintenance_capacity,
        crate::modules::capacity::submit_capacity,
        crate::modules::production_scheduling::submit_schedule,
        crate::modules::production_scheduling::release_schedule,
        crate::modules::production_scheduling::hold_schedule,
        crate::modules::production_scheduling::start_schedule,
        crate::modules::production_scheduling::complete_schedule,
        crate::modules::production_scheduling::cancel_schedule,
        crate::modules::production_cost::calculate_work_order_cost,
        crate::modules::production_cost::get_work_order_cost_detail,
        crate::modules::production_cost::calculate_production_order_cost,
        crate::modules::production_cost::get_period_cost_report,
        crate::modules::production_cost::get_cost_trend,
        crate::modules::production_cost::get_cost_comparison,
        crate::modules::production_cost::get_cost_forecast,
        crate::modules::production_record::list_records,
        crate::modules::production_record::get_record,
        crate::modules::production_record::complete_record,
        crate::modules::work_station::list_work_stations,
        crate::modules::work_station::get_work_station,
        crate::modules::work_station::activate_work_station,
        crate::modules::work_station::deactivate_work_station,
        crate::modules::production_process::list_processes,
        crate::modules::production_process::get_process,
        crate::modules::production_process::deactivate_process,
        crate::modules::energy_management::get_real_time_consumption,
        crate::modules::energy_management::get_consumption_history,
        crate::modules::energy_management::get_energy_report,
        crate::modules::energy_management::get_energy_forecast,
        crate::modules::energy_management::get_energy_alerts,
        crate::modules::energy_management::get_equipment_consumption,
        crate::modules::energy_management::export_energy_report,
        crate::modules::analytics::get_capacity_utilization,
        crate::modules::analytics::get_energy_cost,
        crate::modules::analytics::get_equipment_mtbf,
        crate::modules::analytics::get_delivery_analytics,
        crate::modules::analytics::get_oee_dashboard,
        crate::modules::analytics::get_quality_pareto,
        crate::modules::material_requirement::list_material_requirements,
        crate::modules::material_requirement::get_material_requirement,
        crate::modules::material_requirement::calculate_requirements,
        crate::modules::material_requirement::confirm_requirement,
        crate::modules::material_requirement::release_requirement,
        crate::modules::quality_traceability::forward_traceability,
        crate::modules::quality_traceability::backward_traceability,
        crate::modules::quality_traceability::get_trace_chain,
        crate::modules::quality_traceability::list_quality_records,
        crate::modules::anomaly_detection::list_anomaly_alerts,
        crate::modules::anomaly_detection::get_anomaly_summary,
        crate::modules::anomaly_detection::get_equipment_anomalies,
        crate::modules::anomaly_detection::list_anomaly_rules,
        crate::modules::anomaly_detection::get_anomaly_rule,
        crate::modules::anomaly_detection::trigger_anomaly_scan,
        crate::modules::anomaly_detection::get_anomaly_trend,
        crate::modules::anomaly_detection::approve_anomaly_handling,
        crate::modules::anomaly_detection::reject_anomaly_handling,
        crate::modules::anomaly_detection::start_anomaly_handling_approval,
        crate::modules::quality_management::inspection::approve_concession,
        crate::modules::quality_management::inspection::reject_concession,
        crate::modules::quality_management::inspection::start_concession_approval,
        crate::modules::production_order::approve_order,
        crate::modules::production_order::reject_order,
        crate::modules::production_order::start_order_approval,
        crate::modules::work_report::approve_rework,
        crate::modules::work_report::reject_rework,
        crate::modules::work_report::start_rework_approval,
        crate::modules::mes_plugin::get_plugin_info,
        crate::modules::mes_plugin::plugin_health_check,
        crate::modules::anomaly_detection::update_anomaly_rule,
        crate::modules::basics::list_workshops,
        crate::modules::basics::get_workshop,
        crate::modules::basics::create_workshop,
        crate::modules::basics::update_workshop,
        crate::modules::basics::delete_workshop,
        crate::modules::basics::list_production_lines,
        crate::modules::basics::get_production_line,
        crate::modules::basics::create_production_line,
        crate::modules::basics::update_production_line,
        crate::modules::basics::delete_production_line,
        crate::modules::basics::list_shifts,
        crate::modules::basics::get_shift,
        crate::modules::basics::create_shift,
        crate::modules::basics::update_shift,
        crate::modules::basics::delete_shift,
        crate::modules::basics::list_work_calendars,
        crate::modules::basics::get_work_calendar,
        crate::modules::basics::create_work_calendar,
        crate::modules::basics::update_work_calendar,
        crate::modules::basics::delete_work_calendar,
        crate::modules::capacity::create_capacity,
        crate::modules::capacity::update_capacity,
        crate::modules::capacity::delete_capacity,
        crate::modules::demand_forecast::create_forecast,
        crate::modules::demand_forecast::update_forecast,
        crate::modules::demand_forecast::delete_forecast,
        crate::modules::equipment_oee::stub_efficiency_detail,
        crate::modules::material_plan::create_material_plan,
        crate::modules::material_plan::update_material_plan,
        crate::modules::material_plan::delete_material_plan,
        crate::modules::material_requirement::create_material_requirement,
        crate::modules::material_requirement::update_material_requirement,
        crate::modules::material_requirement::delete_material_requirement,
        crate::modules::process_flow::create_process_flow,
        crate::modules::process_flow::update_process_flow,
        crate::modules::process_flow::delete_process_flow,
        crate::modules::process_flow::add_flow_step,
        crate::modules::process_flow::remove_flow_step,
        crate::modules::process_route::create_process_route,
        crate::modules::process_route::update_process_route,
        crate::modules::process_route::delete_process_route,
        crate::modules::process_route::add_route_step,
        crate::modules::process_route::remove_route_step,
        crate::modules::production_plan::create_plan,
        crate::modules::production_plan::update_plan,
        crate::modules::production_plan::delete_plan,
        crate::modules::production_process::create_process,
        crate::modules::production_process::update_process,
        crate::modules::production_process::delete_process,
        crate::modules::production_record::create_record,
        crate::modules::production_record::update_record,
        crate::modules::production_record::delete_record,
        crate::modules::settings::get_settings,
        crate::modules::settings::update_settings,
        crate::modules::team::create_team,
        crate::modules::team::update_team,
        crate::modules::team::delete_team,
        crate::modules::team::add_team_member,
        crate::modules::wip::stub_wip_transfer_detail,
        crate::modules::work_report::get_today_production_output,
        crate::modules::work_station::create_work_station,
        crate::modules::work_station::update_work_station,
        crate::modules::work_station::delete_work_station,
        crate::modules::quality_management::inspection::list_inspections,
        crate::modules::quality_management::inspection::get_inspection,
        crate::modules::quality_management::inspection::create_inspection,
        crate::modules::quality_management::inspection::update_inspection,
        crate::modules::quality_management::inspection::delete_inspection,
        crate::modules::quality_management::patrol::list_patrols,
        crate::modules::quality_management::patrol::get_patrol,
        crate::modules::quality_management::patrol::create_patrol,
        crate::modules::quality_management::patrol::update_patrol,
        crate::modules::quality_management::patrol::delete_patrol,
        crate::modules::quality_management::patrol::list_patrol_items,
        crate::modules::quality_management::patrol::add_patrol_item,
        crate::modules::quality_management::patrol::update_patrol_item,
        crate::modules::quality_management::patrol::delete_patrol_item,
        crate::modules::quality_management::standard::list_standards,
        crate::modules::quality_management::standard::get_standard,
        crate::modules::quality_management::standard::create_standard,
        crate::modules::quality_management::standard::update_standard,
        crate::modules::quality_management::standard::delete_standard,
        crate::modules::material_bom::bom_handlers::list_material_boms,
        crate::modules::material_bom::bom_handlers::create_material_bom,
        crate::modules::material_bom::bom_handlers::get_material_bom,
        crate::modules::material_bom::bom_handlers::update_material_bom,
        crate::modules::material_bom::bom_handlers::delete_material_bom,
        crate::modules::material_bom::issue_handlers::create_material_issue,
        crate::modules::material_bom::issue_handlers::list_material_issues,
        crate::modules::material_bom::issue_handlers::get_material_issue,
        crate::modules::material_bom::issue_handlers::update_material_issue,
        crate::modules::material_bom::issue_handlers::delete_material_issue,
        crate::modules::material_bom::return_handlers::create_material_return,
        crate::modules::material_bom::return_handlers::list_material_returns,
        crate::modules::material_bom::return_handlers::get_material_return,
        crate::modules::material_bom::return_handlers::update_material_return,
        crate::modules::material_bom::return_handlers::delete_material_return,
        crate::modules::openapi::_doc_production_orders_get,
        crate::modules::openapi::_doc_production_orders_post,
        _doc_mes_analytics_capacity_utilization_id_get,
        _doc_mes_analytics_delivery_analytics_id_get,
        _doc_mes_analytics_energy_cost_id_get,
        _doc_mes_analytics_equipment_mtbf_id_get,
        _doc_mes_analytics_oee_dashboard_id_get,
        _doc_mes_analytics_quality_pareto_id_get,
        _doc_mes_aps_schedule_bottleneck_analysis_id_get,
        _doc_mes_equipment_oee_statistics_id_get,
        _doc_mes_inspections_id_get,
        _doc_mes_kanban_dashboard_id_get,
        _doc_mes_kanban_equipment_status_id_get,
        _doc_mes_kanban_order_progress_id_get,
        _doc_mes_kanban_quality_trend_id_get,
        _doc_mes_maintenances_id_get,
        _doc_mes_schedules_gantt_id_get,
        _doc_mes_traceability_chain_id_get,
        _doc_mes_traceability_quality_records_id_get,
    ),
    components(
        schemas(
            // Work Order
            CreateWorkOrderRequest,
            UpdateWorkOrderRequest,
            WorkOrderResponse,
            // Work Report
            CreateWorkReportRequest,
            UpdateWorkReportRequest,
            RejectWorkReportRequest,
            WorkReportResponse,
            // Production Order
            ProductionOrderSource,
            ErpSalesOrderInfo,
            CreateFromErpRequest,
            CreateProductionOrderRequest,
            UpdateProductionOrderRequest,
            ProductionOrderResponse,
            ListProductionOrdersResponse,
            // Equipment
            CreateEquipmentRequest,
            UpdateEquipmentRequest,
            EquipmentResponse,
            ListEquipmentResponse,
            CreateMaintenanceRecord,
            UpdateMaintenanceStatus,
            MaintenanceRecord,
            CreateInspectionRequest,
            // Equipment OEE
            CreateOeeRecordRequest,
            UpdateOeeRecordRequest,
            OeeRecordResponse,
            ListOeeRecordsResponse,
            OeeStatisticsResponse,
            EquipmentEfficiencyAnalysis,
            // Production Scheduling
            CreateProductionScheduleRequest,
            UpdateProductionScheduleRequest,
            AdjustScheduleRequest,
            ProductionScheduleResponse,
            ListProductionSchedulesResponse,
            GanttDataResponse,
            // WIP
            CreateWipRequest,
            UpdateWipRequest,
            CreateWipTransferRequest,
            WipResponse,
            ListWipResponse,
            WipTransferResponse,
            WipStatisticsResponse,
            // Production Kanban
            DashboardResponse,
        ),
    ),
    tags(
        (name = "WorkOrder", description = "工单管理 API"),
        (name = "WorkReport", description = "报工管理 API"),
        (name = "ProductionOrder", description = "生产订单 API"),
        (name = "Equipment", description = "设备管理 API"),
        (name = "EquipmentOEE", description = "设备 OEE API"),
        (name = "ProductionScheduling", description = "生产排程 API"),
        (name = "WIP", description = "在制品管理 API"),
        (name = "ProductionKanban", description = "生产看板 API"),
    ),
    info(
        title = "TOPEMS MES API",
        version = "1.0.0",
        description = "制造执行系统 API - 包含工单、报工、生产订单、设备 OEE、质量追溯等功能"
    ),
    servers(
        (url = "http://localhost:8030", description = "本地开发环境"),
    )
)]
pub struct MesApiDoc;

/// 文档用：/production/orders（GET）— v1.85 别名，权威路径 /orders
#[utoipa::path(
    get,
    path = "/production/orders",
    tag = "MES",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized")
    ),
    security(("BearerAuth" = ["mes:production_order:read"]))
)]
#[allow(dead_code)]
fn _doc_production_orders_get() {}

/// 文档用：/production/orders（POST）— v1.85 别名，权威路径 /orders
#[utoipa::path(
    post,
    path = "/production/orders",
    tag = "MES",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized")
    ),
    security(("BearerAuth" = ["mes:production_order:create"]))
)]
#[allow(dead_code)]
fn _doc_production_orders_post() {}

/// 文档用：GET /api/mes/analytics/capacity-utilization/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/capacity-utilization/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/analytics/capacity-utilization/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_analytics_capacity_utilization_id_get() {}

/// 文档用：GET /api/mes/analytics/delivery-analytics/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/delivery-analytics/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/analytics/delivery-analytics/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_analytics_delivery_analytics_id_get() {}

/// 文档用：GET /api/mes/analytics/energy-cost/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/energy-cost/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/analytics/energy-cost/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_analytics_energy_cost_id_get() {}

/// 文档用：GET /api/mes/analytics/equipment-mtbf/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/equipment-mtbf/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/analytics/equipment-mtbf/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_analytics_equipment_mtbf_id_get() {}

/// 文档用：GET /api/mes/analytics/oee-dashboard/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/oee-dashboard/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/analytics/oee-dashboard/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_analytics_oee_dashboard_id_get() {}

/// 文档用：GET /api/mes/analytics/quality-pareto/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:analytics:read"])),
    path = "/api/mes/analytics/quality-pareto/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/analytics/quality-pareto/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_analytics_quality_pareto_id_get() {}

/// 文档用：GET /api/mes/aps/schedule/bottleneck-analysis/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:production_schedule:read"])),
    path = "/api/mes/aps/schedule/bottleneck-analysis/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/aps/schedule/bottleneck-analysis/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_aps_schedule_bottleneck_analysis_id_get() {}

/// 文档用：GET /api/mes/equipment-oee/statistics/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:oee:read"])),
    path = "/api/mes/equipment-oee/statistics/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/equipment-oee/statistics/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_equipment_oee_statistics_id_get() {}

/// 文档用：GET /api/mes/inspections/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:equipment:read"])),
    path = "/api/mes/inspections/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/inspections/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_inspections_id_get() {}

/// 文档用：GET /api/mes/kanban/dashboard/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/dashboard/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/dashboard/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_kanban_dashboard_id_get() {}

/// 文档用：GET /api/mes/kanban/equipment-status/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/equipment-status/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/equipment-status/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_kanban_equipment_status_id_get() {}

/// 文档用：GET /api/mes/kanban/order-progress/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/order-progress/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/order-progress/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_kanban_order_progress_id_get() {}

/// 文档用：GET /api/mes/kanban/quality-trend/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:kanban:read"])),
    path = "/api/mes/kanban/quality-trend/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/kanban/quality-trend/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_kanban_quality_trend_id_get() {}

/// 文档用：GET /api/mes/maintenances/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:equipment:read"])),
    path = "/api/mes/maintenances/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/maintenances/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_maintenances_id_get() {}

/// 文档用：GET /api/mes/schedules/gantt/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:production_schedule:read"])),
    path = "/api/mes/schedules/gantt/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/schedules/gantt/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_schedules_gantt_id_get() {}

/// 文档用：GET /api/mes/traceability/chain/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/api/mes/traceability/chain/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/traceability/chain/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_traceability_chain_id_get() {}

/// 文档用：GET /api/mes/traceability/quality-records/{_id}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:traceability:read"])),
    path = "/api/mes/traceability/quality-records/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/traceability/quality-records/{_id}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_mes_traceability_quality_records_id_get() {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn extract_openapi_spec() {
        let spec = MesApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize OpenAPI spec");
        let out_path = std::env::temp_dir().join("topems-mes-openapi.json");
        std::fs::write(&out_path, json).expect("Failed to write spec");
        tracing::info!("OpenAPI spec written to {:?}", out_path);
    }
}
