//! 审计日志查询与导出 handler
//!
//! 提供以下能力：
//! - 通用审计日志查询（public.audit_logs / public.permission_audit_logs / core.login_logs）
//! - 通用审计日志统计
//! - 通用审计日志导出（CSV / JSON）
//!
//! 统一 API 路径：`/api/core/iam/v1/audit/*`

use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::AppState;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::api_success;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::scope::ScopedTxn;

// ==================== 数据模型 ====================

/// 审计日志统一条目
///
/// 三张来源表的 `id` / `user_id` 类型不一致（`audit_logs`、`core_login_logs` 为 uuid，
/// `permission_audit_logs` 为 bigint / varchar），因此统一在 SQL 内 `::text` 收敛为
/// 字符串，结构体不再绑定 Uuid，避免 `query_as` 解码失败被 `unwrap_or_default` 吞成空列表。
/// 线上 JSON 形态不变（uuid 与 bigint 序列化后都是字符串）。
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AuditLogEntry {
    pub id: String,
    pub source: String,
    pub tenant_id: Option<Uuid>,
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub action: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<Uuid>,
    pub resource: Option<String>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub status: Option<String>,
    pub success: Option<bool>,
    pub error_message: Option<String>,
    pub details: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct AuditLogQueryParams {
    pub source: Option<String>,
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub action: Option<String>,
    pub entity_type: Option<String>,
    /// 实体 ID 过滤（audit_logs.entity_id，uuid）。
    ///
    /// 与 `entity_type` 成对使用；非 uuid 的取值由调用方提前拒绝，避免
    /// `entity_id = $n::uuid` 在库内抛类型错误被当成 500。
    pub entity_id: Option<Uuid>,
    pub resource: Option<String>,
    pub status: Option<String>,
    pub success: Option<bool>,
    pub ip_address: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct PaginatedAuditLogs {
    pub items: Vec<AuditLogEntry>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Serialize)]
pub struct AuditLogStats {
    pub total: i64,
    pub today_total: i64,
    pub success_total: i64,
    pub failure_total: i64,
    pub by_action: Vec<AuditLogCount>,
    pub by_source: Vec<AuditLogCount>,
    pub by_user: Vec<AuditLogCount>,
    pub trend: Vec<AuditLogTrend>,
}

#[derive(Debug, Serialize)]
pub struct AuditLogCount {
    pub key: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct AuditLogTrend {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Deserialize)]
pub struct ExportQueryParams {
    pub source: Option<String>,
    pub format: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub action: Option<String>,
    pub status: Option<String>,
    pub user_id: Option<String>,
    pub search: Option<String>,
}

/// 访问审计列表/导出查询参数。
///
/// 只声明 `public.audit_logs` 真实支持的过滤条件：`module`（该表无此列）与
/// `trace_id`（该表无此列，此前被错误映射到 `resource` 从而静默失效）一律不再
/// 出现在契约里，避免前端传了参数却拿全量数据。
#[derive(Debug, Deserialize, Default)]
pub struct AccessLogQuery {
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub operation: Option<String>,
    pub resource_type: Option<String>,
    pub resource_id: Option<String>,
    pub success: Option<bool>,
    pub search: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    /// 导出格式（csv / json），仅导出端点使用；默认 csv。
    pub format: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl AccessLogQuery {
    /// 收敛为 `audit_logs` 来源的统一查询参数。
    ///
    /// `resource_id` 必须是 uuid（`entity_id = $n::uuid` 需要）；非法取值返回
    /// 可直接转 400 的中文原因，不允许落到库内变成 500。
    pub fn into_audit_params(&self) -> Result<AuditLogQueryParams, String> {
        let entity_id = match self.resource_id.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(raw) => Some(
                Uuid::parse_str(raw)
                    .map_err(|_| format!("resource_id 必须是实体 UUID，收到：{raw}"))?,
            ),
        };
        Ok(AuditLogQueryParams {
            source: Some("audit_logs".to_string()),
            user_id: self.user_id.clone(),
            username: self.user_name.clone(),
            action: self.operation.clone(),
            entity_type: self.resource_type.clone(),
            entity_id,
            resource: None,
            status: None,
            success: self.success,
            ip_address: None,
            start_date: self.start_time.clone(),
            end_date: self.end_time.clone(),
            search: self.search.clone(),
            page: self.page,
            page_size: self.page_size,
        })
    }
}

/// 权限变更审计（`public.permission_audit_logs`）查询参数。
///
/// 该表只有 user_id / action / changed_at / old_value / new_value 可过滤，
/// 没有 `change_type`、`role_id`、`permission_id` 等列——这些参数不再出现在契约里。
#[derive(Debug, Deserialize, Default)]
pub struct PermissionChangeQuery {
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub operation: Option<String>,
    pub search: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    /// 导出格式（csv / json），仅导出端点使用；默认 csv。
    pub format: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl PermissionChangeQuery {
    pub fn into_audit_params(&self) -> AuditLogQueryParams {
        AuditLogQueryParams {
            source: Some("permission_audit_logs".to_string()),
            user_id: self.user_id.clone(),
            username: self.user_name.clone(),
            action: self.operation.clone(),
            entity_type: None,
            entity_id: None,
            resource: None,
            status: None,
            success: None,
            ip_address: None,
            start_date: self.start_time.clone(),
            end_date: self.end_time.clone(),
            search: self.search.clone(),
            page: self.page,
            page_size: self.page_size,
        }
    }
}

/// 访问审计统计查询参数（`audit_logs` 统计当前只支持时间区间）。
#[derive(Debug, Deserialize, Default)]
pub struct AccessLogStatsQuery {
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

// ==================== Handler ====================

const ALLOWED_SOURCES: &[&str] = &["audit_logs", "permission_audit_logs", "login_logs"];

/// 解析审计来源。
///
/// B390：未知来源不再静默回落成 `audit_logs` —— 前端拼错 source（或传了别的模块的表名）
/// 会拿到"看起来正常但其实是另一张表"的列表，属于典型假成功。现在返回 Err，由 handler 转 400。
fn resolve_source(source: Option<&str>) -> Result<&'static str, String> {
    match source {
        None | Some("") | Some("audit_logs") => Ok("audit_logs"),
        Some("permission_audit_logs") => Ok("permission_audit_logs"),
        Some("login_logs") => Ok("login_logs"),
        Some(other) => Err(format!(
            "不支持的审计来源：{other}（可选 audit_logs / permission_audit_logs / login_logs）"
        )),
    }
}

fn clamp_pagination(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 200);
    (page, page_size)
}

fn parse_datetime(value: Option<&str>) -> Option<DateTime<Utc>> {
    value.and_then(|s| {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            Some(dt.with_timezone(&Utc))
        } else if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
            Some(Utc.from_utc_datetime(&naive))
        } else if let Ok(date) = s.parse::<chrono::NaiveDate>() {
            Some(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?))
        } else {
            None
        }
    })
}

