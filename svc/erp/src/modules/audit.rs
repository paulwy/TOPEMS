use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use serde::Deserialize;
use sqlx::postgres::PgPool;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::models::AuditLog;
use topems_shared_db::SchemaAwareAuditLogService;

#[derive(Debug)]
pub struct AuditEventParams {
    pub action: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub entity_ids: Option<serde_json::Value>,
    /// 操作者租户（来自 claims.tenant_id，String 形式；写入时解析为 UUID）。
    /// audit 写入走 pool 连接（无请求级 current_setting），必须显式传递租户，
    /// 否则兜底落 nil（服务级）。
    pub tenant_id: Option<String>,
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub request_details: Option<serde_json::Value>,
    pub response_details: Option<serde_json::Value>,
    pub status: String,
    pub error_message: Option<String>,
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/audit-logs", get(list_audit_logs))
        // 统计聚合（前端审计日志页的分组卡片；此前 404，页面数字恒空）
        .route("/audit-logs/stats", get(audit_log_stats))
        .route("/audit-logs/export", get(export_audit_logs))
        .route("/audit-logs/{id}", get(get_audit_log))
}

#[derive(Debug, Deserialize)]
pub struct ListAuditLogsQuery {
    pub action: Option<String>,
    pub entity_type: Option<String>,
    pub user_id: Option<String>,
    pub status: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/audit-logs",
    tag = "Audit",
    responses((status = 200, description = "获取审计日志列表成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn list_audit_logs(
    State(_state): State<ApiState>,
    Query(params): Query<ListAuditLogsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // erp.audit_logs 仅系统通道：读侧显式打开，不能依赖请求租户通道（会静默 0 行）。
    if let Err(e) = topems_shared_db::set_system_channel(txn).await {
        tracing::error!("打开审计系统通道失败: {}", e);
        return ApiResponse::server_error("获取审计日志失败");
    }
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let result = sqlx::query_as::<_, AuditLog>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, tenant_id, action, entity_type, entity_id, entity_ids,
               user_id, user_name, request_details, response_details,
               status, error_message, ip_address, user_agent, created_at
        FROM erp.audit_logs
        WHERE ($1::text IS NULL OR action = $1)
          AND ($2::text IS NULL OR entity_type = $2)
          AND ($3::text IS NULL OR user_id = $3)
          AND ($4::text IS NULL OR status = $4)
          AND ($5::text IS NULL OR created_at >= $5::timestamptz)
          AND ($6::text IS NULL OR created_at <= $6::timestamptz)
        ORDER BY created_at DESC
        LIMIT $7 OFFSET $8
        "#
    ))
    .bind(&params.action)
    .bind(&params.entity_type)
    .bind(&params.user_id)
    .bind(&params.status)
    .bind(params.start_date.clone())
    .bind(params.end_date.clone())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(logs) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "erp",
                r#"
                SELECT COUNT(*) FROM erp.audit_logs
                WHERE ($1::text IS NULL OR action = $1)
                  AND ($2::text IS NULL OR entity_type = $2)
                  AND ($3::text IS NULL OR user_id = $3)
                  AND ($4::text IS NULL OR status = $4)
                  AND ($5::text IS NULL OR created_at >= $5::timestamptz)
                  AND ($6::text IS NULL OR created_at <= $6::timestamptz)
                "#
            ))
            .bind(&params.action)
            .bind(&params.entity_type)
            .bind(&params.user_id)
            .bind(&params.status)
            .bind(params.start_date)
            .bind(params.end_date)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "audit_logs": logs,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取审计日志成功",
            )
        }
        Err(e) => {
            tracing::error!("获取审计日志失败: {}", e);
            ApiResponse::server_error("获取审计日志失败")
        }
    }
}

fn export_error(msg: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        format!("{{\"code\":500,\"message\":\"{}\"}}", msg),
    )
        .into_response()
}

