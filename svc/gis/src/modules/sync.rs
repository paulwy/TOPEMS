#![allow(dead_code)]

use crate::models::{DeviceLocation, EvidenceRecord, TrackPosition, TrackRecord};
use axum::{
    extract::{FromRequestParts, State},
    http::request::Parts,
    Extension, Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::{response::ApiResponse, TopemsError};
use topems_shared_db::scope::Db;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub(crate) struct TenantContext {
    tenant_id: Uuid,
    user_id: Uuid,
}

pub struct TenantRequest {
    ctx: TenantContext,
}

impl<S> FromRequestParts<S> for TenantRequest
where
    S: Send + Sync,
{
    type Rejection = ApiResponse<()>;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let tenant_ctx = parts
            .extensions
            .get::<TenantContext>()
            .cloned()
            .ok_or_else(|| ApiResponse::unauthorized("缺少租户上下文信息"))?;

        Ok(TenantRequest { ctx: tenant_ctx })
    }
}

// ==================== 请求结构 ====================

/// 批量位置上报
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchPositionUpload {
    pub device_id: Uuid,
    pub positions: Vec<PositionItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionItem {
    pub position: serde_json::Value,
    pub altitude: Option<f64>,
    pub speed: Option<f64>,
    pub heading: Option<f64>,
    pub accuracy: Option<f64>,
    pub battery_level: Option<i32>,
    pub timestamp: DateTime<Utc>,
}

/// 批量取证上传
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchEvidenceUpload {
    pub evidence_list: Vec<EvidenceUploadItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceUploadItem {
    pub local_id: String, // 客户端本地ID，用于关联
    pub title: String,
    pub evidence_type: String,
    pub position: serde_json::Value,
    pub file_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration: Option<i32>,
    pub file_size: Option<i64>,
    pub file_hash: Option<String>,
    pub recorded_by: Uuid,
    pub recorded_at: DateTime<Utc>,
    pub tags: Option<Vec<String>>,
    pub description: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

/// 同步响应
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncResponse {
    pub synced_evidence: Vec<SyncedEvidenceResult>,
    pub synced_positions: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncedEvidenceResult {
    pub local_id: String,
    pub server_id: Uuid,
    pub success: bool,
    pub error: Option<String>,
}

/// 离线数据下载请求
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineDataRequest {
    pub include_devices: bool,
    pub include_tracks: bool,
    pub include_evidence: bool,
    pub device_ids: Option<Vec<Uuid>>,
    pub track_date_from: Option<DateTime<Utc>>,
    pub track_date_to: Option<DateTime<Utc>>,
}

/// 离线数据响应
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineDataResponse {
    pub devices: Vec<DeviceLocation>,
    pub tracks: Vec<TrackRecord>,
    pub track_positions: Vec<TrackPosition>,
    pub evidence: Vec<EvidenceRecord>,
    pub synced_at: DateTime<Utc>,
}

// ==================== 批量位置上报 ====================

#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
/// 批量上报设备位置（支持离线同步）- 优化版本
#[utoipa::path(
    post,
    path = "/sync/positions/batch",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
#[allow(dead_code)]
pub async fn batch_upload_positions(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    TenantRequest { ctx }: TenantRequest,
    Json(payload): Json<BatchPositionUpload>,
) -> ApiResponse<usize> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    if payload.positions.is_empty() {
        return ApiResponse::success(0, "没有需要同步的位置数据");
    }

    let positions = payload.positions;
    let tenant_id = ctx.tenant_id;
    let device_id = payload.device_id;

    // 使用批量插入优化性能
    let mut query_builder: sqlx::QueryBuilder<sqlx::Postgres> =
        sqlx::QueryBuilder::new(
            "INSERT INTO gis.device_location_records (device_id, tenant_id, position, altitude, speed, direction, accuracy, battery_level, recorded_at)"
        );

    query_builder.push_values(positions.iter(), |mut b, pos| {
        b.push_bind(device_id)
            .push_bind(tenant_id)
            .push_bind(&pos.position)
            .push_bind(pos.altitude)
            .push_bind(pos.speed)
            .push_bind(pos.heading)
            .push_bind(pos.accuracy)
            .push_bind(pos.battery_level)
            .push_bind(pos.timestamp);
    });

    let query = query_builder.build();
    match query.execute(&mut scope).await {
        Ok(result) => {
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("事务提交失败", e));
            }
            let synced_count = result.rows_affected() as usize;
            ApiResponse::success(synced_count, &format!("成功同步 {} 个位置", synced_count))
        }
        Err(e) => ApiResponse::from(TopemsError::internal("位置同步失败", e)),
    }
}

// ==================== 批量取证上传 ====================

/// 批量上传取证记录（支持离线同步）
#[utoipa::path(
    post,
    path = "/sync/evidence/batch",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
#[allow(dead_code)]
pub async fn batch_upload_evidence(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    TenantRequest { ctx }: TenantRequest,
    Json(payload): Json<BatchEvidenceUpload>,
) -> ApiResponse<SyncResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    if payload.evidence_list.is_empty() {
        return ApiResponse::success(
            SyncResponse {
                synced_evidence: vec![],
                synced_positions: 0,
                errors: vec![],
            },
            "没有需要同步的取证数据",
        );
    }

    let mut results = Vec::new();
    let mut errors = Vec::new();

    for evidence in &payload.evidence_list {
        // 单条失败必须回滚到保存点，否则 PostgreSQL 事务会进入 aborted 状态，
        // 后续取证项和最终提交都会失败，无法兑现“失败项不影响其余项”的批量语义。
        if let Err(e) = sqlx::query("SAVEPOINT gis_evidence_item")
            .execute(&mut scope)
            .await
        {
            return ApiResponse::from(TopemsError::internal("创建取证同步保存点失败", e));
        }

        let insert_result = sqlx::query_as::<_, EvidenceRecord>(only_own_schema_query!(
            "gis",
            r#"
            INSERT INTO gis.evidence_records
            (tenant_id, title, evidence_type, position, file_url, thumbnail_url,
             duration, file_size, file_hash, recorded_by, recorded_at, tags, description, metadata)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
            RETURNING *
            "#
        ))
        .bind(ctx.tenant_id)
        .bind(&evidence.title)
        .bind(&evidence.evidence_type)
        .bind(&evidence.position)
        .bind(&evidence.file_url)
        .bind(&evidence.thumbnail_url)
        .bind(evidence.duration)
        .bind(evidence.file_size)
        .bind(&evidence.file_hash)
        .bind(evidence.recorded_by)
        .bind(evidence.recorded_at)
        .bind(&evidence.tags)
        .bind(&evidence.description)
        .bind(&evidence.metadata)
        .fetch_one(&mut scope)
        .await;

        match insert_result {
            Ok(record) => {
                if let Err(e) = sqlx::query("RELEASE SAVEPOINT gis_evidence_item")
                    .execute(&mut scope)
                    .await
                {
                    return ApiResponse::from(TopemsError::internal("释放取证同步保存点失败", e));
                }

                results.push(SyncedEvidenceResult {
                    local_id: evidence.local_id.clone(),
                    server_id: record.id,
                    success: true,
                    error: None,
                });
            }
            Err(e) => {
                if let Err(rollback_err) = sqlx::query("ROLLBACK TO SAVEPOINT gis_evidence_item")
                    .execute(&mut scope)
                    .await
                {
                    return ApiResponse::from(TopemsError::internal(
                        "回滚失败取证保存点失败",
                        rollback_err,
                    ));
                }

                if let Err(release_err) = sqlx::query("RELEASE SAVEPOINT gis_evidence_item")
                    .execute(&mut scope)
                    .await
                {
                    return ApiResponse::from(TopemsError::internal(
                        "释放回滚后的取证保存点失败",
                        release_err,
                    ));
                }

                let error_msg = format!("取证 {} 同步失败: {}", evidence.local_id, e);
                errors.push(error_msg.clone());
                results.push(SyncedEvidenceResult {
                    local_id: evidence.local_id.clone(),
                    server_id: Uuid::nil(),
                    success: false,
                    error: Some(e.to_string()),
                });
            }
        }
    }

    let success_count = results.iter().filter(|r| r.success).count();
    let failure_count = results.len() - success_count;
    let response = SyncResponse {
        synced_evidence: results,
        synced_positions: success_count,
        errors,
    };
    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    ApiResponse::success(
        response,
        &format!(
            "取证同步完成: {} 成功, {} 失败",
            success_count, failure_count
        ),
    )
}

