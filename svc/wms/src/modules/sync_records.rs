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

#[derive(Debug, Deserialize, utoipa::ToSchema)]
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

fn rand_no() -> String {
    // 原来取 SystemTime 的 subsec_nanos() % 10000，同一纳秒窗口内并发触发会拿到相同后缀，
    // sync_no 没有唯一约束，结果就是列表里出现重复编号；改用 UUID 前 6 位十六进制。
    Uuid::new_v4().simple().to_string()[..6].to_string()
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
    // page_size 原来只 .min(100)：0 退化成 LIMIT 0，负数被 PG 拒绝成 500。
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    // 空串等价于不筛选，否则前端清空输入框会变成「查 source_system = ''」恒空列表。
    let source_system = params
        .source_system
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let target_system = params
        .target_system
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let sync_type = params
        .sync_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let status_filter = match params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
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
    .bind(source_system)
    .bind(target_system)
    .bind(sync_type)
    .bind(status_filter.as_deref())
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
            .bind(source_system)
            .bind(target_system)
            .bind(sync_type)
            .bind(status_filter.as_deref())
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

/// POST /sync-records —— 创建同步记录并触发一次 WMS→SCM 同步
///
/// WMS→SCM 推送链路尚未接线：这里只落一条「触发尝试」记录（status=failed + error_message），
/// 并返回 503。原实现先写 running、随即改成 success 且计数全 0，等于把「什么都没做」记成
/// 「同步成功」，与同文件 `trigger_sync` 已修正的口径保持一致。
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync-records",
    tag = "wms",
    request_body = CreateSyncRequest,
    responses(
        (status = 200, description = "OK"),
        (status = 503, description = "WMS→SCM 同步链路未接线")
    )
)]
pub async fn create_sync_record(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateSyncRequest>,
) -> ApiResponse<serde_json::Value> {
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
    let sync_type = req.sync_type.trim().to_string();
    if sync_type.is_empty() {
        return ApiResponse::bad_request("sync_type 不能为空");
    }
    let sync_no = format!("SYNC-{}-{}", Utc::now().format("%Y%m%d"), rand_no());
    let started = Utc::now();
    const NOT_WIRED: &str = "WMS→SCM 同步未接线：仅记录触发尝试，未推送任何数据";

    let inserted = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.sync_records
            (sync_no, source_system, target_system, sync_type, sync_direction, status,
             started_at, completed_at, total_count, success_count, failed_count,
             skipped_count, duration_seconds, error_message, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), 0, 0, 0, 0, 0, $8, $9)
        RETURNING id
        "#
    ))
    .bind(&sync_no)
    .bind(req.source_system.unwrap_or_else(|| "wms".to_string()))
    .bind(req.target_system.unwrap_or_else(|| "scm".to_string()))
    .bind(&sync_type)
    .bind(req.sync_direction.unwrap_or_else(|| "push".to_string()))
    .bind(SyncRecordStatus::Failed.as_db_str())
    .bind(started)
    .bind(NOT_WIRED)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let sync_id: Uuid = match inserted {
        Ok(row) => row.get("id"),
        Err(e) => {
            tracing::error!("创建同步记录失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建同步记录失败".to_string()));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("同步任务提交失败".to_string()));
        }
    }
    tracing::warn!(
        "拒绝伪造 SCM 同步完成 - create_sync_record sync_id={sync_id} sync_type={sync_type}"
    );
    ApiResponse::from(TopemsError::ServiceUnavailable(format!(
        "{NOT_WIRED}（sync_type: {sync_type}, sync_id: {sync_id}）"
    )))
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
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    // 前端 `listItems(id, { status })` 会传状态筛选，原来 handler 收下 ListSyncParams 却完全忽略，
    // 想筛「只看失败明细」时被静默丢弃、返回全量。
    let status_filter = match params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => match SyncRecordStatus::from_db_str(raw) {
            Some(s) => Some(s.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的同步明细状态过滤值"),
        },
        None => None,
    };

    let items = sqlx::query_as::<_, SyncRecordItem>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, sync_record_id, record_id, record_type, record_name, status,
               error_message, source_data, target_data, created_at
        FROM wms.sync_record_details
        WHERE sync_record_id = $1
          AND ($4::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $4::uuid)
          AND ($5::text IS NULL OR status = $5)
        ORDER BY created_at DESC
        LIMIT $2 OFFSET $3
        "#
    ))
    .bind(sync_id)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .bind(status_filter.as_deref())
    .fetch_all(&mut **txn)
    .await;

    match items {
        Ok(items) => {
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                "SELECT COUNT(*) FROM wms.sync_record_details WHERE sync_record_id = $1 AND ($2::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $2::uuid) AND ($3::text IS NULL OR status = $3)"
            ))
            .bind(sync_id)
            .bind(tenant_bind)
            .bind(status_filter.as_deref())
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
///
/// 重试链路（WMS→SCM 推送）尚未接线。原实现直接把记录改成 success、清空 error_message、
/// duration 置 0 并回「重试完成」：失败记录点一次重试就从统计里消失，属于把失败洗成成功。
/// 现在只推进 updated_at 记录一次重试尝试（状态、计数、原始 error_message 全部保留），并以 503 显形。
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync-records/{id}/retry",
    tag = "wms",
    responses(
        (status = 200, description = "OK"),
        (status = 503, description = "WMS→SCM 重试链路未接线")
    )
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

    let current: Option<String> = sqlx::query_scalar(only_own_schema_query!(
        "wms",
        r#"
        SELECT status FROM wms.sync_records
        WHERE id = $1
          AND ($2::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $2::uuid)
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::error!("查询同步记录状态失败: {}", e);
        None
    });

    let Some(current) = current else {
        return ApiResponse::from(TopemsError::ResourceNotFound("同步记录不存在".to_string()));
    };
    if SyncRecordStatus::success_values().contains(&current.as_str()) {
        return ApiResponse::bad_request("该同步记录已是成功状态，无需重试");
    }

    const NOT_WIRED: &str = "WMS→SCM 重试链路未接线：本次仅记录重试尝试，未推送任何数据";
    // 只推进 updated_at，绝不覆盖 error_message：原失败原因（如「SCM 侧 409：物料编码不存在」）
    // 是唯一的诊断信息、表里没有第二列保存它，一旦写成「链路未接线」就永久丢失。
    // 「本次未接线」的说明通过 503 响应体回给调用方，不必落到记录上。
    let touched = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.sync_records
        SET updated_at = NOW()
        WHERE id = $1
          AND ($2::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $2::uuid)
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    match touched {
        Ok(_) => {}
        Err(e) => {
            tracing::error!("记录重试尝试失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重试同步记录失败".to_string()));
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重试提交失败".to_string()));
        }
    }
    tracing::warn!("拒绝伪造 SCM 重试完成 - sync_record_id={id} current_status={current}");
    ApiResponse::from(TopemsError::ServiceUnavailable(format!(
        "{NOT_WIRED}（sync_record_id: {id}, 当前状态: {current}）"
    )))
}

