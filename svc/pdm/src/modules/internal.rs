//! 服务间内部属主校验端点（供 QMS 等写入前校验跨域主数据归属）
//!
//! 为什么是内部端点而不是复用 `GET /api/pdm/products/{id}`：
//! 那个端点的 `security` 要求 `pdm:read`，且 handler 直接读 `claims.tenant_id`；
//! QMS 的调用者不一定有 pdm 权限，而服务令牌（service claims）不带租户，
//! 两条路都会把「校验」变成「因权限/租户缺失而误拒」。内部端点用共享密钥认证 +
//! 显式 `tenant_id`，语义只有一件事：这个 id 在当前租户下存不存在。
//!
//! 认证：路径含 `/api/internal/`，由 `auth_middleware` 用 `X-Internal-Token` 与
//! `INTERNAL_API_TOKEN` 常量时间比对（未配置即 fail-closed 401）。
//!
//! RLS：本路由挂在 public_routes（无请求级事务），因此用
//! `scope_read_for_tenant(tenant_id)` 自开只读事务，并把 `tenant_id` 作为显式过滤
//! 条件——不依赖调用方声明之外的信息，也不做跨租户放行。

use crate::shared::AppState;
use axum::{extract::State, routing::post, Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use topems_shared_core::response::ApiResponse;

pub fn internal_routes() -> Router<AppState> {
    Router::new().route("/api/internal/pdm/ownership/check", post(check_ownership))
}

#[derive(Debug, Deserialize)]
pub struct OwnershipCheckRequest {
    pub tenant_id: Uuid,
    #[serde(default)]
    pub product_id: Option<Uuid>,
    #[serde(default)]
    pub process_id: Option<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct OwnershipCheckResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_exists: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process_exists: Option<bool>,
}

pub async fn check_ownership(
    State(state): State<AppState>,
    Json(req): Json<OwnershipCheckRequest>,
) -> ApiResponse<OwnershipCheckResponse> {
    if req.product_id.is_none() && req.process_id.is_none() {
        return ApiResponse::bad_request("至少提供 product_id 或 process_id");
    }
    if req.tenant_id.is_nil() {
        return ApiResponse::bad_request("tenant_id 不能为空");
    }

    // 本路由挂在 public_routes（无 Claims/无请求事务），只读一次归属判定，
    // 用「显式租户 + 独立只读事务」而不是复用请求事务。
    // scope-exempt: no-request-txn
    let mut scope = match state.db.scope_read_for_tenant(req.tenant_id).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[pdm] 属主校验只读作用域创建失败: {}", e);
            return ApiResponse::server_error("属主校验失败");
        }
    };

    let mut resp = OwnershipCheckResponse {
        product_exists: None,
        process_exists: None,
    };

    if let Some(id) = req.product_id {
        match sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM pdm.pdm_products \
             WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL)",
        )
        .bind(id)
        .bind(req.tenant_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => resp.product_exists = Some(v),
            Err(e) => {
                tracing::error!("[pdm] 产品属主校验查询失败: {}", e);
                return ApiResponse::server_error("属主校验失败");
            }
        }
    }

    if let Some(id) = req.process_id {
        match sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM pdm.pdm_production_processes \
             WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL)",
        )
        .bind(id)
        .bind(req.tenant_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => resp.process_exists = Some(v),
            Err(e) => {
                tracing::error!("[pdm] 工艺属主校验查询失败: {}", e);
                return ApiResponse::server_error("属主校验失败");
            }
        }
    }

    ApiResponse::success(resp, "属主校验完成")
}