/// 子查询级 savepoint：语句失败只回滚到该点，不 abort 整条请求事务。
///
/// 请求事务由 `tenant_middleware` 持有，任一语句报错都会让整条事务进入 aborted 状态，
/// 后续查询全部失败。审计统计一次要跑多个互相独立的子查询，必须逐个隔离。
async fn sp_begin(scope: &mut ScopedTxn<'_>, name: &'static str) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(format!("SAVEPOINT {name}")))
        .execute(&mut *scope)
        .await
        .map(|_| ())
}

/// 子查询级 savepoint 收尾：成功则释放，失败则回滚到保存点后再释放。
async fn sp_finish(scope: &mut ScopedTxn<'_>, name: &'static str, ok: bool) {
    let stmt = if ok {
        format!("RELEASE SAVEPOINT {name}")
    } else {
        format!("ROLLBACK TO SAVEPOINT {name}")
    };
    if let Err(e) = sqlx::query(sqlx::AssertSqlSafe(stmt))
        .execute(&mut *scope)
        .await
    {
        tracing::warn!(savepoint = name, error = %e, "审计子查询 savepoint 收尾失败");
        return;
    }
    if !ok {
        if let Err(e) = sqlx::query(sqlx::AssertSqlSafe(format!("RELEASE SAVEPOINT {name}")))
            .execute(&mut *scope)
            .await
        {
            tracing::warn!(savepoint = name, error = %e, "审计子查询 savepoint 释放失败");
        }
    }
}

/// 查询审计日志
#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:audit"])),
    path = "/iam/v1/audit/logs",
    tag = "Core-Audit",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn query_audit_logs(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<AuditLogQueryParams>,
) -> ApiResponse<PaginatedAuditLogs> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("审计查询作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };

    let source = match resolve_source(params.source.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let (page, page_size) = clamp_pagination(params.page, params.page_size);
    let offset = (page - 1) * page_size;

    let start_date = parse_datetime(params.start_date.as_deref());
    let end_date = parse_datetime(params.end_date.as_deref());

    let (items, total) = match source {
        "permission_audit_logs" => {
            if let Err(e) = sp_begin(&mut scope, "sp_perm_total").await {
                tracing::error!(savepoint = "sp_perm_total", error = %e, "审计查询 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.logs.permission.total.savepoint",
                    e,
                ));
            }
            let total = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM public.permission_audit_logs
                WHERE ($1::text IS NULL OR user_id = $1::text)
                  AND ($2::text IS NULL OR action = $2)
                  AND ($3::timestamptz IS NULL OR changed_at >= $3)
                  AND ($4::timestamptz IS NULL OR changed_at <= $4)
                  AND ($5::text IS NULL OR COALESCE(action, '') ILIKE '%' || $5 || '%'
                       OR COALESCE(old_value::text, '') ILIKE '%' || $5 || '%'
                       OR COALESCE(new_value::text, '') ILIKE '%' || $5 || '%')
                "#,
            )
            // 该表 user_id 为 varchar：按原始文本绑定，先解析 Uuid 会丢掉非 uuid 用户 id。
            .bind(params.user_id.as_deref())
            .bind(params.action.as_deref())
            .bind(start_date)
            .bind(end_date)
            .bind(params.search.as_deref())
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_perm_total", total.is_ok()).await;
            let total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计日志计数失败（permission_audit_logs）");
                    return ApiResponse::from(TopemsError::internal(
                        "audit.logs.permission.total",
                        e,
                    ));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_perm_items").await {
                tracing::error!(savepoint = "sp_perm_items", error = %e, "审计查询 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.logs.permission.items.savepoint",
                    e,
                ));
            }
            let items = sqlx::query_as::<_, AuditLogEntry>(
                r#"
                SELECT
                    id::text AS id,
                    'permission_audit_logs' AS source,
                    tenant_id,
                    user_id::text AS user_id,
                    changed_by AS username,
                    action,
                    NULL::text AS entity_type,
                    NULL::uuid AS entity_id,
                    NULL::text AS resource,
                    host(ip_address) AS ip_address,
                    user_agent,
                    NULL::text AS status,
                    NULL::bool AS success,
                    NULL::text AS error_message,
                    jsonb_build_object(
                        'old_value', old_value,
                        'new_value', new_value
                    ) AS details,
                    changed_at AS created_at
                FROM public.permission_audit_logs
                WHERE ($1::text IS NULL OR user_id = $1::text)
                  AND ($2::text IS NULL OR action = $2)
                  AND ($3::timestamptz IS NULL OR changed_at >= $3)
                  AND ($4::timestamptz IS NULL OR changed_at <= $4)
                  AND ($5::text IS NULL OR COALESCE(action, '') ILIKE '%' || $5 || '%'
                       OR COALESCE(old_value::text, '') ILIKE '%' || $5 || '%'
                       OR COALESCE(new_value::text, '') ILIKE '%' || $5 || '%')
                ORDER BY changed_at DESC
                LIMIT $6 OFFSET $7
                "#,
            )
            .bind(params.user_id.as_deref())
            .bind(params.action.as_deref())
            .bind(start_date)
            .bind(end_date)
            .bind(params.search.as_deref())
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_perm_items", items.is_ok()).await;
            let items = match items {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(source = "permission_audit_logs", error = %e, "审计列表行解码失败");
                    return ApiResponse::from(TopemsError::internal(
                        "audit.logs.permission.items",
                        e,
                    ));
                }
            };

            (items, total)
        }
        "login_logs" => {
            if let Err(e) = sp_begin(&mut scope, "sp_login_total").await {
                tracing::error!(savepoint = "sp_login_total", error = %e, "审计查询 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.logs.login.total.savepoint",
                    e,
                ));
            }
            let total = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM public.core_login_logs
                WHERE ($1::uuid IS NULL OR user_id = $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR username ILIKE '%' || $3 || '%')
                  AND ($4::text IS NULL OR ip_address = $4)
                  AND ($5::timestamptz IS NULL OR login_time >= $5)
                  AND ($6::timestamptz IS NULL OR login_time <= $6)
                "#,
            )
            .bind(
                params
                    .user_id
                    .as_deref()
                    .and_then(|s| Uuid::parse_str(s).ok()),
            )
            .bind(params.status.as_deref())
            .bind(params.username.as_deref())
            .bind(params.ip_address.as_deref())
            .bind(start_date)
            .bind(end_date)
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_login_total", total.is_ok()).await;
            let total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计日志计数失败（core_login_logs）");
                    return ApiResponse::from(TopemsError::internal("audit.logs.login.total", e));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_login_items").await {
                tracing::error!(savepoint = "sp_login_items", error = %e, "审计查询 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.logs.login.items.savepoint",
                    e,
                ));
            }
            let items = sqlx::query_as::<_, AuditLogEntry>(
                r#"
                SELECT
                    id::text AS id,
                    'login_logs' AS source,
                    tenant_id,
                    user_id::text AS user_id,
                    username,
                    'login' AS action,
                    NULL::text AS entity_type,
                    NULL::uuid AS entity_id,
                    '/api/core/iam/auth/login' AS resource,
                    ip_address,
                    user_agent,
                    status,
                    (status = 'success') AS success,
                    error_message,
                    jsonb_build_object(
                        'login_time', login_time
                    ) AS details,
                    COALESCE(login_time, created_at) AS created_at
                FROM public.core_login_logs
                WHERE ($1::uuid IS NULL OR user_id = $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR username ILIKE '%' || $3 || '%')
                  AND ($4::text IS NULL OR ip_address = $4)
                  AND ($5::timestamptz IS NULL OR login_time >= $5)
                  AND ($6::timestamptz IS NULL OR login_time <= $6)
                ORDER BY login_time DESC
                LIMIT $7 OFFSET $8
                "#,
            )
            .bind(
                params
                    .user_id
                    .as_deref()
                    .and_then(|s| Uuid::parse_str(s).ok()),
            )
            .bind(params.status.as_deref())
            .bind(params.username.as_deref())
            .bind(params.ip_address.as_deref())
            .bind(start_date)
            .bind(end_date)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_login_items", items.is_ok()).await;
            let items = match items {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(source = "login_logs", error = %e, "审计列表行解码失败");
                    return ApiResponse::from(TopemsError::internal("audit.logs.login.items", e));
                }
            };

            (items, total)
        }
        _ => {
            // 复用函数入口已开启的作用域：此处再开一个会同时占用两条连接，
            // 嵌入模式共享池额度紧张时 acquire 超时 → 访问审计查询稳定 500。
            if let Err(e) = sp_begin(&mut scope, "sp_audit_total").await {
                tracing::error!(savepoint = "sp_audit_total", error = %e, "审计查询 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.logs.audit.total.savepoint",
                    e,
                ));
            }
            let total = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM public.audit_logs
                WHERE deleted_at IS NULL
                  AND ($1::text IS NULL OR user_id::text = $1)
                  AND ($2::text IS NULL OR action = $2)
                  AND ($3::text IS NULL OR entity_type = $3)
                  AND ($4::text IS NULL OR status = $4)
                  AND ($5::text IS NULL OR ip_address = $5)
                  AND ($6::timestamptz IS NULL OR created_at >= $6)
                  AND ($7::timestamptz IS NULL OR created_at <= $7)
                  AND ($8::text IS NULL OR COALESCE(user_name, '') ILIKE '%' || $8 || '%'
                       OR COALESCE(action, '') ILIKE '%' || $8 || '%'
                       OR COALESCE(entity_type, '') ILIKE '%' || $8 || '%')
                  AND ($9::uuid IS NULL OR entity_id = $9)
                "#,
            )
            .bind(params.user_id.as_deref())
            .bind(params.action.as_deref())
            .bind(params.entity_type.as_deref())
            .bind(params.status.as_deref())
            .bind(params.ip_address.as_deref())
            .bind(start_date)
            .bind(end_date)
            .bind(params.search.as_deref())
            .bind(params.entity_id)
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_audit_total", total.is_ok()).await;
            let total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计日志计数失败（audit_logs）");
                    return ApiResponse::from(TopemsError::internal("audit.logs.audit.total", e));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_audit_items").await {
                tracing::error!(savepoint = "sp_audit_items", error = %e, "审计查询 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.logs.audit.items.savepoint",
                    e,
                ));
            }
            let items = sqlx::query_as::<_, AuditLogEntry>(
                r#"
                SELECT
                    id::text AS id,
                    'audit_logs' AS source,
                    NULL::uuid AS tenant_id,
                    -- v69 后 public.audit_logs.user_id 为 uuid；旧 text 正则守卫 user_id ~ '...'
                    -- 会触发 "operator does not exist: uuid ~ unknown"，导致行查询被 unwrap_or_default 吞成空列表。
                    user_id::text AS user_id,
                    user_name AS username,
                    action,
                    entity_type,
                    entity_id,
                    NULL::text AS resource,
                    ip_address,
                    user_agent,
                    status,
                    (status = 'success') AS success,
                    error_message,
                    jsonb_build_object(
                        'request_details', request_details,
                        'response_details', response_details,
                        'entity_ids', entity_ids
                    ) AS details,
                    created_at
                FROM public.audit_logs
                WHERE deleted_at IS NULL
                  AND ($1::text IS NULL OR user_id::text = $1)
                  AND ($2::text IS NULL OR action = $2)
                  AND ($3::text IS NULL OR entity_type = $3)
                  AND ($4::text IS NULL OR status = $4)
                  AND ($5::text IS NULL OR ip_address = $5)
                  AND ($6::timestamptz IS NULL OR created_at >= $6)
                  AND ($7::timestamptz IS NULL OR created_at <= $7)
                  AND ($8::text IS NULL OR COALESCE(user_name, '') ILIKE '%' || $8 || '%'
                       OR COALESCE(action, '') ILIKE '%' || $8 || '%'
                       OR COALESCE(entity_type, '') ILIKE '%' || $8 || '%')
                  AND ($9::uuid IS NULL OR entity_id = $9)
                ORDER BY created_at DESC
                LIMIT $10 OFFSET $11
                "#,
            )
            .bind(params.user_id.as_deref())
            .bind(params.action.as_deref())
            .bind(params.entity_type.as_deref())
            .bind(params.status.as_deref())
            .bind(params.ip_address.as_deref())
            .bind(start_date)
            .bind(end_date)
            .bind(params.search.as_deref())
            .bind(params.entity_id)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_audit_items", items.is_ok()).await;
            let items = match items {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(source = "audit_logs", error = %e, "审计列表行解码失败");
                    return ApiResponse::from(TopemsError::internal("audit.logs.audit.items", e));
                }
            };

            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "审计查询作用域提交失败");
                return ApiResponse::from(TopemsError::internal("audit.logs.audit.commit", e));
            }

            (items, total)
        }
    };

    api_success(PaginatedAuditLogs {
        items,
        total,
        page,
        page_size,
    })
}

