//! 移动端代理上游服务时的「用户身份客户端」构造。
//!
//! 背景：`build_service_clients` 给每个状态注入的是**服务身份**客户端，它会附带
//! `x-system-channel: service_token` / `x-caller-service` / `x-system-reason` 三个头。
//! 一旦在这个 client 上 `set_auth_token(用户 token)`，目标服务的 auth 中间件会判定
//! 「系统通道仅限服务身份使用」直接 403；服务 token 不带租户又会被 400「缺少租户上下文」。
//!
//! 所以代理用户请求时要用**干净的同地址客户端** + 用户 token：
//! 租户与权限都跟着真实用户走，不做跨租户提权。

use axum::http::HeaderMap;
use topems_shared_service_client::service_client::trait_api::{ServiceApi, TypedServiceClient};

use super::auth_utils::extract_bearer_token;

/// 用同一 base_url 新建一个不带任何系统通道标记的客户端，并注入当前用户 token。
pub fn user_scoped_client<T>(
    client: &TypedServiceClient<T>,
    headers: &HeaderMap,
) -> TypedServiceClient<T>
where
    T: ServiceApi + Default + Clone,
{
    let base = client.base_url().to_string();
    match TypedServiceClient::<T>::new(T::default(), base) {
        Ok(mut c) => {
            if let Some(token) = extract_bearer_token(headers) {
                c.set_auth_token(token);
            }
            // 上游按租户鉴权（require_tenant）：把当前请求的租户头一并带给目标服务，
            // 不补默认租户，缺租户就让上游按 400 明确拒绝。
            for name in ["x-tenant-id", "x-company-id"] {
                if let Some(v) = headers.get(name).and_then(|h| h.to_str().ok()) {
                    let v = v.trim();
                    if !v.is_empty() {
                        c.add_header(name, v);
                    }
                }
            }
            c
        }
        Err(e) => {
            tracing::warn!("构造用户身份上游客户端失败，回退服务身份客户端: {}", e);
            (*client).clone()
        }
    }
}
