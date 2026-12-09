use axum::{extract::State, Json};
const V49_STATS_NOT_IMPLEMENTED: &str = "生命周期统计/仪表盘未接入真实数据：没有生命周期、归档、退役表可聚合，此前对进程内 LazyLock 数据计数，种子实体（阿里巴巴集团/C0001、zhangsan/lisi）也是启动时现编的，重启归零。";
use topems_shared_core::response::ApiResponse;

use super::super::ApiState;
use super::mdm_v49_types::*;

// ==================== 处理器：仪表盘与统计 ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/mdm-v49/stats/lifecycle",
    tag = "MdmV49",
    operation_id = "get_lifecycle_stats",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_lifecycle_stats(State(_state): State<ApiState>) -> ApiResponse<LifecycleStats> {
    ApiResponse::not_implemented(V49_STATS_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/mdm-v49/stats/archive",
    tag = "MdmV49",
    operation_id = "get_archive_stats",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_archive_stats(State(_state): State<ApiState>) -> ApiResponse<ArchiveStats> {
    ApiResponse::not_implemented(V49_STATS_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/mdm-v49/stats/retirement",
    tag = "MdmV49",
    operation_id = "get_retirement_stats",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_retirement_stats(
    State(_state): State<ApiState>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(V49_STATS_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/mdm-v49/sla/check",
    tag = "MdmV49",
    operation_id = "run_sla_check",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn run_sla_check(State(_state): State<ApiState>) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(V49_STATS_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/mdm-v49/dashboard",
    tag = "MdmV49",
    operation_id = "get_lifecycle_dashboard",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::cast_possible_wrap, clippy::as_conversions)]
pub async fn get_lifecycle_dashboard(
    State(_state): State<ApiState>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(V49_STATS_NOT_IMPLEMENTED)
}

// ==================== 动词式契约补绑 ====================
// 前端 writeOps2.ts / readOps.ts 声明的扁平动词路径，与上方 RESTful 同族处理器
// 共用内存存储；payload 同时覆盖 mdmLifecycle.ts 契约字段（total/passed/failed、
// lifecycle/archive/retirement/sla_compliance）与兄弟端点既有字段。

/// POST /mdm-v49/run-sla-check
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master_data:create"])),
    path = "/api/erp/mdm-v49/run-sla-check",
    tag = "ERP-mdm_v49_stats",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn run_sla_check_verb(
    State(_state): State<ApiState>,
    Json(_payload): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(V49_STATS_NOT_IMPLEMENTED)
}

/// GET /mdm-v49/get-lifecycle-dashboard
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:master_data:read"])),
    path = "/api/erp/mdm-v49/get-lifecycle-dashboard",
    tag = "ERP-mdm_v49_stats",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn get_lifecycle_dashboard_verb(
    State(_state): State<ApiState>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(V49_STATS_NOT_IMPLEMENTED)
}
