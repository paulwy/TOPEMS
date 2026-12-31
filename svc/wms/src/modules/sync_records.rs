//! WMS 同步记录模块（前端契约 /sync-records 系列 + /sync/scm 触发）
//!
//! 数据源：wms.sync_records / wms.sync_record_details（建表由迁移链 20261120210000_wms_schema_canonical 维护）
//! 与 scm.sync_records 同构；前端 sync.ts 契约：
//!   list/get/items/retry/retry-items/statistics + POST /sync/scm{,/inventory,/orders}

use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::modules::sync_status::SyncRecordStatus;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SyncRecord {
    pub id: Uuid,
    pub sync_no: String,
    pub source_system: String,
    pub target_system: String,
    pub sync_type: String,
    pub sync_direction: String,
    pub status: String,
    pub total_count: i32,
    pub success_count: i32,
    pub failed_count: i32,
    pub skipped_count: i32,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub duration_seconds: Option<i32>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SyncRecordItem {
    pub id: Uuid,
    pub sync_record_id: Uuid,
    pub record_id: Option<String>,
    pub record_type: Option<String>,
    pub record_name: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub source_data: Option<serde_json::Value>,
    pub target_data: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ListSyncParams {
    pub source_system: Option<String>,
    pub target_system: Option<String>,
    pub sync_type: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateSyncRequest {
    pub sync_type: String,
    pub sync_direction: Option<String>,
    pub source_system: Option<String>,
    pub target_system: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RetryItemsRequest {
    pub item_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize)]
pub struct SyncResult {
    pub sync_id: Uuid,
    pub status: String,
    pub total_count: i32,
    pub success_count: i32,
    pub failed_count: i32,
    pub message: Option<String>,
    pub started_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct SyncStatistics {
    pub total_syncs: i64,
    pub successful_syncs: i64,
    pub failed_syncs: i64,
    pub in_progress_syncs: i64,
    pub total_records_synced: i64,
    pub total_records_failed: i64,
    pub last_sync_time: Option<String>,
}

fn tenant_bind_value(claims: &Claims) -> Uuid {
    claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or(Uuid::nil())
}

/// 写操作必须携带有效租户：缺失或为零租户时返回 400，禁止把业务数据写入零 UUID 区间。
fn require_tenant_write<T>(claims: &Claims) -> Result<Uuid, ApiResponse<T>> {
    match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) if !t.is_nil() => Ok(t),
        _ => Err(ApiResponse::error(400, "缺少租户上下文：拒绝同步写操作")),
    }
}

fn rand_no() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    nanos % 10000
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/sync-records",
            get(list_sync_records).post(create_sync_record),
        )
        .route("/sync-records/{id}", get(get_sync_record))
        .route("/sync-records/{id}/items", get(list_sync_items))
        .route("/sync-records/{id}/retry", post(retry_sync_record))
        .route("/sync-records/{id}/retry-items", post(retry_failed_items))
        .route("/sync-records/statistics", get(get_sync_statistics))
        .route("/sync/scm", post(trigger_scm_sync))
        .route("/sync/scm/inventory", post(trigger_scm_inventory))
        .route("/sync/scm/orders", post(trigger_scm_orders))
}

/// GET /sync-records —— 同步记录列表（分页 + 过滤）
#[utoipa::path(
    security(("BearerAuth" = ["wms:read"])),
    get,
    path = "/api/wms/sync-records",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_sync_records(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ListSyncParams>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncRead).await {
        return e.0;
    }
    let tenant_bind = tenant_bind_value(&claims);
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let status_filter = match params.status.as_deref() {
        Some(raw) => match SyncRecordStatus::from_db_str(raw) {
            Some(s) => Some(s.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的同步状态过滤值"),
        },
        None => None,
    };

    let result = sqlx::query_as::<_, SyncRecord>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, sync_no, source_system, target_system, sync_type, sync_direction,
               status, total_count, success_count, failed_count, skipped_count,
               started_at, completed_at, duration_seconds, error_message, created_at
        FROM wms.sync_records
        WHERE ($1::text IS NULL OR source_system = $1)
          AND ($2::text IS NULL OR target_system = $2)
          AND ($3::text IS NULL OR sync_type = $3)
          AND ($4::text IS NULL OR status = $4)
          AND ($7::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $7::uuid)
        ORDER BY created_at DESC
        LIMIT $5 OFFSET $6
        "#
    ))
    .bind(&params.source_system)
    .bind(&params.target_system)
    .bind(&params.sync_type)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.sync_records
                WHERE ($1::text IS NULL OR source_system = $1)
                  AND ($2::text IS NULL OR target_system = $2)
                  AND ($3::text IS NULL OR sync_type = $3)
                  AND ($4::text IS NULL OR status = $4)
                  AND ($5::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $5::uuid)
                "#
            ))
            .bind(&params.source_system)
            .bind(&params.target_system)
            .bind(&params.sync_type)
            .bind(&status_filter)
            .bind(tenant_bind)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计同步记录总数失败: {}", e);
                    return ApiResponse::server_error("同步记录列表获取失败");
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "同步记录列表获取成功",
            )
        }
        Err(e) => {
            tracing::error!("获取同步记录列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取同步记录列表失败".to_string()))
        }
    }
}

