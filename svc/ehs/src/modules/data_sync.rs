//! EHS Data Sync module - Sync safety data with QMS and LIMS
//!
//! 租户隔离（W7-B4 收口，2026-11-12）：
//! `ehs.qa_ehs_sync_records` 带可空 `tenant_id` 列，已按租户收口为 fail-closed RLS。
//! QMS/LIMS 对该表的写入点为 0（它们只写各自的 `qa_qms_sync_records` /
//! `qa_lims_sync_records`）；本模块的 list/get/retry/delete 一律按请求租户过滤，
//! 超管必须携带 `x-tenant-id`，缺失/非法由 [`require_tenant`] 返回 400，
//! **不落 NULL、不走系统通道**。

use axum::{
    extract::State,
    routing::{get, post},
    Extension, Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{types::Uuid, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use crate::shared::permission::require_tenant;
use crate::shared::AppState;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/sync-records", get(list_sync_records))
        .route(
            "/sync-records/{id}",
            get(get_sync_record).delete(delete_sync_record),
        )
        .route("/sync-records/{id}/retry", post(retry_sync))
        .route("/sync-records/{id}/details", get(list_sync_record_details))
        .route("/sync", get(list_sync_records_alias))
        .route(
            "/sync/configs",
            get(list_sync_configs).put(update_sync_configs),
        )
        .route("/sync/configs/{id}", get(get_sync_config))
        .route("/sync/retry", post(batch_retry_sync))
        .route("/sync/to-lims", post(sync_accident_to_lims_alias))
        .route("/sync/to-qms", post(sync_hazard_to_qms_alias))
        // 前端 api/ehs/sync.ts 另有一套按语义命名的调用（accident-to-lims /
        // hazard-to-qms），与 utoipa 契约里的路径一致，但此前只在 spec 里存在、
        // 路由没挂，实测 404。这里挂上别名，落到同一处理器（当前均返回 501 待启用），
        // 让「契约声明的端点」与「运行时行为」一致，避免前端把 404 当成网络故障。
        .route("/sync/accident-to-lims", post(sync_accident_to_lims))
        .route("/sync/hazard-to-qms", post(sync_hazard_to_qms))
}

// ==================== Data Structures ====================

#[derive(Debug, Serialize)]
pub struct SyncRecord {
    pub id: String,
    pub sync_no: String,
    pub sync_type: String,
    pub source_id: Option<String>,
    pub target_service: String,
    pub target_id: Option<String>,
    pub status: String,
    pub payload: Option<serde_json::Value>,
    pub response: Option<serde_json::Value>,
    pub error_msg: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct SyncQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub sync_type: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SyncHazardToQmsRequest {
    pub hazard_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SyncAccidentToLimsRequest {
    pub accident_id: String,
    pub test_items: Option<Vec<String>>,
}

// ==================== Handler Functions ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync-records",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_sync_records(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Query(query): axum::extract::Query<SyncQuery>,
) -> ApiResponse<Vec<SyncRecord>> {
    let tenant = match require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(10);
    let offset = (page - 1) * page_size;

    let sql = match (query.sync_type.as_ref(), query.status.as_ref()) {
        (Some(_), Some(_)) => {
            "SELECT id, sync_no, sync_type, source_id, target_service, target_id, status, payload, response, error_msg, created_at, updated_at FROM ehs.qa_ehs_sync_records WHERE tenant_id = $1 AND sync_type = $2 AND status = $3 ORDER BY created_at DESC LIMIT $4 OFFSET $5"
        }
        (Some(_), None) => {
            "SELECT id, sync_no, sync_type, source_id, target_service, target_id, status, payload, response, error_msg, created_at, updated_at FROM ehs.qa_ehs_sync_records WHERE tenant_id = $1 AND sync_type = $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
        }
        (None, Some(_)) => {
            "SELECT id, sync_no, sync_type, source_id, target_service, target_id, status, payload, response, error_msg, created_at, updated_at FROM ehs.qa_ehs_sync_records WHERE tenant_id = $1 AND status = $2 ORDER BY created_at DESC LIMIT $3 OFFSET $4"
        }
        (None, None) => {
            "SELECT id, sync_no, sync_type, source_id, target_service, target_id, status, payload, response, error_msg, created_at, updated_at FROM ehs.qa_ehs_sync_records WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3"
        }
    };

    let mut query_builder = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(tenant);
    match (query.sync_type.as_ref(), query.status.as_ref()) {
        (Some(ty), Some(st)) => {
            query_builder = query_builder.bind(ty).bind(st).bind(page_size).bind(offset);
        }
        (Some(ty), None) => {
            query_builder = query_builder.bind(ty).bind(page_size).bind(offset);
        }
        (None, Some(st)) => {
            query_builder = query_builder.bind(st).bind(page_size).bind(offset);
        }
        (None, None) => {
            query_builder = query_builder.bind(page_size).bind(offset);
        }
    }

    let mut scope = match state.db.
        // scope-exempt: no-request-txn（ehs 全服务无请求事务抽取器，租户读作用域就地创建）
        scope_read_for_tenant(tenant)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope for sync records: {}", e);
            return ApiResponse::server_error("获取同步记录列表失败");
        }
    };

    let records = query_builder.fetch_all(&mut scope).await.map(|rows| {
        rows.into_iter()
            .map(|row| SyncRecord {
                id: row
                    .try_get::<Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                sync_no: row.try_get::<String, _>("sync_no").unwrap_or_default(),
                sync_type: row.try_get::<String, _>("sync_type").unwrap_or_default(),
                source_id: row
                    .try_get::<Option<Uuid>, _>("source_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                target_service: row
                    .try_get::<String, _>("target_service")
                    .unwrap_or_default(),
                target_id: row
                    .try_get::<Option<Uuid>, _>("target_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                status: row
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
                payload: row
                    .try_get::<Option<serde_json::Value>, _>("payload")
                    .ok()
                    .flatten(),
                response: row
                    .try_get::<Option<serde_json::Value>, _>("response")
                    .ok()
                    .flatten(),
                error_msg: row.try_get::<Option<String>, _>("error_msg").ok().flatten(),
                created_at: row
                    .try_get::<Option<DateTime<Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
                updated_at: row
                    .try_get::<Option<DateTime<Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            })
            .collect()
    });

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit sync record read scope: {}", e);
    }

    match records {
        Ok(data) => ApiResponse::success(data, "获取同步记录列表成功"),
        Err(e) => {
            tracing::error!("Failed to fetch sync records: {}", e);
            ApiResponse::server_error("获取同步记录列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync-records/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_sync_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<SyncRecord> {
    let tenant = match require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的同步记录ID"),
    };

    let mut scope = match state.db.
        // scope-exempt: no-request-txn（ehs 全服务无请求事务抽取器，租户读作用域就地创建）
        scope_read_for_tenant(tenant)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope for sync record: {}", e);
            return ApiResponse::server_error("获取同步记录失败");
        }
    };

    let row = sqlx::query(
        only_own_schema_query!("ehs", "SELECT id, sync_no, sync_type, source_id, target_service, target_id, status, payload, response, error_msg, created_at, updated_at FROM ehs.qa_ehs_sync_records WHERE id = $1 AND tenant_id = $2")
    )
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit sync record read scope: {}", e);
    }

    match row {
        Ok(Some(r)) => ApiResponse::success(
            SyncRecord {
                id: r
                    .try_get::<Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                sync_no: r.try_get::<String, _>("sync_no").unwrap_or_default(),
                sync_type: r.try_get::<String, _>("sync_type").unwrap_or_default(),
                source_id: r
                    .try_get::<Option<Uuid>, _>("source_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                target_service: r.try_get::<String, _>("target_service").unwrap_or_default(),
                target_id: r
                    .try_get::<Option<Uuid>, _>("target_id")
                    .ok()
                    .flatten()
                    .map(|v| v.to_string()),
                status: r
                    .try_get::<Option<String>, _>("status")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
                payload: r
                    .try_get::<Option<serde_json::Value>, _>("payload")
                    .ok()
                    .flatten(),
                response: r
                    .try_get::<Option<serde_json::Value>, _>("response")
                    .ok()
                    .flatten(),
                error_msg: r.try_get::<Option<String>, _>("error_msg").ok().flatten(),
                created_at: r
                    .try_get::<Option<DateTime<Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
                updated_at: r
                    .try_get::<Option<DateTime<Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            },
            "获取同步记录成功",
        ),
        Ok(None) => ApiResponse::not_found("同步记录不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch sync record: {}", e);
            ApiResponse::server_error("获取同步记录失败")
        }
    }
}

