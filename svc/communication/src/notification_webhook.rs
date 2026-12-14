//! 通知中心「Webhook」端点（2026-12-08）
//!
//! 对应前端 `apps/web/src/api/notification/webhook.ts` 的 11 个调用。
//! 表结构见 `database/migrations/20261208100000_notification_webhooks.sql`。

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Extension, Json,
};
use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

fn fail(code: u16, msg: &str) -> Response {
    let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        Json(json!({ "success": false, "message": msg, "data": null, "code": code })),
    )
        .into_response()
}

fn ok(data: Value) -> Response {
    Json(json!({ "success": true, "message": "", "data": data, "code": 0 })).into_response()
}

fn tenant_uuid(claims: &Claims) -> Result<Uuid, Response> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .ok_or_else(|| fail(400, "缺少租户上下文"))
}

fn parse_id(raw: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| fail(400, "无效的 ID"))
}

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
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct EventListQuery {
    pub event_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateWebhookBody {
    pub name: String,
    pub url: String,
    pub description: Option<String>,
    pub secret: Option<String>,
    pub event_types: Option<Vec<String>>,
    pub headers: Option<Value>,
    pub max_retries: Option<i32>,
    pub timeout_seconds: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateWebhookBody {
    pub name: Option<String>,
    pub url: Option<String>,
    pub description: Option<String>,
    pub secret: Option<String>,
    pub event_types: Option<Vec<String>>,
    pub headers: Option<Value>,
    pub max_retries: Option<i32>,
    pub timeout_seconds: Option<i32>,
}

fn webhook_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "tenant_id": row.get::<Uuid, _>("tenant_id"),
        "name": row.get::<String, _>("name"),
        "url": row.get::<String, _>("url"),
        "description": row.get::<Option<String>, _>("description"),
        "secret": row.get::<Option<String>, _>("secret"),
        "event_types": row.get::<Vec<String>, _>("event_types"),
        "headers": row.get::<Option<Value>, _>("headers"),
        "is_enabled": row.get::<bool, _>("is_enabled"),
        "max_retries": row.get::<i32, _>("max_retries"),
        "retry_count": row.get::<i32, _>("retry_count"),
        "timeout_seconds": row.get::<i32, _>("timeout_seconds"),
        "last_delivery_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_delivery_at"),
        "last_error": row.get::<Option<String>, _>("last_error"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })
}

fn new_secret() -> String {
    format!("whsec_{}", Uuid::new_v4().simple())
}

