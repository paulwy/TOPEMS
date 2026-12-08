//! IM 子模块 - 即时消息处理器（桩实现，待实时通信接入后完善）

use std::sync::Arc;

use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use serde::Deserialize;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::verify_internal_token;
use topems_shared_db::scope::Db;
use topems_shared_event::event::{EventPublisher, ImMessageEventPayload};
use topems_shared_service_client::service_client::api::hrm_api::{HrmApi, HrmDirectoryQuery};
use topems_shared_service_client::service_client::trait_api::TypedServiceClient;
use uuid::Uuid;

use crate::im_directory::{self, ContactListQuery};
use crate::im_service as svc;

/// 统一成功信封（沿用原 `Json<serde_json::Value>` 返回形态，不改契约）
pub(crate) fn ok(data: serde_json::Value, message: &str) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "code": 200,
        "success": true,
        "message": message,
        "data": data,
        "timestamp": chrono::Utc::now().to_rfc3339(),
    }))
}

/// 统一失败信封
pub(crate) fn fail((code, message): (u16, String)) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "code": code,
        "success": false,
        "message": message,
        "data": null,
    }))
}

/// 请求身份（IM 全部端点都需要）
pub(crate) struct ImCtx {
    pub(crate) user_id: Uuid,
    pub(crate) tenant_id: Uuid,
    pub(crate) system: bool,
    pub(crate) username: String,
}

pub(crate) fn im_ctx(claims: &Claims) -> Result<ImCtx, (u16, String)> {
    let user_id = Uuid::parse_str(claims.sub.trim())
        .map_err(|_| (401u16, "当前令牌缺少有效的用户标识".to_string()))?;
    let tenant_id = claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .unwrap_or_else(Uuid::nil);
    Ok(ImCtx {
        user_id,
        tenant_id,
        system: claims.is_superuser,
        username: claims.username.clone(),
    })
}

#[derive(Debug, Deserialize)]
pub struct MsgQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl MsgQuery {
    fn limit_offset(&self) -> (i64, i64) {
        if let (Some(p), Some(ps)) = (self.page, self.page_size) {
            let page = p.max(1);
            let size = ps.clamp(1, 200);
            return (size, (page - 1) * size);
        }
        (
            self.limit.unwrap_or(50).clamp(1, 200),
            self.offset.unwrap_or(0).max(0),
        )
    }
}

#[derive(Debug, Deserialize)]
pub struct RoomSearchQuery {
    pub keyword: Option<String>,
    pub q: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
}

