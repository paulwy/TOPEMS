use crate::models::{
    AttendanceRecord, Company, Contract, ContractRenewal, CreateAttendanceRequest,
    CreateCompanyRequest, CreateContractRequest, CreateDepartmentRequest, CreateEmployeeRequest,
    CreateSalaryAdjustmentRequest, CreateTrainingCourseRequest, CreateTrainingPlanRequest,
    CreateTrainingRecordRequest, Department, Employee, SalaryAdjustment, TrainingCourse,
    TrainingPaginationParams, TrainingPlan, TrainingRecord, UpdateAttendanceRequest,
    UpdateCompanyRequest, UpdateContractRequest, UpdateDepartmentRequest, UpdateEmployeeRequest,
    UpdateSalaryAdjustmentRequest, UpdateTrainingCourseRequest, UpdateTrainingPlanRequest,
    UpdateTrainingRecordRequest,
};
use crate::modules::audit::ListAuditLogsQuery;
use crate::modules::leave::{CreateLeaveRequest, LeaveRequest, UpdateLeaveRequest};
use crate::modules::position::{CreatePositionRequest, Position, UpdatePositionRequest};
use crate::modules::recruitment::JobOpeningQueryParams;
use crate::modules::salary_adjustment::SalaryAdjustmentPaginationParams;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::performance::create_review,
        crate::modules::performance::update_review,
        crate::modules::performance::delete_review,
        crate::modules::performance::create_goal,
        crate::modules::performance::update_goal,
        crate::modules::performance::delete_goal,
        crate::modules::payroll::create_payroll_detail,
        crate::modules::employee::list_employees,
        crate::modules::employee::create_employee,
        crate::modules::employee::get_employee,
        crate::modules::employee::update_employee,
        crate::modules::employee::delete_employee,
        crate::modules::department::list_departments,
        crate::modules::department::get_department_tree,
        crate::modules::department::create_department,
        crate::modules::department::get_department,
        crate::modules::department::update_department,
        crate::modules::department::delete_department,
        crate::modules::company::list_companies,
        crate::modules::company::create_company,
        crate::modules::company::get_company,
        crate::modules::company::update_company,
        crate::modules::company::delete_company,
        // === V284: HRM utoipa::path 补全 ===
        crate::modules::attendance::list_attendance,
        crate::modules::attendance::create_attendance,
        crate::modules::attendance::get_attendance,
        crate::modules::attendance::update_attendance,
        crate::modules::attendance::delete_attendance,
        crate::modules::audit::list_audit_logs,
        crate::modules::audit::get_audit_log,
        crate::modules::contract::list_contracts,
        crate::modules::contract::create_contract,
        crate::modules::contract::get_contract,
        crate::modules::contract::update_contract,
        crate::modules::contract::delete_contract,
        crate::modules::leave::list_leaves,
        crate::modules::leave::create_leave,
        crate::modules::leave::get_leave,
        crate::modules::leave::update_leave,
        crate::modules::leave::delete_leave,
        crate::modules::position::list_positions,
        crate::modules::position::create_position,
        crate::modules::position::get_position,
        crate::modules::position::update_position,
        crate::modules::position::delete_position,
        crate::modules::salary_adjustment::list_salary_adjustments,
        crate::modules::salary_adjustment::get_salary_adjustment,
        crate::modules::salary_adjustment::create_salary_adjustment,
        crate::modules::salary_adjustment::update_salary_adjustment,
        crate::modules::training::list_plans,
        crate::modules::training::list_courses,
        crate::modules::training::list_records,
        crate::modules::recruitment::list_job_openings,
        crate::modules::performance::list_reviews,
        crate::modules::payroll::list_payroll_runs,
        crate::modules::reports::employee_summary,
        crate::modules::reports::department_summary,
        crate::modules::reports::attendance_summary,
        crate::modules::setup::get_init_progress,
        crate::modules::setup::setup_company_info,
        crate::modules::attendance::get_today_status,
        crate::modules::attendance::check_in,
        crate::modules::attendance::check_out,
        crate::modules::recruitment::get_job_opening,
        crate::modules::recruitment::publish_job_opening,
        crate::modules::recruitment::close_job_opening,
        crate::modules::recruitment::list_candidates,
        crate::modules::recruitment::get_candidate,
        crate::modules::recruitment::list_interviews,
        crate::modules::recruitment::get_interview,
        crate::modules::recruitment::complete_interview,
        crate::modules::training::get_plan,
        crate::modules::training::get_course,
        crate::modules::training::enroll_course,
        crate::modules::training::get_record,
        crate::modules::training::get_course_records,
        crate::modules::training::get_employee_records,
        crate::modules::salary_adjustment::approve_salary_adjustment,
        crate::modules::salary_adjustment::reject_salary_adjustment,
        crate::modules::leave::approve_leave,
        crate::modules::leave::reject_leave,
        crate::modules::contract::list_expiring_contracts,
        crate::modules::contract::create_renewal,
        crate::modules::contract::list_renewals,
        crate::modules::contract::get_renewal,
        crate::modules::contract::approve_renewal,
        crate::modules::contract::reject_renewal,
        crate::modules::contract::execute_renewal,
        crate::modules::performance::get_review,
        crate::modules::performance::submit_review,
        crate::modules::performance::approve_review,
        crate::modules::performance::list_goals,
        crate::modules::performance::get_goal,
        crate::modules::performance::get_employee_reviews,
        crate::modules::performance::get_employee_goals,
        crate::modules::settings::get_settings,
        crate::modules::reports::contract_summary,
        crate::modules::reports::training_summary,
        crate::modules::reports::payroll_summary,
        crate::modules::employee::get_employee_details,
        crate::modules::employee::export_employees,
        crate::modules::payroll::get_payroll_run,
        crate::modules::payroll::calculate_payroll_run,
        crate::modules::payroll::pay_payroll_run,
        crate::modules::payroll::list_payroll_items,
        crate::modules::payroll::get_payroll_item,
        crate::modules::payroll::list_payroll_details,
        crate::modules::payroll::generate_payroll_voucher,
        crate::modules::payroll::list_payroll_slips,
        crate::modules::setup::setup_departments,
        crate::modules::setup::setup_positions,
        crate::modules::setup::setup_admin_user,
        crate::modules::setup::complete_initialization,
        crate::modules::hrm_plugin::get_plugin_info,
        crate::modules::hrm_plugin::plugin_health_check,
        crate::modules::health::health_check,
        crate::modules::attendance::list_attendance_records,
        crate::modules::attendance::get_attendance_stats,
        crate::modules::recruitment::create_job_opening,
        crate::modules::recruitment::update_job_opening,
        crate::modules::recruitment::delete_job_opening,
        crate::modules::recruitment::create_candidate,
        crate::modules::recruitment::update_candidate,
        crate::modules::recruitment::delete_candidate,
        crate::modules::recruitment::create_interview,
        crate::modules::recruitment::update_interview,
        crate::modules::recruitment::delete_interview,
        crate::modules::training::create_plan,
        crate::modules::training::update_plan,
        crate::modules::training::delete_plan,
        crate::modules::training::create_course,
        crate::modules::training::update_course,
        crate::modules::training::delete_course,
        crate::modules::training::create_record,
        crate::modules::training::update_record,
        crate::modules::training::delete_record,
        crate::modules::training::activate_plan,
        crate::modules::training::deactivate_plan,
        crate::modules::training::complete_record,
        crate::modules::contract::list_expiring_tail,
        crate::modules::contract::update_renewal,
        crate::modules::contract::delete_renewal,
        crate::modules::settings::update_settings,
        crate::modules::dashboard::get_dashboard,
        crate::modules::payroll::create_payroll_run,
        crate::modules::payroll::delete_payroll_run,
            _doc_hrm_roles_list,
        _doc_hrm_roles_create,
        _doc_hrm_roles_get,
        _doc_hrm_roles_update,
        _doc_hrm_roles_delete,
        _doc_hrm_reports_attendance_summary_tail_get,
        _doc_hrm_reports_contract_summary_tail_get,
        _doc_hrm_reports_department_summary_tail_get,
        _doc_hrm_reports_employee_summary_tail_get,
        _doc_hrm_reports_payroll_summary_tail_get,
        _doc_hrm_reports_training_summary_tail_get,
),
    components(
        schemas(
            Employee,
            CreateEmployeeRequest,
            UpdateEmployeeRequest,
            Department,
            CreateDepartmentRequest,
            UpdateDepartmentRequest,
            Company,
            CreateCompanyRequest,
            UpdateCompanyRequest,
            AttendanceRecord,
            CreateAttendanceRequest,
            UpdateAttendanceRequest,
            Contract,
            CreateContractRequest,
            UpdateContractRequest,
            ContractRenewal,
            // === V284: 新增 schema ===
            LeaveRequest,
            CreateLeaveRequest,
            UpdateLeaveRequest,
            Position,
            CreatePositionRequest,
            UpdatePositionRequest,
            SalaryAdjustment,
            CreateSalaryAdjustmentRequest,
            UpdateSalaryAdjustmentRequest,
            SalaryAdjustmentPaginationParams,
            TrainingPlan,
            CreateTrainingPlanRequest,
            UpdateTrainingPlanRequest,
            TrainingCourse,
            CreateTrainingCourseRequest,
            UpdateTrainingCourseRequest,
            TrainingRecord,
            CreateTrainingRecordRequest,
            UpdateTrainingRecordRequest,
            TrainingPaginationParams,
            ListAuditLogsQuery,
            JobOpeningQueryParams,
        )
    ),
    tags(
        (name = "employees", description = "员工管理接口"),
        (name = "departments", description = "部门管理接口"),
        (name = "companies", description = "公司管理接口"),
        (name = "positions", description = "职位管理接口"),
        (name = "contracts", description = "合同管理接口"),
        (name = "attendance", description = "考勤管理接口"),
        (name = "reports", description = "报表分析接口"),
        (name = "setup", description = "初始化配置接口"),
        (name = "leave", description = "请假管理接口"),
        (name = "payroll", description = "薪资管理接口"),
        (name = "performance", description = "绩效管理接口"),
        (name = "recruitment", description = "招聘管理接口"),
        (name = "training", description = "培训管理接口"),
        (name = "salary_adjustment", description = "薪资调整接口"),
        (name = "audit", description = "审计日志接口"),
        (name = "health", description = "健康检查接口"),
        (name = "reports", description = "报表接口"),
        (name = "setup", description = "系统设置接口"),
        (name = "company", description = "company 接口"),
        (name = "department", description = "department 接口"),
        (name = "contract", description = "contract 接口"),
        (name = "position", description = "position 接口"),
        (name = "settings", description = "settings 接口"),
        (name = "employee", description = "employee 接口"),
    ),
    info(
        title = "TOPEMS-HRM API",
        version = "1.0.0",
        description = "人力资源管理服务 API",
        contact(
            name = "TOPEMS Team"
        )
    )
)]
pub struct ApiDoc;

