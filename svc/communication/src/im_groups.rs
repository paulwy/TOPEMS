//! 方案 B：个人好友分组（多对多成员关系）。
//!
//! 表：`communication.im_contact_groups`（属主分组，软删）与
//! `communication.im_contact_group_members`（分组-好友多对多，物理删除关联行），
//! 迁移 `20261208360000_communication_im_contact_groups.sql`。
//!
//! 属主隔离口径与 `im_friends` 一致：租户 RLS 兜底；租户中间件不注入 `app.user_id`，
//! 因此分组/成员的 `user_id` 过滤由本模块在每条 SQL 上强制（`user_id = 当前用户`）。
//! 分组仅允许加入“当前用户的活跃好友”；移除成员/删除分组只删关联行，不删好友关系。

use std::collections::HashSet;

use axum::response::Response;
use axum::{
    extract::{Extension, Path, State},
    Json,
};
use serde_json::{json, Value};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::scope::Db;

use crate::im::{fail, im_ctx, ok};
use crate::im_service::parse_uuid;

type ImResult<T> = Result<T, (u16, String)>;

fn db_err(e: sqlx::Error) -> (u16, String) {
    tracing::error!("IM 好友分组数据库操作失败: {e}");
    (500, "数据库操作失败".to_string())
}

/// 唯一冲突（同属主活跃分组重名）转 409，其余按 500。
fn write_err(e: sqlx::Error) -> (u16, String) {
    let unique = e
        .as_database_error()
        .and_then(|d| d.code())
        .map(|c| c == "23505")
        .unwrap_or(false);
    if unique {
        (409, "分组名称已存在".to_string())
    } else {
        db_err(e)
    }
}

// ============================ 纯函数（可单测） ============================

/// 分组名称：去空白、非空、按字符截断校验 1–50（超长直接 400，避免截断后撞唯一约束）。
pub fn normalize_group_name(raw: Option<&str>) -> ImResult<String> {
    let name = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| (400u16, "分组名称不能为空".to_string()))?;
    if name.chars().count() > 50 {
        return Err((400, "分组名称最长 50 个字符".to_string()));
    }
    Ok(name.to_string())
}

/// 排序值：缺省/Null 为 None（更新时表示不改）；创建时由调用方 unwrap_or(0)。
pub fn normalize_sort(raw: Option<i64>) -> ImResult<Option<i32>> {
    match raw {
        None => Ok(None),
        Some(v) => i32::try_from(v)
            .map(Some)
            .map_err(|_| (400u16, "排序值超出整数范围".to_string())),
    }
}

fn opt_str<'a>(payload: &'a Value, key: &str) -> ImResult<Option<&'a str>> {
    match payload.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err((400, format!("{key} 必须是字符串"))),
    }
}

fn opt_i64(payload: &Value, key: &str) -> ImResult<Option<i64>> {
    match payload.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| (400, format!("{key} 必须是整数"))),
        Some(_) => Err((400, format!("{key} 必须是整数"))),
    }
}

/// 解析批量成员 ID：兼容 `friend_user_ids` / `user_ids` / `members`（字符串数组或
/// `{friend_user_id|user_id|id}` 对象数组）；去重保序、拒绝非法 UUID 与加自己、上限 100。
pub fn parse_member_ids(payload: &Value, me: Uuid) -> ImResult<Vec<Uuid>> {
    let raw = payload
        .get("friend_user_ids")
        .or_else(|| payload.get("user_ids"))
        .or_else(|| payload.get("members"));
    let arr = raw
        .and_then(Value::as_array)
        .ok_or_else(|| (400u16, "缺少成员 ID 数组（friend_user_ids）".to_string()))?;

    if arr.is_empty() {
        return Err((400, "成员列表不能为空".to_string()));
    }
    if arr.len() > 100 {
        return Err((400, "单次最多添加 100 个成员".to_string()));
    }

    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let s = match item {
            Value::String(s) => s.as_str(),
            Value::Object(o) => o
                .get("friend_user_id")
                .or_else(|| o.get("user_id"))
                .or_else(|| o.get("id"))
                .and_then(Value::as_str)
                .unwrap_or(""),
            _ => "",
        };
        let s = s.trim();
        if s.is_empty() {
            return Err((400, "成员 ID 不能为空".to_string()));
        }
        let id = Uuid::parse_str(s).map_err(|_| (400, format!("成员 ID 不是合法 UUID：{s}")))?;
        if id == me {
            return Err((400, "不能把自己加入分组".to_string()));
        }
        if seen.insert(id) {
            out.push(id);
        }
    }
    Ok(out)
}

