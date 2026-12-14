//! System Audit Logs module - /system/audit-logs 端点实现

use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::Extension;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

// ─── Models ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct AuditLog {
    pub id: Uuid,
    pub tenant_id: Option<Uuid>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub entity_ids: Option<Value>,
    pub user_id: Option<Uuid>,
    pub user_name: Option<String>,
    pub request_details: Option<Value>,
    pub response_details: Option<Value>,
    pub status: String,
    pub error_message: Option<String>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// 导出专用轻量行：`audit_logs` 的 request_details/response_details 是大 JSON 列，
/// `SELECT *` 把它俩一起解成 Value 会让 4000 行导出跑 40s（实测）。导出只要表头字段。
#[derive(Debug, sqlx::FromRow, serde::Serialize)]
pub struct AuditExportRow {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub user_name: Option<String>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub status: String,
    pub ip_address: Option<String>,
}

// ─── Query params ────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct AuditLogQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,

    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub action: Option<String>,
    pub entity_type: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AuditStatsParams {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub group_by: Option<String>,
}

// ─── Handlers ─────────────────────────────────────────────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/system/audit-logs",
    tag = "Core-System",
    params(
        ("user_id" = Option<String>, Query, description = "按操作人 ID 过滤"),
        ("user_name" = Option<String>, Query, description = "按操作人名称模糊过滤"),
        ("action" = Option<String>, Query, description = "按动作过滤"),
        ("entity_type" = Option<String>, Query, description = "按实体类型过滤"),
        ("status" = Option<String>, Query, description = "success / failed / error / unknown"),
        ("start_date" = Option<String>, Query, description = "起始时间（ISO8601）"),
        ("end_date" = Option<String>, Query, description = "结束时间（ISO8601）"),
        ("search" = Option<String>, Query, description = "动作/实体/操作人模糊搜索"),
        ("page" = Option<i64>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认 20，上限 200"),
    ),
    responses((status = 200, description = "审计日志分页列表"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_audit_logs(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<AuditLogQueryParams>,
) -> ApiResponse<PaginatedResponse<AuditLog>> {
    let page = params.page.unwrap_or(1).max(1);
    // PaginatedResponse 内部把 page_size 钳到 100，这里必须先对齐，
    // 否则 page_size=200 会返回 200 行、metadata 却写 100（前端按 100 算总页数）。
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let user_uuid = params
        .user_id
        .clone()
        .and_then(|s| Uuid::parse_str(&s).ok());
    let search = params.search.clone().unwrap_or_default();

    // 复用 AppState 上的受守卫句柄（同一 "public, shared" search_path），
    // 不再从裸池另造平行 Db。
    let db = &state.db;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };

    let total: i64 = match sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.audit_logs
           WHERE ($1::uuid IS NULL OR user_id = $1)
             AND ($2::text IS NULL OR user_name ILIKE '%' || $2 || '%')
             AND ($3::text IS NULL OR action = $3)
             AND ($4::text IS NULL OR entity_type = $4)
             AND ($5::text IS NULL OR status = $5)
             AND ($6::timestamptz IS NULL OR created_at >= $6::timestamptz)
             AND ($7::timestamptz IS NULL OR created_at <= $7::timestamptz)
             AND ($8 = '' OR action ILIKE '%' || $8 || '%' OR entity_type ILIKE '%' || $8 || '%' OR COALESCE(user_name, '') ILIKE '%' || $8 || '%')"#,
    )
    .bind(user_uuid)
    .bind(&params.user_name)
    .bind(&params.action)
    .bind(&params.entity_type)
    .bind(&params.status)
    .bind(&params.start_date)
    .bind(&params.end_date)
    .bind(&search)
    .fetch_one(&mut scope)
    .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询审计日志总数失败: {}", e);
                return ApiResponse::server_error("查询审计日志总数失败");
            }
        };

    let items: Vec<AuditLog> = sqlx::query_as(
        r#"SELECT * FROM public.audit_logs
           WHERE ($1::uuid IS NULL OR user_id = $1)
             AND ($2::text IS NULL OR user_name ILIKE '%' || $2 || '%')
             AND ($3::text IS NULL OR action = $3)
             AND ($4::text IS NULL OR entity_type = $4)
             AND ($5::text IS NULL OR status = $5)
             AND ($6::timestamptz IS NULL OR created_at >= $6::timestamptz)
             AND ($7::timestamptz IS NULL OR created_at <= $7::timestamptz)
             AND ($8 = '' OR action ILIKE '%' || $8 || '%' OR entity_type ILIKE '%' || $8 || '%' OR COALESCE(user_name, '') ILIKE '%' || $8 || '%')
           ORDER BY created_at DESC LIMIT $9 OFFSET $10"#,
    )
    .bind(user_uuid)
    .bind(&params.user_name)
    .bind(&params.action)
    .bind(&params.entity_type)
    .bind(&params.status)
    .bind(&params.start_date)
    .bind(&params.end_date)
    .bind(&search)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "items", "系统审计按空列表返回");
        Vec::new()
    });

    let _ = scope.commit().await;

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/system/audit-logs/{id}",
    tag = "Core-System",
    params(
        ("id" = Uuid, Path, description = "审计日志 ID"),
    ),
    responses((status = 200, description = "审计日志详情"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_audit_log(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResponse<AuditLog> {
    // 复用 AppState 上的受守卫句柄（同一 "public, shared" search_path），
    // 不再从裸池另造平行 Db。
    let db = &state.db;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };

    let log: Result<AuditLog, _> = sqlx::query_as("SELECT * FROM public.audit_logs WHERE id = $1")
        .bind(id)
        .fetch_one(&mut scope)
        .await;

    let _ = scope.commit().await;

    match log {
        Ok(v) => ApiResponse::success(v, "查询成功"),
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                ApiResponse::from(TopemsError::ResourceNotFound("审计日志不存在".to_string()))
            } else {
                tracing::error!("查询审计日志失败: {}", e);
                ApiResponse::from(TopemsError::Internal("查询审计日志失败".to_string()))
            }
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/system/audit-logs/export",
    tag = "Core-System",
    params(
        ("user_id" = Option<String>, Query, description = "按操作人 ID 过滤"),
        ("user_name" = Option<String>, Query, description = "按操作人名称模糊过滤"),
        ("action" = Option<String>, Query, description = "按动作过滤"),
        ("entity_type" = Option<String>, Query, description = "按实体类型过滤"),
        ("status" = Option<String>, Query, description = "success / failed / error / unknown"),
        ("start_date" = Option<String>, Query, description = "起始时间（ISO8601）"),
        ("end_date" = Option<String>, Query, description = "结束时间（ISO8601）"),
        ("search" = Option<String>, Query, description = "动作/实体/操作人模糊搜索"),
    ),
    responses((status = 200, description = "导出审计日志（JSON，最多 10000 条）"), (status = 500, description = "服务内部错误")),
)]
pub async fn export_audit_logs(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<AuditLogQueryParams>,
) -> ApiResponse<Value> {
    let user_uuid = params
        .user_id
        .clone()
        .and_then(|s| Uuid::parse_str(&s).ok());
    let search = params.search.clone().unwrap_or_default();

    // 复用 AppState 上的受守卫句柄（同一 "public, shared" search_path），
    // 不再从裸池另造平行 Db。
    let db = &state.db;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };

    let items: Result<Vec<AuditExportRow>, sqlx::Error> = sqlx::query_as(
        r#"SELECT id, created_at, user_name, action, entity_type, entity_id, status, ip_address
           FROM public.audit_logs
           WHERE ($1::uuid IS NULL OR user_id = $1)
             AND ($2::text IS NULL OR user_name ILIKE '%' || $2 || '%')
             AND ($3::text IS NULL OR action = $3)
             AND ($4::text IS NULL OR entity_type = $4)
             AND ($5::text IS NULL OR status = $5)
             AND ($6::timestamptz IS NULL OR created_at >= $6::timestamptz)
             AND ($7::timestamptz IS NULL OR created_at <= $7::timestamptz)
             AND ($8 = '' OR action ILIKE '%' || $8 || '%' OR entity_type ILIKE '%' || $8 || '%' OR COALESCE(user_name, '') ILIKE '%' || $8 || '%')
           ORDER BY created_at DESC LIMIT 10000"#,
    )
    .bind(user_uuid)
    .bind(&params.user_name)
    .bind(&params.action)
    .bind(&params.entity_type)
    .bind(&params.status)
    .bind(&params.start_date)
    .bind(&params.end_date)
    .bind(&search)
    .fetch_all(&mut scope)
    .await;

    let items = match items {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("导出审计日志查询失败: {}", e);
            let _ = scope.commit().await;
            return ApiResponse::server_error("导出查询失败");
        }
    };

    tracing::info!(
        "审计日志导出：{} 条（status={:?} entity_type={:?} search={}）",
        items.len(),
        params.status,
        params.entity_type,
        search
    );

    let _ = scope.commit().await;

    ApiResponse::success(
        serde_json::json!({
            "count": items.len(),
            "data": items,
            "format": "json",
            "exported_at": Utc::now().to_rfc3339(),
        }),
        "导出成功",
    )
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/system/audit-logs/stats",
    tag = "Core-System",
    params(
        ("start_date" = Option<String>, Query, description = "起始时间（ISO8601）"),
        ("end_date" = Option<String>, Query, description = "结束时间（ISO8601）"),
        ("group_by" = Option<String>, Query, description = "分组维度，默认 action"),
    ),
    responses((status = 200, description = "审计日志统计"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_audit_stats(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<AuditStatsParams>,
) -> ApiResponse<Value> {
    let group_by = params
        .group_by
        .clone()
        .unwrap_or_else(|| "action".to_string());

    // 复用 AppState 上的受守卫句柄（同一 "public, shared" search_path），
    // 不再从裸池另造平行 Db。
    let db = &state.db;
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };

    let total: i64 = match sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.audit_logs
           WHERE ($1::timestamptz IS NULL OR created_at >= $1::timestamptz)
             AND ($2::timestamptz IS NULL OR created_at <= $2::timestamptz)"#,
    )
    .bind(&params.start_date)
    .bind(&params.end_date)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询审计统计总数失败: {}", e);
            return ApiResponse::server_error("查询审计统计总数失败");
        }
    };

    let success_count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.audit_logs WHERE status = 'success'
           AND ($1::timestamptz IS NULL OR created_at >= $1::timestamptz)
           AND ($2::timestamptz IS NULL OR created_at <= $2::timestamptz)"#,
    )
    .bind(&params.start_date)
    .bind(&params.end_date)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "success_count", "系统审计按 0 计");
        0
    });

    let failed_count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.audit_logs WHERE status != 'success'
           AND ($1::timestamptz IS NULL OR created_at >= $1::timestamptz)
           AND ($2::timestamptz IS NULL OR created_at <= $2::timestamptz)"#,
    )
    .bind(&params.start_date)
    .bind(&params.end_date)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "failed_count", "系统审计按 0 计");
        0
    });

    let by_group: Vec<(String, i64)> = match group_by.as_str() {
        "action" => sqlx::query_as(
            r#"SELECT action as key, COUNT(*) as count FROM public.audit_logs
               WHERE ($1::timestamptz IS NULL OR created_at >= $1::timestamptz)
                 AND ($2::timestamptz IS NULL OR created_at <= $2::timestamptz)
               GROUP BY action ORDER BY count DESC LIMIT 50"#,
        )
        .bind(&params.start_date)
        .bind(&params.end_date)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, metric = "by_group", "系统审计按空列表返回");
            Vec::new()
        }),
        "resource" => sqlx::query_as(
            r#"SELECT entity_type as key, COUNT(*) as count FROM public.audit_logs
               WHERE ($1::timestamptz IS NULL OR created_at >= $1::timestamptz)
                 AND ($2::timestamptz IS NULL OR created_at <= $2::timestamptz)
               GROUP BY entity_type ORDER BY count DESC LIMIT 50"#,
        )
        .bind(&params.start_date)
        .bind(&params.end_date)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, metric = "by_group", "系统审计按空列表返回");
            Vec::new()
        }),
        "user" => sqlx::query_as(
            r#"SELECT COALESCE(user_name, user_id::text, 'unknown') as key, COUNT(*) as count
               FROM public.audit_logs
               WHERE ($1::timestamptz IS NULL OR created_at >= $1::timestamptz)
                 AND ($2::timestamptz IS NULL OR created_at <= $2::timestamptz)
               GROUP BY key ORDER BY count DESC LIMIT 50"#,
        )
        .bind(&params.start_date)
        .bind(&params.end_date)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, metric = "count", "系统审计按空列表返回");
            Vec::new()
        }),
        "date" => sqlx::query_as(
            r#"SELECT created_at::date::text as key, COUNT(*) as count FROM public.audit_logs
               WHERE ($1::timestamptz IS NULL OR created_at >= $1::timestamptz)
                 AND ($2::timestamptz IS NULL OR created_at <= $2::timestamptz)
               GROUP BY key ORDER BY key DESC LIMIT 50"#,
        )
        .bind(&params.start_date)
        .bind(&params.end_date)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, metric = "count", "系统审计按空列表返回");
            Vec::new()
        }),
        _ => Vec::new(),
    };

    let mut group_map = serde_json::Map::new();
    for (key, count) in by_group {
        group_map.insert(key, serde_json::json!(count));
    }

    let _ = scope.commit().await;

    ApiResponse::success(
        serde_json::json!({
            "total": total,
            "success": success_count,
            "failed": failed_count,
            "success_rate": if total > 0 { (success_count as f64 / total as f64) * 100.0 } else { 0.0 },
            "by_group": Value::Object(group_map),
        }),
        "查询成功",
    )
}