/// 审计日志统计
#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:audit"])),
    path = "/iam/v1/audit/logs/stats",
    tag = "Core-Audit",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_audit_log_stats(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<AuditLogQueryParams>,
) -> ApiResponse<AuditLogStats> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("审计统计作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };

    let source = match resolve_source(params.source.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let start_date = parse_datetime(params.start_date.as_deref());
    let end_date = parse_datetime(params.end_date.as_deref());

    let mut stats = AuditLogStats {
        total: 0,
        today_total: 0,
        success_total: 0,
        failure_total: 0,
        by_action: Vec::new(),
        by_source: Vec::new(),
        by_user: Vec::new(),
        trend: Vec::new(),
    };

    match source {
        "permission_audit_logs" => {
            if let Err(e) = sp_begin(&mut scope, "sp_stat_perm_total").await {
                tracing::error!(savepoint = "sp_stat_perm_total", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.permission.total.savepoint",
                    e,
                ));
            }
            let total = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.permission_audit_logs WHERE ($1::timestamptz IS NULL OR changed_at >= $1) AND ($2::timestamptz IS NULL OR changed_at <= $2)",
            )
            .bind(start_date)
            .bind(end_date)
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_perm_total", total.is_ok()).await;
            stats.total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计统计计数失败（permission_audit_logs）");
                    return ApiResponse::from(TopemsError::internal(
                        "audit.stats.permission.total",
                        e,
                    ));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_stat_perm_today").await {
                tracing::error!(savepoint = "sp_stat_perm_today", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.permission.today.savepoint",
                    e,
                ));
            }
            let today = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.permission_audit_logs WHERE changed_at >= CURRENT_DATE",
            )
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_perm_today", today.is_ok()).await;
            stats.today_total = match today {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计今日计数失败（permission_audit_logs）");
                    return ApiResponse::from(TopemsError::internal(
                        "audit.stats.permission.today",
                        e,
                    ));
                }
            };

            // 释放连接后再调用辅助查询（辅助函数内部自成作用域），
            // 否则单请求同时占用两条连接，小池下会 acquire 超时表现为请求挂死。
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "审计统计作用域提交失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.permission.commit",
                    e,
                ));
            }
            drop(guard);

            stats.by_action = match load_top_by_column(
                &state,
                "public.permission_audit_logs",
                "action",
                start_date,
                end_date,
                &txn_arc,
            )
            .await
            {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
            stats.by_user = match load_permission_top_users(&state, &txn_arc).await {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
        }
        "login_logs" => {
            if let Err(e) = sp_begin(&mut scope, "sp_stat_login_total").await {
                tracing::error!(savepoint = "sp_stat_login_total", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.login.total.savepoint",
                    e,
                ));
            }
            let total = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.core_login_logs WHERE ($1::timestamptz IS NULL OR login_time >= $1) AND ($2::timestamptz IS NULL OR login_time <= $2)",
            )
            .bind(start_date)
            .bind(end_date)
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_login_total", total.is_ok()).await;
            stats.total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "登录统计计数失败");
                    return ApiResponse::from(TopemsError::internal("audit.stats.login.total", e));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_stat_login_today").await {
                tracing::error!(savepoint = "sp_stat_login_today", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.login.today.savepoint",
                    e,
                ));
            }
            let today = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.core_login_logs WHERE login_time >= CURRENT_DATE",
            )
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_login_today", today.is_ok()).await;
            stats.today_total = match today {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "登录今日计数失败");
                    return ApiResponse::from(TopemsError::internal("audit.stats.login.today", e));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_stat_login_success").await {
                tracing::error!(savepoint = "sp_stat_login_success", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.login.success.savepoint",
                    e,
                ));
            }
            let success = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.core_login_logs WHERE status = 'success'",
            )
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_login_success", success.is_ok()).await;
            stats.success_total = match success {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "登录成功计数失败");
                    return ApiResponse::from(TopemsError::internal(
                        "audit.stats.login.success",
                        e,
                    ));
                }
            };

            stats.failure_total = stats.total - stats.success_total;

            // 同上：先释放连接，再走辅助查询。
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "审计统计作用域提交失败");
                return ApiResponse::from(TopemsError::internal("audit.stats.login.commit", e));
            }
            drop(guard);

            stats.by_user = match load_login_top_users(&state, &txn_arc).await {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
        }
        _ => {
            // 复用函数入口已开启的作用域：此处再开一个会同时占用两条连接，
            // 嵌入模式共享池额度紧张时 acquire 超时 → 访问审计统计稳定 500。
            if let Err(e) = sp_begin(&mut scope, "sp_stat_audit_total").await {
                tracing::error!(savepoint = "sp_stat_audit_total", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.audit.total.savepoint",
                    e,
                ));
            }
            let total = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.audit_logs WHERE deleted_at IS NULL AND ($1::timestamptz IS NULL OR created_at >= $1) AND ($2::timestamptz IS NULL OR created_at <= $2)",
            )
            .bind(start_date)
            .bind(end_date)
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_audit_total", total.is_ok()).await;
            stats.total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计统计计数失败（audit_logs）");
                    return ApiResponse::from(TopemsError::internal("audit.stats.audit.total", e));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_stat_audit_today").await {
                tracing::error!(savepoint = "sp_stat_audit_today", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.audit.today.savepoint",
                    e,
                ));
            }
            let today = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.audit_logs WHERE deleted_at IS NULL AND created_at >= CURRENT_DATE",
            )
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_audit_today", today.is_ok()).await;
            stats.today_total = match today {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计今日计数失败（audit_logs）");
                    return ApiResponse::from(TopemsError::internal("audit.stats.audit.today", e));
                }
            };

            if let Err(e) = sp_begin(&mut scope, "sp_stat_audit_success").await {
                tracing::error!(savepoint = "sp_stat_audit_success", error = %e, "审计统计 savepoint 创建失败");
                return ApiResponse::from(TopemsError::internal(
                    "audit.stats.audit.success.savepoint",
                    e,
                ));
            }
            let success = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM public.audit_logs WHERE deleted_at IS NULL AND status = 'success'",
            )
            .fetch_one(&mut scope)
            .await;
            sp_finish(&mut scope, "sp_stat_audit_success", success.is_ok()).await;
            stats.success_total = match success {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "审计成功计数失败（audit_logs）");
                    return ApiResponse::from(TopemsError::internal(
                        "audit.stats.audit.success",
                        e,
                    ));
                }
            };

            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "审计统计作用域提交失败");
                return ApiResponse::from(TopemsError::internal("audit.stats.audit.commit", e));
            }
            drop(guard);

            stats.failure_total = stats.total - stats.success_total;

            stats.by_action = match load_top_by_column(
                &state,
                "public.audit_logs",
                "action",
                start_date,
                end_date,
                &txn_arc,
            )
            .await
            {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
            stats.by_user = match load_audit_top_users(&state, &txn_arc).await {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(e),
            };
        }
    }

    // 三张来源表各自真实计数（此前硬编码 0，前端来源分布永远为空）。
    stats.by_source = match load_source_counts(&state, start_date, end_date, &txn_arc).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    stats.trend = match load_trend(&state, source, start_date, end_date, &txn_arc).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    api_success(stats)
}