// ============================ 行映射与查询 ============================

fn group_json(
    id: Uuid,
    name: String,
    sort: i32,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    member_ids: Vec<Uuid>,
) -> Value {
    let member_count = member_ids.len();
    json!({
        "id": id,
        "name": name,
        "sort": sort,
        "member_count": member_count,
        "member_user_ids": member_ids,
        "created_at": created_at,
        "updated_at": updated_at,
    })
}

fn group_row_to_json(r: &sqlx::postgres::PgRow) -> Result<Value, sqlx::Error> {
    let member_ids: Vec<Uuid> = r.try_get("member_ids")?;
    Ok(group_json(
        r.try_get("id")?,
        r.try_get("name")?,
        r.try_get("sort")?,
        r.try_get("created_at")?,
        r.try_get("updated_at")?,
        member_ids,
    ))
}

/// 校验分组存在且属于当前用户（软删/跨租户/他人统一 404，不泄露存在性）。
async fn require_group(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    group_id: Uuid,
) -> ImResult<()> {
    let exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM communication.im_contact_groups
         WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND deleted_at IS NULL",
    )
    .bind(group_id)
    .bind(tenant_id)
    .bind(me)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db_err)?;

    if exists.is_none() {
        return Err((404, "分组不存在".to_string()));
    }
    Ok(())
}

async fn fetch_member_ids(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    group_id: Uuid,
) -> ImResult<Vec<Uuid>> {
    let rows = sqlx::query(
        "SELECT friend_user_id FROM communication.im_contact_group_members
         WHERE tenant_id = $1 AND user_id = $2 AND group_id = $3
         ORDER BY created_at ASC, friend_user_id ASC",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(group_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;

    rows.iter()
        .map(|r| r.try_get::<Uuid, _>("friend_user_id"))
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_err)
}

// ============================ 分组 CRUD ============================

pub async fn list_groups_db(conn: &mut PgConnection, tenant_id: Uuid, me: Uuid) -> ImResult<Value> {
    let rows = sqlx::query(
        "SELECT g.id, g.name, g.sort, g.created_at, g.updated_at,
                COALESCE(array_agg(m.friend_user_id ORDER BY m.created_at, m.friend_user_id)
                         FILTER (WHERE m.friend_user_id IS NOT NULL), '{}') AS member_ids
         FROM communication.im_contact_groups g
         LEFT JOIN communication.im_contact_group_members m
           ON m.group_id = g.id AND m.tenant_id = g.tenant_id AND m.user_id = g.user_id
         WHERE g.tenant_id = $1 AND g.user_id = $2 AND g.deleted_at IS NULL
         GROUP BY g.id
         ORDER BY g.sort ASC, g.created_at ASC",
    )
    .bind(tenant_id)
    .bind(me)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;

    let items = rows
        .iter()
        .map(group_row_to_json)
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_err)?;

    Ok(json!({ "items": items, "total": items.len() }))
}

