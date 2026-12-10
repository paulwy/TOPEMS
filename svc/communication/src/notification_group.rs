//! 通知中心「分组 / 话题」端点（2026-12-08）
//!
//! 背景：`apps/web/src/api/notification/group.ts` 的 19 个调用后端一直没有实现，
//! 页面点了就 404。本模块补齐 groups / members / topics / subscriptions 四组能力，
//! 表结构见 `database/migrations/20261208080000_notification_groups_topics.sql`。
//!
//! 路由挂载：`/notification/groups*`、`/notification/topics*`（api_prefix
//! `/api/communication` 之上，与既有 `/notification/push-config` 同级）。

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::notification::NotificationPriority;

fn fail(code: u16, msg: &str) -> Response {
    let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        Json(json!({ "success": false, "message": msg, "data": null, "code": code })),
    )
        .into_response()
}

fn ok(data: Value) -> Response {
    (
        StatusCode::OK,
        Json(json!({ "success": true, "message": "", "data": data, "code": 0 })),
    )
        .into_response()
}

fn tenant_uuid(claims: &Claims) -> Result<Uuid, Response> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .ok_or_else(|| fail(400, "缺少租户上下文"))
}

fn user_uuid(claims: &Claims) -> Result<Uuid, Response> {
    Uuid::parse_str(&claims.sub).map_err(|_| fail(400, "无效的用户ID"))
}

fn parse_id(raw: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| fail(400, "无效的 ID"))
}

// ============================== 请求体 ==============================