async fn load_top_by_column(
    state: &AppState,
    table: &str,
    column: &str,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<AuditLogCount>, TopemsError> {
    // 三张来源表的时间列不同：permission 是 changed_at、登录是 login_time、其余 created_at。
    // 此前只区分 login / 其他，permission 统计引用了不存在的 created_at 列，
    // 语句报错后整条请求事务进入 aborted，连带 trend 等后续子查询全部失败。
    let date_col = if table.contains("permission_audit_logs") {
        "changed_at"
    } else if table.contains("login") {
        "login_time"
    } else {
        "created_at"
    };
    // audit_logs 有软删列；permission_audit_logs / login_logs 无 deleted_at，保持原样
    let deleted_filter = if table == "public.audit_logs" {
        "AND deleted_at IS NULL"
    } else {
        ""
    };
    let sql = format!(
        r#"
        SELECT COALESCE({column}, 'unknown') AS key, COUNT(*) AS count
        FROM {table}
        WHERE ($1::timestamptz IS NULL OR {date_col} >= $1)
          AND ($2::timestamptz IS NULL OR {date_col} <= $2)
          {deleted_filter}
        GROUP BY {column}
        ORDER BY count DESC
        LIMIT 10
        "#,
        column = column,
        table = table,
        date_col = date_col,
        deleted_filter = deleted_filter,
    );
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return Err(TopemsError::internal("audit.stats.top_action", e));
        }
    };
    sp_begin(&mut scope, "sp_top_by_column")
        .await
        .map_err(|e| TopemsError::internal("audit.stats.top_action.savepoint", e))?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(start_date)
        .bind(end_date)
        .fetch_all(&mut scope)
        .await;
    sp_finish(&mut scope, "sp_top_by_column", rows.is_ok()).await;
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, context = "audit.stats.top_action.commit", "审计统计作用域提交失败");
        return Err(TopemsError::internal("audit.stats.top_action.commit", e));
    }
    let rows = rows.map_err(|e| {
        tracing::error!(table = table, column = column, error = %e, "审计 top 统计查询失败");
        TopemsError::internal("audit.stats.top_action", e)
    })?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let key = row.try_get::<String, _>("key").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.key.decode", "审计统计 key 解码失败");
            TopemsError::internal("audit.stats.key.decode", e)
        })?;
        let count = row.try_get::<i64, _>("count").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.top_action.decode", "审计统计行解码失败");
            TopemsError::internal("audit.stats.top_action.decode", e)
        })?;
        out.push(AuditLogCount { key, count });
    }
    Ok(out)
}

