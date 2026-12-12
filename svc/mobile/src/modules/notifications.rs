#![allow(dead_code)]

use crate::modules::contract_util::unwrap_data;
use crate::modules::service_proxy;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::auth_utils::extract_user_id_from_token;
use topems_shared_core::response::ApiResponse;

use topems_shared_auth::auth::AuthState;
use topems_shared_service_client::service_client::{
    api::notification_api::NotificationApi, TypedServiceClient,
};

#[derive(Debug, Deserialize)]
pub struct NotificationListParams {
    pub page: Option<i32>,
    #[serde(rename = "pageSize")]
    pub page_size: Option<i32>,
    pub status: Option<String>,
    #[serde(rename = "type")]
    pub notification_type: Option<String>,
}

fn unauthorized() -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::UNAUTHORIZED,
        ApiResponse::unauthorized("未授权"),
    )
}

fn internal_error(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        ApiResponse::server_error(msg),
    )
}

fn extract_data(value: &Value) -> Value {
    value.get("data").cloned().unwrap_or(value.clone())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/notifications",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_notifications(
    State(auth_state): State<AuthState>,
    State(notification_client): State<TypedServiceClient<NotificationApi>>,
    headers: HeaderMap,
    Query(params): Query<NotificationListParams>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);

    // 代理必须用「干净的用户身份客户端」：在带 x-system-channel 的服务身份 client 上
    // 只换 Authorization 会被下游以「系统通道仅限服务身份使用」403 拒绝（见 service_proxy）。
    let client = service_proxy::user_scoped_client(&notification_client, &headers);

    let nt = params.notification_type.as_deref();
    match client.list_notifications(page, page_size, nt).await {
        Ok(raw) => {
            let data = extract_data(&raw);
            // 上游 `data` 形如 {notifications:[…], total, unread_count}；移动端契约统一为 {items,total}。
            let body = if let Some(items) = data.as_array() {
                json!({ "items": items, "total": items.len() })
            } else if let Some(items) = data.get("notifications").and_then(|v| v.as_array()) {
                json!({
                    "items": items,
                    "total": data.get("total").cloned().unwrap_or_else(|| json!(items.len())),
                    "unread_count": data.get("unread_count").cloned().unwrap_or_else(|| json!(0)),
                })
            } else if data.is_object() {
                data
            } else {
                json!({ "items": [], "total": 0 })
            };
            (
                StatusCode::OK,
                ApiResponse::success(body, "获取通知列表成功"),
            )
        }
        Err(e) => {
            // Notification 上游未接入时优雅降级：返回空列表（与 inventory/production 列表兜底口径一致）。
            tracing::warn!("调用Notification服务获取通知列表失败（降级空列表）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    json!({ "items": [], "total": 0 }),
                    "获取通知列表成功（Notification 服务未接入，返回空态）",
                ),
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/notifications/unread-count",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_unread_count(
    State(auth_state): State<AuthState>,
    State(notification_client): State<TypedServiceClient<NotificationApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    // 代理必须用「干净的用户身份客户端」：在带 x-system-channel 的服务身份 client 上
    // 只换 Authorization 会被下游以「系统通道仅限服务身份使用」403 拒绝（见 service_proxy）。
    let client = service_proxy::user_scoped_client(&notification_client, &headers);

    match client.get_unread_count().await {
        Ok(count) => {
            let body = json!({ "count": count });
            (
                StatusCode::OK,
                ApiResponse::success(body, "获取未读通知数成功"),
            )
        }
        Err(e) => {
            tracing::warn!("get_unread_count 直接调用失败，尝试原始调用: {}", e);
            let path = client.build_path("/notifications/unread-count");
            match client.get::<Value>(&path).await {
                Ok(raw) => {
                    let count = raw.get("data").and_then(|d| d.as_i64()).unwrap_or(0);
                    let body = json!({ "count": count });
                    (
                        StatusCode::OK,
                        ApiResponse::success(body, "获取未读通知数成功"),
                    )
                }
                Err(e2) => {
                    // 两次调用均失败 → 上游未接入，降级为零值概览（保留 {count} 字段结构）。
                    tracing::warn!(
                        "调用Notification服务获取未读通知数失败（降级空概览）: {}",
                        e2
                    );
                    (
                        StatusCode::OK,
                        ApiResponse::success(
                            json!({ "count": 0 }),
                            "获取未读通知数成功（Notification 服务未接入，返回空态）",
                        ),
                    )
                }
            }
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/notifications/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_notification(
    State(auth_state): State<AuthState>,
    State(notification_client): State<TypedServiceClient<NotificationApi>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    // 代理必须用「干净的用户身份客户端」：在带 x-system-channel 的服务身份 client 上
    // 只换 Authorization 会被下游以「系统通道仅限服务身份使用」403 拒绝（见 service_proxy）。
    let client = service_proxy::user_scoped_client(&notification_client, &headers);

    let path = client.build_path(&format!("/notifications/{}", id));
    match client.get::<Value>(&path).await {
        Ok(raw) => {
            let data = extract_data(&raw);
            (
                StatusCode::OK,
                ApiResponse::success(unwrap_data(data), "获取通知详情成功"),
            )
        }
        Err(e) => {
            tracing::warn!("调用Notification服务获取通知详情失败（降级空态）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::Value::Null,
                    "获取通知详情成功（Notification 服务未接入，返回空态）",
                ),
            )
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/notifications/{id}/read",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn mark_notification_read(
    State(auth_state): State<AuthState>,
    State(notification_client): State<TypedServiceClient<NotificationApi>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    // 代理必须用「干净的用户身份客户端」：在带 x-system-channel 的服务身份 client 上
    // 只换 Authorization 会被下游以「系统通道仅限服务身份使用」403 拒绝（见 service_proxy）。
    let client = service_proxy::user_scoped_client(&notification_client, &headers);

    match client.mark_as_read(&id).await {
        Ok(raw) => {
            let data = extract_data(&raw);
            (
                StatusCode::OK,
                ApiResponse::success(unwrap_data(data), "标记已读成功"),
            )
        }
        Err(e) => {
            // 写操作上游未接入时降级为 503（操作未执行），绝不伪装 200 成功。
            tracing::warn!("调用Notification服务标记已读失败（降级503未接入）: {}", e);
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：Notification，标记已读未执行"),
            )
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/notifications/read-all",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn mark_all_notifications_read(
    State(auth_state): State<AuthState>,
    State(notification_client): State<TypedServiceClient<NotificationApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    // 代理必须用「干净的用户身份客户端」：在带 x-system-channel 的服务身份 client 上
    // 只换 Authorization 会被下游以「系统通道仅限服务身份使用」403 拒绝（见 service_proxy）。
    let client = service_proxy::user_scoped_client(&notification_client, &headers);

    match client.mark_all_as_read().await {
        Ok(_) => (
            StatusCode::OK,
            ApiResponse::success(serde_json::Value::Null, "全部标记已读成功"),
        ),
        Err(e) => {
            tracing::warn!(
                "调用Notification服务全部标记已读失败（降级503未接入）: {}",
                e
            );
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：Notification，全部标记已读未执行"),
            )
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/notifications/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete_notification(
    State(auth_state): State<AuthState>,
    State(notification_client): State<TypedServiceClient<NotificationApi>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    // 代理必须用「干净的用户身份客户端」：在带 x-system-channel 的服务身份 client 上
    // 只换 Authorization 会被下游以「系统通道仅限服务身份使用」403 拒绝（见 service_proxy）。
    let client = service_proxy::user_scoped_client(&notification_client, &headers);

    match client.delete_notification(&id).await {
        Ok(_) => (
            StatusCode::OK,
            ApiResponse::success(serde_json::Value::Null, "删除通知成功"),
        ),
        Err(e) => {
            tracing::warn!("调用Notification服务删除通知失败（降级503未接入）: {}", e);
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：Notification，删除通知未执行"),
            )
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/notifications/read",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete_read_notifications(
    State(auth_state): State<AuthState>,
    State(notification_client): State<TypedServiceClient<NotificationApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    // 代理必须用「干净的用户身份客户端」：在带 x-system-channel 的服务身份 client 上
    // 只换 Authorization 会被下游以「系统通道仅限服务身份使用」403 拒绝（见 service_proxy）。
    let client = service_proxy::user_scoped_client(&notification_client, &headers);

    match client.delete_read_notifications().await {
        Ok(raw) => {
            let data = extract_data(&raw);
            (
                StatusCode::OK,
                ApiResponse::success(unwrap_data(data), "删除已读通知成功"),
            )
        }
        Err(e) => {
            // 写操作上游未接入时降级为 503（操作未执行），绝不伪装 200 成功。
            tracing::warn!(
                "调用Notification服务删除已读通知失败（降级503未接入）: {}",
                e
            );
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：Notification，删除已读通知未执行"),
            )
        }
    }
}
