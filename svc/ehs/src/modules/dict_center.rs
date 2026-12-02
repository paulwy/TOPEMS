//! 统一数据字典维护面。
//!
//! 监测类型 / 法规分类 / 预案分类三张字典原先分散在
//! `environmental_compliance` 与 `emergency_plan` 两个模块下，各自一套路由；
//! 前端要做「字典维护」页就得记住三条不同前缀。本模块把它们收敛成
//! `/api/ehs/dicts/{kind}` 一种形状，kind 白名单固定，实际读写在
//! [`crate::shared::dict`] 里复用同一套 helper。
//!
//! 说明：业务侧的旧路径（`/environmental-compliance/monitoring/types` 等）
//! 继续保留，供表单/筛选下拉使用；这里只作为维护入口。

use axum::{
    extract::{Path, State},
    routing::{get, put},
    Extension, Json, Router,
};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;

use crate::shared::dict::{
    self, CreateDictItemRequest, DictSpec, UpdateDictItemRequest, MONITOR_TYPES, PLAN_CATEGORIES,
    REGULATION_CATEGORIES,
};
use crate::shared::AppState;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/dicts", get(list_dicts))
        .route("/dicts/{kind}", get(list_items).post(create_item))
        .route("/dicts/{kind}/{id}", put(update_item).delete(delete_item))
}

/// kind 白名单：只接受这三张表，未知 kind 一律 400。
fn spec_of(kind: &str) -> Option<DictSpec> {
    match kind {
        "monitor-types" => Some(MONITOR_TYPES),
        "regulation-categories" => Some(REGULATION_CATEGORIES),
        "plan-categories" => Some(PLAN_CATEGORIES),
        _ => None,
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/dicts",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_dicts() -> ApiResponse<Vec<serde_json::Value>> {
    ApiResponse::success(
        vec![
            serde_json::json!({
                "kind": "monitor-types",
                "label": MONITOR_TYPES.label,
                "table": MONITOR_TYPES.table,
            }),
            serde_json::json!({
                "kind": "regulation-categories",
                "label": REGULATION_CATEGORIES.label,
                "table": REGULATION_CATEGORIES.table,
            }),
            serde_json::json!({
                "kind": "plan-categories",
                "label": PLAN_CATEGORIES.label,
                "table": PLAN_CATEGORIES.table,
            }),
        ],
        "获取字典清单成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/dicts/{kind}",
    tag = "ehs",
    params(("kind" = String, Path, description = "字典类型")),
    responses((status = 200, description = "OK")),
)]
pub async fn list_items(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(kind): Path<String>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let spec = match spec_of(&kind) {
        Some(s) => s,
        None => return ApiResponse::bad_request("未知的字典类型"),
    };
    dict::list(&state, &claims, spec, "ehs.dict_center.list_items").await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/dicts/{kind}",
    tag = "ehs",
    params(("kind" = String, Path, description = "字典类型")),
    request_body = CreateDictItemRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn create_item(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(kind): Path<String>,
    Json(req): Json<CreateDictItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let spec = match spec_of(&kind) {
        Some(s) => s,
        None => return ApiResponse::bad_request("未知的字典类型"),
    };
    dict::create(&state, &claims, spec, req).await
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/dicts/{kind}/{id}",
    tag = "ehs",
    params(
        ("kind" = String, Path, description = "字典类型"),
        ("id" = String, Path, description = "字典项ID"),
    ),
    request_body = UpdateDictItemRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn update_item(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path((kind, id)): Path<(String, String)>,
    Json(req): Json<UpdateDictItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let spec = match spec_of(&kind) {
        Some(s) => s,
        None => return ApiResponse::bad_request("未知的字典类型"),
    };
    dict::update(&state, &claims, spec, &id, req).await
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/dicts/{kind}/{id}",
    tag = "ehs",
    params(
        ("kind" = String, Path, description = "字典类型"),
        ("id" = String, Path, description = "字典项ID"),
    ),
    responses((status = 200, description = "OK")),
)]
pub async fn delete_item(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path((kind, id)): Path<(String, String)>,
) -> ApiResponse<()> {
    let spec = match spec_of(&kind) {
        Some(s) => s,
        None => return ApiResponse::bad_request("未知的字典类型"),
    };
    dict::delete(&state, &claims, spec, &id).await
}
