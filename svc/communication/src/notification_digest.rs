//! 通知中心「摘要（digest）/ 定时发送（scheduled）」端点（2026-12-08）
//!
//! 对应前端 `apps/web/src/api/notification/digest.ts` 的 18 个调用，此前后端没有实现。
//! 表结构见 `database/migrations/20261208090000_notification_digest_scheduled.sql`。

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

/// 统一的「取租户上下文 + RLS 事务作用域」样板，避免 18 个 handler 各写 12 行。
macro_rules! scoped {
    ($db:ident, $txn:ident, $claims:ident, |$tid:ident, $scope:ident| $body:block) => {{
        let $tid = match tenant_uuid(&$claims) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let mut guard = $txn.lock().await;
        let Some(txn) = guard.as_mut() else {
            return fail(500, "数据库事务不可用");
        };
        let mut $scope = match $db.scope_with(txn).await {
            Ok(s) => s,
            Err(_) => return fail(500, "数据库事务不可用"),
        };
        $body
    }};
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub enabled: Option<bool>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateDigestBody {
    pub name: String,
    pub description: Option<String>,
    pub scheduled_at: Option<String>,
    pub channels: Option<Vec<String>>,
    pub event_types: Option<Vec<String>>,
    pub group_ids: Option<Vec<String>>,
    pub include_read: Option<bool>,
    pub max_items: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDigestBody {
    pub name: Option<String>,
    pub description: Option<String>,
    pub scheduled_at: Option<String>,
    pub channels: Option<Vec<String>>,
    pub event_types: Option<Vec<String>>,
    pub group_ids: Option<Vec<String>>,
    pub include_read: Option<bool>,
    pub max_items: Option<i32>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateScheduledBody {
    pub title: String,
    pub content: Option<String>,
    pub notification_type: Option<String>,
    pub scheduled_at: String,
    pub recipients: Option<Vec<String>>,
    pub channels: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateScheduledBody {
    pub title: Option<String>,
    pub content: Option<String>,
    pub notification_type: Option<String>,
    pub scheduled_at: Option<String>,
    pub recipients: Option<Vec<String>>,
    pub channels: Option<Vec<String>>,
}

fn uuids_from(raws: &[String]) -> Vec<Uuid> {
    raws.iter()
        .filter_map(|r| Uuid::parse_str(r.trim()).ok())
        .collect()
}

fn digest_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "tenant_id": row.get::<Uuid, _>("tenant_id"),
        "name": row.get::<String, _>("name"),
        "description": row.get::<Option<String>, _>("description"),
        "scheduled_at": row.get::<chrono::DateTime<chrono::Utc>, _>("scheduled_at"),
        "channels": row.get::<Vec<String>, _>("channels"),
        "event_types": row.get::<Vec<String>, _>("event_types"),
        "group_ids": row.get::<Vec<Uuid>, _>("group_ids"),
        "include_read": row.get::<bool, _>("include_read"),
        "max_items": row.get::<i32, _>("max_items"),
        "enabled": row.get::<bool, _>("enabled"),
        "last_sent_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_sent_at"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })
}

fn scheduled_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "tenant_id": row.get::<Uuid, _>("tenant_id"),
        "title": row.get::<String, _>("title"),
        "content": row.get::<String, _>("content"),
        "notification_type": row.get::<String, _>("notification_type"),
        "scheduled_at": row.get::<chrono::DateTime<chrono::Utc>, _>("scheduled_at"),
        "recipients": row.get::<Vec<Uuid>, _>("recipients"),
        "channels": row.get::<Vec<String>, _>("channels"),
        "status": row.get::<String, _>("status"),
        "sent_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("sent_at"),
        "error_message": row.get::<Option<String>, _>("error_message"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
    })
}

