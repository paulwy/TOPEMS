//! CQRS 命令/读模型路由（`/api/finance/cqrs/*`）。
//!
//! 十个端点的真实状态（写给下一个读者，避免按 utoipa 注解误判）：
//! - 7 个是 **501 桩**：create-voucher、post-voucher、reverse-voucher、voucher-summary/{id}、
//!   receivable-aging、events/{aggregate_id}、stats。原因见 `CQRS_INMEMORY_NOT_IMPLEMENTED`：
//!   进程内 CQRS 尚未接线 `PgCqrsContext`，写凭证会「返回成功但库里没有数据」，因此主动下线。
//! - `list_events_paginated`（GET /events）、`replay_view`（POST /views/replay/{view_name}）
//!   走真实 `PgCqrsContext`；`rebuild_views` 先校验 `finance:admin` 再返回 501。
//!
//! 鉴权：路由层统一 `require_permission("finance:event:read")`（纵深防御），
//! 运维写端点额外在 handler 内强制 `finance:admin`（独立部署不经网关时同样生效）。

use axum::{
    extract::{Path, Query},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};

use crate::domain::cqrs::*;
use crate::domain::event_store::EventRecord;
use crate::shared::AppState;

use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;

const CQRS_INMEMORY_NOT_IMPLEMENTED: &str =
    "CQRS 凭证命令与读模型当前只在进程内事件存储/视图中生效（不写 finance 库、重启即丢），尚未接线到 PgCqrsContext；为避免写凭证返回成功而实际无数据，已下线";

/// 分页上限：domain 层 `get_events_by_type` 里 `((page - 1) * page_size) as i64`
/// 是在 `u32` 上算的——`page = 0` 会下溢成 `4294967295`（debug 直接 panic），
/// 大 page × 大 page_size 也会溢出。handler 必须先把参数夹住。
const MAX_PAGE: u32 = 100_000;
const MAX_PAGE_SIZE: u32 = 100;
const MAX_AGGREGATE_TYPE_CHARS: usize = 64;
const MAX_VIEW_NAME_CHARS: usize = 64;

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

/// 事件流分页参数归一：`page` 从 1 起、`page_size` 封顶 100。
fn clamp_events_paging(page: Option<u32>, page_size: Option<u32>) -> (u32, u32) {
    (
        page.unwrap_or(1).clamp(1, MAX_PAGE),
        page_size.unwrap_or(20).clamp(1, MAX_PAGE_SIZE),
    )
}

/// `aggregate_type` 是聚合类型标识（如 `Voucher`），不是用户数据。
/// 原来直接透传：空串会查出 0 行却报「查询成功」，超长串会进 SQL 参数做无谓扫描。
/// 归一 `aggregate_type`：未传（None）走默认 `Voucher`；传了就必须过
/// `validate_aggregate_type`——包括空串与纯空白（trim 后为空 → 400）。
/// 原实现在取值链上 `.filter(|s| !s.is_empty())` 把空串吞成默认值，
/// 于是 `?aggregate_type=` 会返回另一类聚合的事件流并报「查询成功」，
/// 而 `validate_aggregate_type` 的空串分支永远走不到。
fn normalize_aggregate_type(raw: Option<&str>) -> Result<String, String> {
    let value = raw.map(str::trim).unwrap_or("Voucher");
    validate_aggregate_type(value)?;
    Ok(value.to_string())
}

fn validate_aggregate_type(value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err("aggregate_type 不能为空".to_string());
    }
    if value.chars().count() > MAX_AGGREGATE_TYPE_CHARS {
        return Err(format!(
            "aggregate_type 不能超过 {MAX_AGGREGATE_TYPE_CHARS} 个字符"
        ));
    }
    if !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("aggregate_type 只允许字母、数字与下划线".to_string());
    }
    Ok(())
}

