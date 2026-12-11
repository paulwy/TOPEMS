//! 通知「批量模板群发 / 批量进度 / 详细健康检查」端点（2026-12-08）
//!
//! 对应前端 `apps/web/src/api/notification/batch.ts` 与 `index.ts` 缺失的 3 个调用。
//! 批量任务表见 `database/migrations/20261208130000_notification_bulk_tasks.sql`。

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

fn tenant_uuid(claims: &Claims) -> Result<Uuid, Response> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .ok_or_else(|| fail(400, "缺少租户上下文"))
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
pub struct BroadcastBody {
    pub template_id: String,
    pub template_data: Option<Value>,
    pub target_roles: Option<Vec<String>>,
    pub target_departments: Option<Vec<String>>,
    pub target_user_ids: Option<Vec<String>>,
    pub priority: Option<i32>,
    pub send_email: Option<bool>,
}

fn render(template: &str, data: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = after[..end].trim().trim_start_matches('$').trim();
        let v = data.get(key).map(|v| {
            if let Some(s) = v.as_str() {
                s.to_string()
            } else {
                v.to_string()
            }
        });
        out.push_str(v.as_deref().unwrap_or(""));
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/notify/broadcast-with-template",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value), (status = 500, description = "Internal server error"))
)]
pub async fn broadcast_with_template(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<BroadcastBody>,
) -> Response {
    let tid = match Uuid::parse_str(&body.template_id) {
        Ok(v) => v,
        Err(_) => return fail(400, "无效的模板 ID"),
    };
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let recipients = body
        .target_user_ids
        .as_deref()
        .map(|v| {
            v.iter()
                .filter_map(|s| Uuid::parse_str(s.trim()).ok())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if recipients.is_empty() {
        // 按角色/部门解析需要组织架构表的稳定契约，这里先明确拒绝而不是误发全租户。
        return fail(
            400,
            "暂只支持 target_user_ids 指定接收人；按角色/部门定向待组织架构契约确认后开放",
        );
    }
    scoped!(db, txn_arc, |scope| {
        let tpl = match sqlx::query(
            "SELECT title_template, content_template, notification_type, priority FROM public.core_notification_templates WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "模板不存在"),
            Err(e) => {
                tracing::error!("broadcast 查询模板失败: {}", e);
                return fail(500, "查询模板失败");
            }
        };
        let title_tpl: String = tpl.get("title_template");
        let content_tpl: String = tpl.get("content_template");
        let notification_type: String = tpl.get("notification_type");
        let tpl_priority: Option<i32> = tpl.try_get("priority").ok();
        let priority = body.priority.or(tpl_priority).unwrap_or(1);
        let data = body.template_data.clone().unwrap_or_else(|| json!({}));
        let task_id = Uuid::new_v4();
        let user_id = Uuid::parse_str(&claims.sub).ok();
        let started = chrono::Utc::now();
        if let Err(e) = sqlx::query(
            "INSERT INTO public.core_notification_bulk_tasks (id, tenant_id, template_id, status, total_count, processed_count, failed_count, started_at, created_by) VALUES ($1, $2, $3, 'processing', $4, 0, 0, $5, $6)",
        )
        .bind(task_id)
        .bind(tenant_id)
        .bind(tid)
        .bind(i32::try_from(recipients.len()).unwrap_or(i32::MAX))
        .bind(started)
        .bind(user_id)
        .execute(&mut scope)
        .await
        {
            tracing::error!("创建批量任务失败: {}", e);
            return fail(500, "创建批量任务失败" );
        }
        let title = render(&title_tpl, &data);
        let content = render(&content_tpl, &data);
        let mut processed = 0i32;
        let mut failed = 0i32;
        for uid in &recipients {
            let r = sqlx::query(
                "INSERT INTO public.core_notifications (user_id, title, content, notification_type, is_read, priority, data, tenant_id) VALUES ($1, $2, $3, $4, FALSE, $5, $6, $7)",
            )
            .bind(uid)
            .bind(&title)
            .bind(&content)
            .bind(&notification_type)
            .bind(priority)
            .bind(&data)
            .bind(tenant_id)
            .execute(&mut scope)
            .await;
            match r {
                Ok(_) => processed += 1,
                Err(e) => {
                    failed += 1;
                    tracing::warn!("broadcast 投递失败 user={}: {}", uid, e);
                }
            }
        }
        let final_status = if failed > 0 && processed == 0 {
            "failed"
        } else {
            "completed"
        };
        if let Err(e) = sqlx::query(
            "UPDATE public.core_notification_bulk_tasks SET status = $2, processed_count = $3, failed_count = $4, completed_at = now(), error_message = $5 WHERE id = $1",
        )
        .bind(task_id)
        .bind(final_status)
        .bind(processed)
        .bind(failed)
        .bind(if failed > 0 {
            Some(format!("{failed} 条投递失败"))
        } else {
            None
        })
        .execute(&mut scope)
        .await
        {
            tracing::error!("写入批量任务状态失败: {}", e);
            return fail(500, "写入批量任务状态失败" );
        }
        ok(json!({ "batch_id": task_id, "processed_count": processed, "failed_count": failed }))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notifications/bulk-progress/{id}",
    params(("id" = String, Path, description = "批量任务 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn bulk_progress(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let task_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return fail(400, "无效的任务 ID"),
    };
    let tenant_id = match tenant_uuid(&claims) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, |scope| {
        match sqlx::query(
            "SELECT id, status, total_count, processed_count, failed_count, started_at, completed_at, error_message FROM public.core_notification_bulk_tasks WHERE id = $1 AND tenant_id = $2",
        )
        .bind(task_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(json!({
                "id": row.get::<Uuid, _>("id"),
                "status": row.get::<String, _>("status"),
                "total_count": row.get::<i32, _>("total_count"),
                "processed_count": row.get::<i32, _>("processed_count"),
                "failed_count": row.get::<i32, _>("failed_count"),
                "started_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("started_at"),
                "completed_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("completed_at"),
                "error_message": row.get::<Option<String>, _>("error_message"),
            })),
            Ok(None) => fail(404, "批量任务不存在"),
            Err(e) => {
                tracing::error!("bulk_progress 失败: {}", e);
                fail(500, "查询批量任务失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notifications/health/detailed",
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn health_detailed(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let tenant_id = tenant_uuid(&claims).ok();
    scoped!(db, txn_arc, |scope| {
        let db_ok = sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(&mut scope)
            .await
            .is_ok();
        let channel_stats = if tenant_id.is_some() {
            match sqlx::query(
                "SELECT COUNT(*) AS total, COUNT(*) FILTER (WHERE enabled) AS enabled, COUNT(*) FILTER (WHERE status = 'error') AS errored FROM communication.notification_channels",
            )
            .fetch_optional(&mut scope)
            .await
            {
                Ok(row) => row,
                Err(e) => {
                    tracing::warn!(error = %e, "health_detailed 通道统计查询失败，降级为空");
                    None
                }
            }
        } else {
            None
        };
        let (total, enabled, errored) = match channel_stats {
            Some(row) => (
                row.try_get::<i64, _>("total").unwrap_or(0),
                row.try_get::<i64, _>("enabled").unwrap_or(0),
                row.try_get::<i64, _>("errored").unwrap_or(0),
            ),
            None => (0, 0, 0),
        };
        let uptime = std::fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|s| s.split_whitespace().next().map(|v| v.to_string()))
            .map(|secs| format!("{secs}s"))
            .unwrap_or_else(|| "unknown".to_string());
        let redis = if std::env::var("TOPEMS_REDIS_URL")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
        {
            "configured"
        } else {
            "not_configured"
        };
        ok(json!({
            "status": if db_ok { "healthy" } else { "degraded" },
            "uptime": uptime,
            "dependencies": {
                "database": if db_ok { "up" } else { "down" },
                "redis": redis,
            },
            "channels": { "total": total, "enabled": enabled, "errored": errored },
        }))
    })
}