async fn load_audit_top_users(
    state: &AppState,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<AuditLogCount>, TopemsError> {
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return Err(TopemsError::internal("audit.stats.audit_by_user", e));
        }
    };
    sp_begin(&mut scope, "sp_audit_top_users")
        .await
        .map_err(|e| TopemsError::internal("audit.stats.audit_by_user.savepoint", e))?;
    let rows = sqlx::query(
        r#"
        SELECT COALESCE(user_name, user_id::text, 'unknown') AS key, COUNT(*) AS count
        FROM public.audit_logs
        WHERE deleted_at IS NULL
          AND created_at >= NOW() - INTERVAL '30 days'
        GROUP BY user_name, user_id
        ORDER BY count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&mut scope)
    .await;
    sp_finish(&mut scope, "sp_audit_top_users", rows.is_ok()).await;
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, context = "audit.stats.audit_by_user.commit", "审计统计作用域提交失败");
        return Err(TopemsError::internal("audit.stats.audit_by_user.commit", e));
    }
    let rows = rows.map_err(|e| {
        tracing::error!(error = %e, "审计 by_user 统计查询失败");
        TopemsError::internal("audit.stats.audit_by_user", e)
    })?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let key = row.try_get::<String, _>("key").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.key.decode", "审计统计 key 解码失败");
            TopemsError::internal("audit.stats.key.decode", e)
        })?;
        let count = row.try_get::<i64, _>("count").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.audit_by_user.decode", "审计统计行解码失败");
            TopemsError::internal("audit.stats.audit_by_user.decode", e)
        })?;
        out.push(AuditLogCount { key, count });
    }
    Ok(out)
}

async fn load_login_top_users(
    state: &AppState,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<AuditLogCount>, TopemsError> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return Err(TopemsError::internal("audit.stats.login_by_user", e));
        }
    };
    sp_begin(&mut scope, "sp_login_top_users")
        .await
        .map_err(|e| TopemsError::internal("audit.stats.login_by_user.savepoint", e))?;
    let rows = sqlx::query(
        r#"
        SELECT username AS key, COUNT(*) AS count
        FROM public.core_login_logs
        WHERE login_time >= NOW() - INTERVAL '30 days'
        GROUP BY username
        ORDER BY count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&mut scope)
    .await;
    sp_finish(&mut scope, "sp_login_top_users", rows.is_ok()).await;
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, context = "audit.stats.login_by_user.commit", "审计统计作用域提交失败");
        return Err(TopemsError::internal("audit.stats.login_by_user.commit", e));
    }
    let rows = rows.map_err(|e| {
        tracing::error!(error = %e, "登录 by_user 统计查询失败");
        TopemsError::internal("audit.stats.login_by_user", e)
    })?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let key = row.try_get::<String, _>("key").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.key.decode", "审计统计 key 解码失败");
            TopemsError::internal("audit.stats.key.decode", e)
        })?;
        let count = row.try_get::<i64, _>("count").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.login_by_user.decode", "审计统计行解码失败");
            TopemsError::internal("audit.stats.login_by_user.decode", e)
        })?;
        out.push(AuditLogCount { key, count });
    }
    Ok(out)
}

/// permission_audit_logs 的操作人 top：该表没有 username，操作人是 changed_by。
async fn load_permission_top_users(
    state: &AppState,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<AuditLogCount>, TopemsError> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return Err(TopemsError::internal("audit.stats.permission_by_user", e));
        }
    };
    sp_begin(&mut scope, "sp_perm_top_users")
        .await
        .map_err(|e| TopemsError::internal("audit.stats.permission_by_user.savepoint", e))?;
    let rows = sqlx::query(
        r#"
        SELECT COALESCE(changed_by, user_id::text, 'unknown') AS key, COUNT(*) AS count
        FROM public.permission_audit_logs
        WHERE changed_at >= NOW() - INTERVAL '30 days'
        GROUP BY changed_by, user_id
        ORDER BY count DESC
        LIMIT 10
        "#,
    )
    .fetch_all(&mut scope)
    .await;
    sp_finish(&mut scope, "sp_perm_top_users", rows.is_ok()).await;
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, context = "audit.stats.permission_by_user.commit", "审计统计作用域提交失败");
        return Err(TopemsError::internal(
            "audit.stats.permission_by_user.commit",
            e,
        ));
    }
    let rows = rows.map_err(|e| {
        tracing::error!(error = %e, "权限 by_user 统计查询失败");
        TopemsError::internal("audit.stats.permission_by_user", e)
    })?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let key = row.try_get::<String, _>("key").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.key.decode", "审计统计 key 解码失败");
            TopemsError::internal("audit.stats.key.decode", e)
        })?;
        let count = row.try_get::<i64, _>("count").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.permission_by_user.decode", "审计统计行解码失败");
            TopemsError::internal("audit.stats.permission_by_user.decode", e)
        })?;
        out.push(AuditLogCount { key, count });
    }
    Ok(out)
}