pub async fn create_group_db(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    name: String,
    sort: i32,
) -> ImResult<Value> {
    let row = sqlx::query(
        "INSERT INTO communication.im_contact_groups (tenant_id, user_id, name, sort)
         VALUES ($1, $2, $3, $4)
         RETURNING id, name, sort, created_at, updated_at",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(&name)
    .bind(sort)
    .fetch_one(&mut *conn)
    .await
    .map_err(write_err)?;

    Ok(group_json(
        row.try_get("id").map_err(db_err)?,
        row.try_get("name").map_err(db_err)?,
        row.try_get("sort").map_err(db_err)?,
        row.try_get("created_at").map_err(db_err)?,
        row.try_get("updated_at").map_err(db_err)?,
        Vec::new(),
    ))
}

/// 部分更新：仅更新传入的 name/sort；两者皆 None 由 handler 拦截。重名 409。
pub async fn update_group_db(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    group_id: Uuid,
    name: Option<String>,
    sort: Option<i32>,
) -> ImResult<Option<Value>> {
    let row = match (name, sort) {
        (Some(name), Some(sort)) => sqlx::query(
            "UPDATE communication.im_contact_groups
             SET name = $4, sort = $5, updated_at = now()
             WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND deleted_at IS NULL
             RETURNING id, name, sort, created_at, updated_at",
        )
        .bind(group_id)
        .bind(tenant_id)
        .bind(me)
        .bind(name)
        .bind(sort)
        .fetch_optional(&mut *conn)
        .await
        .map_err(write_err)?,
        (Some(name), None) => sqlx::query(
            "UPDATE communication.im_contact_groups
             SET name = $4, updated_at = now()
             WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND deleted_at IS NULL
             RETURNING id, name, sort, created_at, updated_at",
        )
        .bind(group_id)
        .bind(tenant_id)
        .bind(me)
        .bind(name)
        .fetch_optional(&mut *conn)
        .await
        .map_err(write_err)?,
        (None, Some(sort)) => sqlx::query(
            "UPDATE communication.im_contact_groups
             SET sort = $4, updated_at = now()
             WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND deleted_at IS NULL
             RETURNING id, name, sort, created_at, updated_at",
        )
        .bind(group_id)
        .bind(tenant_id)
        .bind(me)
        .bind(sort)
        .fetch_optional(&mut *conn)
        .await
        .map_err(write_err)?,
        (None, None) => return Ok(None),
    };

    let Some(row) = row else {
        return Ok(None);
    };

    let id: Uuid = row.try_get("id").map_err(db_err)?;
    let member_ids = fetch_member_ids(conn, tenant_id, me, id).await?;
    Ok(Some(group_json(
        id,
        row.try_get("name").map_err(db_err)?,
        row.try_get("sort").map_err(db_err)?,
        row.try_get("created_at").map_err(db_err)?,
        row.try_get("updated_at").map_err(db_err)?,
        member_ids,
    )))
}

/// 删除分组：软删分组并物理清除其全部成员关联（不删 im_friends 好友关系）。
pub async fn delete_group_db(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    group_id: Uuid,
) -> ImResult<Value> {
    require_group(conn, tenant_id, me, group_id).await?;

    let deleted = sqlx::query(
        "UPDATE communication.im_contact_groups
         SET deleted_at = now(), updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND user_id = $3 AND deleted_at IS NULL",
    )
    .bind(group_id)
    .bind(tenant_id)
    .bind(me)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();

    if deleted == 0 {
        return Err((404, "分组不存在".to_string()));
    }

    let removed_members = sqlx::query(
        "DELETE FROM communication.im_contact_group_members
         WHERE tenant_id = $1 AND user_id = $2 AND group_id = $3",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(group_id)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();

    Ok(json!({
        "deleted": true,
        "group_id": group_id,
        "removed_members": removed_members,
    }))
}

// ============================ 成员管理 ============================

/// 批量加入成员：分组须属主；所有目标必须是当前用户的活跃好友（任一不满足整体 400 回滚）；
/// 已在组内的幂等跳过。返回实际新增与跳过的 ID。
pub async fn add_members_db(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    group_id: Uuid,
    friend_ids: Vec<Uuid>,
) -> ImResult<Value> {
    require_group(conn, tenant_id, me, group_id).await?;

    // 活跃好友集合（im_friends 中“我→对方”且未软删）。
    let friend_rows = sqlx::query(
        "SELECT friend_user_id FROM communication.im_friends
         WHERE tenant_id = $1 AND user_id = $2 AND deleted_at IS NULL
           AND friend_user_id = ANY($3)",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(&friend_ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;

    let friend_set: HashSet<Uuid> = friend_rows
        .iter()
        .filter_map(|r| r.try_get::<Uuid, _>("friend_user_id").ok())
        .collect();

    let invalid: Vec<Uuid> = friend_ids
        .iter()
        .copied()
        .filter(|id| !friend_set.contains(id))
        .collect();
    if !invalid.is_empty() {
        return Err((
            400,
            format!("以下用户不是你的好友，无法加入分组：{}", invalid.len()),
        ));
    }

    // 已在组内的成员（幂等跳过）。
    let existing_rows = sqlx::query(
        "SELECT friend_user_id FROM communication.im_contact_group_members
         WHERE tenant_id = $1 AND user_id = $2 AND group_id = $3
           AND friend_user_id = ANY($4)",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(group_id)
    .bind(&friend_ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db_err)?;

    let existing: HashSet<Uuid> = existing_rows
        .iter()
        .filter_map(|r| r.try_get::<Uuid, _>("friend_user_id").ok())
        .collect();

    let to_add: Vec<Uuid> = friend_ids
        .iter()
        .copied()
        .filter(|id| !existing.contains(id))
        .collect();
    let skipped: Vec<Uuid> = friend_ids
        .iter()
        .copied()
        .filter(|id| existing.contains(id))
        .collect();

    let added = if to_add.is_empty() {
        Vec::new()
    } else {
        let rows = sqlx::query(
            "INSERT INTO communication.im_contact_group_members
                (tenant_id, user_id, group_id, friend_user_id)
             SELECT $1, $2, $3, t
             FROM unnest($4::uuid[]) AS t
             ON CONFLICT (tenant_id, group_id, friend_user_id) DO NOTHING
             RETURNING friend_user_id",
        )
        .bind(tenant_id)
        .bind(me)
        .bind(group_id)
        .bind(&to_add)
        .fetch_all(&mut *conn)
        .await
        .map_err(db_err)?;

        rows.iter()
            .filter_map(|r| r.try_get::<Uuid, _>("friend_user_id").ok())
            .collect::<Vec<_>>()
    };

    Ok(json!({
        "group_id": group_id,
        "requested": friend_ids.len(),
        "added": added,
        "added_count": added.len(),
        "skipped": skipped,
    }))
}

/// 移除单个成员（物理删除关联行，不删好友关系）；成员本就不存在时幂等返回 removed=false。
pub async fn remove_member_db(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    me: Uuid,
    group_id: Uuid,
    friend_user_id: Uuid,
) -> ImResult<Value> {
    require_group(conn, tenant_id, me, group_id).await?;

    let affected = sqlx::query(
        "DELETE FROM communication.im_contact_group_members
         WHERE tenant_id = $1 AND user_id = $2 AND group_id = $3 AND friend_user_id = $4",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(group_id)
    .bind(friend_user_id)
    .execute(&mut *conn)
    .await
    .map_err(db_err)?
    .rows_affected();

    Ok(json!({
        "group_id": group_id,
        "friend_user_id": friend_user_id,
        "removed": affected > 0,
    }))
}

// ============================ Handlers ============================

fn tenant_or_400(ctx: &crate::im::ImCtx) -> Option<Response> {
    if ctx.tenant_id.is_nil() {
        Some(fail((400, "缺少租户上下文".to_string())))
    } else {
        None
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/im/contact-groups",
    tag = "im",
    responses(
        (status = 200, description = "我的好友分组列表（含成员 ID 与数量）", body = serde_json::Value),
        (status = 401, description = "未认证"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_groups(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(resp) = tenant_or_400(&ctx) {
        return resp;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match list_groups_db(conn, ctx.tenant_id, ctx.user_id).await {
        Ok(v) => ok(v, "获取好友分组成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/contact-groups",
    tag = "im",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建分组", body = serde_json::Value),
        (status = 400, description = "名称/排序非法或缺少租户"),
        (status = 409, description = "同属主分组名已存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn create_group(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<Value>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(resp) = tenant_or_400(&ctx) {
        return resp;
    }

    let name = match opt_str(&payload, "name") {
        Ok(Some(raw)) => match normalize_group_name(Some(raw)) {
            Ok(n) => n,
            Err(e) => return fail(e),
        },
        Ok(None) => return fail((400, "分组名称不能为空".to_string())),
        Err(e) => return fail(e),
    };
    let sort = match opt_i64(&payload, "sort") {
        Ok(raw) => match normalize_sort(raw) {
            Ok(Some(s)) => s,
            Ok(None) => 0,
            Err(e) => return fail(e),
        },
        Err(e) => return fail(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match create_group_db(conn, ctx.tenant_id, ctx.user_id, name, sort).await {
        Ok(v) => ok(v, "创建分组成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/contact-groups/{id}",
    tag = "im",
    params(("id" = Uuid, Path, description = "分组 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新分组（名称/排序）", body = serde_json::Value),
        (status = 400, description = "未提供可更新字段或字段非法"),
        (status = 404, description = "分组不存在"),
        (status = 409, description = "分组名冲突"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn update_group(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(resp) = tenant_or_400(&ctx) {
        return resp;
    }
    let group_id = match parse_uuid("分组 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };

    let name = match opt_str(&payload, "name") {
        Ok(Some(raw)) => match normalize_group_name(Some(raw)) {
            Ok(n) => Some(n),
            Err(e) => return fail(e),
        },
        Ok(None) => None,
        Err(e) => return fail(e),
    };
    let sort = match opt_i64(&payload, "sort") {
        Ok(raw) => match normalize_sort(raw) {
            Ok(s) => s,
            Err(e) => return fail(e),
        },
        Err(e) => return fail(e),
    };
    if name.is_none() && sort.is_none() {
        return fail((400, "至少提供 name 或 sort 之一".to_string()));
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match update_group_db(conn, ctx.tenant_id, ctx.user_id, group_id, name, sort).await {
        Ok(Some(v)) => ok(v, "更新分组成功"),
        Ok(None) => fail((404, "分组不存在".to_string())),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/contact-groups/{id}",
    tag = "im",
    params(("id" = Uuid, Path, description = "分组 ID")),
    responses(
        (status = 200, description = "删除分组（软删分组并清除成员关联）", body = serde_json::Value),
        (status = 404, description = "分组不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn delete_group(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(resp) = tenant_or_400(&ctx) {
        return resp;
    }
    let group_id = match parse_uuid("分组 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match delete_group_db(conn, ctx.tenant_id, ctx.user_id, group_id).await {
        Ok(v) => ok(v, "删除分组成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/contact-groups/{id}/members",
    tag = "im",
    params(("id" = Uuid, Path, description = "分组 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "批量加入成员（仅活跃好友；已在组内幂等跳过）", body = serde_json::Value),
        (status = 400, description = "成员列表非法或包含非好友"),
        (status = 404, description = "分组不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn add_group_members(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(resp) = tenant_or_400(&ctx) {
        return resp;
    }
    let group_id = match parse_uuid("分组 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let friend_ids = match parse_member_ids(&payload, ctx.user_id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match add_members_db(conn, ctx.tenant_id, ctx.user_id, group_id, friend_ids).await {
        Ok(v) => ok(v, "添加分组成员成功"),
        Err(e) => fail(e),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/im/contact-groups/{id}/members/{friend_user_id}",
    tag = "im",
    params(
        ("id" = Uuid, Path, description = "分组 ID"),
        ("friend_user_id" = Uuid, Path, description = "好友用户 ID"),
    ),
    responses(
        (status = 200, description = "移除成员（幂等；不删除好友关系）", body = serde_json::Value),
        (status = 404, description = "分组不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn remove_group_member(
    State(_db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, friend_user_id)): Path<(String, String)>,
) -> Response {
    let ctx = match im_ctx(&claims) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Some(resp) = tenant_or_400(&ctx) {
        return resp;
    }
    let group_id = match parse_uuid("分组 ID", &id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let friend_id = match parse_uuid("好友用户 ID", &friend_user_id) {
        Ok(v) => v,
        Err(e) => return fail(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return fail((500, "数据库事务上下文缺失".to_string()));
    };
    let conn: &mut PgConnection = &mut **txn;
    match remove_member_db(conn, ctx.tenant_id, ctx.user_id, group_id, friend_id).await {
        Ok(v) => ok(v, "移除分组成员成功"),
        Err(e) => fail(e),
    }
}

// ============================ 单元测试 ============================

#[cfg(test)]
mod tests {
    use super::*;

    fn me() -> Uuid {
        Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap()
    }

    #[test]
    fn name_normalize_and_length() {
        assert_eq!(
            normalize_group_name(Some("  同事  ")).unwrap(),
            "同事".to_string()
        );
        assert!(normalize_group_name(Some("   ")).is_err());
        assert!(normalize_group_name(None).is_err());

        let long = "组".repeat(51);
        assert_eq!(normalize_group_name(Some(&long)).unwrap_err().0, 400);
        let exact = "组".repeat(50);
        assert_eq!(
            normalize_group_name(Some(&exact)).unwrap().chars().count(),
            50
        );
    }

    #[test]
    fn sort_optional_i32() {
        assert_eq!(normalize_sort(None).unwrap(), None);
        assert_eq!(normalize_sort(Some(0)).unwrap(), Some(0));
        assert_eq!(normalize_sort(Some(999)).unwrap(), Some(999));
        assert!(normalize_sort(Some(i64::MAX)).is_err());
    }

    #[test]
    fn optional_fields_type_check() {
        let p = json!({"name": 123});
        assert!(opt_str(&p, "name").is_err());
        let p = json!({"sort": "x"});
        assert!(opt_i64(&p, "sort").is_err());
        let p = json!({"name": null, "sort": null});
        assert_eq!(opt_str(&p, "name").unwrap(), None);
        assert_eq!(opt_i64(&p, "sort").unwrap(), None);
    }

    #[test]
    fn member_ids_dedup_self_and_shape() {
        let a = "22222222-2222-4222-8222-222222222222";
        let b = "33333333-3333-4333-8333-333333333333";

        // 字符串数组 + 去重保序 + 兼容 user_ids。
        let p = json!({"user_ids": [a, a, b]});
        let ids = parse_member_ids(&p, me()).unwrap();
        assert_eq!(
            ids,
            vec![Uuid::parse_str(a).unwrap(), Uuid::parse_str(b).unwrap()]
        );

        // 对象数组（friend_user_id / id）。
        let p = json!({"members": [{"friend_user_id": a}, {"id": b}]});
        assert_eq!(parse_member_ids(&p, me()).unwrap().len(), 2);

        // 缺字段 / 空数组 / 非法 UUID / 加自己。
        assert!(parse_member_ids(&json!({}), me()).is_err());
        assert!(parse_member_ids(&json!({"friend_user_ids": []}), me()).is_err());
        assert!(parse_member_ids(&json!({"friend_user_ids": ["nope"]}), me()).is_err());
        let self_p = json!({"friend_user_ids": [me().to_string()]});
        assert_eq!(parse_member_ids(&self_p, me()).unwrap_err().0, 400);

        // 上限 100。
        let too_many = json!({"friend_user_ids": (0..101).map(|_| a).collect::<Vec<_>>()});
        assert!(parse_member_ids(&too_many, me()).is_err());
    }
}
