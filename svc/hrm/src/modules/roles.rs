//! HRM 角色（Role）前端契约兜底模块
//!
//! 【DEPRECATED 2026-10-21 批6/P2-10】本模块为「契约兜底」空桩（前端 roleApi 由
//! createCrudApi 合成 5 端点、adminApi 契约引用但无页面 UI 消费）。HRM 无独立角色
//! 资源表，角色/权限统一由 IAM 承载；本模块按"死代码端点轻量兜底"策略保留挂载，
//! 避免 BFF catch-all 裸 404。后续角色资源落地（IAM 侧）时应由真实实现替换，
//! 或确认前端角色管理页上线后再行迁移，勿删除挂载（契约在则需响应）。
//!
//! 前端 `roleApi = createCrudApi<Role>('/roles')` 合成了 5 个标准 CRUD 端点，
//! 但 HRM 侧暂无独立的角色资源表（权限/角色统一由 IAM 承载）。本模块按
//! "死代码端点轻量兜底" 策略补挂路由，避免 BFF catch-all 裸 404：
//! 第 159 批：5 个端点此前全部回 `success:true`——列表返回空分页、详情回
//! HTTP 200 + 内层 code=404、写操作（创建/更新/删除）不落地但仍回「已记录」成功回执。
//! 对调用方而言这等于「角色资源存在且操作成功」，而 HRM 根本没有角色资源表，
//! 回执没有任何东西背书。现统一改 **501**（`ApiResponse::not_implemented`），
//! 明确「能力缺失」，不再伪造空集合与成功回执；路由与 operationId 保持不变，
//! 待 IAM 侧角色资源落地后替换为真实实现。

use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use uuid::Uuid;

use super::ApiState;
use topems_shared_core::response::ApiResponse;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/roles", get(list_roles).post(create_role))
        .route(
            "/roles/{id}",
            get(get_role).put(update_role).delete(delete_role),
        )
}

/// GET /roles — 角色列表（集合类空列表兜底，待上游支持）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:role:read"])),
    path = "/api/hrm/roles",
    tag = "roles",
    responses((status = 501, description = "能力缺失：HRM 无角色资源表，角色/权限由 IAM 承载")),
)]
pub async fn list_roles(State(_state): State<ApiState>) -> ApiResponse<serde_json::Value> {
    // 没有角色资源表可查：空分页会与「确实没有角色」同形，按 150~158 批口径改 501。
    ApiResponse::not_implemented("角色能力未落地：HRM 无角色资源表，角色/权限统一由 IAM 承载")
}

/// GET /roles/{id} — 角色详情（详情类：HTTP 200 + 内层 404）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:role:read"])),
    path = "/api/hrm/roles/{id}",
    tag = "roles",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 501, description = "能力缺失：HRM 无角色资源表，角色/权限由 IAM 承载")),
)]
pub async fn get_role(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    // 没有角色资源表可查：无法区分「不存在」与「无此能力」，回 501 而不是内层 404。
    let _ = id;
    ApiResponse::not_implemented("角色能力未落地：HRM 无角色资源表，角色/权限统一由 IAM 承载")
}

/// POST /roles — 创建角色（轻量兜底，不落地，待上游支持）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["hrm:role:create"])),
    path = "/api/hrm/roles",
    tag = "roles",
    responses((status = 501, description = "能力缺失：HRM 无角色资源表，角色/权限由 IAM 承载")),
)]
pub async fn create_role(
    State(_state): State<ApiState>,
    Json(_body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    // 不落地却回「已记录」= 假成功；直接 501。
    ApiResponse::not_implemented("角色能力未落地：HRM 无角色资源表，本次未创建任何角色")
}

/// PUT /roles/{id} — 更新角色（轻量兜底，不落地，待上游支持）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["hrm:role:update"])),
    path = "/api/hrm/roles/{id}",
    tag = "roles",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 501, description = "能力缺失：HRM 无角色资源表，角色/权限由 IAM 承载")),
)]
pub async fn update_role(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Json(_body): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    // 不落地却回「已记录」= 假成功；直接 501。
    let _ = id;
    ApiResponse::not_implemented("角色能力未落地：HRM 无角色资源表，本次未更新任何角色")
}

/// DELETE /roles/{id} — 删除角色（轻量兜底，不落地，待上游支持）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["hrm:role:delete"])),
    path = "/api/hrm/roles/{id}",
    tag = "roles",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 501, description = "能力缺失：HRM 无角色资源表，角色/权限由 IAM 承载")),
)]
pub async fn delete_role(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    // 不落地却回「已记录」= 假成功；直接 501。
    let _ = id;
    ApiResponse::not_implemented("角色能力未落地：HRM 无角色资源表，本次未删除任何角色")
}
