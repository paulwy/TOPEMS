//! IM 服务层（2026-11-30 接真）
//!
//! 聊天室 / 成员 / 消息的 SQL 与权限判定集中在这里，`im.rs` 的 handler 只做
//! 入参解析与错误映射。表见迁移 `20261201130000_communication_im_rooms_real.sql`。
//!
//! 权限口径：
//! - 系统通道（超管）可跨房间读写；
//! - 普通用户必须是自己所属房间的成员，否则 403；
//! - 房间不存在一律 404（先判存在再判成员，避免用 403/404 差异探测房间 ID）。

use serde_json::{json, Value};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// 统一错误：(HTTP 状态码, 消息)
pub type ImResult<T> = Result<T, (u16, String)>;

fn db_err(e: sqlx::Error) -> (u16, String) {
    tracing::error!("IM 数据库操作失败: {}", e);
    (500, "数据库操作失败".to_string())
}

/// 解析路径或入参里的 UUID
pub fn parse_uuid(label: &str, raw: &str) -> ImResult<Uuid> {
    Uuid::parse_str(raw.trim()).map_err(|_| (400, format!("{label} 不是合法 UUID")))
}

fn room_json(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.try_get::<Uuid, _>("id").ok(),
        "name": r.try_get::<String, _>("name").ok(),
        "type": r.try_get::<String, _>("room_type").ok(),
        "room_type": r.try_get::<String, _>("room_type").ok(),
        "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
        "avatar": r.try_get::<Option<String>, _>("avatar").ok().flatten(),
        "owner_id": r.try_get::<Option<Uuid>, _>("owner_id").ok().flatten(),
        "is_archived": r.try_get::<bool, _>("is_archived").ok(),
        "last_message_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_message_at").ok().flatten(),
        "member_count": r.try_get::<Option<i64>, _>("member_count").ok().flatten(),
        "created_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
}

fn message_json(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.try_get::<Uuid, _>("id").ok(),
        "room_id": r.try_get::<Uuid, _>("room_id").ok(),
        "sender_id": r.try_get::<Option<Uuid>, _>("sender_id").ok().flatten(),
        "sender_name": r.try_get::<Option<String>, _>("sender_name").ok().flatten(),
        "content": r.try_get::<String, _>("content").ok(),
        "type": r.try_get::<String, _>("message_type").ok(),
        "message_type": r.try_get::<String, _>("message_type").ok(),
        "is_pinned": r.try_get::<bool, _>("is_pinned").ok(),
        "created_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
}