fn csv_escape(v: &str) -> String {
    if v.contains(',') || v.contains('"') || v.contains('\n') || v.contains('\r') {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/audit-logs/export",
    tag = "Audit",
    params(
        ("action" = Option<String>, Query, description = "操作类型过滤"),
        ("entity_type" = Option<String>, Query, description = "资源类型过滤"),
        ("user_id" = Option<String>, Query, description = "用户ID过滤"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("start_date" = Option<String>, Query, description = "开始时间（ISO8601）"),
        ("end_date" = Option<String>, Query, description = "结束时间（ISO8601）")
    ),
    responses((status = 200, description = "审计日志 CSV 导出", content_type = "text/csv")),
)]
pub async fn export_audit_logs(
    State(_state): State<ApiState>,
    Query(params): Query<ListAuditLogsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> Response {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return export_error("数据库事务上下文缺失");
    };
    if let Err(e) = topems_shared_db::set_system_channel(txn).await {
        tracing::error!("打开审计系统通道失败: {}", e);
        return export_error("导出审计日志失败");
    }

    // 导出上限 10000 行，防止单次拉爆内存；超出部分请按时间窗分段导出。
    let result = sqlx::query_as::<_, AuditLog>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, tenant_id, action, entity_type, entity_id, entity_ids,
               user_id, user_name, request_details, response_details,
               status, error_message, ip_address, user_agent, created_at
        FROM erp.audit_logs
        WHERE ($1::text IS NULL OR action = $1)
          AND ($2::text IS NULL OR entity_type = $2)
          AND ($3::text IS NULL OR user_id = $3)
          AND ($4::text IS NULL OR status = $4)
          AND ($5::text IS NULL OR created_at >= $5::timestamptz)
          AND ($6::text IS NULL OR created_at <= $6::timestamptz)
        ORDER BY created_at DESC
        LIMIT 10000
        "#
    ))
    .bind(&params.action)
    .bind(&params.entity_type)
    .bind(&params.user_id)
    .bind(&params.status)
    .bind(params.start_date.clone())
    .bind(params.end_date.clone())
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(logs) => {
            let mut out =
                String::from("\u{feff}日志ID,时间,操作,资源类型,资源ID,用户,状态,IP,错误信息\n");
            for l in &logs {
                let entity_id = l.entity_id.map(|v| v.to_string()).unwrap_or_default();
                out.push_str(&format!(
                    "{},{},{},{},{},{},{},{},{}\n",
                    csv_escape(&l.id.to_string()),
                    csv_escape(&l.created_at.to_rfc3339()),
                    csv_escape(&l.action),
                    csv_escape(&l.entity_type),
                    csv_escape(&entity_id),
                    csv_escape(
                        l.user_name
                            .as_deref()
                            .or(l.user_id.as_deref())
                            .unwrap_or("")
                    ),
                    csv_escape(&l.status),
                    csv_escape(l.ip_address.as_deref().unwrap_or("")),
                    csv_escape(l.error_message.as_deref().unwrap_or("")),
                ));
            }
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                    (
                        header::CONTENT_DISPOSITION,
                        "attachment; filename=\"audit-logs.csv\"",
                    ),
                ],
                out,
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("导出审计日志失败: {}", e);
            export_error("导出审计日志失败")
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AuditLogStatsQuery {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    /// action | entity_type(resource) | user_name(user) | date
    pub group_by: Option<String>,
}

