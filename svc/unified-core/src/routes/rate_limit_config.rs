// 限流 / 非重放配置管理端点（前端 admin RateLimitConfigPage 契约）
// GET/PUT /iam/v1/rate-limit/config           —— 读写多维度限流配置（内存态，进程内生效）
// POST    /iam/v1/rate-limit/config/reset     —— 恢复出厂默认（默认值以后端 RateLimitConfig::default 为准）
// GET/PUT /iam/v1/rate-limit/config/anti-replay —— 读写非重放配置

use axum::{
    extract::State,
    routing::{get, post, put},
    Json, Router,
};

use crate::middleware::anti_replay::AntiReplayConfig;
use crate::middleware::rate_limit::RateLimitConfig;
use crate::AppState;
use topems_shared_core::response::ApiResponse;

pub fn rate_limit_config_routes(state: &AppState) -> Router<AppState> {
    // 挂载点提供 /iam/v1 前缀（routes/mod.rs nest），此处路由相对该前缀
    Router::new()
        .route("/rate-limit/config", get(get_rate_limit_config))
        .route("/rate-limit/config", put(update_rate_limit_config))
        .route("/rate-limit/config/reset", post(reset_rate_limit_config))
        .route(
            "/rate-limit/config/anti-replay",
            get(get_anti_replay_config),
        )
        .route(
            "/rate-limit/config/anti-replay",
            put(update_anti_replay_config),
        )
        // B2-1b：改限流/非重放配置此前只需登录。按方法分流。
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crate::middleware::permission::require_permission_rw(
                "system:rate-limit:read",
                "system:rate-limit:write",
            ),
        ))
        .with_state(state.clone())
}

#[utoipa::path(
    get,
    path = "/iam/v1/rate-limit/config",
    tag = "Core-System",
    security(("BearerAuth" = ["system:rate-limit:read"])),
    responses(
        (status = 200, description = "查询多维度限流配置"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn get_rate_limit_config(State(state): State<AppState>) -> ApiResponse<RateLimitConfig> {
    let cfg = state.rate_limit_middleware.config().await;
    ApiResponse::success(cfg, "查询成功")
}

#[utoipa::path(
    put,
    path = "/iam/v1/rate-limit/config",
    request_body = RateLimitConfig,
    tag = "Core-System",
    security(("BearerAuth" = ["system:rate-limit:write"])),
    responses(
        (status = 200, description = "更新多维度限流配置"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn update_rate_limit_config(
    State(state): State<AppState>,
    Json(mut next): Json<RateLimitConfig>,
) -> ApiResponse<RateLimitConfig> {
    // 合法性兜底：限流参数必须为正
    next.user_default.requests = next.user_default.requests.max(1);
    next.ip_default.requests = next.ip_default.requests.max(1);
    next.tenant_default.requests = next.tenant_default.requests.max(1);
    next.global_default.requests = next.global_default.requests.max(1);
    next.updated_at = Some(chrono::Utc::now());
    state.rate_limit_middleware.update_config(next).await;
    let cfg = state.rate_limit_middleware.config().await;
    ApiResponse::success(cfg, "更新成功")
}

/// 恢复出厂默认限流配置。
///
/// 前端「恢复默认」按钮此前发的是 `POST /iam/v1/rate-limit/config`（该路径只挂了 GET/PUT），
/// 必然 405；而且页面里的 DEFAULT_CONFIG 与后端默认值早已不一致（tenant 2000 vs 500 等），
/// 让前端自己拼默认值只会把口径错列写进运行时。默认值只由后端 `Default` 说了算。
#[utoipa::path(
    post,
    path = "/iam/v1/rate-limit/config/reset",
    tag = "Core-System",
    // 真实门在 create_routes() 的 require_permission_rw：读走 system:rate-limit:read、
    // 写走 system:rate-limit:write。原来这里写 system:write，与挂载门不一致（Gate AG 4→5）。
    security(("BearerAuth" = ["system:rate-limit:write"])),
    responses(
        (status = 200, description = "恢复默认限流配置并返回生效值"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn reset_rate_limit_config(
    State(state): State<AppState>,
) -> ApiResponse<RateLimitConfig> {
    let mut next = RateLimitConfig::default();
    next.updated_at = Some(chrono::Utc::now());
    state.rate_limit_middleware.update_config(next).await;
    let cfg = state.rate_limit_middleware.config().await;
    ApiResponse::success(cfg, "已恢复默认配置")
}

#[utoipa::path(
    get,
    path = "/iam/v1/rate-limit/config/anti-replay",
    tag = "Core-System",
    security(("BearerAuth" = ["system:rate-limit:read"])),
    responses(
        (status = 200, description = "查询非重放配置"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn get_anti_replay_config(
    State(state): State<AppState>,
) -> ApiResponse<AntiReplayConfig> {
    let cfg = state.anti_replay_state.config().await;
    ApiResponse::success(cfg, "查询成功")
}

#[utoipa::path(
    put,
    path = "/iam/v1/rate-limit/config/anti-replay",
    request_body = AntiReplayConfig,
    tag = "Core-System",
    security(("BearerAuth" = ["system:rate-limit:write"])),
    responses(
        (status = 200, description = "更新非重放配置"),
        (status = 500, description = "服务内部错误")
    ),
)]
pub async fn update_anti_replay_config(
    State(state): State<AppState>,
    Json(next): Json<AntiReplayConfig>,
) -> ApiResponse<AntiReplayConfig> {
    state.anti_replay_state.update_config(next).await;
    let cfg = state.anti_replay_state.config().await;
    ApiResponse::success(cfg, "更新成功")
}