/// 三张来源表各自的真实计数（取代此前硬编码全 0）。
async fn load_source_counts(
    state: &AppState,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<AuditLogCount>, TopemsError> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return Err(TopemsError::internal("audit.stats.by_source", e));
        }
    };

    let mut out = Vec::with_capacity(ALLOWED_SOURCES.len());
    for (idx, source) in ALLOWED_SOURCES.iter().enumerate() {
        let (table, date_col, deleted_filter) = match *source {
            "permission_audit_logs" => ("public.permission_audit_logs", "changed_at", ""),
            "login_logs" => ("public.core_login_logs", "login_time", ""),
            _ => ("public.audit_logs", "created_at", "AND deleted_at IS NULL"),
        };
        let sql = format!(
            "SELECT COUNT(*) FROM {table} \
             WHERE ($1::timestamptz IS NULL OR {date_col} >= $1) \
               AND ($2::timestamptz IS NULL OR {date_col} <= $2) {deleted_filter}"
        );
        let sp = match idx {
            0 => "sp_by_source_0",
            1 => "sp_by_source_1",
            _ => "sp_by_source_2",
        };
        sp_begin(&mut scope, sp)
            .await
            .map_err(|e| TopemsError::internal("audit.stats.by_source.savepoint", e))?;
        let count = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(start_date)
            .bind(end_date)
            .fetch_one(&mut scope)
            .await
            .and_then(|row| row.try_get::<i64, _>(0));
        sp_finish(&mut scope, sp, count.is_ok()).await;
        let count = count.map_err(|e| {
            tracing::error!(source = *source, error = %e, context = "audit.stats.by_source", "审计来源计数失败");
            TopemsError::internal("audit.stats.by_source", e)
        })?;
        out.push(AuditLogCount {
            key: (*source).to_string(),
            count,
        });
    }

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, context = "audit.stats.by_source.commit", "审计统计作用域提交失败");
        return Err(TopemsError::internal("audit.stats.by_source.commit", e));
    }
    Ok(out)
}

async fn load_trend(
    state: &AppState,
    source: &str,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<AuditLogTrend>, TopemsError> {
    let (table, date_col) = match source {
        "permission_audit_logs" => ("public.permission_audit_logs", "changed_at"),
        // 必须显式 public：嵌入模式 search_path 为 flow, public，裸名会命中无数据的 flow 副本。
        "login_logs" => ("public.core_login_logs", "login_time"),
        _ => ("public.audit_logs", "created_at"),
    };
    // audit_logs 有软删列；permission_audit_logs / login_logs 无 deleted_at，保持原样
    let deleted_filter = if table == "public.audit_logs" {
        "AND deleted_at IS NULL"
    } else {
        ""
    };
    let sql = format!(
        r#"
        SELECT TO_CHAR(DATE_TRUNC('day', {date_col}), 'YYYY-MM-DD') AS date,
               COUNT(*)::bigint AS count
        FROM {table}
        WHERE ($1::timestamptz IS NULL OR {date_col} >= $1)
          AND ($2::timestamptz IS NULL OR {date_col} <= $2)
          {deleted_filter}
        GROUP BY DATE_TRUNC('day', {date_col})
        ORDER BY date
        "#,
        table = table,
        date_col = date_col,
        deleted_filter = deleted_filter,
    );
    let rows = {
        let mut guard = txn_arc.lock().await;
        let Some(txn) = guard.as_mut() else {
            tracing::error!("rls txn missing: RLS 事务中间件未注入");
            return Err(TopemsError::Internal("数据库事务上下文缺失".to_string()));
        };
        let mut scope = match state.db.scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("数据库作用域创建失败: {}", e);
                return Err(TopemsError::internal("audit.stats.trend", e));
            }
        };
        sp_begin(&mut scope, "sp_trend")
            .await
            .map_err(|e| TopemsError::internal("audit.stats.trend.savepoint", e))?;
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(start_date)
            .bind(end_date)
            .fetch_all(&mut scope)
            .await;
        sp_finish(&mut scope, "sp_trend", rows.is_ok()).await;
        if let Err(e) = scope.commit().await {
            tracing::error!(error = %e, context = "audit.stats.trend.commit", "审计统计作用域提交失败");
            return Err(TopemsError::internal("audit.stats.trend.commit", e));
        }
        rows
    };
    let rows = rows.map_err(|e| {
        tracing::error!(source = source, error = %e, "审计趋势查询失败");
        TopemsError::internal("audit.stats.trend", e)
    })?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let date = row.try_get::<String, _>("date").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.date.decode", "审计趋势日期解码失败");
            TopemsError::internal("audit.stats.date.decode", e)
        })?;
        let count = row.try_get::<i64, _>("count").map_err(|e| {
            tracing::error!(error = %e, context = "audit.stats.trend.decode", "审计趋势行解码失败");
            TopemsError::internal("audit.stats.trend.decode", e)
        })?;
        out.push(AuditLogTrend { date, count });
    }
    Ok(out)
}

/// 导出审计日志
///
/// 支持 CSV / JSON 两种格式。
pub async fn export_audit_logs(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<ExportQueryParams>,
) -> Result<Response, Response> {
    let source = match resolve_source(params.source.as_deref()) {
        Ok(v) => v,
        Err(msg) => {
            return Ok((
                StatusCode::BAD_REQUEST,
                Json(ApiResponse::<()>::from(TopemsError::ValidationFailed(msg))),
            )
                .into_response())
        }
    };
    let format = params.format.as_deref().unwrap_or("csv").to_lowercase();
    let start_date = parse_datetime(params.start_date.as_deref());
    let end_date = parse_datetime(params.end_date.as_deref());

    let items = fetch_export_rows(&state, source, &params, start_date, end_date, &txn_arc)
        .await
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<()>::from(TopemsError::Internal("查询审计日志失败".to_string())),
            )
                .into_response()
        })?;

    let (body, content_type, filename) = match format.as_str() {
        "json" => {
            let body = match serde_json::to_string_pretty(&items) {
                Ok(body) => body,
                Err(e) => {
                    tracing::error!(error = %e, context = "audit.export.json", "审计导出 JSON 序列化失败");
                    return Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::<()>::from(TopemsError::Internal(
                            "审计导出序列化失败".to_string(),
                        )),
                    )
                        .into_response());
                }
            };
            (
                body,
                "application/json; charset=utf-8".to_string(),
                format!("audit_logs_{}.json", source),
            )
        }
        _ => {
            let body = render_csv(&items);
            (
                body,
                "text/csv; charset=utf-8".to_string(),
                format!("audit_logs_{}.csv", source),
            )
        }
    };

    let mut response = (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", filename),
            ),
        ],
        body,
    )
        .into_response();

    response
        .headers_mut()
        .insert("x-audit-source", header::HeaderValue::from_static(source));
    response.headers_mut().insert(
        "x-audit-row-count",
        header::HeaderValue::from_str(&items.len().to_string())
            .unwrap_or(header::HeaderValue::from_static("0")),
    );
    Ok(response)
}

#[derive(Debug, Serialize)]
struct ExportRow {
    id: String,
    source: String,
    tenant_id: Option<String>,
    user_id: Option<String>,
    username: Option<String>,
    action: String,
    entity_type: Option<String>,
    entity_id: Option<String>,
    resource: Option<String>,
    ip_address: Option<String>,
    user_agent: Option<String>,
    status: Option<String>,
    success: Option<bool>,
    error_message: Option<String>,
    created_at: DateTime<Utc>,
}

