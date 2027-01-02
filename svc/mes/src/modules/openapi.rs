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
        crate::modules::production_plan::get_execution_comparison,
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
        crate::modules::production_order::list_production_orders_alias,
        crate::modules::production_order::create_production_order_alias,
        crate::modules::analytics::get_capacity_utilization_alias,
        crate::modules::analytics::get_delivery_analytics_alias,
        crate::modules::analytics::get_energy_cost_alias,
        crate::modules::analytics::get_equipment_mtbf_alias,
        crate::modules::analytics::get_oee_dashboard_alias,
        crate::modules::analytics::get_quality_pareto_alias,
        crate::modules::aps_scheduling::get_bottleneck_analysis_alias,
        crate::modules::equipment_oee::get_oee_statistics_alias,
        crate::modules::equipment::list_inspections_alias,
        crate::modules::production_kanban::get_dashboard_alias,
        crate::modules::production_kanban::get_equipment_status_alias,
        crate::modules::production_kanban::get_order_progress_alias,
        crate::modules::production_kanban::get_quality_trend_alias,
        crate::modules::equipment::list_maintenances_alias,
        crate::modules::production_scheduling::get_gantt_data_alias,
        crate::modules::quality_traceability::get_trace_chain_alias,
        crate::modules::quality_traceability::list_quality_records_alias,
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
        (name = "ProductionPlan", description = "生产计划 API"),
        (name = "ProductionScheduling", description = "生产排程 API"),
        (name = "APS", description = "APS 高级排程 API（可行性校验 / 约束检查 / 优化报告 / 仿真）"),
        (name = "Capacity", description = "产能管理 API"),
        (name = "Team", description = "班组管理 API"),
        (name = "Process", description = "工艺流程与工艺路线 API"),
        (name = "Material", description = "物料 BOM / 领退料 / 需求 / 计划 API"),
        (name = "Forecast", description = "需求预测 API"),
        (name = "Record", description = "生产报工记录 API"),
        // 注：`svc/mes/src/modules/wip.rs` 的注解用大写 "WIP"（8 处），这里按注解原样声明，
        // 否则这 8 条 operation 会落到未声明分组、在 Swagger UI 里显示成没有描述的「WIP」。
        (name = "WIP", description = "在制品管理 API"),
        (name = "Equipment", description = "设备管理 API"),
        (name = "EquipmentOEE", description = "设备 OEE API"),
        (name = "Quality", description = "质量管理 API（检验 / 巡检 / 标准）"),
        (name = "QualityInspection", description = "质量检验 API"),
        (name = "Traceability", description = "质量追溯 API"),
        (name = "AnomalyDetection", description = "异常检测 API"),
        (name = "Analytics", description = "生产分析 API"),
        (name = "Cost", description = "生产成本 API"),
        (name = "Energy", description = "能源管理 API"),
        (name = "ProductionKanban", description = "生产看板 API"),
        (name = "Settings", description = "MES 参数设置 API"),
        (name = "Audit", description = "审计日志 API"),
        // 注：以下两个 tag 名沿用各模块注解里的现值（小写 / 下划线），改名需同步模块文件
        (name = "mes", description = "插件基础信息 API"),
        (name = "mes_plugin", description = "插件健康与能力探测 API"),
        // 注解侧存在大写 "MES"（19 处，历史存量），与上面的 "mes" 分开声明，
        // 避免这 19 条落到未声明分组；统一大小写另开清理项。
        (name = "MES", description = "MES 模块通用 API（历史大写注解存量）"),
    ),
    info(
        title = "TOPEMS MES API",
        version = "1.0.0",
        description = "制造执行系统 API - 包含工单、报工、生产订单、设备 OEE、质量追溯等功能"
    ),
    servers(
        (url = "http://localhost:8030", description = "本地开发环境"),
    ),
    modifiers(&MesSecurityAddon)
)]
pub struct MesApiDoc;

/// 补登 `BearerAuth` 安全方案定义。
///
/// @描 所有 handler 的 `#[utoipa::path(security(("BearerAuth" = [...])))]` 都引用了
///      `BearerAuth`，但 derive OpenApi 不会自动生成 `components.securitySchemes`。
///      缺这一步时生成的 spec 里 `security` 引用一个未定义方案，OpenAPI 校验直接报
///      undefined security scheme，Swagger UI 也不会出现 Authorize 按钮。
struct MesSecurityAddon;

impl utoipa::Modify for MesSecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.security_schemes.insert(
            "BearerAuth".to_string(),
            utoipa::openapi::security::SecurityScheme::Http(
                utoipa::openapi::security::HttpBuilder::new()
                    .scheme(utoipa::openapi::security::HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            )
            .into(),
        );
    }
}