// ============================== digests ==============================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/digests",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_digests(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListQuery>,
) -> Response {
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1) * page_size;
        let rows = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, tenant_id, name, description, scheduled_at, channels, event_types, group_ids, include_read, max_items, enabled, last_sent_at, created_at, updated_at FROM public.core_notification_digests WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::boolean IS NULL OR enabled = $2) ORDER BY created_at DESC LIMIT $3 OFFSET $4"
        ))
        .bind(tenant_id)
        .bind(params.enabled)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("list_digests 失败: {}", e);
                return fail(500, "查询摘要失败");
            }
        };
        let total: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_digests WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::boolean IS NULL OR enabled = $2)"
        ))
        .bind(tenant_id)
        .bind(params.enabled)
        .fetch_one(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("摘要列表统计查询失败: {}", e);
            return fail(500, "摘要列表统计查询失败");
        }
    };
        ok(json!({
            "items": rows.iter().map(digest_row).collect::<Vec<_>>(),
            "total": total,
            "page": page,
            "page_size": page_size,
        }))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/digests/summary",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn summary_digests(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let total: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_digests WHERE tenant_id = $1 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "摘要总数统计失败，按 0 降级");
            0
        });
        let active: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_digests WHERE tenant_id = $1 AND deleted_at IS NULL AND enabled = TRUE"
        ))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "摘要启用数统计失败，按 0 降级");
            0
        });
        let sent: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_digest_history h JOIN public.core_notification_digests d ON d.id = h.digest_id WHERE d.tenant_id = $1"
        ))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "摘要发送数统计失败，按 0 降级");
            0
        });
        ok(json!({ "total": total, "active": active, "sent_total": sent }))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/digests",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "请求参数错误"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn create_digest(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateDigestBody>,
) -> Response {
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let name = body.name.trim();
        if name.is_empty() {
            return fail(400, "名称不能为空");
        }
        let scheduled_at = body
            .scheduled_at
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(chrono::Utc::now);
        let group_ids = uuids_from(body.group_ids.as_deref().unwrap_or(&[]));
        let user_id = Uuid::parse_str(&claims.sub).ok();
        match sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_digests (tenant_id, name, description, scheduled_at, channels, event_types, group_ids, include_read, max_items, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id, tenant_id, name, description, scheduled_at, channels, event_types, group_ids, include_read, max_items, enabled, last_sent_at, created_at, updated_at"
        ))
        .bind(tenant_id)
        .bind(name)
        .bind(body.description.as_deref())
        .bind(scheduled_at)
        .bind(body.channels.as_deref().unwrap_or(&[]).to_vec())
        .bind(body.event_types.as_deref().unwrap_or(&[]).to_vec())
        .bind(group_ids)
        .bind(body.include_read.unwrap_or(false))
        .bind(body.max_items.unwrap_or(50))
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(digest_row(&row)),
            Err(e) => {
                tracing::error!("create_digest 失败: {}", e);
                fail(500, "创建摘要失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/digests/{id}",
    params(("id" = String, Path, description = "摘要 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn get_digest(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let did = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, tenant_id, name, description, scheduled_at, channels, event_types, group_ids, include_read, max_items, enabled, last_sent_at, created_at, updated_at FROM public.core_notification_digests WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(did)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(digest_row(&row)),
            Ok(None) => fail(404, "摘要不存在"),
            Err(e) => {
                tracing::error!("get_digest 失败: {}", e);
                fail(500, "查询摘要失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/digests/{id}",
    params(("id" = String, Path, description = "摘要 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn update_digest(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateDigestBody>,
) -> Response {
    let did = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let scheduled_at = body
            .scheduled_at
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&chrono::Utc));
        let group_ids = body.group_ids.as_deref().map(uuids_from);
        match sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_digests SET name = COALESCE($3, name), description = COALESCE($4, description), scheduled_at = COALESCE($5, scheduled_at), channels = COALESCE($6, channels), event_types = COALESCE($7, event_types), group_ids = COALESCE($8, group_ids), include_read = COALESCE($9, include_read), max_items = COALESCE($10, max_items), enabled = COALESCE($11, enabled), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, name, description, scheduled_at, channels, event_types, group_ids, include_read, max_items, enabled, last_sent_at, created_at, updated_at"
        ))
        .bind(did)
        .bind(tenant_id)
        .bind(body.name.as_deref())
        .bind(body.description.as_deref())
        .bind(scheduled_at)
        .bind(body.channels)
        .bind(body.event_types)
        .bind(group_ids)
        .bind(body.include_read)
        .bind(body.max_items)
        .bind(body.enabled)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(digest_row(&row)),
            Ok(None) => fail(404, "摘要不存在"),
            Err(e) => {
                tracing::error!("update_digest 失败: {}", e);
                fail(500, "更新摘要失败")
            }
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/digests/{id}",
    params(("id" = String, Path, description = "摘要 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn delete_digest(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let did = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let res = sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_digests SET deleted_at = now(), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(did)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
            Ok(_) => fail(404, "摘要不存在"),
            Err(e) => {
                tracing::error!("delete_digest 失败: {}", e);
                fail(500, "删除摘要失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/digests/{id}/history",
    params(("id" = String, Path, description = "摘要 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn digest_history(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let did = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let owned: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_digests WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(did)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "摘要归属查询失败，按 0 降级");
            0
        });
        if owned == 0 {
            return fail(404, "摘要不存在");
        }
        match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, digest_id, sent_at, item_count, recipient_count, status, error_message FROM public.core_notification_digest_history WHERE digest_id = $1 ORDER BY sent_at DESC LIMIT 100"
        ))
        .bind(did)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                let items: Vec<Value> = rows
                    .iter()
                    .map(|row| {
                        json!({
                            "id": row.get::<Uuid, _>("id"),
                            "digest_id": row.get::<Uuid, _>("digest_id"),
                            "sent_at": row.get::<chrono::DateTime<chrono::Utc>, _>("sent_at"),
                            "item_count": row.get::<i32, _>("item_count"),
                            "recipient_count": row.get::<i32, _>("recipient_count"),
                            "status": row.get::<String, _>("status"),
                            "error_message": row.get::<Option<String>, _>("error_message"),
                        })
                    })
                    .collect();
                ok(Value::Array(items))
            }
            Err(e) => {
                tracing::error!("digest_history 失败: {}", e);
                fail(500, "查询摘要历史失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/digests/{id}/send",
    params(("id" = String, Path, description = "摘要 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn send_digest(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let did = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let row = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, name, max_items, group_ids FROM public.core_notification_digests WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(did)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "摘要不存在"),
            Err(e) => {
                tracing::error!("send_digest 查询失败: {}", e);
                return fail(500, "查询摘要失败");
            }
        };
        let name: String = row.get("name");
        let max_items: i32 = row.get("max_items");
        let group_ids: Vec<Uuid> = row.get("group_ids");
        let title = format!("摘要：{name}");
        let priority = NotificationPriority::Normal.as_i32();
        let recipient_rows = if group_ids.is_empty() {
            sqlx::query(only_own_schema_query!(
                "public",
                "SELECT user_id FROM public.core_tenant_users WHERE tenant_id = $1 AND deleted_at IS NULL LIMIT $2"
            ))
            .bind(tenant_id)
            .bind(i64::try_from(max_items).unwrap_or(i64::MAX))
            .fetch_all(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "摘要收件人（租户用户）查询失败，返回空列表");
                Vec::<sqlx::postgres::PgRow>::new()
            })
        } else {
            sqlx::query(only_own_schema_query!(
                "public",
                "SELECT m.user_id FROM public.core_notification_group_members m WHERE m.group_id = ANY($1) LIMIT $2"
            ))
            .bind(&group_ids)
            .bind(i64::try_from(max_items).unwrap_or(i64::MAX))
            .fetch_all(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "摘要收件人（分组成员）查询失败，返回空列表");
                Vec::<sqlx::postgres::PgRow>::new()
            })
        };
        let recipients: Vec<Uuid> = recipient_rows.iter().map(|r| r.get("user_id")).collect();
        let mut inserted = 0i64;
        for uid in &recipients {
            let r = sqlx::query(only_own_schema_query!(
                "public",
                "INSERT INTO public.core_notifications (user_id, title, content, notification_type, is_read, priority, data, tenant_id) VALUES ($1, $2, $3, 'digest', FALSE, $4, NULL, $5)"
            ))
            .bind(uid)
            .bind(&title)
            .bind(format!("共 {} 条待读通知", max_items))
            .bind(priority)
            .bind(tenant_id)
            .execute(&mut scope)
            .await;
            match r {
                Ok(r) => inserted += i64::try_from(r.rows_affected()).unwrap_or(i64::MAX),
                Err(e) => {
                    tracing::error!(error = %e, "单条通知写入失败（继续其余收件人）");
                }
            }
        }
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_digest_history (digest_id, item_count, recipient_count, status) VALUES ($1, $2, $3, 'sent')"
        ))
        .bind(did)
        .bind(max_items)
        .bind(i32::try_from(recipients.len()).unwrap_or(i32::MAX))
        .execute(&mut scope)
        .await
        {
            tracing::error!(error = %e, "写入摘要发送历史失败");
            return fail(500, "写入摘要发送历史失败");
        }
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_digests SET last_sent_at = now(), updated_at = now() WHERE id = $1"
        ))
        .bind(did)
        .execute(&mut scope)
        .await
        {
            tracing::error!(error = %e, "更新摘要最近发送时间失败");
            return fail(500, "更新摘要最近发送时间失败");
        }
        ok(json!({ "sent_count": inserted }))
    })
}