/// 房间是否存在（未软删）
pub async fn room_exists(conn: &mut PgConnection, room_id: Uuid) -> ImResult<bool> {
    sqlx::query_scalar::<_, i64>(
        "SELECT 1::int8 FROM communication.im_rooms WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(room_id)
    .fetch_optional(&mut *conn)
    .await
    .map(|v| v.is_some())
    .map_err(db_err)
}

/// 成员角色（None = 非成员）
pub async fn member_role(
    conn: &mut PgConnection,
    room_id: Uuid,
    user_id: Uuid,
) -> ImResult<Option<String>> {
    sqlx::query_scalar::<_, String>(
        "SELECT role FROM communication.im_room_members WHERE room_id = $1 AND user_id = $2",
    )
    .bind(room_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)
}

/// 统一房间访问校验：返回成员角色；系统通道返回 Some("__system__")
pub async fn require_room_access(
    conn: &mut PgConnection,
    room_id: Uuid,
    user_id: Uuid,
    system: bool,
) -> ImResult<Option<String>> {
    if !room_exists(conn, room_id).await? {
        return Err((404, "聊天室不存在".to_string()));
    }
    if system {
        return Ok(Some("__system__".to_string()));
    }
    match member_role(conn, room_id, user_id).await? {
        Some(role) => Ok(Some(role)),
        None => Err((403, "不在该聊天室中".to_string())),
    }
}

/// 是否具备房间管理权（handler 层也要用，故公开）
pub fn is_manager_public(role: &str) -> bool {
    matches!(role, "owner" | "admin" | "__system__")
}

#[allow(clippy::too_many_arguments)]
pub async fn list_rooms(
    conn: &mut PgConnection,
    user_id: Uuid,
    system: bool,
    search: Option<&str>,
    page: i64,
    page_size: i64,
) -> ImResult<Value> {
    let offset = (page - 1) * page_size;
    let like = search.map(|s| format!("%{}%", s.trim()));
    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM communication.im_rooms r
         WHERE r.deleted_at IS NULL
           AND ($1::boolean OR EXISTS (
                 SELECT 1 FROM communication.im_room_members m
                 WHERE m.room_id = r.id AND m.user_id = $2))
           AND ($3::text IS NULL OR r.name ILIKE $3)",
    )
    .bind(system)
    .bind(user_id)
    .bind(like.as_deref())
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;

    let rows = sqlx::query(
        "SELECT r.id, r.name, r.room_type, r.description, r.avatar, r.owner_id,
                r.is_archived, r.last_message_at, r.created_at, r.updated_at,
                (SELECT COUNT(*) FROM communication.im_room_members m2 WHERE m2.room_id = r.id) AS member_count
         FROM communication.im_rooms r
         WHERE r.deleted_at IS NULL
           AND ($1::boolean OR EXISTS (
                 SELECT 1 FROM communication.im_room_members m
                 WHERE m.room_id = r.id AND m.user_id = $2))
           AND ($3::text IS NULL OR r.name ILIKE $3)
         ORDER BY COALESCE(r.last_message_at, r.created_at) DESC
         LIMIT $4 OFFSET $5",
    )
    .bind(system)
    .bind(user_id)
    .bind(like.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;

    let items: Vec<Value> = rows.iter().map(room_json).collect();
    Ok(
        json!({ "items": items, "rooms": items, "total": total, "page": page, "page_size": page_size }),
    )
}

pub async fn create_room(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    created_by: &str,
    name: &str,
    room_type: &str,
    description: Option<&str>,
    member_ids: &[Uuid],
) -> ImResult<Value> {
    let row = sqlx::query(
        "INSERT INTO communication.im_rooms (tenant_id, name, room_type, description, owner_id, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id, name, room_type, description, avatar, owner_id, is_archived,
                   last_message_at, created_at, updated_at",
    )
    .bind(tenant_id)
    .bind(name)
    .bind(room_type)
    .bind(description)
    .bind(user_id)
    .bind(created_by)
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;
    let room_id: Uuid = row.try_get("id").map_err(db_err)?;

    // 创建者 + 显式成员，重复忽略
    let mut ids: Vec<Uuid> = Vec::with_capacity(member_ids.len() + 1);
    ids.push(user_id);
    for m in member_ids {
        // 跳过 nil UUID 与重复项：脏入参不应写进成员表（该行不对应任何用户）
        if m.is_nil() || ids.contains(m) {
            continue;
        }
        ids.push(*m);
    }
    sqlx::query(
        "INSERT INTO communication.im_room_members (tenant_id, room_id, user_id, role)
         SELECT $1, $2, u, CASE WHEN u = $3 THEN 'owner' ELSE 'member' END
         FROM UNNEST($4::uuid[]) AS u
         ON CONFLICT (room_id, user_id) DO NOTHING",
    )
    .bind(tenant_id)
    .bind(room_id)
    .bind(user_id)
    .bind(&ids)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?;

    Ok(json!({
        "id": room_id,
        "name": row.try_get::<String, _>("name").ok(),
        "type": row.try_get::<String, _>("room_type").ok(),
        "room_type": row.try_get::<String, _>("room_type").ok(),
        "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
        "owner_id": row.try_get::<Option<Uuid>, _>("owner_id").ok().flatten(),
        "member_count": i64::try_from(ids.len()).unwrap_or(i64::MAX),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
    }))
}

pub async fn get_room(conn: &mut PgConnection, room_id: Uuid) -> ImResult<Value> {
    let row = sqlx::query(
        "SELECT r.id, r.name, r.room_type, r.description, r.avatar, r.owner_id,
                r.is_archived, r.last_message_at, r.created_at, r.updated_at,
                (SELECT COUNT(*) FROM communication.im_room_members m WHERE m.room_id = r.id) AS member_count
         FROM communication.im_rooms r
         WHERE r.id = $1 AND r.deleted_at IS NULL",
    )
    .bind(room_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;
    row.map(|r| room_json(&r))
        .ok_or_else(|| (404, "聊天室不存在".to_string()))
}

pub async fn update_room(
    conn: &mut PgConnection,
    room_id: Uuid,
    name: Option<&str>,
    description: Option<&str>,
    is_archived: Option<bool>,
) -> ImResult<Value> {
    let row = sqlx::query(
        "UPDATE communication.im_rooms
         SET name = COALESCE($2, name),
             description = COALESCE($3, description),
             is_archived = COALESCE($4, is_archived),
             updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL
         RETURNING id, name, room_type, description, avatar, owner_id, is_archived,
                   last_message_at, created_at, updated_at",
    )
    .bind(room_id)
    .bind(name)
    .bind(description)
    .bind(is_archived)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;
    row.map(|r| room_json(&r))
        .ok_or_else(|| (404, "聊天室不存在".to_string()))
}

pub async fn delete_room(conn: &mut PgConnection, room_id: Uuid) -> ImResult<Value> {
    let affected = sqlx::query(
        "UPDATE communication.im_rooms SET deleted_at = now(), updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(room_id)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();
    if affected == 0 {
        return Err((404, "聊天室不存在".to_string()));
    }
    Ok(json!({ "id": room_id, "deleted": true }))
}

pub async fn list_members(conn: &mut PgConnection, room_id: Uuid) -> ImResult<Value> {
    let rows = sqlx::query(
        "SELECT id, user_id, role, is_muted, last_read_at, joined_at
         FROM communication.im_room_members
         WHERE room_id = $1
         ORDER BY CASE role WHEN 'owner' THEN 0 WHEN 'admin' THEN 1 ELSE 2 END, joined_at",
    )
    .bind(room_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.try_get::<Uuid, _>("id").ok(),
                "user_id": r.try_get::<Uuid, _>("user_id").ok(),
                "role": r.try_get::<String, _>("role").ok(),
                "is_muted": r.try_get::<bool, _>("is_muted").ok(),
                "last_read_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_read_at").ok().flatten(),
                "joined_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("joined_at").ok(),
            })
        })
        .collect();
    Ok(json!({ "items": items, "total": items.len() }))
}