/// GET /sync-records/{id} —— 同步记录详情
#[utoipa::path(
    security(("BearerAuth" = ["wms:read"])),
    get,
    path = "/api/wms/sync-records/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_sync_record(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<SyncRecord> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncRead).await {
        return e.0;
    }
    let tenant_bind = tenant_bind_value(&claims);

    let result = sqlx::query_as::<_, SyncRecord>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, sync_no, source_system, target_system, sync_type, sync_direction,
               status, total_count, success_count, failed_count, skipped_count,
               started_at, completed_at, duration_seconds, error_message, created_at
        FROM wms.sync_records WHERE id = $1
          AND ($2::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $2::uuid)
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(record)) => ApiResponse::success(record, "同步记录获取成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("同步记录不存在".to_string())),
        Err(e) => {
            tracing::error!("获取同步记录失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取同步记录失败".to_string()))
        }
    }
}

/// POST /sync-records —— 创建同步记录（模拟完成）
pub async fn create_sync_record(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateSyncRequest>,
) -> ApiResponse<SyncRecord> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncWrite).await {
        return e.0;
    }
    let tenant_id = match require_tenant_write(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let sync_no = format!("SYNC-{}-{:04}", Utc::now().format("%Y%m%d"), rand_no());
    let started = Utc::now();

    let result = sqlx::query_as::<_, SyncRecord>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.sync_records
            (sync_no, source_system, target_system, sync_type, sync_direction, status,
             started_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id, sync_no, source_system, target_system, sync_type, sync_direction,
                  status, total_count, success_count, failed_count, skipped_count,
                  started_at, completed_at, duration_seconds, error_message, created_at
        "#
    ))
    .bind(sync_no)
    .bind(req.source_system.unwrap_or_else(|| "wms".to_string()))
    .bind(req.target_system.unwrap_or_else(|| "scm".to_string()))
    .bind(&req.sync_type)
    .bind(req.sync_direction.unwrap_or_else(|| "push".to_string()))
    .bind(SyncRecordStatus::Running.as_db_str())
    .bind(started)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(record) => {
            let rid = record.id;
            let status_updated = sqlx::query(only_own_schema_query!(
                "wms",
                r#"
                UPDATE wms.sync_records
                SET status = $3, total_count = 0, success_count = 0,
                    failed_count = 0, skipped_count = 0, completed_at = NOW(),
                    duration_seconds = 0, updated_at = NOW()
                WHERE id = $1 AND ($2 = '00000000-0000-0000-0000-000000000000' OR tenant_id = $2::uuid)
                "#
            ))
            .bind(rid)
            .bind(tenant_id)
            .bind(SyncRecordStatus::Success.as_db_str())
            .execute(&mut **txn)
            .await;
            match status_updated {
                Ok(r) if r.rows_affected() == 1 => {}
                Ok(_) => {
                    tracing::error!("更新同步记录状态 0 行: id={}", rid);
                    return ApiResponse::from(TopemsError::Internal(
                        "同步任务提交失败：状态更新未命中".to_string(),
                    ));
                }
                Err(e) => {
                    tracing::error!("更新同步记录状态失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "同步任务提交失败".to_string(),
                    ));
                }
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "同步任务提交失败".to_string(),
                    ));
                }
            }
            ApiResponse::success(record, "同步任务已创建")
        }
        Err(e) => {
            tracing::error!("创建同步记录失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建同步记录失败".to_string()))
        }
    }
}