/// 审计日志统计：按 action / 资源 / 用户 / 日期分组计数
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/audit-logs/stats",
    tag = "Audit",
    params(
        ("start_date" = Option<String>, Query, description = "起始时间"),
        ("end_date" = Option<String>, Query, description = "结束时间"),
        ("group_by" = Option<String>, Query, description = "分组维度：action/entity_type/user_name/date"),
    ),
    responses((status = 200, description = "审计日志统计成功", body = ApiResponse<serde_json::Value>))
)]
pub async fn audit_log_stats(
    State(state): State<ApiState>,
    Query(params): Query<AuditLogStatsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // group_by 白名单映射，避免把请求参数直接拼进 SQL
    let column = match params.group_by.as_deref() {
        None | Some("action") => "action",
        Some("resource") | Some("entity_type") => "entity_type",
        Some("user") | Some("user_name") => "coalesce(user_name, user_id)",
        Some("date") => "to_char(created_at, 'YYYY-MM-DD')",
        Some(other) => return ApiResponse::bad_request(&format!("不支持的 group_by: {other}")),
    };

    let sql = format!(
        r#"
        SELECT {column} AS bucket, COUNT(*) AS cnt
        FROM erp.audit_logs
        WHERE ($1::text IS NULL OR created_at >= $1::timestamptz)
          AND ($2::text IS NULL OR created_at <= $2::timestamptz)
        GROUP BY 1
        ORDER BY cnt DESC
        LIMIT 200
        "#
    );

    // 审计日志跨租户：显式系统读作用域（app.rls_system='on' + nil 租户），
    // 并且复用请求事务（§17.2），不拿裸事务连接直查
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立审计统计作用域失败: {}", e);
            return ApiResponse::server_error("获取审计日志统计失败");
        }
    };
    let rows = sqlx::query_as::<_, (Option<String>, i64)>(sqlx::AssertSqlSafe(sql))
        .bind(params.start_date.as_deref())
        .bind(params.end_date.as_deref())
        .fetch_all(&mut scope)
        .await;

    match rows {
        Ok(rows) => {
            let mut buckets = serde_json::Map::new();
            let mut total: i64 = 0;
            for (bucket, cnt) in rows {
                total += cnt;
                buckets.insert(
                    bucket.unwrap_or_else(|| "(空)".to_string()),
                    serde_json::json!(cnt),
                );
            }
            ApiResponse::success(
                serde_json::json!({
                    "group_by": params.group_by.unwrap_or_else(|| "action".to_string()),
                    "total": total,
                    "buckets": buckets
                }),
                "获取审计日志统计成功",
            )
        }
        Err(e) => {
            tracing::error!("获取审计日志统计失败: {}", e);
            ApiResponse::server_error("获取审计日志统计失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/audit-logs/{id}",
    tag = "Audit",
    params(("id" = Uuid, Path, description = "审计日志ID")),
    responses((status = 200, description = "获取审计日志详情成功", body = ApiResponse<AuditLog>))
)]
pub async fn get_audit_log(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<AuditLog> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // erp.audit_logs 仅系统通道：读侧显式打开。
    if let Err(e) = topems_shared_db::set_system_channel(txn).await {
        tracing::error!("打开审计系统通道失败: {}", e);
        return ApiResponse::server_error("获取审计日志失败");
    }
    let result = sqlx::query_as::<_, AuditLog>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, tenant_id, action, entity_type, entity_id, entity_ids,
               user_id, user_name, request_details, response_details,
               status, error_message, ip_address, user_agent, created_at
        FROM erp.audit_logs WHERE id = $1
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(log)) => ApiResponse::success(log, "获取审计日志成功"),
        Ok(None) => ApiResponse::not_found("审计日志不存在"),
        Err(e) => {
            tracing::error!("获取审计日志失败: {}", e);
            ApiResponse::server_error("获取审计日志失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/audit/log-audit-event",
    tag = "Audit",
    operation_id = "log_audit_event",
    responses(
        (status = 200, description = "操作成功"),
    ),
)]
pub async fn log_audit_event(db: &PgPool, params: AuditEventParams, headers: &HeaderMap) {
    use topems_shared_db::CreateAuditLogRequest;
    let AuditEventParams {
        action,
        entity_type,
        entity_id,
        entity_ids,
        tenant_id,
        user_id,
        user_name,
        request_details,
        response_details,
        status,
        error_message,
    } = params;
    let ip_address = headers
        .get("x-forwarded-for")
        .and_then(|h| h.to_str().ok())
        .or_else(|| headers.get("x-real-ip").and_then(|h| h.to_str().ok()))
        .map(|s| s.to_string());

    let user_agent = headers
        .get("user-agent")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());

    // P1-3: schema prefix = None (ERP connection search_path already scoped)
    let mut req = CreateAuditLogRequest::new(action, entity_type, status);
    if let Some(eid) = entity_id {
        req = req.with_entity_id(eid);
    }
    if let Some(eids) = entity_ids {
        req = req.with_entity_ids(eids);
    }
    if let Some(tid) = tenant_id.as_deref().and_then(|s| Uuid::parse_str(s).ok()) {
        req = req.with_tenant_id(tid);
    }
    if user_id.is_some() || user_name.is_some() {
        req = req.with_user(user_id.unwrap_or_default(), user_name.unwrap_or_default());
    }
    if let Some(rd) = request_details {
        req = req.with_request_details(rd);
    }
    if let Some(rd) = response_details {
        req = req.with_response_details(rd);
    }
    if let Some(err) = error_message {
        req = req.with_error(err);
    }
    req.ip_address = ip_address;
    req.user_agent = user_agent;

    // erp.audit_logs 策略仅保留系统通道（fail-closed），写入必须显式系统作用域。
    let service = SchemaAwareAuditLogService::new_system_channel(db, "erp");
    if let Err(e) = service.create_audit_log(&req).await {
        tracing::error!("记录审计日志失败: {}", e);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_list_audit_logs_query_deserialize() {
        let query = "action=create&entity_type=customer&user_id=user1&status=success&start_date=2024-01-01&end_date=2024-01-31&page=1&page_size=20";
        let params: ListAuditLogsQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.action.as_deref(), Some("create"));
        assert_eq!(params.entity_type.as_deref(), Some("customer"));
        assert_eq!(params.user_id.as_deref(), Some("user1"));
        assert_eq!(params.status.as_deref(), Some("success"));
        assert_eq!(params.start_date.as_deref(), Some("2024-01-01"));
        assert_eq!(params.end_date.as_deref(), Some("2024-01-31"));
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
    }

    #[test]
    fn test_list_audit_logs_query_default() {
        let query = "";
        let params: ListAuditLogsQuery = serde_urlencoded::from_str(query).unwrap();
        assert!(params.action.is_none());
        assert!(params.entity_type.is_none());
        assert!(params.user_id.is_none());
        assert!(params.status.is_none());
        assert!(params.start_date.is_none());
        assert!(params.end_date.is_none());
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
    }

    #[test]
    fn test_list_audit_logs_query_partial() {
        let query = "action=update&page=2";
        let params: ListAuditLogsQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.action.as_deref(), Some("update"));
        assert!(params.entity_type.is_none());
        assert_eq!(params.page, Some(2));
        assert!(params.page_size.is_none());
    }
}
