//! 通知中心「Provider（渠道服务商）」端点（2026-12-08）
//!
//! 对应前端 `apps/web/src/api/notification/channel.ts` 的 providers 增删改查与
//! provider-types 共 6 个调用。表结构见
//! `database/migrations/20261208110000_notification_providers.sql`。

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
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
    pub r#type: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateProviderBody {
    pub name: String,
    pub r#type: String,
    pub status: Option<String>,
    pub config: Option<Value>,
    pub is_predefined: Option<bool>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProviderBody {
    pub name: Option<String>,
    pub r#type: Option<String>,
    pub status: Option<String>,
    pub config: Option<Value>,
    pub description: Option<String>,
}

fn provider_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "tenant_id": row.get::<Uuid, _>("tenant_id"),
        "name": row.get::<String, _>("name"),
        "type": row.get::<String, _>("provider_type"),
        "status": row.get::<String, _>("status"),
        "config": row.get::<Option<Value>, _>("config"),
        "is_predefined": row.get::<bool, _>("is_predefined"),
        "description": row.get::<Option<String>, _>("description"),
        "last_tested_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_tested_at"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })
}

/// 支持的渠道类型（与前端 `ChannelType` 联合类型保持一致）。
const PROVIDER_TYPES: [(&str, &str, bool); 8] = [
    ("in_app", "站内通知", false),
    ("email", "电子邮件", true),
    ("sms", "短信", true),
    ("push", "移动推送", true),
    ("webhook", "Webhook", true),
    ("slack", "Slack", true),
    ("dingtalk", "钉钉", true),
    ("wechat", "微信", true),
];

fn known_type(raw: &str) -> bool {
    PROVIDER_TYPES.iter().any(|(t, _, _)| *t == raw)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/provider-types",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn provider_types() -> Response {
    let items: Vec<Value> = PROVIDER_TYPES
        .iter()
        .map(|(t, name, configurable)| {
            json!({ "type": t, "name": name, "is_configurable": configurable })
        })
        .collect();
    ok(Value::Array(items))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/providers",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn list_providers(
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
            "SELECT id, tenant_id, name, provider_type, status, config, is_predefined, description, last_tested_at, created_at, updated_at FROM public.core_notification_providers WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR provider_type = $2) AND ($3::text IS NULL OR status = $3) ORDER BY created_at DESC LIMIT $4 OFFSET $5"
        ))
        .bind(tenant_id)
        .bind(params.r#type.as_deref())
        .bind(params.status.as_deref())
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("list_providers 失败: {}", e);
                return fail(500, "查询渠道服务商失败");
            }
        };
        let total: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_providers WHERE tenant_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR provider_type = $2) AND ($3::text IS NULL OR status = $3)"
        ))
        .bind(tenant_id)
        .bind(params.r#type.as_deref())
        .bind(params.status.as_deref())
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询渠道服务商数量失败: {}", e);
                return fail(500, "查询渠道服务商数量失败");
            }
        };
        ok(json!({
            "items": rows.iter().map(provider_row).collect::<Vec<_>>(),
            "total": total,
            "page": page,
            "page_size": page_size,
        }))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/providers/{id}",
    params(("id" = String, Path, description = "服务商 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_provider(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let pid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, tenant_id, name, provider_type, status, config, is_predefined, description, last_tested_at, created_at, updated_at FROM public.core_notification_providers WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(pid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(provider_row(&row)),
            Ok(None) => fail(404, "渠道服务商不存在"),
            Err(e) => {
                tracing::error!("get_provider 失败: {}", e);
                fail(500, "查询渠道服务商失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/providers",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn create_provider(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateProviderBody>,
) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return fail(400, "名称不能为空");
    }
    if !known_type(&body.r#type) {
        return fail(400, "不支持的渠道类型");
    }
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let user_id = Uuid::parse_str(&claims.sub).ok();
        let status = body.status.as_deref().unwrap_or_else(|| {
            if body.config.is_some() {
                "configured"
            } else {
                "unconfigured"
            }
        });
        match sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_providers (tenant_id, name, provider_type, status, config, is_predefined, description, created_by) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id, tenant_id, name, provider_type, status, config, is_predefined, description, last_tested_at, created_at, updated_at"
        ))
        .bind(tenant_id)
        .bind(&name)
        .bind(&body.r#type)
        .bind(status)
        .bind(body.config.as_ref())
        .bind(body.is_predefined.unwrap_or(false))
        .bind(body.description.as_deref())
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(provider_row(&row)),
            Err(e) => {
                tracing::error!("create_provider 失败: {}", e);
                fail(500, "创建渠道服务商失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/providers/{id}",
    params(("id" = String, Path, description = "服务商 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn update_provider(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateProviderBody>,
) -> Response {
    let pid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if let Some(t) = body.r#type.as_deref() {
        if !known_type(t) {
            return fail(400, "不支持的渠道类型");
        }
    }
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_providers SET name = COALESCE($3, name), provider_type = COALESCE($4, provider_type), status = COALESCE($5, status), config = COALESCE($6, config), description = COALESCE($7, description), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, tenant_id, name, provider_type, status, config, is_predefined, description, last_tested_at, created_at, updated_at"
        ))
        .bind(pid)
        .bind(tenant_id)
        .bind(body.name.as_deref())
        .bind(body.r#type.as_deref())
        .bind(body.status.as_deref())
        .bind(body.config.as_ref())
        .bind(body.description.as_deref())
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(provider_row(&row)),
            Ok(None) => fail(404, "渠道服务商不存在"),
            Err(e) => {
                tracing::error!("update_provider 失败: {}", e);
                fail(500, "更新渠道服务商失败")
            }
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/providers/{id}",
    params(("id" = String, Path, description = "服务商 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn delete_provider(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let pid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let res = sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_providers SET deleted_at = now(), updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND is_predefined = FALSE"
        ))
        .bind(pid)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
            Ok(_) => fail(409, "服务商不存在或为预置项不可删除"),
            Err(e) => {
                tracing::error!("delete_provider 失败: {}", e);
                fail(500, "删除渠道服务商失败")
            }
        }
    })
}
