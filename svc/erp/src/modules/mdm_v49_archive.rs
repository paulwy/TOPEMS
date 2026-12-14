use axum::{extract::Path, extract::Query, extract::State, Json};
const ARCHIVE_NOT_IMPLEMENTED: &str = "主数据归档未接入持久化：归档策略、归档记录都存进程内 LazyLock<LifecycleStore>，种子策略（财务凭证 3 年→Glacier 等）是启动时现编的，库里没有归档策略/归档记录表；restore 只改内存状态。";
use serde::Deserialize;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

use super::super::ApiState;
use super::mdm_v49_types::*;

// ==================== 处理器：归档策略 ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/mdm-v49/archive/policies",
    tag = "MdmV49",
    operation_id = "list_archive_policies",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn list_archive_policies(
    State(_state): State<ApiState>,
    Query(_params): Query<ArchivePolicyQuery>,
) -> ApiResponse<PaginatedResponse<ArchivePolicy>> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ArchivePolicyQuery {
    pub domain: Option<String>,
    pub entity_type: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/mdm-v49/archive/policies",
    tag = "MdmV49",
    operation_id = "create_archive_policy",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn create_archive_policy(
    State(_state): State<ApiState>,
    Json(_req): Json<ArchivePolicyRequest>,
) -> ApiResponse<ArchivePolicy> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/mdm-v49/archive/policies/{policy_id}",
    tag = "MdmV49",
    operation_id = "get_archive_policy",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn get_archive_policy(
    State(_state): State<ApiState>,
    Path(_policy_id): Path<String>,
) -> ApiResponse<ArchivePolicy> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/mdm-v49/archive/policies/{policy_id}",
    tag = "MdmV49",
    operation_id = "update_archive_policy",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn update_archive_policy(
    State(_state): State<ApiState>,
    Path(_policy_id): Path<String>,
    Json(_req): Json<ArchivePolicyRequest>,
) -> ApiResponse<ArchivePolicy> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/mdm-v49/archive/policies/{policy_id}",
    tag = "MdmV49",
    operation_id = "delete_archive_policy",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn delete_archive_policy(
    State(_state): State<ApiState>,
    Path(_policy_id): Path<String>,
) -> ApiResponse<()> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

// ==================== 处理器：归档执行 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/mdm-v49/archive/run",
    tag = "MdmV49",
    operation_id = "run_archive",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn run_archive(
    State(_state): State<ApiState>,
    Json(_req): Json<ArchiveRunRequest>,
) -> ApiResponse<Vec<ArchiveRecord>> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/mdm-v49/archive/records",
    tag = "MdmV49",
    operation_id = "list_archive_records",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn list_archive_records(
    State(_state): State<ApiState>,
    Query(_params): Query<ArchiveRecordQuery>,
) -> ApiResponse<PaginatedResponse<ArchiveRecord>> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/mdm-v49/archive/records/{record_id}",
    tag = "MdmV49",
    operation_id = "get_archive_record",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn get_archive_record(
    State(_state): State<ApiState>,
    Path(_record_id): Path<String>,
) -> ApiResponse<ArchiveRecord> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:update"])),
    path = "/mdm-v49/archive/records/{record_id}/restore",
    tag = "MdmV49",
    operation_id = "restore_archive_record",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn restore_archive_record(
    State(_state): State<ApiState>,
    Path(_record_id): Path<String>,
    Json(_req): Json<ArchiveRestoreRequest>,
) -> ApiResponse<ArchiveRecord> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

// ==================== 动词式契约补绑 ====================
// 前端 readOps.ts / writeOps.ts 声明的扁平动词路径（无 {id} 路径段），
// 与上方 RESTful 同族处理器共用内存存储；请求体宽松解析（空对象 -> 占位默认值），
// 返回 payload 结构与兄弟端点（ArchivePolicy / ArchiveRecord）保持一致。

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ArchivePolicyVerbQuery {
    pub policy_id: Option<String>,
    pub id: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ArchiveRecordVerbQuery {
    pub record_id: Option<String>,
    pub id: Option<String>,
}

/// GET /mdm-v49/get-archive-policy
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:master_data:read"])),
    path = "/api/erp/mdm-v49/get-archive-policy",
    tag = "ERP-mdm_v49_archive",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn get_archive_policy_verb(
    State(_state): State<ApiState>,
    Query(_params): Query<ArchivePolicyVerbQuery>,
) -> ApiResponse<ArchivePolicy> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

/// POST /mdm-v49/create-archive-policy
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master_data:create"])),
    path = "/api/erp/mdm-v49/create-archive-policy",
    tag = "ERP-mdm_v49_archive",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn create_archive_policy_verb(
    State(_state): State<ApiState>,
    Json(_payload): Json<serde_json::Value>,
) -> ApiResponse<ArchivePolicy> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

/// PUT /mdm-v49/update-archive-policy
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:master_data:update"])),
    path = "/api/erp/mdm-v49/update-archive-policy",
    tag = "ERP-mdm_v49_archive",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn update_archive_policy_verb(
    State(_state): State<ApiState>,
    Query(_params): Query<ArchivePolicyVerbQuery>,
    Json(_payload): Json<serde_json::Value>,
) -> ApiResponse<ArchivePolicy> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

/// DELETE /mdm-v49/delete-archive-policy
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:master_data:delete"])),
    path = "/api/erp/mdm-v49/delete-archive-policy",
    tag = "ERP-mdm_v49_archive",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn delete_archive_policy_verb(
    State(_state): State<ApiState>,
    Query(_params): Query<ArchivePolicyVerbQuery>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}

/// POST /mdm-v49/restore-archive-record
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master_data:create"])),
    path = "/api/erp/mdm-v49/restore-archive-record",
    tag = "ERP-mdm_v49_archive",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存种子 + 内存状态机，无持久化表"),(status = 500, description = "服务内部错误")),
)]
pub async fn restore_archive_record_verb(
    State(_state): State<ApiState>,
    Query(_params): Query<ArchiveRecordVerbQuery>,
    Json(_payload): Json<serde_json::Value>,
) -> ApiResponse<ArchiveRecord> {
    ApiResponse::not_implemented(ARCHIVE_NOT_IMPLEMENTED)
}
