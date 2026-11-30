//! IM 子模块 - 即时消息处理器（桩实现，待实时通信接入后完善）

use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use serde::Deserialize;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::im_service as svc;

/// 统一成功信封（沿用原 `Json<serde_json::Value>` 返回形态，不改契约）
fn ok(data: serde_json::Value, message: &str) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "code": 200,
        "success": true,
        "message": message,
        "data": data,
        "timestamp": chrono::Utc::now().to_rfc3339(),
    }))
}

/// 统一失败信封
fn fail((code, message): (u16, String)) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "code": code,
        "success": false,
        "message": message,
        "data": null,
    }))
}

/// 请求身份（IM 全部端点都需要）
struct ImCtx {
    user_id: Uuid,
    tenant_id: Uuid,
    system: bool,
    username: String,
}

fn im_ctx(claims: &Claims) -> Result<ImCtx, (u16, String)> {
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
        Ok(v) => ok(v, "发送成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/contacts",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn list_contacts(State(_db): State<Db>) -> Json<serde_json::Value> {
    fail((
        501,
        "通讯录联系人列表尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/contacts",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "im"
)]
pub async fn add_contact(
    State(_db): State<Db>,
    Json(_payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "通讯录联系人新增尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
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
        Ok(v) => ok(v, "已读"),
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

pub async fn create_contact_group(
    State(_db): State<Db>,
    Json(_payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "联系人分组尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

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
    security(("BearerAuth" = [])),
    path = "/im/contacts/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /im/contacts/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_contact(
    State(_db): State<Db>,
    Path(_id): Path<String>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "通讯录联系人详情尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

pub async fn remove_contact(
    State(_db): State<Db>,
    Path(_id): Path<String>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "通讯录联系人删除尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
}

pub async fn update_contact(
    State(_db): State<Db>,
    Path(_id): Path<String>,
    Json(_payload): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    fail((
        501,
        "通讯录联系人修改尚未接入：待连通 HRM 通讯录服务后实现".to_string(),
    ))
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

    // ===== axum handler 桩实现测试（用 lazy pool 直接调用） =====

    fn lazy_pool() -> Db {
        use sqlx::postgres::PgPoolOptions;
        Db::new(
            PgPoolOptions::new()
                .connect_lazy("postgres://127.0.0.1:1/none")
                .expect("lazy pool"),
            "communication, public",
        )
    }

    #[tokio::test]
    async fn test_list_rooms_stub() {
        let res = list_rooms(State(lazy_pool())).await;
        assert_eq!(res.0["success"], true);
        assert_eq!(res.0["data"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn test_create_room_stub() {
        let res = create_room(State(lazy_pool()), Json(serde_json::json!({"name": "r"}))).await;
        assert_eq!(res.0["success"], true);
        assert_eq!(res.0["message"], "create_room success");
    }

    #[tokio::test]
    async fn test_get_room_stub() {
        let res = get_room(State(lazy_pool()), Path("room-1".to_string())).await;
        assert_eq!(res.0["success"], true);
        assert_eq!(res.0["message"], "get_room success");
    }

    #[tokio::test]
    async fn test_get_messages_stub() {
        let res = get_messages(State(lazy_pool()), Path("room-1".to_string())).await;
        assert_eq!(res.0["success"], true);
        assert!(res.0["data"].is_array());
    }

    #[tokio::test]
    async fn test_send_message_stub() {
        let res = send_message(
            State(lazy_pool()),
            Path("room-1".to_string()),
            Json(serde_json::json!({"content": "hi"})),
        )
        .await;
        assert_eq!(res.0["success"], true);
    }

    #[tokio::test]
    async fn test_list_contacts_stub() {
        let res = list_contacts(State(lazy_pool())).await;
        assert_eq!(res.0["success"], true);
        assert_eq!(res.0["message"], "list_contacts success");
    }

    #[tokio::test]
    async fn test_add_contact_stub() {
        let res = add_contact(
            State(lazy_pool()),
            Json(serde_json::json!({"user_id": "u1"})),
        )
        .await;
        assert_eq!(res.0["success"], true);
    }

    #[tokio::test]
    async fn test_get_online_status_stub() {
        let res = get_online_status(State(lazy_pool()), Path("user-1".to_string())).await;
        assert_eq!(res.0["success"], true);
        assert_eq!(res.0["data"]["online"], false);
    }

    #[tokio::test]
    async fn test_update_room_stub() {
        let res = update_room(
            State(lazy_pool()),
            Path("room-1".to_string()),
            Json(serde_json::json!({"name": "new"})),
        )
        .await;
        assert_eq!(res.0["success"], true);
    }

    #[tokio::test]
    async fn test_delete_room_stub() {
        let res = delete_room(State(lazy_pool()), Path("room-1".to_string())).await;
        assert_eq!(res.0["success"], true);
        assert_eq!(res.0["message"], "delete_room success");
    }

    #[tokio::test]
    async fn test_list_members_stub() {
        let res = list_members(State(lazy_pool()), Path("room-1".to_string())).await;
        assert_eq!(res.0["success"], true);
        assert!(res.0["data"].is_array());
    }

    #[tokio::test]
    async fn test_add_and_remove_member_stub() {
        let pool = lazy_pool();
        let add_res = add_member(
            State(pool.clone()),
            Path("room-1".to_string()),
            Json(serde_json::json!({"user_id": "u1"})),
        )
        .await;
        assert_eq!(add_res.0["success"], true);
        let rm_res = remove_member(
            State(pool),
            Path("room-1".to_string()),
            Json(serde_json::json!({"user_id": "u1"})),
        )
        .await;
        assert_eq!(rm_res.0["success"], true);
    }

    #[tokio::test]
    async fn test_update_and_delete_message_stub() {
        let pool = lazy_pool();
        let upd = update_message(
            State(pool.clone()),
            Path("msg-1".to_string()),
            Json(serde_json::json!({"content": "edited"})),
        )
        .await;
        assert_eq!(upd.0["success"], true);
        let del = delete_message(State(pool), Path("msg-1".to_string())).await;
        assert_eq!(del.0["success"], true);
    }

    #[tokio::test]
    async fn test_mark_messages_read_stub() {
        let res = mark_messages_read(State(lazy_pool()), Path("room-1".to_string())).await;
        assert_eq!(res.0["success"], true);
    }

    #[tokio::test]
    async fn test_list_im_notifications_stub() {
        let res = list_im_notifications(State(lazy_pool()), Path("user-1".to_string())).await;
        assert_eq!(res.0["success"], true);
        assert!(res.0["data"].is_array());
    }

    #[tokio::test]
    async fn test_project_groups_stubs() {
        let pool = lazy_pool();
        let list = list_project_groups(State(pool.clone())).await;
        assert_eq!(list.0["success"], true);
        let create =
            create_project_group(State(pool), Json(serde_json::json!({"name": "g"}))).await;
        assert_eq!(create.0["success"], true);
    }

    #[tokio::test]
    async fn test_contact_groups_crud_stubs() {
        let pool = lazy_pool();
        assert_eq!(
            list_contact_groups(State(pool.clone())).await.0["success"],
            true
        );
        assert_eq!(
            create_contact_group(State(pool.clone()), Json(serde_json::json!({"n": 1})))
                .await
                .0["success"],
            true
        );
        assert_eq!(
            update_contact_group(
                State(pool.clone()),
                Path("g1".to_string()),
                Json(serde_json::json!({"name": "x"}))
            )
            .await
            .0["success"],
            true
        );
        assert_eq!(
            delete_contact_group(State(pool), Path("g1".to_string()))
                .await
                .0["success"],
            true
        );
    }

    #[tokio::test]
    async fn test_mute_and_pin_room_stubs() {
        let pool = lazy_pool();
        let mute = mute_room(
            State(pool.clone()),
            Path("room-1".to_string()),
            Json(serde_json::json!({"muted": true})),
        )
        .await;
        assert_eq!(mute.0["success"], true);
        let pin = pin_message(
            State(pool),
            Path("room-1".to_string()),
            Json(serde_json::json!({"msg_id": "m1"})),
        )
        .await;
        assert_eq!(pin.0["success"], true);
    }

    #[tokio::test]
    async fn test_search_rooms_and_messages_stubs() {
        let pool = lazy_pool();
        assert_eq!(search_rooms(State(pool.clone())).await.0["success"], true);
        assert_eq!(
            search_messages(State(pool), Path("room-1".to_string()))
                .await
                .0["success"],
            true
        );
    }

    #[tokio::test]
    async fn test_contact_get_remove_update_stubs() {
        let pool = lazy_pool();
        assert_eq!(
            get_contact(State(pool.clone()), Path("c1".to_string()))
                .await
                .0["success"],
            true
        );
        assert_eq!(
            remove_contact(State(pool.clone()), Path("c1".to_string()))
                .await
                .0["success"],
            true
        );
        assert_eq!(
            update_contact(
                State(pool),
                Path("c1".to_string()),
                Json(serde_json::json!({"name": "x"}))
            )
            .await
            .0["success"],
            true
        );
    }
}