/// POST /sync-records/{id}/retry-items —— 重试失败明细
///
/// 与 `retry_sync_record` 同因：明细重试链路未接线。原实现把选中明细一律改成 success
/// 并清空 error_message，`retried_count` 还直接用请求数组长度（跨记录、跨租户、不存在
/// 的 id 也计入），等于既洗白数据又虚报条数。现在只读统计命中的失败明细并以 503 显形。
#[utoipa::path(
    security(("BearerAuth" = ["wms:write"])),
    post,
    path = "/api/wms/sync-records/{id}/retry-items",
    tag = "wms",
    responses(
        (status = 200, description = "OK"),
        (status = 503, description = "WMS→SCM 明细重试链路未接线")
    )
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
    if req.item_ids.is_empty() {
        return ApiResponse::bad_request("item_ids 不能为空");
    }

    let record_exists: Option<Uuid> = sqlx::query_scalar(only_own_schema_query!(
        "wms",
        r#"
        SELECT id FROM wms.sync_records
        WHERE id = $1
          AND ($2::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $2::uuid)
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::error!("查询同步记录失败: {}", e);
        None
    });
    if record_exists.is_none() {
        return ApiResponse::from(TopemsError::ResourceNotFound("同步记录不存在".to_string()));
    }

    // 只读统计：请求里的 id 有多少条真的落在本记录、本租户且仍是失败态。
    let matched: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "wms",
        r#"
        SELECT COUNT(*) FROM wms.sync_record_details
        WHERE sync_record_id = $1 AND id = ANY($2::uuid[])
          AND ($3::uuid = '00000000-0000-0000-0000-000000000000' OR tenant_id = $3::uuid)
          AND status = ANY($4::text[])
        "#
    ))
    .bind(id)
    .bind(&req.item_ids)
    .bind(tenant_bind)
    .bind(SyncRecordStatus::failed_values().to_vec())
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计待重试明细失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重试同步明细失败".to_string()));
        }
    };

    drop(guard);
    tracing::warn!(
        "拒绝伪造 SCM 明细重试完成 - sync_record_id={id} requested={} matched_failed={matched}",
        req.item_ids.len()
    );
    ApiResponse::from(TopemsError::ServiceUnavailable(format!(
        "WMS→SCM 明细重试链路未接线：请求 {} 条明细，命中失败明细 {matched} 条，未做任何状态变更",
        req.item_ids.len()
    )))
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
    let sync_no = format!("SYNC-{}-{}", Utc::now().format("%Y%m%d"), rand_no());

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
