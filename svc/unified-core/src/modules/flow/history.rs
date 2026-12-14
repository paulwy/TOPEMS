//! History submodule - Workflow history record handlers
//!
//! 第 151 批：本模块 4 个 handler 此前一律返回 `{"success": true, "data": []}` /
//! `{"success": true, "data": null}`，既不查库也不带租户过滤 —— 对任何调用方都表现为
//! 「查到了，只是没有历史」。真实数据源存在但口径未定（`public.core_workflow_instances`
//! 的终态实例 vs `flow.audit_logs` 操作留痕），未做取舍前返回 501「尚未启用」比返回空列表
//! 诚实。接真实查询时按 `instance.rs` 的 `TenantScope` + `RlsTxnCell` 通道实现。

use crate::AppState;
use axum::extract::{Path, State};
use topems_shared_core::response::ApiResponse;

const NOT_IMPLEMENTED: &str = "尚未实现：工作流历史记录尚未启用";

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/history",
    tag = "Flow-History",
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 501, description = "尚未实现：工作流历史记录尚未启用"),
    ),
)]
pub async fn list_history(State(_state): State<AppState>) -> ApiResponse<serde_json::Value> {
    tracing::warn!("Flow history list_history：历史记录尚未启用");
    ApiResponse::not_implemented(NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/history/{id}",
    tag = "Flow-History",
    params(
        ("id" = String, Path, description = "历史记录ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 501, description = "尚未实现：工作流历史记录尚未启用"),
    ),
)]
pub async fn get_history(
    State(_state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    tracing::warn!(id = %id, "Flow history get_history：历史记录尚未启用");
    ApiResponse::not_implemented(NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/history/instance/{instance_id}",
    tag = "Flow-History",
    params(
        ("instance_id" = String, Path, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 501, description = "尚未实现：工作流历史记录尚未启用"),
    ),
)]
pub async fn get_instance_history(
    State(_state): State<AppState>,
    Path(instance_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    tracing::warn!(instance_id = %instance_id, "Flow history get_instance_history：历史记录尚未启用");
    ApiResponse::not_implemented(NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/history/workflow/{workflow_id}",
    tag = "Flow-History",
    params(
        ("workflow_id" = String, Path, description = "工作流ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 501, description = "尚未实现：工作流历史记录尚未启用"),
    ),
)]
pub async fn get_workflow_history(
    State(_state): State<AppState>,
    Path(workflow_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    tracing::warn!(workflow_id = %workflow_id, "Flow history get_workflow_history：历史记录尚未启用");
    ApiResponse::not_implemented(NOT_IMPLEMENTED)
}