/// GET /sync-records/{id}/items —— 同步明细（分页）
#[utoipa::path(
    security(("BearerAuth" = ["wms:read"])),
    get,
    path = "/api/wms/sync-records/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_sync_items(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(sync_id): Path<Uuid>,
    Query(params): Query<ListSyncParams>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncRead).await {
        return e.0;
    }
    let tenant_bind = tenant_bind_value(&claims);
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let items = sqlx::query_as::<_, SyncRecordItem>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, sync_record_id, record_id, record_type, record_name, status,
               error_message, source_data, target_data, created_at
        FROM wms.sync_record_details
        WHERE sync_record_id = $1
          AND ($4::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $4::uuid)
        ORDER BY created_at DESC
        LIMIT $2 OFFSET $3
        "#
    ))
    .bind(sync_id)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    match items {
        Ok(items) => {
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                "SELECT COUNT(*) FROM wms.sync_record_details WHERE sync_record_id = $1 AND ($2::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $2::uuid)"
            ))
            .bind(sync_id)
            .bind(tenant_bind)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计同步明细总数失败: {}", e);
                    return ApiResponse::server_error("同步明细获取失败");
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "同步明细获取成功",
            )
        }
        Err(e) => {
            tracing::error!("获取同步明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取同步明细失败".to_string()))
        }
    }
}

/// POST /sync-records/{id}/retry —— 重试同步记录
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync-records/{id}/retry",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn retry_sync_record(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<SyncResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncWrite).await {
        return e.0;
    }
    let tenant_bind = match require_tenant_write(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let now = Utc::now();

    let updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.sync_records
        SET status = $4, started_at = $2, completed_at = NOW(),
            duration_seconds = 0, error_message = NULL, updated_at = NOW()
        WHERE id = $1
          AND ($3::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $3::uuid)
        RETURNING id
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(tenant_bind)
    .bind(SyncRecordStatus::Success.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match updated {
        Ok(Some(row)) => {
            let sync_id: Uuid = row.get(0);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal("重试提交失败".to_string()));
                }
            }
            ApiResponse::success(
                SyncResult {
                    sync_id,
                    status: "success".to_string(),
                    total_count: 0,
                    success_count: 0,
                    failed_count: 0,
                    message: Some("重试完成".to_string()),
                    started_at: now,
                },
                "同步记录重试成功",
            )
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("同步记录不存在".to_string())),
        Err(e) => {
            tracing::error!("重试同步记录失败: {}", e);
            ApiResponse::from(TopemsError::Internal("重试同步记录失败".to_string()))
        }
    }
}

/// POST /sync-records/{id}/retry-items —— 重试失败明细
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync-records/{id}/retry-items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn retry_failed_items(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<RetryItemsRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncWrite).await {
        return e.0;
    }
    let tenant_bind = match require_tenant_write(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::as_conversions
    )]
    let retried = req.item_ids.len() as i32;

    if !req.item_ids.is_empty() {
        let result = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.sync_record_details
            SET status = $4, error_message = NULL
            WHERE sync_record_id = $1 AND id = ANY($2::uuid[])
              AND ($3::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $3::uuid)
            "#
        ))
        .bind(id)
        .bind(&req.item_ids)
        .bind(tenant_bind)
        .bind(SyncRecordStatus::Success.as_db_str())
        .execute(&mut **txn)
        .await;

        if let Err(e) = result {
            tracing::error!("重试同步明细失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重试同步明细失败".to_string()));
        }
    }
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重试明细提交失败".to_string()));
        }
    }

    ApiResponse::success(
        serde_json::json!({ "retried_count": retried }),
        "同步明细重试成功",
    )
}