/// `view_name` 必须是 `AsyncProjector` 内注册的视图名。非法名在 domain 层会变成
/// `Err(String)`（`ok_or_else(|| format!("View '{}' not found"))`），再经 `err_resp`
/// 落到 500——运维点错一个字母就看到「服务内部错误」。这里先挡成 400。
fn validate_view_name(value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err("view_name 不能为空".to_string());
    }
    if value.chars().count() > MAX_VIEW_NAME_CHARS {
        return Err(format!("view_name 不能超过 {MAX_VIEW_NAME_CHARS} 个字符"));
    }
    if !value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("view_name 只允许字母、数字、下划线与连字符".to_string());
    }
    Ok(())
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:voucher:create"])),
    request_body = CreateVoucherCommand,
    path = "/api/finance/cqrs/commands/create-voucher",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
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
    request_body = PostVoucherCommand,
    path = "/api/finance/cqrs/commands/post-voucher/{id}",
    tag = "Finance CQRS",
    params(
        ("id" = String, Path, description = "凭证 ID"),
    ),
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
    ),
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
    request_body = ReverseVoucherCommand,
    path = "/api/finance/cqrs/commands/reverse-voucher/{id}",
    tag = "Finance CQRS",
    params(
        ("id" = String, Path, description = "凭证 ID"),
    ),
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
    ),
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
    path = "/api/finance/cqrs/views/voucher-summary/{id}",
    tag = "Finance CQRS",
    params(
        ("id" = String, Path, description = "凭证 ID"),
    ),
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
    ),
)]
pub async fn get_voucher_summary_by_id(Path(_id): Path<String>) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/cqrs/views/receivable-aging",
    tag = "Finance CQRS",
    params(ReceivableAgingQueryParams),
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
    ),
)]
pub async fn list_receivable_aging(
    Query(_params): Query<ReceivableAgingQueryParams>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/cqrs/events/{aggregate_id}",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
    ),
    params(
        ("aggregate_id" = String, Path, description = "聚合根 ID"),
    ),
    tag = "Finance CQRS",
    operation_id = "get_events",
)]
pub async fn get_events(Path(_aggregate_id): Path<String>) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/api/finance/cqrs/views/rebuild",
    tag = "Finance CQRS",
    responses(
        (status = 403, description = "权限不足"),
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
    ),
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
    path = "/api/finance/cqrs/stats",
    tag = "Finance CQRS",
    responses(
        (status = 501, description = "CQRS 写命令/读模型仅进程内生效，未接线 PgCqrsContext"),
    ),
)]
pub async fn get_stats() -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CQRS_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/cqrs/events",
    tag = "Finance CQRS",
    params(EventsQueryParams),
    responses(
        (status = 200, description = "事件流分页结果"),
        (status = 400, description = "aggregate_type 非法"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn list_events_paginated(
    Query(params): Query<EventsQueryParams>,
) -> ApiResponse<PaginatedEventsResponse> {
    let (page, page_size) = clamp_events_paging(params.page, params.page_size);
    let aggregate_type = match normalize_aggregate_type(params.aggregate_type.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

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

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/api/finance/cqrs/views/replay/{view_name}",
    tag = "Finance CQRS",
    params(
        ("view_name" = String, Path, description = "投影视图名（代码内注册名）"),
    ),
    responses(
        (status = 200, description = "重放成功"),
        (status = 400, description = "view_name 非法"),
        (status = 403, description = "权限不足"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn replay_view(
    Path(view_name): Path<String>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<()> {
    // 运维操作（单视图事件重放）：服务内强制财务管理员，与 OpenAPI 声明一致。
    if !claims.has_permission("finance:admin") {
        return ApiResponse::forbidden("仅财务管理员可重放 CQRS 视图");
    }
    if let Err(msg) = validate_view_name(&view_name) {
        return ApiResponse::bad_request(&msg);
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

    #[test]
    fn clamp_events_paging_rejects_zero_and_overlarge() {
        // page=0 会在 domain 层 `(page - 1) * page_size` 里 u32 下溢
        assert_eq!(clamp_events_paging(None, None), (1, 20));
        assert_eq!(clamp_events_paging(Some(0), Some(0)), (1, 1));
        assert_eq!(clamp_events_paging(Some(3), Some(50)), (3, 50));
        assert_eq!(
            clamp_events_paging(Some(u32::MAX), Some(u32::MAX)),
            (MAX_PAGE, MAX_PAGE_SIZE)
        );
        // 夹住后 (page - 1) * page_size 不会越过 u32
        let (p, s) = clamp_events_paging(Some(u32::MAX), Some(u32::MAX));
        assert!((p - 1).checked_mul(s).is_some());
    }

    #[test]
    fn normalize_aggregate_type_keeps_empty_string_a_400() {
        // 未传 → 默认 Voucher
        assert_eq!(normalize_aggregate_type(None).unwrap(), "Voucher");
        // 显式传空串 / 纯空白 → 必须 400，不能静默落到默认值
        assert!(normalize_aggregate_type(Some("")).is_err());
        assert!(normalize_aggregate_type(Some("   ")).is_err());
        // 前后空白被裁掉
        assert_eq!(
            normalize_aggregate_type(Some(" Voucher ")).unwrap(),
            "Voucher"
        );
        assert!(normalize_aggregate_type(Some("Voucher; DROP TABLE")).is_err());
    }

    #[test]
    fn validate_aggregate_type_rejects_bad_values() {
        assert!(validate_aggregate_type("Voucher").is_ok());
        assert!(validate_aggregate_type("ReceivableAging").is_ok());
        assert!(validate_aggregate_type("").is_err());
        assert!(validate_aggregate_type("Voucher; DROP TABLE").is_err());
        assert!(validate_aggregate_type(&"A".repeat(MAX_AGGREGATE_TYPE_CHARS + 1)).is_err());
    }

    #[test]
    fn validate_view_name_rejects_bad_values() {
        assert!(validate_view_name("voucher_summary").is_ok());
        assert!(validate_view_name("receivable-aging").is_ok());
        assert!(validate_view_name("").is_err());
        assert!(validate_view_name("voucher summary").is_err());
        assert!(validate_view_name(&"v".repeat(MAX_VIEW_NAME_CHARS + 1)).is_err());
    }
}
