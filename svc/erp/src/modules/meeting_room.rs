use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::meeting_status::{MeetingBookingStatus, MeetingRoomStatus};
use super::ApiState;
use crate::models::{
    CreateMeetingBookingRequest, CreateMeetingRoomRequest, MeetingBooking, MeetingRoom,
    UpdateMeetingBookingRequest, UpdateMeetingRoomRequest,
};
use crate::modules::audit::{log_audit_event, AuditEventParams};
use crate::utils::validate_required_field;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::try_tenant_id_from_claims;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};

#[derive(Debug, Deserialize)]
pub struct RoomQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
}

/// 会议室响应归一：未知历史值回落默认态
fn normalize_room(mut room: MeetingRoom) -> MeetingRoom {
    room.status = MeetingRoomStatus::normalize(&room.status).to_string();
    room
}

/// 会议预约响应归一：未知历史值回落默认态
fn normalize_booking(mut booking: MeetingBooking) -> MeetingBooking {
    booking.status = MeetingBookingStatus::normalize(&booking.status).to_string();
    booking
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/meeting-rooms", get(list_rooms).post(create_room))
        .route(
            "/meeting-rooms/{id}",
            get(get_room).put(update_room).delete(delete_room),
        )
        .route("/meeting-bookings", get(list_bookings).post(create_booking))
        .route(
            "/meeting-bookings/{id}",
            get(get_booking).put(update_booking).delete(delete_booking),
        )
        .route("/meeting-rooms/{id}/bookings", get(get_room_bookings))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/meeting-rooms",
    responses(
        (status = 200, description = "list_rooms OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn list_rooms(
    State(_state): State<ApiState>,
    Query(params): Query<RoomQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<MeetingRoom>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter: Option<String> =
        match MeetingRoomStatus::parse_filter(params.status.as_deref()) {
            Ok(Some(status)) => Some(status.as_db_str().to_string()),
            Ok(None) => None,
            Err(_) => {
                return ApiResponse::error(
                    400,
                    "status 取值非法，允许 available/occupied/maintenance/unavailable",
                )
            }
        };

    let result = sqlx::query_as::<_, MeetingRoom>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, name, capacity, location, facilities, status, created_at, updated_at
        FROM erp.meeting_rooms
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR name ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rooms) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "erp",
                r#"
                SELECT COUNT(*) FROM erp.meeting_rooms
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR name ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                "#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计会议室总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计会议室总数失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                PaginatedResponse::new(
                    rooms.into_iter().map(normalize_room).collect::<Vec<_>>(),
                    total,
                    page,
                    page_size,
                ),
                "获取会议室列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取会议室列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取会议室列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/meeting-rooms",
    request_body = CreateMeetingRoomRequest,
    responses(
        (status = 200, description = "create_room OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn create_room(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateMeetingRoomRequest>,
) -> ApiResponse<MeetingRoom> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = validate_required_field("会议室名称", &req.name) {
        return ApiResponse::from(TopemsError::ValidationFailed(e.to_string()));
    }
    // 写入必须绑定真实租户：表已 FORCE RLS，NULL 行会被策略当共享行放行（跨租户可见）。
    // 只认 claims 里的租户（超管的 x-tenant-id 已由 tenant_middleware 写入 claims）；
    // 不采信请求头覆盖，claims 无租户即 400。
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();

    let result = sqlx::query_as::<_, MeetingRoom>(
        only_own_schema_query!("erp", r#"
        INSERT INTO erp.meeting_rooms (id, name, capacity, location, facilities, status, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING id, name, capacity, location, facilities, status, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&req.name)
    .bind(req.capacity)
    .bind(&req.location)
    .bind(&req.facilities)
    .bind(MeetingRoomStatus::DEFAULT.as_db_str())
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(room) => (
            ApiResponse::success(normalize_room(room.clone()), "会议室创建成功"),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("创建会议室失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("会议室创建失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(room) = &result {
        serde_json::to_value(room).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "meeting_room".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/meeting-rooms/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "get_room OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn get_room(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<MeetingRoom> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, MeetingRoom>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, name, capacity, location, facilities, status, created_at, updated_at
        FROM erp.meeting_rooms WHERE id = $1
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(room)) => ApiResponse::success(normalize_room(room), "获取会议室成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("会议室不存在".to_string())),
        Err(e) => {
            tracing::error!("获取会议室失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取会议室失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/meeting-rooms/{id}",
    request_body = UpdateMeetingRoomRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "update_room OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn update_room(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<UpdateMeetingRoomRequest>,
) -> ApiResponse<MeetingRoom> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let existing = sqlx::query_as::<_, MeetingRoom>(
        only_own_schema_query!("erp", "SELECT id, name, capacity, location, facilities, status, created_at, updated_at FROM erp.meeting_rooms WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("会议室不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询会议室失败: {}", e)),
    };

    let request_data = serde_json::to_value(&req).ok();

    let name = req.name.unwrap_or(existing.name);
    let capacity = req.capacity.or(Some(existing.capacity));
    let location = req.location.or(existing.location);
    let facilities = req.facilities.or(existing.facilities);
    let status: Option<String> = match req.status.as_deref() {
        None => Some(existing.status.clone()),
        Some(raw) => match MeetingRoomStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "status 取值非法，允许 available/occupied/maintenance/unavailable".to_string(),
                ))
            }
        },
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, MeetingRoom>(only_own_schema_query!(
        "erp",
        r#"
        UPDATE erp.meeting_rooms SET
            name = $2, capacity = $3, location = $4, facilities = $5, status = $6, updated_at = $7
        WHERE id = $1
        RETURNING id, name, capacity, location, facilities, status, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&name)
    .bind(capacity)
    .bind(&location)
    .bind(&facilities)
    .bind(&status)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(room) => (
            ApiResponse::success(normalize_room(room.clone()), "会议室更新成功"),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("更新会议室失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("会议室更新失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(room) = &result {
        serde_json::to_value(room).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "update".to_string(),
            entity_type: "meeting_room".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/meeting-rooms/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "delete_room OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn delete_room(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.meeting_rooms SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success("".to_string(), "会议室删除成功"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("会议室不存在".to_string())),
            "error".to_string(),
            Some("会议室不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除会议室失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("会议室删除失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "delete".to_string(),
            entity_type: "meeting_room".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: None,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

/// 预约列表 SQL 抽成常量，供 handler 与 db-tests 共用同一份口径（K3）。
const LIST_BOOKINGS_SQL: &str = only_own_schema_query!(
    "erp",
    r#"
        SELECT id, room_id, room_name, title, organizer, start_time, end_time, status, created_at, updated_at
        FROM erp.meeting_bookings
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR title ILIKE $1 OR room_name ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY start_time DESC
        LIMIT $3 OFFSET $4
        "#
);

const COUNT_BOOKINGS_SQL: &str = only_own_schema_query!(
    "erp",
    r#"
                SELECT COUNT(*) FROM erp.meeting_bookings
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR title ILIKE $1 OR room_name ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                "#
);

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/meeting-bookings",
    responses(
        (status = 200, description = "list_bookings OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn list_bookings(
    State(_state): State<ApiState>,
    Query(params): Query<RoomQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<MeetingBooking>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter: Option<String> =
        match MeetingBookingStatus::parse_filter(params.status.as_deref()) {
            Ok(Some(status)) => Some(status.as_db_str().to_string()),
            Ok(None) => None,
            Err(_) => return ApiResponse::error(400, "status 取值非法，允许 confirmed/cancelled"),
        };

    let result = sqlx::query_as::<_, MeetingBooking>(LIST_BOOKINGS_SQL)
        .bind(&search_pattern)
        .bind(&status_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut **txn)
        .await;

    match result {
        Ok(bookings) => {
            let count_result = sqlx::query_scalar::<_, i64>(COUNT_BOOKINGS_SQL)
                .bind(&search_pattern)
                .bind(&status_filter)
                .fetch_one(&mut **txn)
                .await;

            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计预约总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计预约总数失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                PaginatedResponse::new(
                    bookings
                        .into_iter()
                        .map(normalize_booking)
                        .collect::<Vec<_>>(),
                    total,
                    page,
                    page_size,
                ),
                "获取会议预约列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取会议预约列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取会议预约列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/meeting-bookings",
    request_body = CreateMeetingBookingRequest,
    responses(
        (status = 200, description = "create_booking OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn create_booking(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateMeetingBookingRequest>,
) -> ApiResponse<MeetingBooking> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = validate_required_field("会议标题", &req.title) {
        return ApiResponse::from(TopemsError::ValidationFailed(e.to_string()));
    }
    // 写入必须绑定真实租户（同 meeting_rooms：NULL 行会被策略当共享行放行）。
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    // 显式列出 MeetingRoom 全部字段：query_as 按列名映射，投影缺列会直接报
    // `no column found for name: ...` 并把创建预约打成 500（K2）。
    let room_result = sqlx::query_as::<_, MeetingRoom>(
        only_own_schema_query!("erp", "SELECT id, name, capacity, location, facilities, status, created_at, updated_at FROM erp.meeting_rooms WHERE deleted_at IS NULL AND id = $1 AND status = $2"),
    )
    .bind(req.room_id)
    .fetch_optional(&mut **txn)
    .await;

    let room = match room_result {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "会议室不可用或不存在".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询会议室失败: {}", e)),
    };

    let overlapping = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "erp",
        r#"
        SELECT COUNT(*) FROM erp.meeting_bookings
        WHERE deleted_at IS NULL AND room_id = $1 AND status = $4
          AND ((start_time < $2 AND end_time > $2) OR (start_time < $3 AND end_time > $3))
        "#
    ))
    .bind(req.room_id)
    .bind(req.end_time)
    .bind(req.start_time)
    .bind(MeetingBookingStatus::Confirmed.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    if let Ok(count) = overlapping {
        if count > 0 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该时间段已有会议预约".to_string(),
            ));
        }
    }

    let id = Uuid::new_v4();
    let now = Utc::now();

    let result = sqlx::query_as::<_, MeetingBooking>(
        only_own_schema_query!("erp", r#"
        INSERT INTO erp.meeting_bookings (id, room_id, room_name, title, organizer, start_time, end_time, status, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, room_id, room_name, title, organizer, start_time, end_time, status, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(req.room_id)
    .bind(&room.name)
    .bind(&req.title)
    .bind(&req.organizer)
    .bind(req.start_time)
    .bind(req.end_time)
    .bind(MeetingBookingStatus::DEFAULT.as_db_str())
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(booking) => (
            ApiResponse::success(normalize_booking(booking.clone()), "会议预约创建成功"),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("创建会议预约失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("会议预约创建失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(booking) = &result {
        serde_json::to_value(booking).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "meeting_booking".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/meeting-bookings/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_booking OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn get_booking(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<MeetingBooking> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, MeetingBooking>(
        only_own_schema_query!("erp", r#"
        SELECT id, room_id, room_name, title, organizer, start_time, end_time, status, created_at, updated_at
        FROM erp.meeting_bookings WHERE id = $1
        "#),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(booking)) => ApiResponse::success(normalize_booking(booking), "获取会议预约成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("会议预约不存在".to_string())),
        Err(e) => {
            tracing::error!("获取会议预约失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取会议预约失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/meeting-bookings/{id}",
    request_body = UpdateMeetingBookingRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "update_booking OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn update_booking(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<UpdateMeetingBookingRequest>,
) -> ApiResponse<MeetingBooking> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let existing = sqlx::query_as::<_, MeetingBooking>(
        only_own_schema_query!("erp", "SELECT id, room_id, room_name, title, organizer, start_time, end_time, status, created_at, updated_at FROM erp.meeting_bookings WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(b)) => b,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("会议预约不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询会议预约失败: {}", e)),
    };

    let request_data = serde_json::to_value(&req).ok();

    let title = req.title.unwrap_or(existing.title);
    let organizer = req.organizer.or(Some(existing.organizer));
    let start_time = req.start_time.or(Some(existing.start_time));
    let end_time = req.end_time.or(Some(existing.end_time));
    let status: Option<String> = match req.status.as_deref() {
        None => Some(existing.status.clone()),
        Some(raw) => match MeetingBookingStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "status 取值非法，允许 confirmed/cancelled".to_string(),
                ))
            }
        },
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, MeetingBooking>(
        only_own_schema_query!("erp", r#"
        UPDATE erp.meeting_bookings SET
            title = $2, organizer = $3, start_time = $4, end_time = $5, status = $6, updated_at = $7
        WHERE id = $1
        RETURNING id, room_id, room_name, title, organizer, start_time, end_time, status, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&title)
    .bind(&organizer)
    .bind(start_time)
    .bind(end_time)
    .bind(&status)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(booking) => (
            ApiResponse::success(normalize_booking(booking.clone()), "会议预约更新成功"),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("更新会议预约失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("会议预约更新失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(booking) = &result {
        serde_json::to_value(booking).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "update".to_string(),
            entity_type: "meeting_booking".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/meeting-bookings/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "delete_booking OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn delete_booking(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.meeting_bookings SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success("".to_string(), "会议预约删除成功"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("会议预约不存在".to_string())),
            "error".to_string(),
            Some("会议预约不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除会议预约失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("会议预约删除失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "delete".to_string(),
            entity_type: "meeting_booking".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: None,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/meeting-rooms/{id}/bookings",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_room_bookings OK")
    ),
    tag = "ERP/meeting-room"
)]
pub async fn get_room_bookings(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<MeetingBooking>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, MeetingBooking>(
        only_own_schema_query!("erp", r#"
        SELECT id, room_id, room_name, title, organizer, start_time, end_time, status, created_at, updated_at
        FROM erp.meeting_bookings
        WHERE deleted_at IS NULL AND room_id = $1
        ORDER BY start_time ASC
        "#),
    )
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(bookings) => ApiResponse::success(
            bookings
                .into_iter()
                .map(normalize_booking)
                .collect::<Vec<_>>(),
            "获取会议室预约列表成功",
        ),
        Err(e) => {
            tracing::error!("获取会议室预约列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取会议室预约列表失败".to_string()))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_room_query_params_deserialize() {
        let query = "page=1&page_size=20&search=meeting&status=available";
        let params: RoomQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.search.as_deref(), Some("meeting"));
        assert_eq!(params.status.as_deref(), Some("available"));
    }

    #[test]
    fn test_room_query_params_default() {
        let query = "";
        let params: RoomQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.search.is_none());
        assert!(params.status.is_none());
    }
}

/// 软删过滤的库级回归：与 handler 共用同一份 SQL 常量，列表与计数口径不一致即失败。
#[cfg(all(test, feature = "db-tests"))]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod db_tests {
    use super::*;

    async fn setup_bookings(pool: &sqlx::PgPool) {
        sqlx::query("CREATE SCHEMA IF NOT EXISTS erp")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS erp.meeting_bookings (
                id UUID PRIMARY KEY,
                room_id UUID NOT NULL,
                room_name VARCHAR(128) NOT NULL,
                title VARCHAR(256) NOT NULL,
                organizer VARCHAR(128) NOT NULL,
                start_time TIMESTAMPTZ NOT NULL,
                end_time TIMESTAMPTZ NOT NULL,
                status VARCHAR(32) NOT NULL,
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                deleted_at TIMESTAMPTZ
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_booking(pool: &sqlx::PgPool, title: &str, deleted: bool) -> Uuid {
        let id = Uuid::new_v4();
        let deleted_at = if deleted { Some(Utc::now()) } else { None };
        sqlx::query(
            r#"INSERT INTO erp.meeting_bookings
               (id, room_id, room_name, title, organizer, start_time, end_time, status,
                created_at, updated_at, deleted_at)
               VALUES ($1, $2, '3F-1', $3, '预约人', NOW(), NOW() + INTERVAL '1 hour',
                       'confirmed', NOW(), NOW(), $4)"#,
        )
        .bind(id)
        .bind(Uuid::new_v4())
        .bind(title)
        .bind(deleted_at)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn fetch_bookings(pool: &sqlx::PgPool) -> (Vec<MeetingBooking>, i64) {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("SET search_path TO erp, public")
            .execute(&mut *conn)
            .await
            .unwrap();
        let rows = sqlx::query_as::<_, MeetingBooking>(LIST_BOOKINGS_SQL)
            .bind(None::<String>)
            .bind(None::<String>)
            .bind(20_i64)
            .bind(0_i64)
            .fetch_all(&mut *conn)
            .await
            .expect("预约列表查询应成功");
        let total: i64 = sqlx::query_scalar(COUNT_BOOKINGS_SQL)
            .bind(None::<String>)
            .bind(None::<String>)
            .fetch_one(&mut *conn)
            .await
            .expect("预约计数应成功");
        (rows, total)
    }

    /// 软删预约不得出现在列表，也不得计入 total（修「有行但分页 0-0 共 0 条」）。
    #[sqlx::test(migrations = false)]
    async fn list_bookings_excludes_soft_deleted(pool: sqlx::PgPool) {
        setup_bookings(&pool).await;
        let alive = insert_booking(&pool, "需求评审", false).await;
        insert_booking(&pool, "已取消预约", true).await;

        let (rows, total) = fetch_bookings(&pool).await;
        assert_eq!(total, 1, "软删预约不应计入 total");
        assert_eq!(rows.len(), 1, "软删预约不应出现在列表");
        assert_eq!(rows[0].id, alive);
    }
}