/// 同步明细（前端 GET /sync-records/{id}/details）。
///
/// 明细来自 `ehs.qa_ehs_sync_record_details`：每条记录一行（entity_id/operation/status），
/// 由同步流程在写业务对象时落库；同步记录本身不存在时返回 404，不返回空列表掩盖。
#[derive(Debug, Deserialize)]
pub struct SyncDetailQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync-records/{id}/details",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "同步记录ID"),
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页条数"),
        ("status" = Option<String>, Query, description = "明细状态过滤"),
    ),
    responses((status = 200, description = "OK"), (status = 404, description = "同步记录不存在")),
)]
pub async fn list_sync_record_details(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<String>,
    axum::extract::Query(params): axum::extract::Query<SyncDetailQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let sync_id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的同步记录ID"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * page_size;

    let mut scope = match state.db.
        // scope-exempt: no-request-txn（ehs 全服务无请求事务抽取器，租户读作用域就地创建）
        scope_read_for_tenant(tenant)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope for sync details: {}", e);
            return ApiResponse::server_error("获取同步明细失败");
        }
    };

    // 先确认同步记录存在（同租户），避免把「记录不存在」伪装成「没有明细」
    let exists = sqlx::query(only_own_schema_query!(
        "ehs",
        "SELECT 1 FROM ehs.qa_ehs_sync_records WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(sync_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    match exists {
        Ok(Some(_)) => {}
        Ok(None) => {
            let _ = scope.commit().await;
            return ApiResponse::not_found("同步记录不存在");
        }
        Err(e) => {
            tracing::error!("Failed to check sync record: {}", e);
            return ApiResponse::server_error("获取同步明细失败");
        }
    }

    let rows = sqlx::query(only_own_schema_query!(
        "ehs",
        r#"SELECT id::text AS id, sync_id::text AS sync_id, entity_id::text AS entity_id,
                  entity_type, entity_name, operation, status, error_message,
                  source_data, target_data, retried_count,
                  last_retry_at, created_at, updated_at
           FROM ehs.qa_ehs_sync_record_details
           WHERE sync_id = $1 AND tenant_id = $2 AND deleted_at IS NULL
             AND ($3::text IS NULL OR status = $3)
           ORDER BY created_at ASC
           LIMIT $4 OFFSET $5"#
    ))
    .bind(sync_id)
    .bind(tenant)
    .bind(params.status.clone())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "ehs",
        r#"SELECT COUNT(*)::int8 FROM ehs.qa_ehs_sync_record_details
           WHERE sync_id = $1 AND tenant_id = $2 AND deleted_at IS NULL
             AND ($3::text IS NULL OR status = $3)"#
    ))
    .bind(sync_id)
    .bind(tenant)
    .bind(params.status.clone())
    .fetch_one(&mut scope)
    .await;

    let _ = scope.commit().await;

    match (rows, total) {
        (Ok(rows), Ok(total)) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| {
                    serde_json::json!({
                        "id": r.get::<String, _>("id"),
                        "sync_id": r.get::<String, _>("sync_id"),
                        "entity_id": r.get::<String, _>("entity_id"),
                        "entity_type": r.get::<String, _>("entity_type"),
                        "entity_name": r.get::<Option<String>, _>("entity_name"),
                        "operation": r.get::<String, _>("operation"),
                        "status": r.get::<String, _>("status"),
                        "error_message": r.get::<Option<String>, _>("error_message"),
                        "source_data": r.get::<Option<serde_json::Value>, _>("source_data"),
                        "target_data": r.get::<Option<serde_json::Value>, _>("target_data"),
                        "retried_count": r.get::<Option<i32>, _>("retried_count").unwrap_or(0),
                        "last_retry_at": r.get::<Option<DateTime<Utc>>, _>("last_retry_at"),
                        "created_at": r.get::<DateTime<Utc>, _>("created_at"),
                        "updated_at": r.get::<DateTime<Utc>, _>("updated_at"),
                    })
                })
                .collect();
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "获取同步明细成功",
            )
        }
        _ => ApiResponse::server_error("获取同步明细失败"),
    }
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:hazard:admin"])),
    path = "/api/ehs/sync/hazard-to-qms",
    request_body = SyncHazardToQmsRequest,
    tag = "ehs",
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：隐患同步到 QMS 数据源尚未启用")),
)]
pub async fn sync_hazard_to_qms(
    State(_state): State<crate::shared::AppState>,
    Json(_req): Json<SyncHazardToQmsRequest>,
) -> ApiResponse<SyncRecord> {
    tracing::warn!("Data sync module not yet enabled");
    ApiResponse::not_implemented("数据同步数据源尚未启用")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/sync/accident-to-lims",
    request_body = SyncAccidentToLimsRequest,
    tag = "ehs",
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：事故同步到 LIMS 数据源尚未启用")),
)]
pub async fn sync_accident_to_lims(
    State(_state): State<crate::shared::AppState>,
    Json(_req): Json<SyncAccidentToLimsRequest>,
) -> ApiResponse<SyncRecord> {
    tracing::warn!("Data sync module not yet enabled");
    ApiResponse::not_implemented("数据同步数据源尚未启用")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/sync-records/{id}/retry",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn retry_sync(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<SyncRecord> {
    let tenant = match require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的同步记录ID"),
    };

    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant write scope for retry: {}", e);
            return ApiResponse::server_error("同步重试失败");
        }
    };

    let row = sqlx::query(
        only_own_schema_query!("ehs", "UPDATE ehs.qa_ehs_sync_records SET status = 'pending', updated_at = NOW() WHERE id = $1 AND tenant_id = $2 RETURNING id, sync_no, sync_type, source_id, target_service, target_id, status, payload, response, error_msg, created_at, updated_at")
    )
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    if row.is_err() {
        tracing::error!("Failed to retry sync: {:?}", row.as_ref().err());
        return ApiResponse::server_error("同步重试失败");
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit retry sync: {}", e);
        return ApiResponse::server_error("同步重试失败");
    }

    match row {
        Ok(Some(r)) => ApiResponse::success(
            SyncRecord {
                id: r.get("id"),
                sync_no: r.get("sync_no"),
                sync_type: r.get("sync_type"),
                source_id: r.get("source_id"),
                target_service: r.get("target_service"),
                target_id: r.get("target_id"),
                status: r.get("status"),
                payload: r.get("payload"),
                response: r.get("response"),
                error_msg: r.get("error_msg"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            },
            "同步记录已重置为待处理",
        ),
        Ok(None) => ApiResponse::not_found("同步记录不存在"),
        Err(_) => ApiResponse::server_error("同步重试失败"),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:delete"])),
    path = "/api/ehs/sync-records/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_sync_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<bool> {
    let tenant = match require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let id = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的同步记录ID"),
    };

    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant write scope for delete: {}", e);
            return ApiResponse::server_error("同步记录删除失败");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "ehs",
        "DELETE FROM ehs.qa_ehs_sync_records WHERE id = $1 AND tenant_id = $2"
    ))
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete sync record: {}", e);
            return ApiResponse::server_error("同步记录删除失败");
        }
    };

    if result.rows_affected() == 0 {
        return ApiResponse::not_found("同步记录不存在");
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit delete sync record: {}", e);
        return ApiResponse::server_error("同步记录删除失败");
    }

    ApiResponse::success(true, "同步记录删除成功")
}

