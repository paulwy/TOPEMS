//! 插件健康检查（与其他插件服务对齐的 `/api/plugins/health` 契约）。
//!
//! 前端插件注册中心会按 `/plugin-health/{code}/api/plugins/health` 探测各服务。
//! 此前 finance 未挂载该路由，探测会回落到前端 SPA 页面（200 HTML），
//! 监控侧无法真实反映 finance 库是否可达。
//!
//! 位置约束：本路由必须挂在**根级公共路由**（`main` 在 `build_application` 之后
//! 用 `Router::new().route("/api/plugins/health", ...)` 直接声明并 merge，形态与 analytics 一致）。
//! 若挂进 `modules::create_routes()`，会被 nest 成 `/api/finance/api/plugins/health` 与
//! `/api/core/finance/v1/api/plugins/health`，注册中心探测的 `/api/plugins/health` 仍然 404；
//! 且业务路由带 tenant_middleware，探测请求没有 Claims 会先被拦下。
//! 健康探测只需要回答「库可达」，因此直接用连接池 `SELECT 1`，与 analytics 的同类实现一致。

use axum::extract::State;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

use crate::shared::AppState;

/// 插件健康检查：验证 finance 数据库连接可达。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/plugins/health",
    tag = "Plugin",
    operation_id = "finance_plugin_health_check",
    responses(
        (status = 200, description = "OK"),
        (status = 503, description = "Database unavailable")
    )
)]
pub async fn plugin_health_check(State(state): State<AppState>) -> ApiResponse<()> {
    // tenant-system: 健康探测只验库可达，不读任何租户数据，也没有请求租户可绑
    match sqlx::query("SELECT 1").fetch_one(&state.pool).await {
        Ok(_) => ApiResponse::success((), "Healthy"),
        Err(e) => {
            tracing::warn!("finance plugin health: database error: {}", e);
            ApiResponse::from(TopemsError::ServiceUnavailable(
                "Database error".to_string(),
            ))
        }
    }
}