/// 文档用：/production/orders（GET）— v1.85 别名，权威路径 /orders
/// 文档用：/production/orders（POST）— v1.85 别名，权威路径 /orders
/// 文档用：GET /api/mes/analytics/capacity-utilization/{_id}
/// 文档用：GET /api/mes/analytics/delivery-analytics/{_id}
/// 文档用：GET /api/mes/analytics/energy-cost/{_id}
/// 文档用：GET /api/mes/analytics/equipment-mtbf/{_id}
/// 文档用：GET /api/mes/analytics/oee-dashboard/{_id}
/// 文档用：GET /api/mes/analytics/quality-pareto/{_id}
/// 文档用：GET /api/mes/aps/schedule/bottleneck-analysis/{_id}
/// 文档用：GET /api/mes/equipment-oee/statistics/{_id}
/// 文档用：GET /api/mes/inspections/{_id}
/// 文档用：GET /api/mes/kanban/dashboard/{_id}
/// 文档用：GET /api/mes/kanban/equipment-status/{_id}
/// 文档用：GET /api/mes/kanban/order-progress/{_id}
/// 文档用：GET /api/mes/kanban/quality-trend/{_id}
/// 文档用：GET /api/mes/maintenances/{_id}
/// 文档用：GET /api/mes/schedules/gantt/{_id}
/// 文档用：GET /api/mes/traceability/chain/{_id}
/// 文档用：GET /api/mes/traceability/quality-records/{_id}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// 收集 JSON 里所有 `#/components/schemas/<Name>` 引用中的 `<Name>`。
    fn collect_schema_refs(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    if k == "$ref" {
                        if let Some(name) = v
                            .as_str()
                            .and_then(|s| s.strip_prefix("#/components/schemas/"))
                        {
                            out.push(name.to_string());
                        }
                    } else {
                        collect_schema_refs(v, out);
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    collect_schema_refs(item, out);
                }
            }
            _ => {}
        }
    }

    /// 校验生成的 OpenAPI spec 自洽，并落盘到临时目录供人工核对。
    ///
    /// 断言的都是「曾经真实出过问题」的点，而不是把当前产物当快照：
    /// 1. paths 规模 —— `paths(...)` 被误删/漏注册时立即暴露；
    /// 2. `BearerAuth` 方案 —— 所有 handler 都用 `security(("BearerAuth" = [...]))`，
    ///    缺 `MesSecurityAddon` 时 spec 会引用一个未定义的安全方案；
    /// 3. schema 引用完整性 —— 出现悬空 `$ref` 时 Swagger UI 直接渲染失败；
    /// 4. 每个 operation 都有 tag 与 security —— 否则文档分组与鉴权标注缺失。
    #[test]
    fn extract_openapi_spec() {
        let spec = MesApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize OpenAPI spec");
        let out_path = std::env::temp_dir().join("topems-mes-openapi.json");
        std::fs::write(&out_path, json).expect("Failed to write spec");

        let value = serde_json::to_value(&spec).expect("Failed to convert spec to JSON value");

        let path_count = value["paths"].as_object().map_or(0, |o| o.len());
        assert!(
            path_count >= 200,
            "OpenAPI paths 数量异常：{path_count} < 200"
        );

        let components = spec.components.as_ref().expect("components 为空");
        assert!(
            components.security_schemes.contains_key("BearerAuth"),
            "components.securitySchemes 缺少 BearerAuth（MesSecurityAddon 未生效）"
        );

        let mut refs = Vec::new();
        collect_schema_refs(&value, &mut refs);
        let missing: Vec<&String> = refs
            .iter()
            .filter(|name| !components.schemas.contains_key(name.as_str()))
            .collect();
        assert!(missing.is_empty(), "存在悬空 schema 引用：{missing:?}");

        let declared_tags: std::collections::HashSet<String> = value["tags"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|t| t["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let mut ops = 0_usize;
        let mut untagged = Vec::new();
        let mut undeclared = Vec::new();
        let mut unsecured = Vec::new();
        // 公开探针：这两个 handler 挂在 main.rs 的 `public_routes` 上、不经 JWT 中间件
        // （插件注册中心与网关探活直接调用），因此文档里也不该给它们声明 `security`。
        const PUBLIC_PROBE_PATHS: [&str; 2] = ["/api/plugins/info", "/api/plugins/health"];
        if let Some(paths) = value["paths"].as_object() {
            for (path, item) in paths {
                let Some(methods) = item.as_object() else {
                    continue;
                };
                for (method, op) in methods {
                    if !matches!(
                        method.as_str(),
                        "get" | "post" | "put" | "delete" | "patch" | "head" | "options"
                    ) {
                        continue;
                    }
                    ops += 1;
                    let tagged = op
                        .get("tags")
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(|a| !a.is_empty());
                    if !tagged {
                        untagged.push(format!("{method} {path}"));
                    }
                    // 声明与使用漂移：operation 的 tag 必须在 `tags()` 里声明过，
                    // 否则 Swagger UI 会凭空多出一个没有描述的分组（WIP / MES 就是这样漏掉的）。
                    if let Some(tags) = op.get("tags").and_then(serde_json::Value::as_array) {
                        for tag in tags.iter().filter_map(serde_json::Value::as_str) {
                            if !declared_tags.contains(tag) {
                                undeclared.push(format!("{method} {path} tag={tag}"));
                            }
                        }
                    }
                    let secured = op
                        .get("security")
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(|a| !a.is_empty());
                    if !secured && !PUBLIC_PROBE_PATHS.contains(&path.as_str()) {
                        unsecured.push(format!("{method} {path}"));
                    }
                }
            }
        }
        assert!(ops >= 250, "OpenAPI operation 数量异常：{ops} < 250");
        assert!(
            untagged.is_empty(),
            "存在未标注 tag 的 operation：{untagged:?}"
        );
        assert!(
            undeclared.is_empty(),
            "存在未在 tags() 里声明的 tag（Swagger 会出现无描述分组）：{undeclared:?}"
        );
        assert!(
            unsecured.is_empty(),
            "存在未标注 security 的 operation：{unsecured:?}"
        );

        tracing::info!("OpenAPI spec written to {:?}", out_path);
    }
}
