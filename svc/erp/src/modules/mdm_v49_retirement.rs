use axum::{extract::Path, extract::Query, extract::State, Json};
const RETIREMENT_NOT_IMPLEMENTED: &str = "主数据退役未接入持久化：退役计划、影响评估、通知、确认/执行/回滚/取消全部只改进程内 LazyLock<LifecycleStore> 里的 Vec，库里没有退役计划表，也没有影响评估数据源。";
use serde::Deserialize;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

use super::super::ApiState;
use super::mdm_v49_types::*;

// ==================== 处理器：退役管理 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/api/erp/mdm-v49/retirement/plans",
    tag = "Master Data",
    operation_id = "create_retirement_plan",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn create_retirement_plan(
    State(_state): State<ApiState>,
    Json(_req): Json<RetirementPlanRequest>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/mdm-v49/retirement/plans",
    tag = "MdmV49",
    operation_id = "list_retirement_plans",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn list_retirement_plans(
    State(_state): State<ApiState>,
    Query(_params): Query<RetirementPlanQuery>,
) -> ApiResponse<PaginatedResponse<RetirementPlan>> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct RetirementPlanQuery {
    pub status: Option<String>,
    pub entity_type: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl RetirementStatus {
    fn from_str(s: &str) -> Self {
        match s {
            "impact_assessed" => Self::ImpactAssessed,
            "stakeholder_notified" => Self::StakeholderNotified,
            "confirmed" => Self::Confirmed,
            "executing" => Self::Executing,
            "completed" => Self::Completed,
            "rolled_back" => Self::RolledBack,
            "cancelled" => Self::Cancelled,
            _ => Self::Draft,
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/mdm-v49/retirement/plans/{plan_id}",
    tag = "Master Data",
    operation_id = "get_retirement_plan",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn get_retirement_plan(
    State(_state): State<ApiState>,
    Path(_plan_id): Path<String>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/mdm-v49/retirement/plans/{plan_id}/assess",
    tag = "Master Data",
    operation_id = "assess_impact",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn assess_impact(
    State(_state): State<ApiState>,
    Path(_plan_id): Path<String>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/mdm-v49/retirement/plans/{plan_id}/notify",
    tag = "Master Data",
    operation_id = "notify_stakeholders",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn notify_stakeholders(
    State(_state): State<ApiState>,
    Path(_plan_id): Path<String>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/mdm-v49/retirement/plans/{plan_id}/confirm",
    tag = "Master Data",
    operation_id = "confirm_retirement_plan",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn confirm_retirement_plan(
    State(_state): State<ApiState>,
    Path(_plan_id): Path<String>,
    Json(_req): Json<RetirementConfirmRequest>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/mdm-v49/retirement/plans/{plan_id}/execute",
    tag = "MdmV49",
    operation_id = "execute_retirement_plan",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions)]
pub async fn execute_retirement_plan(
    State(_state): State<ApiState>,
    Path(_plan_id): Path<String>,
    Json(_req): Json<RetirementExecuteRequest>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:update"])),
    path = "/mdm-v49/retirement/plans/{plan_id}/rollback",
    tag = "MdmV49",
    operation_id = "rollback_retirement_plan",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn rollback_retirement_plan(
    State(_state): State<ApiState>,
    Path(_plan_id): Path<String>,
    Json(_req): Json<RetirementRollbackRequest>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:update"])),
    path = "/mdm-v49/retirement/plans/{plan_id}/cancel",
    tag = "MdmV49",
    operation_id = "cancel_retirement_plan",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn cancel_retirement_plan(
    State(_state): State<ApiState>,
    Path(_plan_id): Path<String>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

// ==================== 动词式契约补绑 ====================
// 前端 readOps.ts / writeOps.ts 声明的扁平动词路径（无 {id} 路径段），
// 与上方 RESTful 同族处理器共用内存存储与状态机语义。

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct RetirementPlanVerbQuery {
    pub plan_id: Option<String>,
    pub id: Option<String>,
}

/// GET /mdm-v49/cancel-retirement-plan
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:master_data:read"])),
    path = "/api/erp/mdm-v49/cancel-retirement-plan",
    tag = "ERP-mdm_v49_retirement",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn cancel_retirement_plan_verb(
    State(_state): State<ApiState>,
    Query(_params): Query<RetirementPlanVerbQuery>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}

/// POST /mdm-v49/rollback-retirement-plan
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master_data:create"])),
    path = "/api/erp/mdm-v49/rollback-retirement-plan",
    tag = "ERP-mdm_v49_retirement",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn rollback_retirement_plan_verb(
    State(_state): State<ApiState>,
    Query(_params): Query<RetirementPlanVerbQuery>,
    Json(_payload): Json<serde_json::Value>,
) -> ApiResponse<RetirementPlan> {
    ApiResponse::not_implemented(RETIREMENT_NOT_IMPLEMENTED)
}