#[derive(Debug, Deserialize)]
pub struct GroupQuery {
    pub r#type: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateGroupBody {
    pub name: String,
    pub description: Option<String>,
    pub r#type: Option<String>,
    pub is_private: Option<bool>,
    pub member_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateGroupBody {
    pub name: Option<String>,
    pub description: Option<String>,
    pub is_private: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct MembersBody {
    pub user_ids: Vec<String>,
    #[serde(default)]
    pub user_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MemberRoleBody {
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct BroadcastBody {
    pub title: String,
    pub content: String,
    pub notification_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TopicQuery {
    pub group_id: Option<String>,
    pub event_type: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTopicBody {
    pub name: String,
    pub description: Option<String>,
    pub group_id: Option<String>,
    pub event_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTopicBody {
    pub name: Option<String>,
    pub description: Option<String>,
    pub group_id: Option<String>,
}

fn group_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "tenant_id": row.get::<Uuid, _>("tenant_id"),
        "name": row.get::<String, _>("name"),
        "description": row.get::<Option<String>, _>("description"),
        "type": row.get::<String, _>("group_type"),
        "member_count": row.get::<i32, _>("member_count"),
        "is_private": row.get::<bool, _>("is_private"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })
}

fn topic_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "tenant_id": row.get::<Uuid, _>("tenant_id"),
        "name": row.get::<String, _>("name"),
        "description": row.get::<Option<String>, _>("description"),
        "group_id": row.get::<Option<Uuid>, _>("group_id"),
        "event_type": row.get::<String, _>("event_type"),
        "subscriber_count": row.get::<i32, _>("subscriber_count"),
        "status": row.get::<String, _>("status"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })
}

const GROUP_COLUMNS: &str =
    "id, tenant_id, name, description, group_type, member_count, is_private, created_at, updated_at";
const TOPIC_COLUMNS: &str = "id, tenant_id, name, description, group_id, event_type, \
     subscriber_count, status, created_at, updated_at";

// ============================== 分组 ==============================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/groups",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_groups(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<GroupQuery>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let keyword = params.keyword.as_deref().map(|k| format!("%{k}%"));

    let rows = match sqlx::query(only_own_schema_query!("public", "SELECT id, tenant_id, name, description, group_type, member_count, is_private, created_at, updated_at FROM public.core_notification_groups WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR group_type = $2) AND ($3::text IS NULL OR name ILIKE $3) ORDER BY created_at DESC LIMIT $4 OFFSET $5"))
        .bind(tenant_id)
        .bind(params.r#type.as_deref())
        .bind(keyword.as_deref())
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("list_groups 查询失败: {}", e);
            return fail(500, "查询分组失败");
        }
    };
    let total: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_groups \
         WHERE tenant_id = $1 AND deleted_at IS NULL \
           AND ($2::text IS NULL OR group_type = $2) \
           AND ($3::text IS NULL OR name ILIKE $3)"
    ))
    .bind(tenant_id)
    .bind(params.r#type.as_deref())
    .bind(keyword.as_deref())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("分组列表统计查询失败: {}", e);
            return fail(500, "分组列表统计查询失败");
        }
    };

    ok(json!({
        "items": rows.iter().map(group_row).collect::<Vec<_>>(),
        "total": total,
        "page": page,
        "page_size": page_size,
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/groups",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "请求参数错误"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn create_group(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateGroupBody>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let name = body.name.trim();
    if name.is_empty() {
        return fail(400, "分组名称不能为空");
    }
    let group_type = body.r#type.as_deref().unwrap_or("custom");
    let mut member_ids = Vec::new();
    for raw in body.member_ids.clone().unwrap_or_default() {
        if let Ok(id) = Uuid::parse_str(&raw) {
            member_ids.push(id);
        }
    }

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };

    let row = match sqlx::query(only_own_schema_query!("public", "INSERT INTO public.core_notification_groups (tenant_id, name, description, group_type, is_private, member_count, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id, tenant_id, name, description, group_type, member_count, is_private, created_at, updated_at"))
        .bind(tenant_id)
        .bind(name)
        .bind(body.description.as_deref())
        .bind(group_type)
        .bind(body.is_private.unwrap_or(false))
        .bind(i32::try_from(member_ids.len()).unwrap_or(i32::MAX))
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("create_group 失败: {}", e);
            return fail(500, "创建分组失败");
        }
    };
    if !member_ids.is_empty() {
        let gid: Uuid = row.get("id");
        for uid in &member_ids {
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "public",
                "INSERT INTO public.core_notification_group_members (group_id, user_id, member_role) \
                 VALUES ($1, $2, 'member') ON CONFLICT (group_id, user_id) DO NOTHING"
            ))
            .bind(gid)
            .bind(*uid)
            .execute(&mut scope)
            .await
            {
                tracing::error!(error = %e, "批量添加分组成员失败");
                return fail(500, "批量添加分组成员失败");
            }
        }
    }
    ok(group_row(&row))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/groups/{id}",
    params(("id" = String, Path, description = "分组 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn get_group(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    match sqlx::query(only_own_schema_query!("public", "SELECT id, tenant_id, name, description, group_type, member_count, is_private, created_at, updated_at FROM public.core_notification_groups WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"))
        .bind(gid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(row)) => ok(group_row(&row)),
        Ok(None) => fail(404, "分组不存在"),
        Err(e) => {
            tracing::error!("get_group 失败: {}", e);
            fail(500, "查询分组失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/groups/{id}",
    params(("id" = String, Path, description = "分组 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn update_group(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateGroupBody>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    match sqlx::query(only_own_schema_query!("public", "UPDATE public.core_notification_groups SET name = COALESCE($3, name), description = COALESCE($4, description), is_private = COALESCE($5, is_private), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, name, description, group_type, member_count, is_private, created_at, updated_at"))
        .bind(gid)
        .bind(tenant_id)
        .bind(body.name.as_deref())
        .bind(body.description.as_deref())
        .bind(body.is_private)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(row)) => ok(group_row(&row)),
        Ok(None) => fail(404, "分组不存在"),
        Err(e) => {
            tracing::error!("update_group 失败: {}", e);
            fail(500, "更新分组失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/groups/{id}",
    params(("id" = String, Path, description = "分组 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn delete_group(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let res = sqlx::query(only_own_schema_query!(
        "public",
        "UPDATE public.core_notification_groups SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(gid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    match res {
        Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
        Ok(_) => fail(404, "分组不存在"),
        Err(e) => {
            tracing::error!("delete_group 失败: {}", e);
            fail(500, "删除分组失败")
        }
    }
}

// ============================== 分组成员 ==============================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/groups/{id}/members",
    params(("id" = String, Path, description = "分组 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_group_members(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let exists: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_groups \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(gid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("分组存在性检查查询失败: {}", e);
            return fail(500, "分组存在性检查查询失败");
        }
    };
    if exists == 0 {
        return fail(404, "分组不存在");
    }
    let rows = match sqlx::query(only_own_schema_query!(
        "public",
        "SELECT user_id, user_name, member_role, joined_at \
         FROM public.core_notification_group_members WHERE group_id = $1 \
         ORDER BY joined_at ASC"
    ))
    .bind(gid)
    .fetch_all(&mut scope)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("list_group_members 失败: {}", e);
            return fail(500, "查询成员失败");
        }
    };
    ok(Value::Array(
        rows.iter()
            .map(|row| {
                json!({
                    "user_id": row.get::<Uuid, _>("user_id"),
                    "user_name": row.get::<Option<String>, _>("user_name").unwrap_or_default(),
                    "role": row.get::<String, _>("member_role"),
                    "joined_at": row.get::<chrono::DateTime<chrono::Utc>, _>("joined_at"),
                })
            })
            .collect(),
    ))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/groups/{id}/members",
    params(("id" = String, Path, description = "分组 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn add_group_members(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<MembersBody>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let exists: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_groups \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(gid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "分组归属查询失败，按 0 降级");
        0
    });
    if exists == 0 {
        return fail(404, "分组不存在");
    }

    let mut added = 0i64;
    for raw in &body.user_ids {
        let Ok(uid) = Uuid::parse_str(raw.trim()) else {
            continue;
        };
        let res = sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_group_members (group_id, user_id, user_name, member_role) \
             VALUES ($1, $2, $3, 'member') ON CONFLICT (group_id, user_id) DO NOTHING"
        ))
        .bind(gid)
        .bind(uid)
        .bind(body.user_name.as_deref())
        .execute(&mut scope)
        .await;
        if let Ok(r) = res {
            added += i64::try_from(r.rows_affected()).unwrap_or(i64::MAX);
        }
    }
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "public",
        "UPDATE public.core_notification_groups SET member_count = ( \
             SELECT COUNT(*)::int FROM public.core_notification_group_members WHERE group_id = $1 \
         ), updated_at = now() WHERE id = $1"
    ))
    .bind(gid)
    .execute(&mut scope)
    .await
    {
        tracing::error!(error = %e, "更新分组成员数失败");
        return fail(500, "更新分组成员数失败");
    }
    ok(json!({ "added_count": added }))
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/groups/{id}/members/{user_id}",
    params(("id" = String, Path, description = "分组 ID"), ("user_id" = String, Path, description = "用户 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn remove_group_member(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, user_id)): Path<(String, String)>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let uid = match parse_id(&user_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let owned: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_groups \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(gid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "分组归属查询失败，按 0 降级");
        0
    });
    if owned == 0 {
        return fail(404, "分组不存在");
    }
    let res = sqlx::query(only_own_schema_query!(
        "public",
        "DELETE FROM public.core_notification_group_members WHERE group_id = $1 AND user_id = $2"
    ))
    .bind(gid)
    .bind(uid)
    .execute(&mut scope)
    .await;
    let deleted = matches!(res, Ok(r) if r.rows_affected() > 0);
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "public",
        "UPDATE public.core_notification_groups SET member_count = ( \
             SELECT COUNT(*)::int FROM public.core_notification_group_members WHERE group_id = $1 \
         ), updated_at = now() WHERE id = $1"
    ))
    .bind(gid)
    .execute(&mut scope)
    .await
    {
        tracing::error!(error = %e, "更新分组成员数失败");
        return fail(500, "更新分组成员数失败");
    }
    ok(json!({ "deleted": deleted }))
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/groups/{id}/members/{user_id}",
    params(("id" = String, Path, description = "分组 ID"), ("user_id" = String, Path, description = "用户 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "请求参数错误"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn set_group_member_role(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, user_id)): Path<(String, String)>,
    Json(body): Json<MemberRoleBody>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let uid = match parse_id(&user_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let role = match body.role.as_str() {
        "owner" | "admin" | "member" => body.role.as_str(),
        _ => return fail(400, "无效的角色"),
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let owned: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_groups \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(gid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "分组归属查询失败，按 0 降级");
        0
    });
    if owned == 0 {
        return fail(404, "分组不存在");
    }
    match sqlx::query(only_own_schema_query!(
        "public",
        "UPDATE public.core_notification_group_members SET member_role = $3 \
         WHERE group_id = $1 AND user_id = $2 RETURNING user_id, user_name, member_role, joined_at"
    ))
    .bind(gid)
    .bind(uid)
    .bind(role)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => ok(json!({
            "user_id": row.get::<Uuid, _>("user_id"),
            "user_name": row.get::<Option<String>, _>("user_name").unwrap_or_default(),
            "role": row.get::<String, _>("member_role"),
            "joined_at": row.get::<chrono::DateTime<chrono::Utc>, _>("joined_at"),
        })),
        Ok(None) => fail(404, "成员不存在"),
        Err(e) => {
            tracing::error!("set_group_member_role 失败: {}", e);
            fail(500, "更新成员角色失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/groups/{id}/broadcast",
    params(("id" = String, Path, description = "分组 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "请求参数错误"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn broadcast_to_group(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<BroadcastBody>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let title = body.title.trim();
    if title.is_empty() {
        return fail(400, "标题不能为空");
    }
    let priority = NotificationPriority::Normal.as_i32();
    let notification_type = body
        .notification_type
        .as_deref()
        .unwrap_or("group_broadcast");

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let owned: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_groups \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(gid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "分组归属查询失败，按 0 降级");
        0
    });
    if owned == 0 {
        return fail(404, "分组不存在");
    }
    let res = sqlx::query(only_own_schema_query!(
        "public",
        "INSERT INTO public.core_notifications \
         (user_id, title, content, notification_type, is_read, priority, data, tenant_id) \
         SELECT m.user_id, $2, $3, $4, FALSE, $5, NULL, $1 \
         FROM public.core_notification_group_members m WHERE m.group_id = $6"
    ))
    .bind(tenant_id)
    .bind(title)
    .bind(body.content.as_str())
    .bind(notification_type)
    .bind(priority)
    .bind(gid)
    .execute(&mut scope)
    .await;
    match res {
        Ok(r) => ok(json!({ "sent_count": i64::try_from(r.rows_affected()).unwrap_or(i64::MAX) })),
        Err(e) => {
            tracing::error!("broadcast_to_group 失败: {}", e);
            fail(500, "群发失败")
        }
    }
}

// ============================== 话题 ==============================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/topics",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_topics(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<TopicQuery>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let group_id = match params.group_id.as_deref().map(parse_id) {
        Some(Err(e)) => return e,
        Some(Ok(v)) => Some(v),
        None => None,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let rows = match sqlx::query(only_own_schema_query!("public", "SELECT id, tenant_id, name, description, group_id, event_type, subscriber_count, status, created_at, updated_at FROM public.core_notification_topics WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR group_id = $2) AND ($3::text IS NULL OR event_type = $3) AND ($4::text IS NULL OR status = $4) ORDER BY created_at DESC LIMIT $5 OFFSET $6"))
        .bind(tenant_id)
        .bind(group_id)
        .bind(params.event_type.as_deref())
        .bind(params.status.as_deref())
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("list_topics 失败: {}", e);
            return fail(500, "查询话题失败");
        }
    };
    let total: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_topics \
         WHERE tenant_id = $1 AND deleted_at IS NULL \
           AND ($2::uuid IS NULL OR group_id = $2) \
           AND ($3::text IS NULL OR event_type = $3) \
           AND ($4::text IS NULL OR status = $4)"
    ))
    .bind(tenant_id)
    .bind(group_id)
    .bind(params.event_type.as_deref())
    .bind(params.status.as_deref())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("话题列表统计查询失败: {}", e);
            return fail(500, "话题列表统计查询失败");
        }
    };
    ok(json!({
        "items": rows.iter().map(topic_row).collect::<Vec<_>>(),
        "total": total,
        "page": page,
        "page_size": page_size,
    }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/topics/{id}",
    params(("id" = String, Path, description = "话题 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn get_topic(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    match sqlx::query(only_own_schema_query!("public", "SELECT id, tenant_id, name, description, group_id, event_type, subscriber_count, status, created_at, updated_at FROM public.core_notification_topics WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"))
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(row)) => ok(topic_row(&row)),
        Ok(None) => fail(404, "话题不存在"),
        Err(e) => {
            tracing::error!("get_topic 失败: {}", e);
            fail(500, "查询话题失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/topics",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "请求参数错误"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn create_topic(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateTopicBody>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let name = body.name.trim();
    if name.is_empty() {
        return fail(400, "话题名称不能为空");
    }
    let group_id = match body.group_id.as_deref().map(parse_id) {
        Some(Err(e)) => return e,
        Some(Ok(v)) => Some(v),
        None => None,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    match sqlx::query(only_own_schema_query!("public", "INSERT INTO public.core_notification_topics (tenant_id, name, description, group_id, event_type) VALUES ($1, $2, $3, $4, $5) RETURNING id, tenant_id, name, description, group_id, event_type, subscriber_count, status, created_at, updated_at"))
        .bind(tenant_id)
        .bind(name)
        .bind(body.description.as_deref())
        .bind(group_id)
        .bind(body.event_type.as_deref().unwrap_or("custom"))
        .fetch_one(&mut scope)
        .await
    {
        Ok(row) => ok(topic_row(&row)),
        Err(e) => {
            tracing::error!("create_topic 失败: {}", e);
            fail(500, "创建话题失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/topics/{id}",
    params(("id" = String, Path, description = "话题 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn update_topic(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateTopicBody>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let group_id = match body.group_id.as_deref().map(parse_id) {
        Some(Err(e)) => return e,
        Some(Ok(v)) => Some(v),
        None => None,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    match sqlx::query(only_own_schema_query!("public", "UPDATE public.core_notification_topics SET name = COALESCE($3, name), description = COALESCE($4, description), group_id = COALESCE($5, group_id), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, name, description, group_id, event_type, subscriber_count, status, created_at, updated_at"))
        .bind(tid)
        .bind(tenant_id)
        .bind(body.name.as_deref())
        .bind(body.description.as_deref())
        .bind(group_id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(row)) => ok(topic_row(&row)),
        Ok(None) => fail(404, "话题不存在"),
        Err(e) => {
            tracing::error!("update_topic 失败: {}", e);
            fail(500, "更新话题失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/topics/{id}",
    params(("id" = String, Path, description = "话题 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn delete_topic(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let res = sqlx::query(only_own_schema_query!(
        "public",
        "UPDATE public.core_notification_topics SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(tid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    match res {
        Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
        Ok(_) => fail(404, "话题不存在"),
        Err(e) => {
            tracing::error!("delete_topic 失败: {}", e);
            fail(500, "删除话题失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/topics/{id}/subscribe",
    params(("id" = String, Path, description = "话题 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn subscribe_topic(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let exists: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_topics WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(tid)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("话题存在性检查查询失败: {}", e);
            return fail(500, "话题存在性检查查询失败");
        }
    };
    if exists == 0 {
        return fail(404, "话题不存在");
    }
    let res = sqlx::query(only_own_schema_query!(
        "public",
        "INSERT INTO public.core_notification_topic_subscriptions (topic_id, user_id) \
         VALUES ($1, $2) ON CONFLICT (topic_id, user_id) DO NOTHING"
    ))
    .bind(tid)
    .bind(user_id)
    .execute(&mut scope)
    .await;
    if let Err(e) = res {
        tracing::error!("subscribe_topic 失败: {}", e);
        return fail(500, "订阅失败");
    }
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "public",
        "UPDATE public.core_notification_topics SET subscriber_count = ( \
             SELECT COUNT(*)::int FROM public.core_notification_topic_subscriptions WHERE topic_id = $1 \
         ), updated_at = now() WHERE id = $1"
    ))
    .bind(tid)
    .execute(&mut scope)
    .await
    {
        tracing::error!(error = %e, "更新话题订阅数失败");
        return fail(500, "更新话题订阅数失败");
    }
    ok(json!({ "subscribed": true }))
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/topics/{id}/subscribe",
    params(("id" = String, Path, description = "话题 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn unsubscribe_topic(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "public",
        "DELETE FROM public.core_notification_topic_subscriptions WHERE topic_id = $1 AND user_id = $2"
    ))
    .bind(tid)
    .bind(user_id)
    .execute(&mut scope)
    .await
    {
        tracing::error!(error = %e, "取消话题订阅失败");
        return fail(500, "取消话题订阅失败");
    }
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "public",
        "UPDATE public.core_notification_topics SET subscriber_count = ( \
             SELECT COUNT(*)::int FROM public.core_notification_topic_subscriptions WHERE topic_id = $1 \
         ), updated_at = now() WHERE id = $1"
    ))
    .bind(tid)
    .execute(&mut scope)
    .await
    {
        tracing::error!(error = %e, "更新话题订阅数失败");
        return fail(500, "更新话题订阅数失败");
    }
    ok(json!({ "unsubscribed": true }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/my-topics",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_my_topics(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    match sqlx::query(only_own_schema_query!("public", "SELECT t.id, t.tenant_id, t.name, t.description, t.group_id, t.event_type, t.subscriber_count, t.status, t.created_at, t.updated_at FROM public.core_notification_topics t JOIN public.core_notification_topic_subscriptions s ON s.topic_id = t.id WHERE s.user_id = $1 AND t.deleted_at IS NULL ORDER BY t.created_at DESC"))
        .bind(user_id)
        .fetch_all(&mut scope)
        .await
    {
        Ok(rows) => ok(Value::Array(rows.iter().map(topic_row).collect())),
        Err(e) => {
            tracing::error!("list_my_topics 失败: {}", e);
            fail(500, "查询我的话题失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/groups/{id}/topics",
    params(("id" = String, Path, description = "分组 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_group_topics(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let gid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return fail(500, "数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(_) => return fail(500, "数据库事务不可用"),
    };
    let owned: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "public",
        "SELECT COUNT(*) FROM public.core_notification_groups \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(gid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "分组归属查询失败，按 0 降级");
        0
    });
    if owned == 0 {
        return fail(404, "分组不存在");
    }
    match sqlx::query(only_own_schema_query!("public", "SELECT id, tenant_id, name, description, group_id, event_type, subscriber_count, status, created_at, updated_at FROM public.core_notification_topics WHERE group_id = $1 AND tenant_id = $2 AND deleted_at IS NULL ORDER BY created_at DESC"))
        .bind(gid)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
    {
        Ok(rows) => ok(Value::Array(rows.iter().map(topic_row).collect())),
        Err(e) => {
            tracing::error!("list_group_topics 失败: {}", e);
            fail(500, "查询分组的主题失败")
        }
    }
}