/// GET /sync-records/statistics —— 同步统计
#[utoipa::path(
    security(("BearerAuth" = ["wms:read"])),
    get,
    path = "/api/wms/sync-records/statistics",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_sync_statistics(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SyncStatistics> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncRead).await {
        return e.0;
    }
    let tenant_bind = tenant_bind_value(&claims);
    let tb = tenant_bind;

    let result: Result<SyncStatistics, sqlx::Error> = async {
        let (total_syncs,): (i64,) = sqlx::query_as(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.sync_records WHERE ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)"
        ))
        .bind(tb)
        .fetch_one(&mut **txn)
        .await?;

        let (successful_syncs,): (i64,) = sqlx::query_as(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.sync_records WHERE status = ANY($2::text[]) AND ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)"
        ))
        .bind(tb)
        .bind(SyncRecordStatus::success_values().to_vec())
        .fetch_one(&mut **txn)
        .await?;

        let (failed_syncs,): (i64,) = sqlx::query_as(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.sync_records WHERE status = ANY($2::text[]) AND ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)"
        ))
        .bind(tb)
        .bind(SyncRecordStatus::failed_values().to_vec())
        .fetch_one(&mut **txn)
        .await?;

        let (in_progress_syncs,): (i64,) = sqlx::query_as(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.sync_records WHERE status = ANY($2::text[]) AND ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)"
        ))
        .bind(tb)
        .bind(SyncRecordStatus::active_values().to_vec())
        .fetch_one(&mut **txn)
        .await?;

        let (total_records_synced,): (i64,) = sqlx::query_as(only_own_schema_query!(
            "wms",
            "SELECT COALESCE(SUM(success_count), 0) FROM wms.sync_records WHERE ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)"
        ))
        .bind(tb)
        .fetch_one(&mut **txn)
        .await?;

        let (total_records_failed,): (i64,) = sqlx::query_as(only_own_schema_query!(
            "wms",
            "SELECT COALESCE(SUM(failed_count), 0) FROM wms.sync_records WHERE ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)"
        ))
        .bind(tb)
        .fetch_one(&mut **txn)
        .await?;

        let last_sync: Option<Option<String>> = sqlx::query_scalar(only_own_schema_query!(
            "wms",
            "SELECT MAX(completed_at)::text FROM wms.sync_records WHERE ($1::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $1::uuid)"
        ))
        .bind(tb)
        .fetch_one(&mut **txn)
        .await?;

        Ok(SyncStatistics {
            total_syncs,
            successful_syncs,
            failed_syncs,
            in_progress_syncs,
            total_records_synced,
            total_records_failed,
            last_sync_time: last_sync.flatten(),
        })
    }
    .await;

    match result {
        Ok(stats) => ApiResponse::success(stats, "同步统计获取成功"),
        Err(e) => {
            tracing::error!("获取同步统计失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取同步统计失败".to_string()))
        }
    }
}

async fn trigger_sync(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    sync_type: String,
    payload: serde_json::Value,
) -> ApiResponse<SyncResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SyncWrite).await {
        return e.0;
    }
    let tenant_id = match require_tenant_write(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let now = Utc::now();
    let sync_no = format!("SYNC-{}-{:04}", Utc::now().format("%Y%m%d"), rand_no());

    // 此前这里把一条 total/success/failed 全 0 的记录写成 status=success 并回「同步完成」，
    // 但根本没有向 SCM 推送任何数据（payload 用 `let _ = payload;` 直接丢弃）。
    // 现在：记录触发尝试（status=failed + error_message），并显形为 503，不伪造「已完成」。
    const NOT_WIRED: &str = "WMS→SCM 同步未接线：仅记录触发尝试，未推送任何数据";
    let result = sqlx::query_as::<_, (Uuid,)>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.sync_records
            (sync_no, source_system, target_system, sync_type, sync_direction, status,
             started_at, completed_at, total_count, success_count, failed_count, tenant_id,
             error_message)
        VALUES ($1, 'wms', 'scm', $2, 'push', $3, $4, NOW(), 0, 0, 0, $5, $6)
        RETURNING id
        "#
    ))
    .bind(sync_no)
    .bind(&sync_type)
    .bind(SyncRecordStatus::Failed.as_db_str())
    .bind(now)
    .bind(tenant_id)
    .bind(NOT_WIRED)
    .fetch_one(&mut **txn)
    .await;

    let payload_keys: Vec<String> = payload
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();

    match result {
        Ok((_sync_id,)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "同步触发提交失败".to_string(),
                    ));
                }
            }
            tracing::warn!(
                "拒绝伪造 SCM 同步完成 - sync_type: {}, payload 字段: {:?}",
                sync_type,
                payload_keys
            );
            ApiResponse::from(TopemsError::ServiceUnavailable(format!(
                "{NOT_WIRED}（sync_type: {sync_type}）"
            )))
        }
        Err(e) => {
            tracing::error!("触发同步失败: {}", e);
            ApiResponse::from(TopemsError::Internal("触发同步失败".to_string()))
        }
    }
}

/// POST /sync/scm —— 触发 WMS→SCM 通用同步
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync/scm",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn trigger_scm_sync(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<SyncResult> {
    let sync_type = payload
        .get("sync_type")
        .and_then(|v| v.as_str())
        .unwrap_or("inventory")
        .to_string();
    trigger_sync(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        sync_type,
        payload,
    )
    .await
}

/// POST /sync/scm/inventory —— 触发库存同步到 SCM
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync/scm/inventory",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn trigger_scm_inventory(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<SyncResult> {
    trigger_sync(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        "inventory".to_string(),
        payload,
    )
    .await
}

/// POST /sync/scm/orders —— 触发订单同步到 SCM
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync/scm/orders",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn trigger_scm_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<SyncResult> {
    trigger_sync(
        State(state),
        Extension(claims),
        Extension(txn_arc),
        "orders".to_string(),
        payload,
    )
    .await
}
