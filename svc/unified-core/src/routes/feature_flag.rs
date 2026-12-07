use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use topems_shared_core::TopemsError;
use utoipa::ToSchema;

use crate::middleware::permission::require_permission;
use crate::AppState;
use topems_shared_core::feature_flag::{FeatureContext, FeatureFlag, FeatureState};
use topems_shared_core::response::{api_success, ApiResponse};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct UpdateFeatureFlagRequest {
    pub enabled: bool,
}

#[utoipa::path(
    get,
    path = "/system/feature-flags",
    tag = "FeatureFlag",
    responses(
        (status = 200, description = "列出所有 Feature Flags")
    ),
    security(("BearerAuth" = ["system:read"]))
)]
pub(crate) async fn list_feature_flags(
    State(state): State<AppState>,
) -> Json<ApiResponse<Vec<FeatureFlag>>> {
    let flags = state.feature_flag_service.list_all();
    Json(api_success(flags))
}

#[utoipa::path(
    get,
    path = "/system/feature-flags/{key}",
    tag = "FeatureFlag",
    params(
        ("key" = String, Path, description = "Feature Flag key")
    ),
    responses(
        (status = 200, description = "获取单个 Feature Flag"),
        (status = 404, description = "Flag 不存在")
    ),
    security(("BearerAuth" = ["system:read"]))
)]
pub(crate) async fn get_feature_flag(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Json<ApiResponse<FeatureFlag>> {
    let flags = state.feature_flag_service.list_all();
    match flags.into_iter().find(|f| f.key == key) {
        Some(flag) => Json(api_success(flag)),
        None => Json(ApiResponse::from(TopemsError::ResourceNotFound(
            "Feature flag 不存在".to_string(),
        ))),
    }
}

/// `POST /api/core/feature-flags/check` 请求体（前端 useFeatureFlag 直接读 `enabled`）
#[derive(Debug, Clone, serde::Deserialize, ToSchema)]
pub struct CheckFeatureFlagRequest {
    pub key: String,
    #[serde(default)]
    pub context: Option<CheckFeatureFlagContext>,
}

#[derive(Debug, Clone, Default, serde::Deserialize, ToSchema)]
pub struct CheckFeatureFlagContext {
    pub tenant_id: Option<String>,
    pub user_id: Option<String>,
    pub environment: Option<String>,
    pub plan_tier: Option<String>,
}

/// 单个开关的求值：前端 hooks/useFeatureFlag.ts 就是打这个端点。
///
/// 返回**扁平** `{enabled}`（无 ApiResponse 包装）——前端按 `res.enabled` 读，
/// 这里不能套 api_success，否则永远取不到值。
#[utoipa::path(
    post,
    path = "/feature-flags/check",
    tag = "FeatureFlag",
    request_body = CheckFeatureFlagRequest,
    responses(
        (status = 200, description = "开关求值结果（扁平 {enabled}）")
    ),
    security(("BearerAuth" = ["system:read"]))
)]
pub(crate) async fn check_feature_flag(
    State(state): State<AppState>,
    Json(req): Json<CheckFeatureFlagRequest>,
) -> Json<serde_json::Value> {
    let ctx = req.context.unwrap_or_default();
    let fc = FeatureContext {
        tenant_id: ctx
            .tenant_id
            .as_deref()
            .and_then(|v| uuid::Uuid::parse_str(v).ok()),
        user_id: ctx
            .user_id
            .as_deref()
            .and_then(|v| uuid::Uuid::parse_str(v).ok()),
        environment: ctx.environment.unwrap_or_else(|| "prod".to_string()),
        plan_tier: ctx.plan_tier,
        metadata: std::collections::HashMap::new(),
    };
    let enabled = state.feature_flag_service.is_enabled(&req.key, &fc);
    Json(serde_json::json!({ "enabled": enabled, "key": req.key }))
}

#[utoipa::path(
    put,
    path = "/system/feature-flags/{key}",
    tag = "FeatureFlag",
    params(
        ("key" = String, Path, description = "Feature Flag key")
    ),
    request_body = UpdateFeatureFlagRequest,
    responses(
        (status = 200, description = "更新 Feature Flag 状态"),
        (status = 404, description = "Flag 不存在")
    ),
    security(("BearerAuth" = ["system:write"]))
)]
pub(crate) async fn update_feature_flag(
    State(state): State<AppState>,
    Path(key): Path<String>,
    Json(req): Json<UpdateFeatureFlagRequest>,
) -> Json<ApiResponse<FeatureFlag>> {
    let new_state = if req.enabled {
        FeatureState::Enabled
    } else {
        FeatureState::Disabled
    };

    let updated = state.feature_flag_service.update_state(&key, new_state);
    if !updated {
        return Json(ApiResponse::from(TopemsError::ResourceNotFound(
            "Feature flag 不存在".to_string(),
        )));
    }

    let flags = state.feature_flag_service.list_all();
    match flags.into_iter().find(|f| f.key == key) {
        Some(flag) => Json(api_success(flag)),
        None => Json(ApiResponse::from(TopemsError::Internal(
            "更新后查找失败".to_string(),
        ))),
    }
}

#[utoipa::path(
    post,
    path = "/system/feature-flags/{key}/refresh",
    tag = "FeatureFlag",
    params(
        ("key" = String, Path, description = "Feature Flag key")
    ),
    responses(
        (status = 200, description = "刷新 Feature Flag")
    ),
    security(("BearerAuth" = ["system:write"]))
)]
pub(crate) async fn refresh_feature_flag(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Json<ApiResponse<serde_json::Value>> {
    let flags = state.feature_flag_service.list_all();
    let exists = flags.iter().any(|f| f.key == key);

    Json(api_success(serde_json::json!({
        "key": key,
        "refreshed": true,
        "existed": exists
    })))
}

pub fn feature_flag_routes(state: &AppState) -> Router<AppState> {
    let read = Router::new()
        .route("/feature-flags/check", post(check_feature_flag))
        .route("/system/feature-flags", get(list_feature_flags))
        .route("/system/feature-flags/{key}", get(get_feature_flag))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("system:read"),
        ));

    let write = Router::new()
        .route("/system/feature-flags/{key}", put(update_feature_flag))
        .route(
            "/system/feature-flags/{key}/refresh",
            post(refresh_feature_flag),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("system:write"),
        ));

    read.merge(write)
}