pub async fn add_member(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    room_id: Uuid,
    user_id: Uuid,
    role: &str,
) -> ImResult<Value> {
    let role = if matches!(role, "owner" | "admin" | "member") {
        role
    } else {
        "member"
    };
    sqlx::query(
        "INSERT INTO communication.im_room_members (tenant_id, room_id, user_id, role)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (room_id, user_id) DO UPDATE SET role = EXCLUDED.role",
    )
    .bind(tenant_id)
    .bind(room_id)
    .bind(user_id)
    .bind(role)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?;
    Ok(json!({ "room_id": room_id, "user_id": user_id, "role": role }))
}

pub async fn remove_member(
    conn: &mut PgConnection,
    room_id: Uuid,
    user_id: Uuid,
) -> ImResult<Value> {
    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT owner_id FROM communication.im_rooms WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(room_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?
    .flatten();
    if owner == Some(user_id) {
        return Err((400, "不能移除聊天室创建者".to_string()));
    }
    let affected = sqlx::query(
        "DELETE FROM communication.im_room_members WHERE room_id = $1 AND user_id = $2",
    )
    .bind(room_id)
    .bind(user_id)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();
    if affected == 0 {
        return Err((404, "该用户不是聊天室成员".to_string()));
    }
    Ok(json!({ "room_id": room_id, "user_id": user_id, "removed": true }))
}

pub async fn list_messages(
    conn: &mut PgConnection,
    room_id: Uuid,
    limit: i64,
    offset: i64,
) -> ImResult<Value> {
    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM communication.im_messages WHERE room_id = $1 AND deleted_at IS NULL",
    )
    .bind(room_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;
    let rows = sqlx::query(
        "SELECT id, room_id, sender_id, sender_name, content, message_type, is_pinned, created_at, updated_at
         FROM communication.im_messages
         WHERE room_id = $1 AND deleted_at IS NULL
         ORDER BY created_at DESC
         LIMIT $2 OFFSET $3",
    )
    .bind(room_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;
    let items: Vec<Value> = rows.iter().map(message_json).collect();
    Ok(json!({ "items": items, "messages": items, "total": total }))
}

/// 发送消息的结构化结果：既有下发 JSON + 构造 IM 事件所需的强类型字段。
pub struct SentMessage {
    pub json: Value,
    pub message_id: Uuid,
    pub room_id: Uuid,
    pub sender_id: Option<Uuid>,
    pub sender_name: Option<String>,
    pub content: String,
    pub message_type: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn send_message(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    room_id: Uuid,
    sender_id: Uuid,
    sender_name: Option<&str>,
    content: &str,
    message_type: &str,
) -> ImResult<SentMessage> {
    let row = sqlx::query(
        "INSERT INTO communication.im_messages
             (tenant_id, room_id, sender_id, sender_name, content, message_type)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id, room_id, sender_id, sender_name, content, message_type, is_pinned, created_at, updated_at",
    )
    .bind(tenant_id)
    .bind(room_id)
    .bind(sender_id)
    .bind(sender_name)
    .bind(content)
    .bind(message_type)
    .fetch_one(&mut *conn)
    .await
    .map_err(db_err)?;
    sqlx::query("UPDATE communication.im_rooms SET last_message_at = now() WHERE id = $1")
        .bind(room_id)
        .execute(&mut *conn)
        .await
        .map_err(db_err)?;

    let message_id: Uuid = row.try_get("id").map_err(db_err)?;
    let room_id: Uuid = row.try_get("room_id").map_err(db_err)?;
    let sender_id: Option<Uuid> = row.try_get("sender_id").ok().flatten();
    let sender_name: Option<String> = row.try_get("sender_name").ok().flatten();
    let content: String = row.try_get("content").map_err(db_err)?;
    let message_type: String = row
        .try_get("message_type")
        .unwrap_or_else(|_| "text".to_string());
    let created_at: chrono::DateTime<chrono::Utc> = row.try_get("created_at").map_err(db_err)?;

    Ok(SentMessage {
        json: message_json(&row),
        message_id,
        room_id,
        sender_id,
        sender_name,
        content,
        message_type,
        created_at,
    })
}

pub async fn update_message(
    conn: &mut PgConnection,
    message_id: Uuid,
    sender_id: Uuid,
    system: bool,
    content: &str,
) -> ImResult<Value> {
    let row = sqlx::query(
        "UPDATE communication.im_messages
         SET content = $2, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND ($3::boolean OR sender_id = $4)
         RETURNING id, room_id, sender_id, sender_name, content, message_type, is_pinned, created_at, updated_at",
    )
    .bind(message_id)
    .bind(content)
    .bind(system)
    .bind(sender_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;
    match row {
        Some(r) => Ok(message_json(&r)),
        None => Err((404, "消息不存在或无权修改".to_string())),
    }
}

pub async fn delete_message(
    conn: &mut PgConnection,
    message_id: Uuid,
    sender_id: Uuid,
    system: bool,
) -> ImResult<Value> {
    let affected = sqlx::query(
        "UPDATE communication.im_messages SET deleted_at = now(), updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND ($2::boolean OR sender_id = $3)",
    )
    .bind(message_id)
    .bind(system)
    .bind(sender_id)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();
    if affected == 0 {
        return Err((404, "消息不存在或无权删除".to_string()));
    }
    Ok(json!({ "id": message_id, "deleted": true }))
}

pub async fn mark_read(conn: &mut PgConnection, room_id: Uuid, user_id: Uuid) -> ImResult<Value> {
    let affected =
        sqlx::query("UPDATE communication.im_room_members SET last_read_at = now() WHERE room_id = $1 AND user_id = $2")
            .bind(room_id)
            .bind(user_id)
            .execute(&mut *conn)
            .await
            .map_err(db_err)?
            .rows_affected();
    if affected == 0 {
        return Err((403, "不在该聊天室中".to_string()));
    }
    Ok(json!({ "room_id": room_id, "read": true }))
}

pub async fn mute_room(
    conn: &mut PgConnection,
    room_id: Uuid,
    user_id: Uuid,
    muted: bool,
) -> ImResult<Value> {
    let affected = sqlx::query(
        "UPDATE communication.im_room_members SET is_muted = $3 WHERE room_id = $1 AND user_id = $2",
    )
    .bind(room_id)
    .bind(user_id)
    .bind(muted)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();
    if affected == 0 {
        return Err((403, "不在该聊天室中".to_string()));
    }
    Ok(json!({ "room_id": room_id, "is_muted": muted }))
}

/// 消息所属聊天室（未软删）。按消息做操作前先取房间，再走 require_room_access，
/// 避免只按 message_id 更新造成跨房间越权。
pub async fn message_room_id(conn: &mut PgConnection, message_id: Uuid) -> ImResult<Uuid> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT room_id FROM communication.im_messages WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(message_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?
    .ok_or_else(|| (404, "消息不存在".to_string()))
}

pub async fn pin_message(
    conn: &mut PgConnection,
    room_id: Uuid,
    message_id: Uuid,
    pinned: bool,
) -> ImResult<Value> {
    let row = sqlx::query(
        "UPDATE communication.im_messages SET is_pinned = $2, updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL AND room_id = $3
         RETURNING id, room_id, sender_id, sender_name, content, message_type, is_pinned, created_at, updated_at",
    )
    .bind(message_id)
    .bind(pinned)
    .bind(room_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;
    row.map(|r| message_json(&r))
        .ok_or_else(|| (404, "消息不存在".to_string()))
}

pub async fn search_messages(
    conn: &mut PgConnection,
    room_id: Uuid,
    user_id: Uuid,
    system: bool,
    keyword: &str,
    limit: i64,
) -> ImResult<Value> {
    let like = format!("%{}%", keyword.trim());
    let rows = sqlx::query(
        "SELECT m.id, m.room_id, m.sender_id, m.sender_name, m.content, m.message_type,
                m.is_pinned, m.created_at, m.updated_at
         FROM communication.im_messages m
         WHERE m.deleted_at IS NULL
           AND m.room_id = $1
           AND m.content ILIKE $2
           AND ($3::boolean OR EXISTS (
                 SELECT 1 FROM communication.im_room_members rm
                 WHERE rm.room_id = m.room_id AND rm.user_id = $4))
         ORDER BY m.created_at DESC
         LIMIT $5",
    )
    .bind(room_id)
    .bind(&like)
    .bind(system)
    .bind(user_id)
    .bind(limit)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;
    let items: Vec<Value> = rows.iter().map(message_json).collect();
    Ok(json!({ "items": items, "messages": items, "total": items.len() }))
}
