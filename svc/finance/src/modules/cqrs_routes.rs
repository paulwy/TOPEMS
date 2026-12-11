use axum::{
    extract::{Path, Query},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};

use crate::domain::cqrs::*;
use crate::domain::event_store::EventRecord;
use crate::shared::AppState;

const CQRS_INMEMORY_NOT_IMPLEMENTED: &str =
    "CQRS 凭证命令与读模型当前只在进程内事件存储/视图中生效（不写 finance 库、重启即丢），尚未接线到 PgCqrsContext；为避免写凭证返回成功而实际无数据，已下线";

use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ReceivableAgingQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CqrsStatsResponse {
    pub view_names: Vec<String>,
    pub voucher_summary_count: usize,
    pub receivable_aging_count: usize,
    pub event_count: usize,
    pub snapshot_count: usize,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct EventsQueryParams {
    pub aggregate_type: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginatedEventsResponse {
    pub items: Vec<EventRecord>,
    pub total: u64,
    pub page: u32,
    pub page_size: u32,
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:voucher:create"])),
    path = "/finance/cqrs/commands/create-voucher",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    tag = "Finance CQRS",
    operation_id = "handle_create_voucher",
)]

pub async fn handle_create_voucher(
    Json(_req): Json<CreateVoucherCommand>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:voucher:update"])),
    path = "/finance/cqrs/commands/post-voucher/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),(status = 200, description = "post /api/finance/commands/post-voucher/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn handle_post_voucher(
    Path(_id): Path<String>,
    Json(_req): Json<PostVoucherCommand>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:voucher:update"])),
    path = "/finance/cqrs/commands/reverse-voucher/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),(status = 200, description = "post /api/finance/commands/reverse-voucher/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn handle_reverse_voucher(
    Path(_id): Path<String>,
    Json(_req): Json<ReverseVoucherCommand>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/finance/cqrs/views/voucher-summary/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),(status = 200, description = "get /api/finance/views/voucher-summary/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_voucher_summary_by_id(Path(_id): Path<String>) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/finance/cqrs/views/receivable-aging",
    tag = "Auto-Backfill",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),(status = 200, description = "get /api/finance/views/receivable-aging"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_receivable_aging(
    Query(_params): Query<ReceivableAgingQueryParams>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/finance/cqrs/events/{aggregate_id}",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),
        (status = 200, description = "成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    params(
        ("aggregate_id" = String, Path, description = "资源 ID"),
    ),
    tag = "Finance CQRS",
    operation_id = "get_events",
)]

pub async fn get_events(Path(_aggregate_id): Path<String>) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

// gate: admin-only —— 请求内 claims.has_permission("finance:admin")，403 由 handler 直接返回。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/finance/cqrs/views/rebuild",
    tag = "Auto-Backfill",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),(status = 200, description = "post /api/finance/views/rebuild"), (status = 403, description = "权限不足"), (status = 500, description = "服务内部错误")),
)]
pub async fn rebuild_views(Extension(claims): Extension<Claims>) -> ApiResponse<serde_json::Value> {
    if !claims.has_permission("finance:admin") {
        return ApiResponse::forbidden("仅财务管理员可重建 CQRS 视图");
    }
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:dashboard:read"])),
    path = "/finance/cqrs/stats",
    tag = "Auto-Backfill",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
        (status = 500, description = "服务内部错误"),(status = 200, description = "get /api/finance/stats"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_stats() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/finance/cqrs/events",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/events"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_events_paginated(
    Query(params): Query<EventsQueryParams>,
) -> ApiResponse<PaginatedEventsResponse> {
    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(20);
    let aggregate_type = params
        .aggregate_type
        .unwrap_or_else(|| "Voucher".to_string());

    match get_pg_cqrs_context() {
        Some(ctx) => match ctx
            .event_store
            .get_events_by_type(&aggregate_type, page, page_size)
            .await
        {
            Ok((items, total)) => {
                let response = PaginatedEventsResponse {
                    items,
                    total,
                    page,
                    page_size,
                };
                ApiResponse::success(response, "查询成功")
            }
            Err(e) => crate::shared::err_resp(e),
        },
        None => ApiResponse::server_error("PgCqrsContext 未初始化"),
    }
}

// gate: admin-only —— 请求内 claims.has_permission("finance:admin")，403 由 handler 直接返回。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/finance/cqrs/views/replay/{view_name}",
    tag = "Auto-Backfill",
    params(
        ("view_name" = String, Path, description = "view_name"),
    ),
    responses((status = 200, description = "post /api/finance/views/replay/{view_name}"), (status = 403, description = "权限不足"), (status = 500, description = "服务内部错误")),
)]
pub async fn replay_view(
    Path(view_name): Path<String>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<()> {
    // 运维操作（单视图事件重放）：服务内强制财务管理员，与 OpenAPI 声明一致。
    if !claims.has_permission("finance:admin") {
        return ApiResponse::forbidden("仅财务管理员可重放 CQRS 视图");
    }
    match get_pg_cqrs_context() {
        Some(ctx) => match ctx.async_projector.replay_view(&view_name).await {
            Ok(()) => ApiResponse::success((), "重放成功"),
            Err(e) => crate::shared::err_resp(e),
        },
        None => ApiResponse::server_error("PgCqrsContext 未初始化"),
    }
}

pub fn cqrs_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/commands/create-voucher",
            axum::routing::post(handle_create_voucher),
        )
        .route(
            "/commands/post-voucher/{id}",
            axum::routing::post(handle_post_voucher),
        )
        .route(
            "/commands/reverse-voucher/{id}",
            axum::routing::post(handle_reverse_voucher),
        )
        .route(
            "/views/voucher-summary/{id}",
            axum::routing::get(get_voucher_summary_by_id),
        )
        .route(
            "/views/receivable-aging",
            axum::routing::get(list_receivable_aging),
        )
        .route("/events/{aggregate_id}", axum::routing::get(get_events))
        .route("/views/rebuild", axum::routing::post(rebuild_views))
        .route("/stats", axum::routing::get(get_stats))
        .route("/events", axum::routing::get(list_events_paginated))
        .route(
            "/views/replay/{view_name}",
            axum::routing::post(replay_view),
        )
        // 批 41：CQRS 视图/事件流路由统一挂 finance:event:read 细码（纵深防御）。
        // 其中 rebuild/replay 两个运维写端点在 handler 内额外强制 finance:admin
        // （独立部署不经网关时同样生效），注解 security 与该检查保持一致。
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:event:read"),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event_store::{EventMetadata, EventRecord};
    use crate::domain::events::{FinanceDomainEvent, VoucherCreatedEvent};
    use chrono::Utc;
    use serde::{Deserialize, Serialize};
    use serde_json::{from_value, to_value, Value};

    fn uid() -> String {
        uuid::Uuid::new_v4().to_string()
    }
    fn now() -> chrono::DateTime<Utc> {
        Utc::now()
    }

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(v: &T) {
        let a = to_value(v).unwrap();
        let b: T = from_value(a.clone()).unwrap();
        let c = to_value(&b).unwrap();
        assert_eq!(a, c);
    }

    #[test]
    fn cqrs_stats_response_roundtrip() {
        roundtrip(&CqrsStatsResponse {
            view_names: vec!["v1".into(), "v2".into()],
            voucher_summary_count: 10,
            receivable_aging_count: 5,
            event_count: 100,
            snapshot_count: 3,
        });
        roundtrip(&CqrsStatsResponse {
            view_names: vec![],
            voucher_summary_count: 0,
            receivable_aging_count: 0,
            event_count: 0,
            snapshot_count: 0,
        });
    }

    #[test]
    fn paginated_events_response_roundtrip() {
        let evt = FinanceDomainEvent::VoucherCreated(VoucherCreatedEvent {
            voucher_id: uid(),
            voucher_no: "V-001".into(),
            voucher_type: "journal".into(),
            total_amount: 100.0,
            created_by: "u".into(),
            occurred_at: now(),
        });
        let record = EventRecord {
            id: uid(),
            aggregate_id: uid(),
            aggregate_type: "Voucher".into(),
            event_type: "VoucherCreated".into(),
            version: 1,
            payload: evt,
            metadata: EventMetadata {
                causation_id: None,
                correlation_id: Some(uid()),
                user_id: Some("u".into()),
                ip_address: None,
                extra: Value::Null,
            },
            occurred_at: now(),
        };
        roundtrip(&PaginatedEventsResponse {
            items: vec![record],
            total: 1,
            page: 1,
            page_size: 20,
        });
        roundtrip(&PaginatedEventsResponse {
            items: vec![],
            total: 0,
            page: 1,
            page_size: 20,
        });
    }
}