// ==================== 离线数据下载 ====================

/// 下载离线业务数据
#[utoipa::path(
    post,
    path = "/sync/offline-data",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
#[allow(dead_code)]
pub async fn download_offline_data(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    TenantRequest { ctx: _ }: TenantRequest,
    Extension(_claims): Extension<Claims>,
    Json(payload): Json<OfflineDataRequest>,
) -> ApiResponse<OfflineDataResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    let mut devices = Vec::new();
    let mut tracks = Vec::new();
    let mut track_positions = Vec::new();
    let mut evidence = Vec::new();

    // 下载设备数据
    if payload.include_devices {
        match sqlx::query_as::<_, DeviceLocation>(
            only_own_schema_query!("gis", "SELECT id, tenant_id, map_id, device_name, device_code, device_type, position, status, description, last_inspected, created_at, updated_at FROM gis.device_locations ORDER BY created_at DESC"),
        )
        .fetch_all(&mut scope)
        .await
        {
            Ok(data) => devices = data,
            Err(e) => {
                return ApiResponse::from(TopemsError::internal("下载设备数据失败", e))
            }
        }
    }

    // 下载轨迹数据
    if payload.include_tracks {
        let mut query = "SELECT id, tenant_id, device_id, device_name, start_time, end_time, total_distance, created_at FROM gis.track_records WHERE TRUE".to_string();

        if payload.track_date_from.is_some() {
            query.push_str(" AND start_time >= $1");
        }
        if payload.track_date_to.is_some() {
            query.push_str(" AND end_time <= $2");
        }
        query.push_str(" ORDER BY start_time DESC");

        let mut q = sqlx::query_as::<_, TrackRecord>(sqlx::AssertSqlSafe(query));
        if let Some(ref date_from) = payload.track_date_from {
            q = q.bind(date_from);
        }
        if let Some(ref date_to) = payload.track_date_to {
            q = q.bind(date_to);
        }

        match q.fetch_all(&mut scope).await {
            Ok(data) => tracks = data,
            Err(e) => return ApiResponse::from(TopemsError::internal("下载轨迹数据失败", e)),
        }

        // 下载轨迹位置点
        if !tracks.is_empty() {
            let track_ids: Vec<Uuid> = tracks.iter().map(|t| t.id).collect();
            match sqlx::query_as::<_, TrackPosition>(
                only_own_schema_query!("gis", "SELECT id, track_id, position, altitude, speed, heading, accuracy, battery_level, timestamp, created_at FROM gis.track_positions WHERE track_id = ANY($1) ORDER BY timestamp ASC"),
            )
            .bind(&track_ids)
            .fetch_all(&mut scope)
            .await
            {
                Ok(data) => track_positions = data,
                Err(e) => {
                    return ApiResponse::from(TopemsError::internal("下载轨迹位置数据失败", e))
                }
            }
        }
    }

    // 下载取证数据
    if payload.include_evidence {
        match sqlx::query_as::<_, EvidenceRecord>(
            only_own_schema_query!("gis", "SELECT id, tenant_id, title, evidence_type, position, file_url, thumbnail_url, duration, file_size, file_hash, recorded_by, recorded_at, tags, description, metadata, created_at, updated_at FROM gis.evidence_records ORDER BY recorded_at DESC"),
        )
        .fetch_all(&mut scope)
        .await
        {
            Ok(data) => evidence = data,
            Err(e) => return ApiResponse::from(TopemsError::internal("下载取证数据失败", e)),
        }
    }

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    ApiResponse::success(
        OfflineDataResponse {
            devices,
            tracks,
            track_positions,
            evidence,
            synced_at: Utc::now(),
        },
        "离线数据下载成功",
    )
}

// ==================== 同步状态查询 ====================

/// 获取同步状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatusResponse {
    pub server_time: DateTime<Utc>,
    pub pending_count: i64,
}

pub async fn get_sync_status(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    TenantRequest { ctx: _ }: TenantRequest,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<SyncStatusResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    // 统计待处理的数据量（最近24小时内的位置记录）
    let result = sqlx::query_as::<_, (i64,)>(only_own_schema_query!(
        "gis",
        r#"
        SELECT COUNT(*) FROM gis.device_location_records WHERE recorded_at > NOW() - INTERVAL '24 hours'
        "#
    ))
    .fetch_one(&mut scope)
    .await;

    let pending_count = match result {
        Ok((count,)) => count,
        Err(_) => 0,
    };

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    ApiResponse::success(
        SyncStatusResponse {
            server_time: Utc::now(),
            pending_count,
        },
        "获取同步状态成功",
    )
}
