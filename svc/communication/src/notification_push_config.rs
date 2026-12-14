//! 通知中心「推送偏好 / 免打扰 / 渠道开关」端点（2026-12-08）
//!
//! 对应前端 `apps/web/src/api/notification/pushConfig.ts` 缺失的 6 个调用：
//! push-config/preferences（GET/PUT）、push-config/quiet-hours（PUT/DELETE）、
//! push-config/channels/{id}/enable|disable。
//!
//! 底层沿用已有表：`communication.core_notification_preferences`（按用户一行）与
//! `communication.notification_channels`（渠道开关写 enabled/status）。

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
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

fn user_uuid(claims: &Claims) -> Result<Uuid, Response> {
    Uuid::parse_str(&claims.sub).map_err(|_| fail(400, "无效的用户ID"))
}

fn tenant_uuid(claims: &Claims) -> Option<Uuid> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
}

macro_rules! scoped {
    ($db:ident, $txn:ident, |$scope:ident| $body:block) => {{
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
pub struct PreferencesBody {
    pub categories: Option<Value>,
    pub quiet_hours: Option<Value>,
    pub global_mute: Option<bool>,
    pub default_channels: Option<Vec<String>>,
    pub language: Option<String>,
    pub timezone: Option<String>,
    pub channel_preferences: Option<Value>,
    pub digest_preferences: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct QuietHoursBody {
    #[serde(default)]
    pub enabled: Option<bool>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub timezone: Option<String>,
    pub days: Option<Vec<i32>>,
}

async fn preferences_json(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    user_id: Uuid,
) -> Response {
    let row = sqlx::query(
        "SELECT categories, quiet_hours, global_mute, default_channels, language, timezone \
         FROM communication.core_notification_preferences WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(&mut *scope);
    let row = match row.await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("push preferences 查询失败: {}", e);
            return fail(500, "查询推送偏好失败");
        }
    };
    match row {
        Some(r) => {
            let categories: Option<Value> = r.try_get("categories").ok();
            let quiet_hours: Option<Value> = r.try_get("quiet_hours").ok();
            let global_mute = r
                .try_get::<Option<Value>, _>("global_mute")
                .ok()
                .flatten()
                .and_then(|v| v.as_bool());
            let default_channels: Option<Vec<String>> = r.try_get("default_channels").ok();
            let language: Option<String> = r.try_get("language").ok();
            let timezone: Option<String> = r.try_get("timezone").ok();
            ok(json!({
                "categories": categories.unwrap_or_else(|| json!([])),
                "quiet_hours": quiet_hours,
                "global_mute": global_mute.unwrap_or(false),
                "default_channels": default_channels.unwrap_or_default(),
                "language": language.unwrap_or_else(|| "zh-CN".to_string()),
                "timezone": timezone.unwrap_or_else(|| "Asia/Shanghai".to_string()),
            }))
        }
        None => ok(json!({
            "categories": [],
            "quiet_hours": Value::Null,
            "global_mute": false,
            "default_channels": [],
            "language": "zh-CN",
            "timezone": "Asia/Shanghai",
        })),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/push-config/preferences",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_push_preferences(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, |scope| {
        preferences_json(&mut scope, user_id).await
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/push-config/preferences",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn put_push_preferences(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<PreferencesBody>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, |scope| {
        let current = sqlx::query(
            "SELECT categories, quiet_hours FROM communication.core_notification_preferences WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&mut scope)
        .await;
        let (old_categories, old_quiet_hours) = match current {
            Ok(Some(r)) => (
                r.try_get::<Option<Value>, _>("categories").ok().flatten(),
                r.try_get::<Option<Value>, _>("quiet_hours").ok().flatten(),
            ),
            _ => (None, None),
        };
        let categories = body
            .categories
            .or(old_categories)
            .unwrap_or_else(|| json!([]));
        let quiet_hours = match body.quiet_hours {
            Some(v) if v.is_null() => None,
            Some(v) => Some(v),
            None => old_quiet_hours,
        };
        let tenant_id = tenant_uuid(&claims);
        let res = sqlx::query(
            "INSERT INTO communication.core_notification_preferences \
             (user_id, categories, quiet_hours, global_mute, default_channels, language, timezone, tenant_id, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now()) \
             ON CONFLICT (user_id) DO UPDATE SET categories = $2, quiet_hours = $3, global_mute = $4, \
             default_channels = $5, language = $6, timezone = $7, updated_at = now()",
        )
        .bind(user_id)
        .bind(&categories)
        .bind(&quiet_hours)
        .bind(json!(body.global_mute.unwrap_or(false)))
        .bind(body.default_channels.as_deref().unwrap_or(&[]).to_vec())
        .bind(body.language.as_deref().unwrap_or("zh-CN"))
        .bind(body.timezone.as_deref().unwrap_or("Asia/Shanghai"))
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(_) => preferences_json(&mut scope, user_id).await,
            Err(e) => {
                tracing::error!("put_push_preferences 失败: {}", e);
                fail(500, "保存推送偏好失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/push-config/quiet-hours",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn put_quiet_hours(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<QuietHoursBody>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let quiet_hours = json!({
        "enabled": body.enabled.unwrap_or(true),
        "start": body.start,
        "end": body.end,
        "timezone": body.timezone,
        "days": body.days,
    });
    scoped!(db, txn_arc, |scope| {
        let tenant_id = tenant_uuid(&claims);
        let res = sqlx::query(
            "INSERT INTO communication.core_notification_preferences \
             (user_id, categories, quiet_hours, global_mute, default_channels, language, timezone, tenant_id, updated_at) \
             VALUES ($1, '[]'::jsonb, $2, 'false'::jsonb, '{}'::text[], 'zh-CN', 'Asia/Shanghai', $3, now()) \
             ON CONFLICT (user_id) DO UPDATE SET quiet_hours = $2, updated_at = now()",
        )
        .bind(user_id)
        .bind(&quiet_hours)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(_) => ok(json!({ "quiet_hours": quiet_hours })),
            Err(e) => {
                tracing::error!("put_quiet_hours 失败: {}", e);
                fail(500, "保存免打扰时段失败")
            }
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/push-config/quiet-hours",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn delete_quiet_hours(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let user_id = match user_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, |scope| {
        let res = sqlx::query(
            "UPDATE communication.core_notification_preferences SET quiet_hours = NULL, updated_at = now() WHERE user_id = $1",
        )
        .bind(user_id)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) => ok(json!({ "deleted": r.rows_affected() > 0 })),
            Err(e) => {
                tracing::error!("delete_quiet_hours 失败: {}", e);
                fail(500, "清除免打扰时段失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/push-config/channels/{id}/enable",
    params(("id" = String, Path, description = "渠道 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn enable_push_channel(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    toggle_channel(db, txn_arc, claims, id, true).await
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/push-config/channels/{id}/disable",
    params(("id" = String, Path, description = "渠道 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn disable_push_channel(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    toggle_channel(db, txn_arc, claims, id, false).await
}

async fn toggle_channel(
    db: Db,
    txn_arc: RlsTxnCell,
    _claims: Claims,
    id: String,
    enabled: bool,
) -> Response {
    let cid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return fail(400, "无效的渠道 ID"),
    };
    scoped!(db, txn_arc, |scope| {
        let status = if enabled { "active" } else { "inactive" };
        let res = sqlx::query(
            "UPDATE communication.notification_channels SET enabled = $2, status = $3, updated_at = now() WHERE id = $1",
        )
        .bind(cid)
        .bind(enabled)
        .bind(status)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => {
                ok(json!({ "id": cid, "enabled": enabled, "status": status }))
            }
            Ok(_) => fail(404, "渠道不存在"),
            Err(e) => {
                tracing::error!("toggle_channel 失败: {}", e);
                fail(500, "更新渠道状态失败")
            }
        }
    })
}
