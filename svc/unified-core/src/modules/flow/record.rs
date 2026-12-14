//! Record submodule - Approval record handlers
//!
//! 第 151 批：本模块 2 个 handler 此前返回 `{"success": true, "data": []}` /
//! `{"success": true, "data": null}`，不查任何表。审批留痕的真实读取入口已是
//! `flow/approval.rs` 的 `/api/core/flow/approvals*` 一组（按 `public.approvals` /
//! `public.approval_records` 查询），本组没有独立语义，故返回 501 而不冒充「空记录」。

use crate::AppState;
use axum::extract::{Path, State};
use topems_shared_core::response::ApiResponse;

const NOT_IMPLEMENTED: &str = "尚未实现：审批记录独立查询尚未启用，请使用 /api/core/flow/approvals";

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/records",
    tag = "Flow-Approval",
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 501, description = "尚未实现：审批记录独立查询尚未启用"),
    ),
)]
pub async fn list_records(State(_state): State<AppState>) -> ApiResponse<serde_json::Value> {
    tracing::warn!("Flow record list_records：审批记录独立查询尚未启用");
    ApiResponse::not_implemented(NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/records/{approval_id}",
    tag = "Flow-Approval",
    params(
        ("approval_id" = String, Path, description = "审批ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
        (status = 501, description = "尚未实现：审批记录独立查询尚未启用"),
    ),
)]
pub async fn get_record(
    State(_state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    tracing::warn!(id = %id, "Flow record get_record：审批记录独立查询尚未启用");
    ApiResponse::not_implemented(NOT_IMPLEMENTED)
}