// ==================== /roles 文档补齐（2026-12-02）====================
// roles 路由已挂、handler 无注解；实现为「待上游支持」的轻量兜底（空列表 / 200+内层404）。
// 路径与方法都是对外契约，补文档并如实描述行为。
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/roles",
    tag = "roles",
    responses((status = 200, description = "get /api/hrm/roles（待上游支持，返回兜底结构）"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_roles_list() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/hrm/roles",
    tag = "roles",
    responses((status = 200, description = "post /api/hrm/roles（待上游支持，返回兜底结构）"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_roles_create() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/roles/{id}",
    tag = "roles",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/hrm/roles/{id}（待上游支持，返回兜底结构）"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_roles_get() {}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/hrm/roles/{id}",
    tag = "roles",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/hrm/roles/{id}（待上游支持，返回兜底结构）"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_roles_update() {}
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/hrm/roles/{id}",
    tag = "roles",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "delete /api/hrm/roles/{id}（待上游支持，返回兜底结构）"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_roles_delete() {}


/// 文档用：GET /api/hrm/reports/attendance-summary/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/reports/attendance-summary/{tail}",
    tag = "HRM",
    responses((status = 200, description = "get /api/hrm/reports/attendance-summary/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_reports_attendance_summary_tail_get() {}

/// 文档用：GET /api/hrm/reports/contract-summary/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/reports/contract-summary/{tail}",
    tag = "HRM",
    responses((status = 200, description = "get /api/hrm/reports/contract-summary/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_reports_contract_summary_tail_get() {}

/// 文档用：GET /api/hrm/reports/department-summary/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/reports/department-summary/{tail}",
    tag = "HRM",
    responses((status = 200, description = "get /api/hrm/reports/department-summary/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_reports_department_summary_tail_get() {}

/// 文档用：GET /api/hrm/reports/employee-summary/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/reports/employee-summary/{tail}",
    tag = "HRM",
    responses((status = 200, description = "get /api/hrm/reports/employee-summary/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_reports_employee_summary_tail_get() {}

/// 文档用：GET /api/hrm/reports/payroll-summary/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/reports/payroll-summary/{tail}",
    tag = "HRM",
    responses((status = 200, description = "get /api/hrm/reports/payroll-summary/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_reports_payroll_summary_tail_get() {}

/// 文档用：GET /api/hrm/reports/training-summary/{tail}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/hrm/reports/training-summary/{tail}",
    tag = "HRM",
    responses((status = 200, description = "get /api/hrm/reports/training-summary/{tail}"), (status = 500, description = "服务内部错误")),
)]
fn _doc_hrm_reports_training_summary_tail_get() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_openapi_spec() {
        let spec = ApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize OpenAPI spec");
        let out_path = std::env::temp_dir().join("topems-hrm-openapi.json");
        std::fs::write(&out_path, json).expect("Failed to write spec");
        tracing::debug!("OpenAPI spec written to {:?}", out_path);
    }
}