async fn fetch_export_rows(
    state: &AppState,
    source: &str,
    params: &ExportQueryParams,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<ExportRow>, sqlx::Error> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return Err(sqlx::Error::Protocol("RLS 事务缺失：请求事务未注入".into()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("审计导出作用域创建失败: {}", e);
            return Err(e);
        }
    };

    let limit: i64 = 10_000;

    let rows: Vec<sqlx::postgres::PgRow> = match source {
        "permission_audit_logs" => {
            sqlx::query(
                r#"
                SELECT id, tenant_id, user_id, action, changed_by,
                       host(ip_address) AS ip_address, user_agent,
                       changed_at AS created_at
                FROM public.permission_audit_logs
                WHERE ($1::timestamptz IS NULL OR changed_at >= $1)
                  AND ($2::timestamptz IS NULL OR changed_at <= $2)
                  AND ($3::text IS NULL OR action = $3)
                  -- user_id 列为 varchar：须按 text 比较，避免计划期报
                  -- "operator does not exist: character varying = uuid"（历史 export 500 根因）。
                  AND ($4::text IS NULL OR user_id = $4)
                ORDER BY changed_at DESC
                LIMIT $5
                "#,
            )
            .bind(start_date)
            .bind(end_date)
            .bind(params.action.as_deref())
            .bind(params.user_id.as_deref())
            .bind(limit)
            .fetch_all(&mut scope)
            .await?
        }
        "login_logs" => {
            sqlx::query(
                r#"
                SELECT id, tenant_id, user_id, username, status, ip_address, user_agent,
                       error_message, login_time, created_at
                FROM public.core_login_logs
                WHERE ($1::timestamptz IS NULL OR login_time >= $1)
                  AND ($2::timestamptz IS NULL OR login_time <= $2)
                  AND ($3::text IS NULL OR status = $3)
                  AND ($4::uuid IS NULL OR user_id = $4)
                ORDER BY login_time DESC
                LIMIT $5
                "#,
            )
            .bind(start_date)
            .bind(end_date)
            .bind(params.status.as_deref())
            .bind(
                params
                    .user_id
                    .as_deref()
                    .and_then(|s| Uuid::parse_str(s).ok()),
            )
            .bind(limit)
            .fetch_all(&mut scope)
            .await?
        }
        _ => {
            // 复用 fetch_export_rows 入口已开启的作用域，避免同请求占用两条连接。
            let rows = sqlx::query(
                r#"
                SELECT id, user_id::text, user_name, action, entity_type, entity_id,
                       status, error_message, ip_address, user_agent, created_at
                FROM public.audit_logs
                WHERE deleted_at IS NULL
                  AND ($1::timestamptz IS NULL OR created_at >= $1)
                  AND ($2::timestamptz IS NULL OR created_at <= $2)
                  AND ($3::text IS NULL OR action = $3)
                  AND ($4::text IS NULL OR status = $4)
                  AND ($5::text IS NULL OR user_id::text = $5)
                ORDER BY created_at DESC
                LIMIT $6
                "#,
            )
            .bind(start_date)
            .bind(end_date)
            .bind(params.action.as_deref())
            .bind(params.status.as_deref())
            .bind(params.user_id.as_deref())
            .bind(limit)
            .fetch_all(&mut scope)
            .await?;
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, context = "audit.export.commit", "审计导出作用域提交失败");
                return Err(e);
            }
            rows
        }
    };

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let created_at: DateTime<Utc> = row
            .try_get::<DateTime<Utc>, _>("created_at")
            .or_else(|_| {
                row.try_get::<NaiveDateTime, _>("created_at")
                    .map(|d| Utc.from_utc_datetime(&d))
            })
            .map_err(|e| {
                tracing::error!(error = %e, context = "audit.export.created_at", "审计导出时间列解码失败");
                e
            })?;

        let entry = match source {
            "permission_audit_logs" => ExportRow {
                // prod permission_audit_logs.id 为 bigint（非 uuid）
                id: row.try_get::<i64, _>("id")?.to_string(),
                source: source.to_string(),
                tenant_id: row
                    .try_get::<Option<Uuid>, _>("tenant_id")?
                    .map(|v| v.to_string()),
                user_id: row.try_get::<Option<String>, _>("user_id")?,
                // 该分支真实可用列为旧/新值 + 操作者；无 target_type/target_id/reason，
                // 语义差异见 docs/quality/decode-contract-audit-2026-11-05.md §10.6。
                username: row
                    .try_get::<Option<String>, _>("changed_by")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "changed_by", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                action: row.try_get::<String, _>("action").map_err(|e| {
                    tracing::error!(error = %e, column = "action", context = "audit.export.decode", "审计导出行解码失败");
                    e
                })?,
                entity_type: None,
                entity_id: None,
                resource: None,
                ip_address: row
                    .try_get::<Option<String>, _>("ip_address")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "ip_address", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                user_agent: row
                    .try_get::<Option<String>, _>("user_agent")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "user_agent", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                status: None,
                success: None,
                error_message: None,
                created_at,
            },
            "login_logs" => ExportRow {
                id: row.try_get::<Uuid, _>("id")?.to_string(),
                source: source.to_string(),
                tenant_id: row
                    .try_get::<Option<Uuid>, _>("tenant_id")?
                    .map(|v| v.to_string()),
                user_id: row
                    .try_get::<Option<Uuid>, _>("user_id")?
                    .map(|v| v.to_string()),
                username: row
                    .try_get::<Option<String>, _>("username")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "username", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                action: "login".to_string(),
                entity_type: None,
                entity_id: None,
                resource: Some("/api/core/iam/auth/login".to_string()),
                ip_address: row
                    .try_get::<Option<String>, _>("ip_address")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "ip_address", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                user_agent: row
                    .try_get::<Option<String>, _>("user_agent")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "user_agent", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                status: row
                    .try_get::<Option<String>, _>("status")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "status", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                success: Some(
                    row.try_get::<Option<String>, _>("status")
                        .ok()
                        .flatten()
                        .map(|s| s == "success")
                        .unwrap_or(false),
                ),
                error_message: row
                    .try_get::<Option<String>, _>("error_message")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "error_message", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                created_at,
            },
            _ => ExportRow {
                id: row.try_get::<Uuid, _>("id")?.to_string(),
                source: source.to_string(),
                tenant_id: None,
                user_id: row.try_get::<Option<String>, _>("user_id").ok().flatten(),
                username: row
                    .try_get::<Option<String>, _>("user_name")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "user_name", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                action: row.try_get::<String, _>("action").map_err(|e| {
                    tracing::error!(error = %e, column = "action", context = "audit.export.decode", "审计导出行解码失败");
                    e
                })?,
                entity_type: row
                    .try_get::<Option<String>, _>("entity_type")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "entity_type", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                entity_id: row
                    .try_get::<Option<Uuid>, _>("entity_id")?
                    .map(|v| v.to_string()),
                resource: None,
                ip_address: row
                    .try_get::<Option<String>, _>("ip_address")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "ip_address", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                user_agent: row
                    .try_get::<Option<String>, _>("user_agent")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "user_agent", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                status: row
                    .try_get::<Option<String>, _>("status")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "status", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                success: Some(
                    row.try_get::<Option<String>, _>("status")
                        .ok()
                        .flatten()
                        .map(|s| s == "success")
                        .unwrap_or(false),
                ),
                error_message: row
                    .try_get::<Option<String>, _>("error_message")
                    .map_err(|e| {
                        tracing::error!(error = %e, column = "error_message", context = "audit.export.decode", "审计导出行解码失败");
                        e
                    })?,
                created_at,
            },
        };
        out.push(entry);
    }
    Ok(out)
}