fn sign_payload(secret: &str, body: &[u8]) -> String {
    type HmacSha256 = Hmac<Sha256>;
    let mut mac = match HmacSha256::new_from_slice(secret.as_bytes()) {
        Ok(m) => m,
        Err(_) => return String::new(),
    };
    mac.update(body);
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/webhooks",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn list_webhooks(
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
            "SELECT id, tenant_id, name, url, description, secret, event_types, headers, is_enabled, max_retries, retry_count, timeout_seconds, last_delivery_at, last_error, created_at, updated_at FROM public.core_notification_webhooks WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::boolean IS NULL OR is_enabled = $2) ORDER BY created_at DESC LIMIT $3 OFFSET $4"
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
                tracing::error!("list_webhooks 失败: {}", e);
                return fail(500, "查询 Webhook 失败");
            }
        };
        let total: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_webhooks WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::boolean IS NULL OR is_enabled = $2)"
        ))
        .bind(tenant_id)
        .bind(params.enabled)
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询 Webhook 总数失败: {}", e);
                return fail(500, "查询 Webhook 总数失败");
            }
        };
        ok(json!({
            "items": rows.iter().map(webhook_row).collect::<Vec<_>>(),
            "total": total,
            "page": page,
            "page_size": page_size,
        }))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/webhooks",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn create_webhook(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateWebhookBody>,
) -> Response {
    let name = body.name.trim().to_string();
    let url = body.url.trim().to_string();
    if name.is_empty() {
        return fail(400, "名称不能为空");
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return fail(400, "URL 必须以 http:// 或 https:// 开头");
    }
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let user_id = Uuid::parse_str(&claims.sub).ok();
        let secret = body.secret.clone().unwrap_or_else(new_secret);
        match sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_webhooks (tenant_id, name, url, description, secret, event_types, headers, max_retries, timeout_seconds, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id, tenant_id, name, url, description, secret, event_types, headers, is_enabled, max_retries, retry_count, timeout_seconds, last_delivery_at, last_error, created_at, updated_at"
        ))
        .bind(tenant_id)
        .bind(&name)
        .bind(&url)
        .bind(body.description.as_deref())
        .bind(&secret)
        .bind(body.event_types.as_deref().unwrap_or(&[]).to_vec())
        .bind(body.headers.as_ref())
        .bind(body.max_retries.unwrap_or(3))
        .bind(body.timeout_seconds.unwrap_or(10))
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(webhook_row(&row)),
            Err(e) => {
                tracing::error!("create_webhook 失败: {}", e);
                fail(500, "创建 Webhook 失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/webhooks/{id}",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_webhook(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, tenant_id, name, url, description, secret, event_types, headers, is_enabled, max_retries, retry_count, timeout_seconds, last_delivery_at, last_error, created_at, updated_at FROM public.core_notification_webhooks WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(wid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(webhook_row(&row)),
            Ok(None) => fail(404, "Webhook 不存在"),
            Err(e) => {
                tracing::error!("get_webhook 失败: {}", e);
                fail(500, "查询 Webhook 失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/webhooks/{id}",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn update_webhook(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateWebhookBody>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if let Some(u) = body.url.as_deref() {
        if !u.starts_with("http://") && !u.starts_with("https://") {
            return fail(400, "URL 必须以 http:// 或 https:// 开头");
        }
    }
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_webhooks SET name = COALESCE($3, name), url = COALESCE($4, url), description = COALESCE($5, description), secret = COALESCE($6, secret), event_types = COALESCE($7, event_types), headers = COALESCE($8, headers), max_retries = COALESCE($9, max_retries), timeout_seconds = COALESCE($10, timeout_seconds), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, name, url, description, secret, event_types, headers, is_enabled, max_retries, retry_count, timeout_seconds, last_delivery_at, last_error, created_at, updated_at"
        ))
        .bind(wid)
        .bind(tenant_id)
        .bind(body.name.as_deref())
        .bind(body.url.as_deref())
        .bind(body.description.as_deref())
        .bind(body.secret.as_deref())
        .bind(body.event_types)
        .bind(body.headers.as_ref())
        .bind(body.max_retries)
        .bind(body.timeout_seconds)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(webhook_row(&row)),
            Ok(None) => fail(404, "Webhook 不存在"),
            Err(e) => {
                tracing::error!("update_webhook 失败: {}", e);
                fail(500, "更新 Webhook 失败")
            }
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/webhooks/{id}",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn delete_webhook(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let res = sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_webhooks SET deleted_at = now(), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(wid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
            Ok(_) => fail(404, "Webhook 不存在"),
            Err(e) => {
                tracing::error!("delete_webhook 失败: {}", e);
                fail(500, "删除 Webhook 失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/webhooks/{id}/enable",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn enable_webhook(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    toggle_webhook(db, txn_arc, claims, id, true).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/webhooks/{id}/disable",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn disable_webhook(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    toggle_webhook(db, txn_arc, claims, id, false).await
}

async fn toggle_webhook(
    db: Db,
    txn_arc: RlsTxnCell,
    claims: Claims,
    id: String,
    enabled: bool,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_webhooks SET is_enabled = $3, updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, name, url, description, secret, event_types, headers, is_enabled, max_retries, retry_count, timeout_seconds, last_delivery_at, last_error, created_at, updated_at"
        ))
        .bind(wid)
        .bind(tenant_id)
        .bind(enabled)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(webhook_row(&row)),
            Ok(None) => fail(404, "Webhook 不存在"),
            Err(e) => {
                tracing::error!("toggle_webhook 失败: {}", e);
                fail(500, "更新 Webhook 状态失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/webhooks/{id}/rotate-secret",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn rotate_webhook_secret(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let secret = new_secret();
        match sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_webhooks SET secret = $3, updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, name, url, description, secret, event_types, headers, is_enabled, max_retries, retry_count, timeout_seconds, last_delivery_at, last_error, created_at, updated_at"
        ))
        .bind(wid)
        .bind(tenant_id)
        .bind(&secret)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(webhook_row(&row)),
            Ok(None) => fail(404, "Webhook 不存在"),
            Err(e) => {
                tracing::error!("rotate_webhook_secret 失败: {}", e);
                fail(500, "重置签名密钥失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/webhooks/{id}/events",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn list_webhook_events(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(params): Query<EventListQuery>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let owned: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_webhooks WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(wid)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "Webhook 归属查询失败，按 0 降级");
            0
        });
        if owned == 0 {
            return fail(404, "Webhook 不存在");
        }
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1) * page_size;
        let rows = sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, webhook_id, event_type, payload, created_at FROM public.core_notification_webhook_events WHERE webhook_id = $1 AND ($2::text IS NULL OR event_type = $2) ORDER BY created_at DESC LIMIT $3 OFFSET $4"
        ))
        .bind(wid)
        .bind(params.event_type.as_deref())
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
        let total: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_webhook_events WHERE webhook_id = $1 AND ($2::text IS NULL OR event_type = $2)"
        ))
        .bind(wid)
        .bind(params.event_type.as_deref())
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "Webhook 事件总数统计失败，按 0 降级");
            0
        });
        match rows {
            Ok(rows) => {
                let items: Vec<Value> = rows
                    .iter()
                    .map(|row| {
                        json!({
                            "id": row.get::<Uuid, _>("id"),
                            "webhook_id": row.get::<Uuid, _>("webhook_id"),
                            "event_type": row.get::<String, _>("event_type"),
                            "payload": row.get::<Option<Value>, _>("payload"),
                            "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                        })
                    })
                    .collect();
                ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))
            }
            Err(e) => {
                tracing::error!("list_webhook_events 失败: {}", e);
                fail(500, "查询 Webhook 事件失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/webhooks/events/{event_id}/deliveries",
    params(("event_id" = String, Path, description = "事件 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn list_event_deliveries(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(event_id): Path<String>,
) -> Response {
    let eid = match parse_id(&event_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let owned: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_webhook_events e JOIN public.core_notification_webhooks w ON w.id = e.webhook_id WHERE e.id = $1 AND w.tenant_id = $2 AND w.deleted_at IS NULL"
        ))
        .bind(eid)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "Webhook 事件归属查询失败，按 0 降级");
            0
        });
        if owned == 0 {
            return fail(404, "事件不存在");
        }
        match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, webhook_id, event_id, request_url, response_status, response_body, duration_ms, retry_count, delivered_at, failed_at, error_message, created_at FROM public.core_notification_webhook_deliveries WHERE event_id = $1 ORDER BY created_at DESC LIMIT 100"
        ))
        .bind(eid)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                let items: Vec<Value> = rows
                    .iter()
                    .map(|row| {
                        json!({
                            "id": row.get::<Uuid, _>("id"),
                            "webhook_id": row.get::<Uuid, _>("webhook_id"),
                            "event_id": row.get::<Option<Uuid>, _>("event_id"),
                            "request_url": row.get::<String, _>("request_url"),
                            "response_status": row.get::<Option<i32>, _>("response_status"),
                            "response_body": row.get::<Option<String>, _>("response_body"),
                            "duration_ms": row.get::<i32, _>("duration_ms"),
                            "retry_count": row.get::<i32, _>("retry_count"),
                            "delivered_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("delivered_at"),
                            "failed_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("failed_at"),
                            "error_message": row.get::<Option<String>, _>("error_message"),
                            "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                        })
                    })
                    .collect();
                ok(Value::Array(items))
            }
            Err(e) => {
                tracing::error!("list_event_deliveries 失败: {}", e);
                fail(500, "查询投递记录失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/webhooks/{id}/test",
    params(("id" = String, Path, description = "Webhook ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value), (status = 500, description = "Internal server error"))
)]
pub async fn test_webhook(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let row = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT url, secret, headers, timeout_seconds FROM public.core_notification_webhooks WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(wid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "Webhook 不存在"),
            Err(e) => {
                tracing::error!("test_webhook 查询失败: {}", e);
                return fail(500, "查询 Webhook 失败");
            }
        };
        let url: String = row.get("url");
        let secret: Option<String> = row.get("secret");
        let headers: Option<Value> = row.get("headers");
        let timeout_seconds: i32 = row.get("timeout_seconds");
        let event_id = Uuid::new_v4();
        let payload = json!({ "event": "test", "event_id": event_id, "webhook_id": wid });
        let body_bytes = serde_json::to_vec(&payload).unwrap_or_default();
        let started = std::time::Instant::now();
        let client = reqwest::Client::new();
        let mut req = client
            .post(&url)
            .timeout(std::time::Duration::from_secs(
                u64::try_from(timeout_seconds.max(1)).unwrap_or(1),
            ))
            .header("Content-Type", "application/json")
            .header("X-Webhook-Event", "test");
        if let Some(s) = secret.as_deref().filter(|s| !s.is_empty()) {
            let sig = sign_payload(s, &body_bytes);
            req = req
                .header("X-Webhook-Signature", format!("sha256={sig}"))
                .header("X-Topems-Signature", format!("sha256={sig}"));
        }
        if let Some(Value::Object(map)) = &headers {
            for (k, v) in map {
                if let Some(val) = v.as_str() {
                    req = req.header(k, val);
                }
            }
        }
        let result = req.body(body_bytes).send().await;
        let duration_ms = i32::try_from(started.elapsed().as_millis().min(2_147_483_647_u128))
            .unwrap_or(i32::MAX);
        let (response_status, response_body, delivered_at, failed_at, error_message, success) =
            match result {
                Ok(resp) => {
                    let status = i32::from(resp.status().as_u16());
                    let text = resp.text().await.unwrap_or_default();
                    let snippet: String = text.chars().take(2000).collect();
                    if (200..300).contains(&status) {
                        (
                            Some(status),
                            Some(snippet),
                            Some(chrono::Utc::now()),
                            None,
                            None,
                            true,
                        )
                    } else {
                        (
                            Some(status),
                            Some(snippet.clone()),
                            None,
                            Some(chrono::Utc::now()),
                            Some(format!("HTTP {status}: {snippet}")),
                            false,
                        )
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    let short: String = msg.chars().take(500).collect();
                    (
                        None,
                        None,
                        None,
                        Some(chrono::Utc::now()),
                        Some(short),
                        false,
                    )
                }
            };
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_webhook_events (id, webhook_id, event_type, payload) VALUES ($1, $2, 'test', $3)"
        ))
        .bind(event_id)
        .bind(wid)
        .bind(&payload)
        .execute(&mut scope)
        .await
        {
            tracing::error!("写入 webhook 测试事件失败: {}", e);
            return fail(500, "写入 webhook 测试事件失败" );
        }
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_webhook_deliveries (webhook_id, event_id, request_url, response_status, response_body, duration_ms, delivered_at, failed_at, error_message) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"
        ))
        .bind(wid)
        .bind(event_id)
        .bind(&url)
        .bind(response_status)
        .bind(&response_body)
        .bind(duration_ms)
        .bind(delivered_at)
        .bind(failed_at)
        .bind(&error_message)
        .execute(&mut scope)
        .await
        {
            tracing::error!("写入 webhook 投递记录失败: {}", e);
            return fail(500, "写入 webhook 投递记录失败" );
        }
        let hook_update = if success {
            sqlx::query(only_own_schema_query!(
                "public",
                "UPDATE public.core_notification_webhooks SET last_delivery_at = now(), last_error = NULL, updated_at = now() WHERE id = $1"
            ))
            .bind(wid)
            .execute(&mut scope)
            .await
        } else {
            sqlx::query(only_own_schema_query!(
                "public",
                "UPDATE public.core_notification_webhooks SET last_error = $2, updated_at = now() WHERE id = $1"
            ))
            .bind(wid)
            .bind(error_message.as_deref())
            .execute(&mut scope)
            .await
        };
        if let Err(e) = hook_update {
            tracing::error!("更新 webhook 最近投递状态失败: {}", e);
            return fail(500, "更新 webhook 最近投递状态失败");
        }
        ok(json!({
            "success": success,
            "status_code": response_status.unwrap_or(0),
            "response_body": response_body,
            "duration_ms": duration_ms,
            "error_message": error_message,
        }))
    })
}