#[derive(Debug, Serialize)]
pub struct SyncConfig {
    pub qms_enabled: bool,
    pub qms_url: String,
    pub lims_enabled: bool,
    pub lims_url: String,
    pub auto_sync: bool,
    pub sync_interval: i32,
    pub last_sync_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync/configs",
    tag = "ehs",
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：数据同步配置尚未启用")),
)]
pub async fn list_sync_configs(
    State(_state): State<crate::shared::AppState>,
) -> ApiResponse<SyncConfig> {
    tracing::warn!("Data sync module not yet enabled");
    ApiResponse::not_implemented("数据同步数据源尚未启用")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:update"])),
    path = "/api/ehs/sync/configs",
    request_body = serde_json::Value,
    tag = "ehs",
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：数据同步配置尚未启用")),
)]
pub async fn update_sync_configs(
    State(_state): State<crate::shared::AppState>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<SyncConfig> {
    tracing::warn!("Data sync module not yet enabled");
    ApiResponse::not_implemented("数据同步数据源尚未启用")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync/configs/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "id")),
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：数据同步配置尚未启用")),
)]
pub async fn get_sync_config(
    State(_state): State<crate::shared::AppState>,
    axum::extract::Path(_id): axum::extract::Path<String>,
) -> ApiResponse<SyncConfig> {
    tracing::warn!("Data sync module not yet enabled");
    ApiResponse::not_implemented("数据同步数据源尚未启用")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/sync/retry",
    request_body = serde_json::Value,
    tag = "ehs",
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：数据同步配置尚未启用")),
)]
pub async fn batch_retry_sync(
    State(_state): State<crate::shared::AppState>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    tracing::warn!("Data sync module not yet enabled");
    ApiResponse::not_implemented("数据同步数据源尚未启用")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn list_sync_records_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Query(query): axum::extract::Query<SyncQuery>,
) -> ApiResponse<Vec<SyncRecord>> {
    list_sync_records(State(state), Extension(claims), axum::extract::Query(query)).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync/to-lims",
    tag = "ehs",
    request_body = SyncAccidentToLimsRequest,
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：事故同步到 LIMS 数据源尚未启用"))
)]
#[allow(dead_code)]
pub async fn sync_accident_to_lims_alias(
    State(_state): State<crate::shared::AppState>,
    Json(_req): Json<SyncAccidentToLimsRequest>,
) -> ApiResponse<SyncRecord> {
    sync_accident_to_lims(State(_state), Json(_req)).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/sync/to-qms",
    tag = "ehs",
    request_body = SyncHazardToQmsRequest,
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：隐患同步到 QMS 数据源尚未启用"))
)]
#[allow(dead_code)]
pub async fn sync_hazard_to_qms_alias(
    State(_state): State<crate::shared::AppState>,
    Json(_req): Json<SyncHazardToQmsRequest>,
) -> ApiResponse<SyncRecord> {
    sync_hazard_to_qms(State(_state), Json(_req)).await
}