fn render_csv(rows: &[ExportRow]) -> String {
    let mut output = String::with_capacity(rows.len() * 128);
    output.push_str("id,source,tenant_id,user_id,username,action,entity_type,entity_id,resource,ip_address,user_agent,status,success,error_message,created_at\n");
    for row in rows {
        let fields = [
            csv_field(&row.id),
            csv_field(&row.source),
            csv_field(row.tenant_id.as_deref().unwrap_or("")),
            csv_field(row.user_id.as_deref().unwrap_or("")),
            csv_field(row.username.as_deref().unwrap_or("")),
            csv_field(&row.action),
            csv_field(row.entity_type.as_deref().unwrap_or("")),
            csv_field(row.entity_id.as_deref().unwrap_or("")),
            csv_field(row.resource.as_deref().unwrap_or("")),
            csv_field(row.ip_address.as_deref().unwrap_or("")),
            csv_field(row.user_agent.as_deref().unwrap_or("")),
            csv_field(row.status.as_deref().unwrap_or("")),
            csv_field(if row.success.unwrap_or(false) {
                "true"
            } else {
                "false"
            }),
            csv_field(row.error_message.as_deref().unwrap_or("")),
            csv_field(&row.created_at.to_rfc3339()),
        ];
        output.push_str(&fields.join(","));
        output.push('\n');
    }
    output
}

fn csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        let escaped = value.replace('"', "\"\"");
        format!("\"{}\"", escaped)
    } else {
        value.to_string()
    }
}

/// 列出可用的审计日志源
#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:audit"])),
    path = "/iam/v1/audit/sources",
    tag = "Core-Audit",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_audit_sources() -> ApiResponse<serde_json::Value> {
    api_success(serde_json::json!({
        "sources": ALLOWED_SOURCES,
        "default": "audit_logs",
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_source() {
        assert_eq!(resolve_source(Some("audit_logs")), Ok("audit_logs"));
        assert_eq!(
            resolve_source(Some("permission_audit_logs")),
            Ok("permission_audit_logs")
        );
        assert_eq!(resolve_source(Some("login_logs")), Ok("login_logs"));
        assert_eq!(resolve_source(None), Ok("audit_logs"));
        assert_eq!(resolve_source(Some("")), Ok("audit_logs"));
        // B390：未知来源必须报错，不能静默回落成 audit_logs
        assert!(resolve_source(Some("invalid")).is_err());
        assert!(resolve_source(Some("finance_vouchers")).is_err());
    }

    #[test]
    fn test_clamp_pagination() {
        assert_eq!(clamp_pagination(None, None), (1, 20));
        assert_eq!(clamp_pagination(Some(0), Some(0)), (1, 1));
        assert_eq!(clamp_pagination(Some(-1), Some(500)), (1, 200));
        assert_eq!(clamp_pagination(Some(3), Some(50)), (3, 50));
    }

    #[test]
    fn test_csv_field_escape() {
        assert_eq!(csv_field("simple"), "simple");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
        assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
    }

    #[test]
    fn test_parse_datetime_rfc3339() {
        let v = parse_datetime(Some("2026-07-21T00:00:00Z"));
        assert!(v.is_some());
    }

    #[test]
    fn test_parse_datetime_naive() {
        let v = parse_datetime(Some("2026-07-21 12:30:00"));
        assert!(v.is_some());
    }

    #[test]
    fn test_parse_datetime_invalid() {
        assert!(parse_datetime(Some("not-a-date")).is_none());
    }

    #[test]
    fn test_render_csv_header_and_row() {
        let rows = vec![ExportRow {
            id: "id-1".to_string(),
            source: "audit_logs".to_string(),
            tenant_id: None,
            user_id: Some("user-1".to_string()),
            username: Some("alice".to_string()),
            action: "create".to_string(),
            entity_type: Some("user".to_string()),
            entity_id: None,
            resource: None,
            ip_address: Some("127.0.0.1".to_string()),
            user_agent: None,
            status: Some("success".to_string()),
            success: Some(true),
            error_message: None,
            created_at: DateTime::parse_from_rfc3339("2026-07-21T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
        }];
        let output = render_csv(&rows);
        assert!(output.starts_with("id,source"));
        assert!(output.contains("create"));
        assert!(output.contains("alice"));
    }
}

#[cfg(test)]
mod access_log_query_tests {
    use super::*;

    #[test]
    fn access_log_maps_supported_filters() {
        let query = AccessLogQuery {
            user_id: Some("u-1".to_string()),
            user_name: Some("alice".to_string()),
            operation: Some("order.update".to_string()),
            resource_type: Some("order".to_string()),
            resource_id: Some("8f14e45f-ceea-467f-a8e0-1d0b2d6d7c11".to_string()),
            success: Some(true),
            search: Some("alice".to_string()),
            start_time: Some("2026-12-01T00:00:00Z".to_string()),
            end_time: Some("2026-12-02T00:00:00Z".to_string()),
            format: None,
            page: Some(2),
            page_size: Some(50),
        };
        let Ok(params) = query.into_audit_params() else {
            panic!("uuid resource_id 应通过");
        };
        assert_eq!(params.source.as_deref(), Some("audit_logs"));
        assert_eq!(params.username.as_deref(), Some("alice"));
        assert_eq!(params.action.as_deref(), Some("order.update"));
        assert_eq!(params.entity_type.as_deref(), Some("order"));
        assert_eq!(
            params.entity_id.map(|v| v.to_string()).as_deref(),
            Some("8f14e45f-ceea-467f-a8e0-1d0b2d6d7c11")
        );
        assert_eq!(params.success, Some(true));
        assert_eq!(params.search.as_deref(), Some("alice"));
        assert!(params.resource.is_none(), "trace_id/resource 不再参与过滤");
        assert_eq!(params.page, Some(2));
        assert_eq!(params.page_size, Some(50));
    }

    #[test]
    fn access_log_rejects_non_uuid_resource_id() {
        let query = AccessLogQuery {
            resource_id: Some("order-123".to_string()),
            ..Default::default()
        };
        match query.into_audit_params() {
            Ok(_) => panic!("非 uuid resource_id 必须被拒绝"),
            Err(err) => assert!(err.contains("resource_id")),
        }
    }

    #[test]
    fn access_log_blank_resource_id_is_absent() {
        let query = AccessLogQuery {
            resource_id: Some("   ".to_string()),
            ..Default::default()
        };
        let Ok(params) = query.into_audit_params() else {
            panic!("空白 resource_id 应视为未传");
        };
        assert!(params.entity_id.is_none());
    }

    #[test]
    fn permission_change_query_only_uses_real_columns() {
        let query = PermissionChangeQuery {
            operation: Some("role_assignment".to_string()),
            search: Some("admin".to_string()),
            ..Default::default()
        };
        let params = query.into_audit_params();
        assert_eq!(params.source.as_deref(), Some("permission_audit_logs"));
        assert_eq!(params.action.as_deref(), Some("role_assignment"));
        assert_eq!(params.search.as_deref(), Some("admin"));
        assert!(
            params.entity_type.is_none(),
            "permission_audit_logs 无 entity_type 列"
        );
    }
}