impl RoomSearchQuery {
    fn keyword(&self) -> Option<&str> {
        self.keyword
            .as_deref()
            .or(self.q.as_deref())
            .or(self.search.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

/// 根据 last_active_secs 与 now 的差值分类 IM 用户状态
/// diff <= 300s → online，<= 1800s → away，否则 offline；时钟倒拨视为 offline
pub fn classify_im_status(last_active_secs: i64, now: i64) -> &'static str {
    if last_active_secs > now {
        return "offline";
    }
    let diff = now - last_active_secs;
    if diff <= 300 {
        "online"
    } else if diff <= 1800 {
        "away"
    } else {
        "offline"
    }
}

/// 按 UTF-8 字符边界截断消息，超出时追加省略号
pub fn truncate_message(msg: &str, max_len: usize) -> String {
    if msg.chars().count() <= max_len {
        return msg.to_string();
    }
    let mut result: String = msg.chars().take(max_len).collect();
    result.push('…');
    result
}

/// 格式化 IM 消息为 "sender: content"，空 sender 用 "匿名" 兜底，并按最大长度截断
pub fn format_im_message(sender: &str, content: &str, max_len: usize) -> String {
    let sender = sender.trim();
    let prefix = if sender.is_empty() { "匿名" } else { sender };
    let full = format!("{}: {}", prefix, content);
    truncate_message(&full, max_len)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/rooms",
    tag = "notification",
    responses(
        (status = 200, description = "List of chat rooms", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn list_rooms(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::list_rooms(conn, c.user_id, c.system, None, 1, 50).await {
        Ok(v) => ok(v, "查询成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/rooms",
    tag = "notification",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "Chat room created", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn create_room(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if c.tenant_id.is_nil() {
        return fail((400, "缺少租户上下文，无法创建聊天室".to_string()));
    }
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if name.is_empty() {
        return fail((400, "聊天室名称（name）不能为空".to_string()));
    }
    let room_type = payload
        .get("type")
        .or_else(|| payload.get("room_type"))
        .and_then(|v| v.as_str())
        .unwrap_or("group");
    let description = payload
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut member_ids: Vec<Uuid> = Vec::new();
    if let Some(arr) = payload.get("member_ids").and_then(|v| v.as_array()) {
        for item in arr {
            let Some(raw) = item.as_str() else { continue };
            match Uuid::parse_str(raw.trim()) {
                Ok(id) => member_ids.push(id),
                Err(_) => return fail((400, format!("member_ids 含非法 UUID: {raw}"))),
            }
        }
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::create_room(
        conn,
        c.tenant_id,
        c.user_id,
        &c.username,
        name,
        room_type,
        description,
        &member_ids,
    )
    .await
    {
        Ok(v) => ok(v, "创建成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/rooms/{id}",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn get_room(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    if let Err(e) = svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        return fail(e);
    }
    match svc::get_room(conn, room_id).await {
        Ok(v) => ok(v, "查询成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/rooms/{id}/messages",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn get_messages(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(q): Query<MsgQuery>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let (limit, offset) = q.limit_offset();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    if let Err(e) = svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        return fail(e);
    }
    match svc::list_messages(conn, room_id, limit, offset).await {
        Ok(v) => ok(v, "查询成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/rooms/{id}/messages",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn send_message(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Extension(publisher): Extension<Option<Arc<EventPublisher>>>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if c.tenant_id.is_nil() {
        return fail((400, "缺少租户上下文，无法发送消息".to_string()));
    }
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let content = payload
        .get("content")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if content.is_empty() {
        return fail((400, "消息内容（content）不能为空".to_string()));
    }
    let message_type = payload
        .get("type")
        .or_else(|| payload.get("message_type"))
        .and_then(|v| v.as_str())
        .unwrap_or("text");
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    if let Err(e) = svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        return fail(e);
    }
    match svc::send_message(
        conn,
        c.tenant_id,
        room_id,
        c.user_id,
        Some(c.username.as_str()),
        content,
        message_type,
    )
    .await
    {
        Ok(msg) => {
            // 提交后发布 ImMessageEvent(op=sent)；事件失败入重试队列，不回滚写库主路径。
            let event_payload = ImMessageEventPayload {
                tenant_id: Some(c.tenant_id),
                op: "sent".to_string(),
                room_id: msg.room_id,
                message_id: msg.message_id,
                sender_id: msg.sender_id,
                sender_name: msg.sender_name,
                content: msg.content,
                message_type: msg.message_type,
                created_at: msg.created_at,
                reader_id: None,
            };
            crate::im_event::publish_im_message(&publisher, event_payload);
            ok(msg.json, "发送成功")
        }
        Err(e) => fail(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct InternalAccessQuery {
    pub user_id: String,
}

/// 内部端点：校验某用户是否为房间成员（D3/W4-IM 路径 A，供 unified-core WS 订阅鉴权回调）。
///
/// 挂在 public 路由（不经 JWT / 租户中间件），由本 handler 自包含校验：
/// - `X-Internal-Token` 共享密钥（fail-closed，未配置即拒）；
/// - `X-Tenant-ID` 显式租户；
/// 只读 `im_room_members`，响应 `{ member, role }`，不透传成员名单。
pub async fn internal_room_access(
    State(db): State<Db>,
    headers: HeaderMap,
    Path(room_id_raw): Path<String>,
    Query(q): Query<InternalAccessQuery>,
) -> Json<serde_json::Value> {
    if !verify_internal_token(&headers) {
        tracing::warn!("[communication] 内部访问校验拒绝：缺少或错误的 X-Internal-Token");
        return fail((401, "内部接口要求有效的 X-Internal-Token".to_string()));
    }
    let tenant_id = headers
        .get("x-tenant-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|t| Uuid::parse_str(t.trim()).ok());
    let Some(tenant_id) = tenant_id else {
        return fail((400, "缺少合法租户标识 X-Tenant-ID".to_string()));
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &room_id_raw) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let user_id = match svc::parse_uuid("user_id", &q.user_id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };

    // scope-exempt: no-request-txn
    let mut scope = match db.scope_read_for_tenant(tenant_id).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[communication] 内部访问校验打开租户读作用域失败: {}", e);
            return fail((500, "数据库操作失败".to_string()));
        }
    };

    let role: Result<Option<String>, (u16, String)> = sqlx::query_scalar(
        "SELECT role FROM communication.im_room_members WHERE room_id = $1 AND user_id = $2",
    )
    .bind(room_id)
    .bind(user_id)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| {
        tracing::error!("[communication] 内部成员校验查询失败: {}", e);
        (500, "数据库操作失败".to_string())
    });

    match role {
        Ok(role) => ok(
            serde_json::json!({ "member": role.is_some(), "role": role }),
            "查询成功",
        ),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/contacts",
    params(
        ("keyword" = Option<String>, Query, description = "姓名/工号模糊搜索"),
        ("department_id" = Option<Uuid>, Query, description = "部门 ID（UUID）"),
        ("page" = Option<i64>, Query, description = "页码，从 1 开始"),
        ("page_size" = Option<i64>, Query, description = "每页条数，1-100"),
    ),
    responses(
        (status = 200, description = "获取企业通讯录成功", body = serde_json::Value),
        (status = 400, description = "查询参数非法"),
        (status = 403, description = "无通讯录访问权限"),
        (status = 503, description = "通讯录服务暂不可用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn list_contacts(
    State(_db): State<Db>,
    Extension(hrm): Extension<Option<TypedServiceClient<HrmApi>>>,
    headers: HeaderMap,
    Query(query): Query<ContactListQuery>,
) -> Json<serde_json::Value> {
    let Some(client) = hrm else {
        return fail((503, "通讯录服务暂不可用".to_string()));
    };
    let (keyword, department_id, page, page_size) = query.normalized();
    // 以当前用户身份透传调用 HRM：租户/权限随真实用户走，不做服务令牌提权。
    let user_client = im_directory::user_scoped_hrm(&client, &headers);
    let directory_query = HrmDirectoryQuery {
        keyword,
        department_id,
        page: Some(page),
        page_size: Some(page_size),
        include_inactive: Some(false),
        user_id: None,
    };
    match user_client.list_directory(&directory_query).await {
        Ok(page) => ok(im_directory::directory_page_data(page), "获取联系人成功"),
        Err(err) => fail(im_directory::map_directory_error(&err)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/contacts",
    description = "发起好友申请（双向申请-接受模型）。已是好友/已有同向 pending 时幂等返回；若对方已向我发起 pending，则直接接受并建立双向好友。",
    responses(
        (status = 200, description = "申请已发送 / 幂等命中 / 已自动接受", body = serde_json::Value),
        (status = 400, description = "参数非法、缺少目标或不能添加自己"),
        (status = 401, description = "未认证"),
        (status = 404, description = "目标用户不存在或已离职"),
        (status = 503, description = "通讯录服务暂不可用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn add_contact(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Extension(hrm): Extension<Option<TypedServiceClient<HrmApi>>>,
    headers: HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if ctx.tenant_id.is_nil() {
        return fail((400, "缺少租户上下文，无法发起好友申请".to_string()));
    }
    let target = match crate::im_friends::parse_target_user_id(&payload, ctx.user_id) {
        Ok(id) => id,
        Err(e) => return fail(e),
    };

    // 以当前用户身份校验目标真实存在且在本租户（HRM 目录默认仅返回在职用户）。
    let Some(client) = hrm else {
        return fail((503, "通讯录服务暂不可用".to_string()));
    };
    let scoped = im_directory::user_scoped_hrm(&client, &headers);
    match scoped.get_directory_by_user(target).await {
        Ok(Some(_)) => {}
        Ok(None) => return fail((404, "目标用户不存在或已离职".to_string())),
        Err(err) => return fail(im_directory::map_directory_error(&err)),
    }

    let message =
        crate::im_friends::normalize_message(payload.get("message").and_then(|v| v.as_str()));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match crate::im_friends::send_request(conn, ctx.tenant_id, ctx.user_id, target, message).await {
        Ok(v) => ok(v, "好友申请已处理"),
        Err(e) => fail(e),
    }
}

#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/im/online-status/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /im/online-status/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_online_status(
    State(_db): State<Db>,
    Path(_user_id): Path<String>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "在线状态尚未接入：无实时在线心跳存储，不能凭猜测返回在线/离线".to_string(),
    ))
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/rooms/{id}",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn update_room(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let description = payload
        .get("description")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let is_archived = payload.get("is_archived").and_then(|v| v.as_bool());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        Ok(Some(role)) if crate::im_service::is_manager_public(&role) => {}
        Ok(_) => return fail((403, "只有房间管理员可以修改聊天室".to_string())),
        Err(e) => return fail(e),
    }
    match svc::update_room(conn, room_id, name, description, is_archived).await {
        Ok(v) => ok(v, "更新成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/rooms/{id}",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn delete_room(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        Ok(Some(role)) if crate::im_service::is_manager_public(&role) => {}
        Ok(_) => return fail((403, "只有房间管理员可以删除聊天室".to_string())),
        Err(e) => return fail(e),
    }
    match svc::delete_room(conn, room_id).await {
        Ok(v) => ok(v, "删除成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/rooms/{id}/members",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn add_member(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let Some(raw_user) = payload
        .get("user_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return fail((400, "user_id 不能为空".to_string()));
    };
    let member_id = match svc::parse_uuid("user_id", raw_user) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let role = payload
        .get("role")
        .and_then(|v| v.as_str())
        .unwrap_or("member");
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        Ok(Some(r)) if crate::im_service::is_manager_public(&r) => {}
        Ok(_) => return fail((403, "只有房间管理员可以添加成员".to_string())),
        Err(e) => return fail(e),
    }
    match svc::add_member(conn, c.tenant_id, room_id, member_id, role).await {
        Ok(v) => ok(v, "添加成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/rooms/{id}/members",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn remove_member(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let Some(raw_user) = payload
        .get("user_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return fail((400, "user_id 不能为空".to_string()));
    };
    let member_id = match svc::parse_uuid("user_id", raw_user) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        Ok(Some(r)) if crate::im_service::is_manager_public(&r) => {}
        Ok(_) => return fail((403, "只有房间管理员可以移除成员".to_string())),
        Err(e) => return fail(e),
    }
    match svc::remove_member(conn, room_id, member_id).await {
        Ok(v) => ok(v, "移除成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/rooms/{id}/members",
    params(
        ("id" = String, Path, description = "Room ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn list_members(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    if let Err(e) = svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        return fail(e);
    }
    match svc::list_members(conn, room_id).await {
        Ok(v) => ok(v, "查询成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/im/messages/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /im/messages/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_message(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let message_id = match svc::parse_uuid("消息 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let content = payload
        .get("content")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if content.is_empty() {
        return fail((400, "消息内容（content）不能为空".to_string()));
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::update_message(conn, message_id, c.user_id, c.system, content).await {
        Ok(v) => ok(v, "更新成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/im/messages/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "delete /im/messages/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_message(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let message_id = match svc::parse_uuid("消息 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::delete_message(conn, message_id, c.user_id, c.system).await {
        Ok(v) => ok(v, "删除成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/im/rooms/{id}/read",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /im/rooms/{id}/read"), (status = 500, description = "服务内部错误")),
)]
pub async fn mark_messages_read(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Extension(publisher): Extension<Option<Arc<EventPublisher>>>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    if let Err(e) = svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        return fail(e);
    }
    match svc::mark_read(conn, room_id, c.user_id).await {
        Ok(v) => {
            // 提交后发布 ImMessageEvent(op=read)：通知同房间其他成员刷新已读/未读；
            // 整室已读无单条消息 id，message_id 置 nil，reader_id 为阅读人。
            let event_payload = ImMessageEventPayload {
                tenant_id: Some(c.tenant_id),
                op: "read".to_string(),
                room_id,
                message_id: Uuid::nil(),
                sender_id: None,
                sender_name: None,
                content: String::new(),
                message_type: "read".to_string(),
                created_at: chrono::Utc::now(),
                reader_id: Some(c.user_id),
            };
            crate::im_event::publish_im_message(&publisher, event_payload);
            ok(v, "已读")
        }
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/im/notifications/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /im/notifications/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_im_notifications(
    State(_db): State<Db>,
    Path(_user_id): Path<String>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "IM 通知尚未接入：应改用 /api/communication/notification/* 真实通知端点".to_string(),
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/im/project-groups",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /im/project-groups"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_project_groups(State(_db): State<Db>) -> Json<serde_json::Value> {
    fail((
        501,
        "项目群组尚未接入：待与项目主数据联动后实现".to_string(),
    ))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/im/project-groups",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /im/project-groups"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_project_group(
    State(_db): State<Db>,
    Json(_payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "项目群组尚未接入：待与项目主数据联动后实现".to_string(),
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/im/contact-groups",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /im/contact-groups"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_contact_groups(State(_db): State<Db>) -> Json<serde_json::Value> {
    fail((
        501,
        "联系人分组尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

// 文档注解迁移：原 _doc_communication_im_contact_groups_post 影子
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contact-groups",
    description = "企业通讯录为只读目录；个人好友分组写能力尚未开放，请勿调用。",
    tag = "communication",
    responses((status = 200, description = "post /api/communication/im/contact-groups"), (status = 501, description = "个人好友分组写能力尚未开放"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_contact_group(
    State(_db): State<Db>,
    Json(_payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "联系人分组尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

// 文档注解迁移：原 _doc_communication_im_contact_groups_id_put 影子
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contact-groups/{id}",
    description = "企业通讯录为只读目录；个人好友分组写能力尚未开放，请勿调用。",
    tag = "communication",
    responses((status = 200, description = "put /api/communication/im/contact-groups/{id}"), (status = 501, description = "个人好友分组写能力尚未开放"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_contact_group(
    State(_db): State<Db>,
    Path(_id): Path<String>,
    Json(_payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "联系人分组尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

// 文档注解迁移：原 _doc_communication_im_contact_groups_id_delete 影子
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/api/communication/im/contact-groups/{id}",
    description = "企业通讯录为只读目录；个人好友分组写能力尚未开放，请勿调用。",
    tag = "communication",
    responses((status = 200, description = "delete /api/communication/im/contact-groups/{id}"), (status = 501, description = "个人好友分组写能力尚未开放"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_contact_group(
    State(_db): State<Db>,
    Path(_id): Path<String>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "联系人分组尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/im/rooms/{id}/mute",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /im/rooms/{id}/mute"), (status = 500, description = "服务内部错误")),
)]
pub async fn mute_room(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let muted = payload
        .get("muted")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    if let Err(e) = svc::require_room_access(conn, room_id, c.user_id, c.system).await {
        return fail(e);
    }
    match svc::mute_room(conn, room_id, c.user_id, muted).await {
        Ok(v) => ok(v, "设置成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    path = "/im/rooms/{id}/pin",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /im/rooms/{id}/pin"), (status = 500, description = "服务内部错误")),
)]
pub async fn pin_message(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let _c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let message_id = match svc::parse_uuid("消息 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let pinned = payload
        .get("pinned")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::pin_message(conn, message_id, pinned).await {
        Ok(v) => ok(v, "设置成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/rooms/search",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn search_rooms(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<RoomSearchQuery>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::list_rooms(conn, c.user_id, c.system, q.keyword(), 1, limit).await {
        Ok(v) => ok(v, "查询成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/im/rooms/{id}/messages/search",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /im/rooms/{id}/messages/search"), (status = 500, description = "服务内部错误")),
)]
pub async fn search_messages(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(q): Query<RoomSearchQuery>,
) -> Json<serde_json::Value> {
    let c = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let _room_id = match svc::parse_uuid("聊天室 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let Some(keyword) = q.keyword() else {
        return fail((400, "搜索关键词（keyword/q）不能为空".to_string()));
    };
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match svc::search_messages(conn, c.user_id, c.system, keyword, limit).await {
        Ok(v) => ok(v, "查询成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/contacts/{id}",
    tag = "im",
    params(
        ("id" = Uuid, Path, description = "IAM 用户 ID（UUID）"),
    ),
    responses(
        (status = 200, description = "获取联系人成功", body = serde_json::Value),
        (status = 400, description = "ID 非法"),
        (status = 403, description = "无通讯录访问权限"),
        (status = 404, description = "联系人不存在"),
        (status = 503, description = "通讯录服务暂不可用"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn get_contact(
    State(_db): State<Db>,
    Extension(hrm): Extension<Option<TypedServiceClient<HrmApi>>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let user_id = match svc::parse_uuid("联系人 ID", &id) {
        Ok(value) => value,
        Err(err) => return fail(err),
    };
    let Some(client) = hrm else {
        return fail((503, "通讯录服务暂不可用".to_string()));
    };
    let user_client = im_directory::user_scoped_hrm(&client, &headers);
    match user_client.get_directory_by_user(user_id).await {
        Ok(Some(entry)) => ok(im_directory::to_im_contact(entry), "获取联系人成功"),
        Ok(None) => fail((404, "联系人不存在".to_string())),
        Err(err) => fail(im_directory::map_directory_error(&err)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/im/contacts/{id}",
    description = "解除好友关系：软删双向关系行，幂等（原本非好友也返回成功）。",
    tag = "im",
    params(("id" = Uuid, Path, description = "好友用户 ID")),
    responses(
        (status = 200, description = "已解除或原本非好友", body = serde_json::Value),
        (status = 400, description = "ID 非法"),
        (status = 401, description = "未认证"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn remove_contact(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Json<serde_json::Value> {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let friend_id = match svc::parse_uuid("好友用户 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match crate::im_friends::remove_friend(conn, ctx.tenant_id, ctx.user_id, friend_id).await {
        Ok(v) => ok(v, "已解除好友关系"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/im/contacts/{id}",
    description = "更新好友备注；remark 传空字符串或 null 表示清除备注。",
    tag = "im",
    params(("id" = Uuid, Path, description = "好友用户 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "备注已更新", body = serde_json::Value),
        (status = 400, description = "ID 非法"),
        (status = 401, description = "未认证"),
        (status = 404, description = "好友关系不存在"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn update_contact(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let friend_id = match svc::parse_uuid("好友用户 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let remark =
        crate::im_friends::normalize_remark(payload.get("remark").and_then(|v| v.as_str()));
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut sqlx::PgConnection = &mut **txn;
    match crate::im_friends::update_remark(conn, ctx.tenant_id, ctx.user_id, friend_id, remark)
        .await
    {
        Ok(v) => ok(v, "备注已更新"),
        Err(e) => fail(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_im_status_online() {
        assert_eq!(classify_im_status(1000, 1000), "online");
        assert_eq!(classify_im_status(700, 1000), "online");
    }

    #[test]
    fn test_classify_im_status_away() {
        assert_eq!(classify_im_status(699, 1000), "away");
        assert_eq!(classify_im_status(-800, 1000), "away");
    }

    #[test]
    fn test_classify_im_status_offline() {
        assert_eq!(classify_im_status(0, 10000), "offline");
    }

    #[test]
    fn test_classify_im_status_future_time() {
        assert_eq!(classify_im_status(2000, 1000), "offline");
    }

    #[test]
    fn test_classify_im_status_boundary_300() {
        assert_eq!(classify_im_status(0, 300), "online");
        assert_eq!(classify_im_status(0, 301), "away");
    }

    #[test]
    fn test_classify_im_status_boundary_1800() {
        assert_eq!(classify_im_status(0, 1800), "away");
        assert_eq!(classify_im_status(0, 1801), "offline");
    }

    #[test]
    fn test_truncate_message_no_truncation() {
        assert_eq!(truncate_message("hi", 10), "hi");
        assert_eq!(truncate_message("hi", 2), "hi");
    }

    #[test]
    fn test_truncate_message_truncates() {
        assert_eq!(truncate_message("hello world", 5), "hello…");
    }

    #[test]
    fn test_truncate_message_utf8() {
        assert_eq!(truncate_message("你好世界朋友", 3), "你好世…");
    }

    #[test]
    fn test_truncate_message_empty() {
        assert_eq!(truncate_message("", 5), "");
    }

    #[test]
    fn test_truncate_message_zero_max() {
        assert_eq!(truncate_message("hello", 0), "…");
    }

    #[test]
    fn test_truncate_message_exact_length() {
        assert_eq!(truncate_message("abcde", 5), "abcde");
    }

    #[test]
    fn test_format_im_message_normal() {
        assert_eq!(format_im_message("Alice", "hello", 100), "Alice: hello");
    }

    #[test]
    fn test_format_im_message_empty_sender() {
        assert_eq!(format_im_message("", "hello", 100), "匿名: hello");
    }

    #[test]
    fn test_format_im_message_truncates() {
        let result = format_im_message("Bob", "abcdefghij", 9);
        assert_eq!(result, "Bob: abcd…");
    }

    #[test]
    fn test_format_im_message_trims_sender() {
        assert_eq!(format_im_message("  Alice  ", "hi", 100), "Alice: hi");
    }

    #[test]
    fn test_format_im_message_empty_content() {
        assert_eq!(format_im_message("Alice", "", 100), "Alice: ");
    }
}