// ============================== scheduled ==============================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/scheduled",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn list_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListQuery>,
) -> Response {
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1) * page_size;
        let rows = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, tenant_id, title, content, notification_type, scheduled_at, recipients, channels, status, sent_at, error_message, created_at FROM public.core_notification_scheduled WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR status = $2) ORDER BY scheduled_at ASC LIMIT $3 OFFSET $4"
        ))
        .bind(tenant_id)
        .bind(params.status.as_deref())
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("list_scheduled 失败: {}", e);
                return fail(500, "查询定时通知失败");
            }
        };
        let total: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_scheduled WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR status = $2)"
        ))
        .bind(tenant_id)
        .bind(params.status.as_deref())
        .fetch_one(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("定时通知列表统计查询失败: {}", e);
            return fail(500, "定时通知列表统计查询失败");
        }
    };
        ok(json!({
            "items": rows.iter().map(scheduled_row).collect::<Vec<_>>(),
            "total": total,
            "page": page,
            "page_size": page_size,
        }))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/my-scheduled",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn my_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, tenant_id, title, content, notification_type, scheduled_at, recipients, channels, status, sent_at, error_message, created_at FROM public.core_notification_scheduled WHERE tenant_id = $1 AND deleted_at IS NULL AND $2 = ANY(recipients) ORDER BY scheduled_at ASC LIMIT 100"
        ))
        .bind(tenant_id)
        .bind(user_id)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => ok(Value::Array(rows.iter().map(scheduled_row).collect())),
            Err(e) => {
                tracing::error!("my_scheduled 失败: {}", e);
                fail(500, "查询我的定时通知失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/scheduled",
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "请求参数错误"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn create_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateScheduledBody>,
) -> Response {
    let title = body.title.trim().to_string();
    if title.is_empty() {
        return fail(400, "标题不能为空");
    }
    let scheduled_at = match chrono::DateTime::parse_from_rfc3339(&body.scheduled_at) {
        Ok(d) => d.with_timezone(&chrono::Utc),
        Err(_) => return fail(400, "scheduled_at 格式不正确"),
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let recipients = uuids_from(body.recipients.as_deref().unwrap_or(&[]));
        let user_id = Uuid::parse_str(&claims.sub).ok();
        match sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_scheduled (tenant_id, title, content, notification_type, scheduled_at, recipients, channels, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id, tenant_id, title, content, notification_type, scheduled_at, recipients, channels, status, sent_at, error_message, created_at"
        ))
        .bind(tenant_id)
        .bind(&title)
        .bind(body.content.as_deref().unwrap_or(""))
        .bind(body.notification_type.as_deref().unwrap_or("scheduled"))
        .bind(scheduled_at)
        .bind(recipients)
        .bind(body.channels.as_deref().unwrap_or(&[]).to_vec())
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(scheduled_row(&row)),
            Err(e) => {
                tracing::error!("create_scheduled 失败: {}", e);
                fail(500, "创建定时通知失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/scheduled/{id}",
    params(("id" = String, Path, description = "定时通知 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn get_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let sid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, tenant_id, title, content, notification_type, scheduled_at, recipients, channels, status, sent_at, error_message, created_at FROM public.core_notification_scheduled WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(sid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(scheduled_row(&row)),
            Ok(None) => fail(404, "定时通知不存在"),
            Err(e) => {
                tracing::error!("get_scheduled 失败: {}", e);
                fail(500, "查询定时通知失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/scheduled/{id}",
    params(("id" = String, Path, description = "定时通知 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "请求参数错误"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn update_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateScheduledBody>,
) -> Response {
    let sid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let scheduled_at = match body.scheduled_at.as_deref() {
        Some(s) => match chrono::DateTime::parse_from_rfc3339(s) {
            Ok(d) => Some(d.with_timezone(&chrono::Utc)),
            Err(_) => return fail(400, "scheduled_at 格式不正确"),
        },
        None => None,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let recipients = body.recipients.as_deref().map(uuids_from);
        match sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_scheduled SET title = COALESCE($3, title), content = COALESCE($4, content), notification_type = COALESCE($5, notification_type), scheduled_at = COALESCE($6, scheduled_at), recipients = COALESCE($7, recipients), channels = COALESCE($8, channels), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, title, content, notification_type, scheduled_at, recipients, channels, status, sent_at, error_message, created_at"
        ))
        .bind(sid)
        .bind(tenant_id)
        .bind(body.title.as_deref())
        .bind(body.content.as_deref())
        .bind(body.notification_type.as_deref())
        .bind(scheduled_at)
        .bind(recipients)
        .bind(body.channels)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(scheduled_row(&row)),
            Ok(None) => fail(404, "定时通知不存在"),
            Err(e) => {
                tracing::error!("update_scheduled 失败: {}", e);
                fail(500, "更新定时通知失败")
            }
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/scheduled/{id}",
    params(("id" = String, Path, description = "定时通知 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn delete_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let sid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let res = sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_scheduled SET deleted_at = now(), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(sid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
            Ok(_) => fail(404, "定时通知不存在"),
            Err(e) => {
                tracing::error!("delete_scheduled 失败: {}", e);
                fail(500, "删除定时通知失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/scheduled/{id}/cancel",
    params(("id" = String, Path, description = "定时通知 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 409, description = "状态冲突"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn cancel_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let sid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let res = sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_scheduled SET status = 'cancelled', updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND status = 'pending'"
        ))
        .bind(sid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => ok(json!({ "cancelled": true })),
            Ok(_) => fail(409, "只有待发送的通知可以取消"),
            Err(e) => {
                tracing::error!("cancel_scheduled 失败: {}", e);
                fail(500, "取消失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/scheduled/{id}/send",
    params(("id" = String, Path, description = "定时通知 ID")),
    tag = "notification",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "资源不存在"),
        (status = 409, description = "状态冲突"),
        (status = 500, description = "服务内部错误"),
    )
)]
pub async fn send_scheduled(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let sid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let row = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT title, content, notification_type, recipients, status FROM public.core_notification_scheduled WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(sid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "定时通知不存在"),
            Err(e) => {
                tracing::error!("send_scheduled 查询失败: {}", e);
                return fail(500, "查询定时通知失败");
            }
        };
        let status: String = row.get("status");
        if status == "sent" || status == "cancelled" {
            return fail(409, "该通知已发送或已取消");
        }
        let title: String = row.get("title");
        let content: String = row.get("content");
        let notification_type: String = row.get("notification_type");
        let recipients: Vec<Uuid> = row.get("recipients");
        let priority = NotificationPriority::Normal.as_i32();
        let mut sent = 0i64;
        for uid in &recipients {
            let r = sqlx::query(only_own_schema_query!(
                "public",
                "INSERT INTO public.core_notifications (user_id, title, content, notification_type, is_read, priority, data, tenant_id) VALUES ($1, $2, $3, $4, FALSE, $5, NULL, $6)"
            ))
            .bind(uid)
            .bind(&title)
            .bind(&content)
            .bind(&notification_type)
            .bind(priority)
            .bind(tenant_id)
            .execute(&mut scope)
            .await;
            match r {
                Ok(r) => sent += i64::try_from(r.rows_affected()).unwrap_or(i64::MAX),
                Err(e) => {
                    tracing::error!(error = %e, "单条通知写入失败（继续其余收件人）");
                }
            }
        }
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_scheduled SET status = 'sent', sent_at = now(), updated_at = now() WHERE id = $1"
        ))
        .bind(sid)
        .execute(&mut scope)
        .await
        {
            tracing::error!(error = %e, "更新定时通知发送状态失败");
            return fail(500, "更新定时通知发送状态失败");
        }
        ok(json!({ "sent_count": sent }))
    })
}
