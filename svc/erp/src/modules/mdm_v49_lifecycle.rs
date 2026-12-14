use axum::{extract::Path, extract::Query, extract::State, Json};
const V49_LIFECYCLE_NOT_IMPLEMENTED: &str = "主数据生命周期未接入持久化：实体阶段、任务清单、阶段流转事件全部只存在进程内 LazyLock<LifecycleStore>，种子实体（阿里巴巴集团/C0001、zhangsan/lisi）是启动时现编的，库里没有生命周期表。";
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

use super::super::ApiState;
use super::mdm_v49_types::*;

// ==================== 处理器：生命周期实体 ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/mdm-v49/lifecycle/entities",
    tag = "MdmV49",
    operation_id = "list_lifecycle_entities",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn list_lifecycle_entities(
    State(_state): State<ApiState>,
    Query(_params): Query<LifecycleEntityQuery>,
) -> ApiResponse<PaginatedResponse<LifecycleEntity>> {
    ApiResponse::not_implemented(V49_LIFECYCLE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/api/erp/mdm-v49/lifecycle/entities/{master_data_id}",
    tag = "Master Data",
    operation_id = "get_lifecycle_entity",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn get_lifecycle_entity(
    State(_state): State<ApiState>,
    Path(_master_data_id): Path<String>,
) -> ApiResponse<LifecycleEntity> {
    ApiResponse::not_implemented(V49_LIFECYCLE_NOT_IMPLEMENTED)
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/api/erp/mdm-v49/lifecycle/entities",
    tag = "Master Data",
    operation_id = "create_lifecycle_entity",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn create_lifecycle_entity(
    State(_state): State<ApiState>,
    Json(_payload): Json<serde_json::Value>,
) -> ApiResponse<LifecycleEntity> {
    ApiResponse::not_implemented(V49_LIFECYCLE_NOT_IMPLEMENTED)
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/api/erp/mdm-v49/lifecycle/entities/{master_data_id}",
    tag = "Master Data",
    operation_id = "transition_lifecycle_stage",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn transition_lifecycle_stage(
    State(_state): State<ApiState>,
    Path(_master_data_id): Path<String>,
    Json(_req): Json<TransitionRequest>,
) -> ApiResponse<LifecycleEntity> {
    ApiResponse::not_implemented(V49_LIFECYCLE_NOT_IMPLEMENTED)
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/api/erp/mdm-v49/lifecycle/entities/{master_data_id}/tasks/{task_id}",
    tag = "Master Data",
    operation_id = "update_lifecycle_task",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn update_lifecycle_task(
    State(_state): State<ApiState>,
    Path((_master_data_id, _task_id)): Path<(String, String)>,
    Json(_req): Json<TaskUpdateRequest>,
) -> ApiResponse<LifecycleEntity> {
    ApiResponse::not_implemented(V49_LIFECYCLE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/api/erp/mdm-v49/lifecycle/entities/{master_data_id}/events",
    tag = "Master Data",
    operation_id = "get_lifecycle_events",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn get_lifecycle_events(
    State(_state): State<ApiState>,
    Path(_master_data_id): Path<String>,
) -> ApiResponse<Vec<LifecycleEvent>> {
    ApiResponse::not_implemented(V49_LIFECYCLE_NOT_IMPLEMENTED)
}
