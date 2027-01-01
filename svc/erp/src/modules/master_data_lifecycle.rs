//! V38.0 AC-10: 主数据生命周期管理（归档/恢复/销毁策略 + 合规审计）
//!
//! 提供主数据归档、恢复、安排销毁、取消销毁、执行销毁（软删除）功能，
//! 以及已归档和待销毁主数据列表查询。
//! 从 master_data_refs.rs 拆分。

use axum::extract::{Extension, Path, Query, State};
use axum::Json;
use serde::Deserialize;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};
use utoipa::IntoParams;

use super::master_data_crud::{normalize_filter, normalize_pagination};
use super::master_data_refs::{MasterDataRef, MasterDataRow};
use super::ApiState;

#[derive(Debug, Deserialize)]
pub struct ArchiveRequest {
    pub reason: String,
    pub archived_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RestoreRequest {
    pub restored_by: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ScheduleDestructionRequest {
    pub scheduled_at: Option<chrono::DateTime<chrono::Utc>>,
    pub reason: String,
    pub scheduled_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DestroyRequest {
    pub destroyed_by: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct LifecycleQuery {
    pub domain: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

/// V38.0 AC-10: 内部辅助函数 - 记录生命周期审计事件
#[allow(clippy::indexing_slicing)] // pos/job_pos/idx 由 position() 前置校验（Some 或 else 提前返回）保证存在，索引数学安全
async fn record_lifecycle_audit(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    master_data_id: &str,
    domain: &str,
    action: &str,
    changed_by: Option<&str>,
    old_status: &str,
    new_status: &str,
    reason: Option<&str>,
) -> Result<(), TopemsError> {
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| TopemsError::internal("获取租户作用域失败", e))?;
    let id = uuid::Uuid::new_v4();
    let now = chrono::Utc::now();
    let old_values = serde_json::json!({
        "status": old_status,
    });
    let mut new_values = serde_json::json!({
        "status": new_status,
    });
    if let Some(r) = reason {
        new_values["reason"] = serde_json::json!(r);
    }

    sqlx::query(only_own_schema_query!(
        "erp",
        r#"INSERT INTO erp.erp_master_data_audit_trail
           (id, master_data_id, domain, action, source_service, target_service,
            changed_by, old_values, new_values, created_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#
    ))
    .bind(id)
    .bind(master_data_id)
    .bind(domain)
    .bind(action)
    .bind("erp")
    .bind("erp")
    .bind(changed_by)
    .bind(old_values)
    .bind(new_values)
    .bind(now)
    .execute(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("记录生命周期审计事件失败", e))?;
    Ok(())
}

/// V38.0 AC-10: 归档主数据引用
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:read"])),
    path = "/api/erp/master-data-refs/{master_data_id}/archive",
    tag = "Master Data",
    operation_id = "archive_master_data_ref",
    responses((status = 200, description = "OK")),
)]
pub async fn archive_master_data_ref(
    State(state): State<ApiState>,
    Extension(_claims): Extension<Claims>,
    Path(master_data_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ArchiveRequest>,
) -> ApiResponse<MasterDataRef> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // 归档：uuid 列入参先做解析校验，非法值给 400，不落到 PG 的 22P02。
    if let Some(raw) = req.archived_by.as_deref() {
        if uuid::Uuid::parse_str(raw).is_err() {
            return ApiResponse::bad_request("archived_by 不是合法 UUID");
        }
    }
    let now = chrono::Utc::now();

    let row = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
    ))
    .bind(&master_data_id)
    .fetch_optional(&mut **txn)
    .await;

    match row {
        Ok(Some(existing)) => {
            if existing.status == "archived" {
                return ApiResponse::bad_request("主数据已处于归档状态");
            }
            if existing.status == "destroyed" {
                return ApiResponse::bad_request("已销毁的主数据无法归档");
            }

            let old_status = existing.status.clone();
            let domain = existing.domain.clone();

            let result = sqlx::query(only_own_schema_query!(
                "erp",
                r#"UPDATE erp.erp_master_data_refs
                   SET status = 'archived',
                       archived_at = $1,
                       archived_by = $2::uuid,
                       archive_reason = $3,
                       updated_at = $4
                   WHERE master_data_id = $5"#
            ))
            .bind(now)
            .bind(&req.archived_by)
            .bind(&req.reason)
            .bind(now)
            .bind(&master_data_id)
            .execute(&mut **txn)
            .await;

            match result {
                Ok(_) => {
                    if let Err(e) = record_lifecycle_audit(
                        txn,
                        &state.db,
                        &master_data_id,
                        &domain,
                        "archive",
                        req.archived_by.as_deref(),
                        &old_status,
                        "archived",
                        Some(&req.reason),
                    )
                    .await
                    {
                        tracing::error!("记录生命周期审计事件失败: {}", e);
                        return ApiResponse::from(TopemsError::internal(
                            "记录生命周期审计事件失败",
                            e,
                        ));
                    }

                    let updated = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
                        "erp",
                        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
                    ))
                    .bind(&master_data_id)
                    .fetch_one(&mut **txn)
                    .await;

                    match updated {
                        Ok(row) => {
                            if let Some(t) = guard.take() {
                                if let Err(e) = t.commit().await {
                                    tracing::error!("事务提交失败: {}", e);
                                    return ApiResponse::server_error("事务提交失败");
                                }
                            }
                            ApiResponse::success(row.into(), "主数据归档成功")
                        }
                        Err(e) => {
                            tracing::warn!("[erp-mdm] 查询归档后数据失败: {}", e);
                            ApiResponse::server_error("归档成功但查询失败")
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("[erp-mdm] 归档主数据失败: {}", e);
                    ApiResponse::from(TopemsError::internal("归档失败", e))
                }
            }
        }
        Ok(None) => ApiResponse::not_found("未找到主数据引用"),
        Err(e) => {
            tracing::warn!("[erp-mdm] 查询主数据失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

/// V38.0 AC-10: 恢复已归档的主数据引用
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:read"])),
    path = "/api/erp/master-data-refs/{master_data_id}/restore",
    tag = "Master Data",
    operation_id = "restore_master_data_ref",
    responses((status = 200, description = "OK")),
)]
pub async fn restore_master_data_ref(
    State(state): State<ApiState>,
    Extension(_claims): Extension<Claims>,
    Path(master_data_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RestoreRequest>,
) -> ApiResponse<MasterDataRef> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let now = chrono::Utc::now();

    let row = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
    ))
    .bind(&master_data_id)
    .fetch_optional(&mut **txn)
    .await;

    match row {
        Ok(Some(existing)) => {
            if existing.status != "archived" {
                return ApiResponse::bad_request("只有已归档的主数据才能恢复");
            }

            let old_status = existing.status.clone();
            let domain = existing.domain.clone();

            let result = sqlx::query(only_own_schema_query!(
                "erp",
                r#"UPDATE erp.erp_master_data_refs
                   SET status = 'active',
                       archived_at = NULL,
                       archived_by = NULL,
                       archive_reason = NULL,
                       updated_at = $1
                   WHERE master_data_id = $2"#
            ))
            .bind(now)
            .bind(&master_data_id)
            .execute(&mut **txn)
            .await;

            match result {
                Ok(_) => {
                    if let Err(e) = record_lifecycle_audit(
                        txn,
                        &state.db,
                        &master_data_id,
                        &domain,
                        "restore",
                        req.restored_by.as_deref(),
                        &old_status,
                        "active",
                        req.reason.as_deref(),
                    )
                    .await
                    {
                        tracing::error!("记录生命周期审计事件失败: {}", e);
                        return ApiResponse::from(TopemsError::internal(
                            "记录生命周期审计事件失败",
                            e,
                        ));
                    }

                    let updated = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
                        "erp",
                        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
                    ))
                    .bind(&master_data_id)
                    .fetch_one(&mut **txn)
                    .await;

                    match updated {
                        Ok(row) => {
                            if let Some(t) = guard.take() {
                                if let Err(e) = t.commit().await {
                                    tracing::error!("事务提交失败: {}", e);
                                    return ApiResponse::server_error("事务提交失败");
                                }
                            }
                            ApiResponse::success(row.into(), "主数据恢复成功")
                        }
                        Err(e) => {
                            tracing::warn!("[erp-mdm] 查询恢复后数据失败: {}", e);
                            ApiResponse::server_error("恢复成功但查询失败")
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("[erp-mdm] 恢复主数据失败: {}", e);
                    ApiResponse::from(TopemsError::internal("恢复失败", e))
                }
            }
        }
        Ok(None) => ApiResponse::not_found("未找到主数据引用"),
        Err(e) => {
            tracing::warn!("[erp-mdm] 查询主数据失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

/// V38.0 AC-10: 安排销毁计划
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/master-data-refs/{master_data_id}/schedule-destruction",
    tag = "Master Data",
    operation_id = "schedule_destruction",
    responses((status = 200, description = "OK")),
)]
pub async fn schedule_destruction(
    State(state): State<ApiState>,
    Extension(_claims): Extension<Claims>,
    Path(master_data_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ScheduleDestructionRequest>,
) -> ApiResponse<MasterDataRef> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // 计划销毁：uuid 列入参先做解析校验，非法值给 400，不落到 PG 的 22P02。
    if let Some(raw) = req.scheduled_by.as_deref() {
        if uuid::Uuid::parse_str(raw).is_err() {
            return ApiResponse::bad_request("scheduled_by 不是合法 UUID");
        }
    }
    let now = chrono::Utc::now();
    let scheduled_at = req
        .scheduled_at
        .unwrap_or_else(|| now + chrono::Duration::days(30));

    let row = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
    ))
    .bind(&master_data_id)
    .fetch_optional(&mut **txn)
    .await;

    match row {
        Ok(Some(existing)) => {
            if existing.status == "destroyed" {
                return ApiResponse::bad_request("已销毁的主数据无法安排销毁计划");
            }

            let old_status = existing.status.clone();
            let domain = existing.domain.clone();

            let result = sqlx::query(only_own_schema_query!(
                "erp",
                r#"UPDATE erp.erp_master_data_refs
                   SET status = 'pending_destruction',
                       destroy_scheduled_at = $1,
                       destroy_reason = $2,
                       destroy_scheduled_by = $3::uuid,
                       updated_at = $4
                   WHERE master_data_id = $5"#
            ))
            .bind(scheduled_at)
            .bind(&req.reason)
            .bind(&req.scheduled_by)
            .bind(now)
            .bind(&master_data_id)
            .execute(&mut **txn)
            .await;

            match result {
                Ok(_) => {
                    if let Err(e) = record_lifecycle_audit(
                        txn,
                        &state.db,
                        &master_data_id,
                        &domain,
                        "schedule_destruction",
                        req.scheduled_by.as_deref(),
                        &old_status,
                        "pending_destruction",
                        Some(&req.reason),
                    )
                    .await
                    {
                        tracing::error!("记录生命周期审计事件失败: {}", e);
                        return ApiResponse::from(TopemsError::internal(
                            "记录生命周期审计事件失败",
                            e,
                        ));
                    }

                    let updated = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
                        "erp",
                        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
                    ))
                    .bind(&master_data_id)
                    .fetch_one(&mut **txn)
                    .await;

                    match updated {
                        Ok(row) => {
                            if let Some(t) = guard.take() {
                                if let Err(e) = t.commit().await {
                                    tracing::error!("事务提交失败: {}", e);
                                    return ApiResponse::server_error("事务提交失败");
                                }
                            }
                            ApiResponse::success(row.into(), "销毁计划已安排")
                        }
                        Err(e) => {
                            tracing::warn!("[erp-mdm] 查询销毁计划数据失败: {}", e);
                            ApiResponse::server_error("计划安排成功但查询失败")
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("[erp-mdm] 安排销毁计划失败: {}", e);
                    ApiResponse::from(TopemsError::internal("安排失败", e))
                }
            }
        }
        Ok(None) => ApiResponse::not_found("未找到主数据引用"),
        Err(e) => {
            tracing::warn!("[erp-mdm] 查询主数据失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

/// V38.0 AC-10: 取消销毁计划
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/master-data-refs/{master_data_id}/cancel-destruction",
    tag = "Master Data",
    operation_id = "cancel_destruction",
    responses((status = 200, description = "OK")),
)]
pub async fn cancel_destruction(
    State(state): State<ApiState>,
    Extension(_claims): Extension<Claims>,
    Path(master_data_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<MasterDataRef> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let now = chrono::Utc::now();

    let row = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
    ))
    .bind(&master_data_id)
    .fetch_optional(&mut **txn)
    .await;

    match row {
        Ok(Some(existing)) => {
            if existing.status != "pending_destruction" {
                return ApiResponse::bad_request("只有待销毁状态的主数据才能取消销毁计划");
            }

            let old_status = existing.status.clone();
            let domain = existing.domain.clone();

            let result = sqlx::query(only_own_schema_query!(
                "erp",
                r#"UPDATE erp.erp_master_data_refs
                   SET status = 'active',
                       destroy_scheduled_at = NULL,
                       destroy_reason = NULL,
                       destroy_scheduled_by = NULL,
                       updated_at = $1
                   WHERE master_data_id = $2"#
            ))
            .bind(now)
            .bind(&master_data_id)
            .execute(&mut **txn)
            .await;

            match result {
                Ok(_) => {
                    if let Err(e) = record_lifecycle_audit(
                        txn,
                        &state.db,
                        &master_data_id,
                        &domain,
                        "cancel_destruction",
                        None,
                        &old_status,
                        "active",
                        None,
                    )
                    .await
                    {
                        tracing::error!("记录生命周期审计事件失败: {}", e);
                        return ApiResponse::from(TopemsError::internal(
                            "记录生命周期审计事件失败",
                            e,
                        ));
                    }

                    let updated = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
                        "erp",
                        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
                    ))
                    .bind(&master_data_id)
                    .fetch_one(&mut **txn)
                    .await;

                    match updated {
                        Ok(row) => {
                            if let Some(t) = guard.take() {
                                if let Err(e) = t.commit().await {
                                    tracing::error!("事务提交失败: {}", e);
                                    return ApiResponse::server_error("事务提交失败");
                                }
                            }
                            ApiResponse::success(row.into(), "销毁计划已取消")
                        }
                        Err(e) => {
                            tracing::warn!("[erp-mdm] 查询取消销毁后数据失败: {}", e);
                            ApiResponse::server_error("取消成功但查询失败")
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("[erp-mdm] 取消销毁计划失败: {}", e);
                    ApiResponse::from(TopemsError::internal("取消失败", e))
                }
            }
        }
        Ok(None) => ApiResponse::not_found("未找到主数据引用"),
        Err(e) => {
            tracing::warn!("[erp-mdm] 查询主数据失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

/// V38.0 AC-10: 执行销毁（软删除，DELETE 语义）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:master-data:read"])),
    path = "/api/erp/master-data-refs/{master_data_id}/destroy",
    tag = "Master Data",
    operation_id = "destroy_master_data_ref_delete",
    params(("masterDataId" = String, Path, description = "主数据ID")),
    responses((status = 200, description = "OK")),
)]
pub async fn destroy_master_data_ref_delete(
    state: State<ApiState>,
    claims: Extension<Claims>,
    path: Path<String>,
    txn: Extension<RlsTxnCell>,
    body: Json<DestroyRequest>,
) -> ApiResponse<MasterDataRef> {
    destroy_master_data_ref(state, claims, path, txn, body).await
}

/// V38.0 AC-10: 执行销毁（软删除）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:read"])),
    path = "/api/erp/master-data-refs/{master_data_id}/destroy",
    tag = "Master Data",
    operation_id = "destroy_master_data_ref",
    responses((status = 200, description = "OK")),
)]
pub async fn destroy_master_data_ref(
    State(state): State<ApiState>,
    Extension(_claims): Extension<Claims>,
    Path(master_data_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<DestroyRequest>,
) -> ApiResponse<MasterDataRef> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // 销毁：uuid 列入参先做解析校验，非法值给 400，不落到 PG 的 22P02。
    if let Some(raw) = req.destroyed_by.as_deref() {
        if uuid::Uuid::parse_str(raw).is_err() {
            return ApiResponse::bad_request("destroyed_by 不是合法 UUID");
        }
    }
    let now = chrono::Utc::now();

    let row = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
    ))
    .bind(&master_data_id)
    .fetch_optional(&mut **txn)
    .await;

    match row {
        Ok(Some(existing)) => {
            if existing.status == "destroyed" {
                return ApiResponse::bad_request("主数据已处于销毁状态");
            }

            let old_status = existing.status.clone();
            let domain = existing.domain.clone();

            let result = sqlx::query(only_own_schema_query!(
                "erp",
                r#"UPDATE erp.erp_master_data_refs
                   SET status = 'destroyed',
                       destroyed_at = $1,
                       destroyed_by = $2::uuid,
                       destroy_reason = COALESCE($3, destroy_reason),
                       updated_at = $4
                   WHERE master_data_id = $5"#
            ))
            .bind(now)
            .bind(&req.destroyed_by)
            .bind(&req.reason)
            .bind(now)
            .bind(&master_data_id)
            .execute(&mut **txn)
            .await;

            match result {
                Ok(_) => {
                    if let Err(e) = record_lifecycle_audit(
                        txn,
                        &state.db,
                        &master_data_id,
                        &domain,
                        "destroy",
                        req.destroyed_by.as_deref(),
                        &old_status,
                        "destroyed",
                        req.reason.as_deref(),
                    )
                    .await
                    {
                        tracing::error!("记录生命周期审计事件失败: {}", e);
                        return ApiResponse::from(TopemsError::internal(
                            "记录生命周期审计事件失败",
                            e,
                        ));
                    }

                    let updated = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
                        "erp",
                        r#"SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs WHERE master_data_id = $1"#
                    ))
                    .bind(&master_data_id)
                    .fetch_one(&mut **txn)
                    .await;

                    match updated {
                        Ok(row) => {
                            if let Some(t) = guard.take() {
                                if let Err(e) = t.commit().await {
                                    tracing::error!("事务提交失败: {}", e);
                                    return ApiResponse::server_error("事务提交失败");
                                }
                            }
                            ApiResponse::success(row.into(), "主数据已销毁（软删除）")
                        }
                        Err(e) => {
                            tracing::warn!("[erp-mdm] 查询销毁后数据失败: {}", e);
                            ApiResponse::server_error("销毁成功但查询失败")
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("[erp-mdm] 销毁主数据失败: {}", e);
                    ApiResponse::from(TopemsError::internal("销毁失败", e))
                }
            }
        }
        Ok(None) => ApiResponse::not_found("未找到主数据引用"),
        Err(e) => {
            tracing::warn!("[erp-mdm] 查询主数据失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

/// 主数据引用列表的列清单（仅用于动态 SQL；`MasterDataRow::from_row` 的字段必须与此一致）
const MDM_REF_SELECT_COLUMNS: &str = "SELECT master_data_id, tenant_id, domain, code, name, status, source_service, local_entity_type, local_entity_id, payload_snapshot, last_synced_at, created_at, updated_at, archived_at, archived_by, archive_reason, destroy_scheduled_at, destroy_reason, destroy_scheduled_by, destroyed_at, destroyed_by FROM erp.erp_master_data_refs";

/// LIKE 通配符转义：用户关键字里的 `%` / `_` / `\` 按字面量匹配，
/// 否则检索 `100%` 会变成全表匹配（Postgres LIKE 默认转义符为反斜杠）
fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// 构造生命周期列表的筛选条件，并同时产出列表 SQL 与计数 SQL。
/// 两者共用同一份筛选绑定值，避免「总数与实际条数对不上」。
///
/// 返回 `(list_sql, count_sql, filter_binds, list_binds)`：计数 SQL 的占位符只到筛选条件为止，
/// 不能多绑 LIMIT/OFFSET（原实现把分页参数绑进了计数查询，占位符数量不匹配，统计整条报错）。
fn build_lifecycle_sql(
    status: &'static str,
    order_by: &str,
    params: &LifecycleQuery,
    page_size: i64,
    offset: i64,
) -> (String, String, Vec<String>, Vec<String>) {
    let mut where_sql = format!("status = '{status}' AND deleted_at IS NULL");
    let mut binds: Vec<String> = Vec::new();
    let mut param_idx: i32 = 1;

    if let Some(domain) = normalize_filter(params.domain.as_deref()) {
        where_sql.push_str(&format!(" AND domain = ${param_idx}"));
        binds.push(domain);
        param_idx += 1;
    }

    if let Some(keyword) = normalize_filter(params.keyword.as_deref()) {
        where_sql.push_str(&format!(
            " AND (code ILIKE ${param_idx} OR name ILIKE ${})",
            param_idx + 1
        ));
        let pattern = format!("%{}%", escape_like(&keyword));
        binds.push(pattern.clone());
        binds.push(pattern);
        param_idx += 2;
    }

    let list_sql = format!(
        "{MDM_REF_SELECT_COLUMNS} WHERE {where_sql} ORDER BY {order_by} LIMIT ${param_idx}::bigint OFFSET ${}::bigint",
        param_idx + 1
    );
    let count_sql = format!("SELECT COUNT(*) FROM erp.erp_master_data_refs WHERE {where_sql}");

    // 分页绑定必须与列表 SQL 的 LIMIT/OFFSET 占位符顺序一致；计数 SQL 不含这两个占位符
    let filter_binds = binds;
    let mut list_binds = filter_binds.clone();
    list_binds.push(page_size.to_string());
    list_binds.push(offset.to_string());

    (list_sql, count_sql, filter_binds, list_binds)
}

/// V38.0 AC-10: 列出已归档的主数据引用
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/archived",
    tag = "Master Data",
    operation_id = "list_archived",
    params(LifecycleQuery),
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_archived(
    State(_state): State<ApiState>,
    Query(params): Query<LifecycleQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<MasterDataRef>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let (page, page_size) = normalize_pagination(params.page, params.page_size);
    let offset = (page - 1).saturating_mul(page_size);
    let (list_sql, count_sql, filter_binds, list_binds) = build_lifecycle_sql(
        "archived",
        "archived_at DESC NULLS LAST, master_data_id",
        &params,
        page_size,
        offset,
    );

    let mut count_query = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql));
    for bind in &filter_binds {
        count_query = count_query.bind(bind);
    }
    let total: i64 = match count_query.fetch_one(&mut **txn).await {
        Ok(total) => total,
        Err(e) => {
            tracing::error!("[erp-mdm] 统计已归档主数据失败: {}", e);
            return ApiResponse::server_error("统计已归档主数据失败");
        }
    };

    let mut query = sqlx::query_as::<_, MasterDataRow>(sqlx::AssertSqlSafe(list_sql));
    for bind in &list_binds {
        query = query.bind(bind);
    }

    match query.fetch_all(&mut **txn).await {
        Ok(data) => {
            let items: Vec<MasterDataRef> = data.into_iter().map(Into::into).collect();
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "已归档主数据列表",
            )
        }
        Err(e) => {
            tracing::error!("[erp-mdm] 查询已归档主数据失败: {}", e);
            ApiResponse::server_error("查询已归档主数据失败")
        }
    }
}

/// V38.0 AC-10: 列出待销毁的主数据引用
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/pending-destruction",
    tag = "Master Data",
    operation_id = "list_pending_destruction",
    params(LifecycleQuery),
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_pending_destruction(
    State(_state): State<ApiState>,
    Query(params): Query<LifecycleQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<MasterDataRef>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let (page, page_size) = normalize_pagination(params.page, params.page_size);
    let offset = (page - 1).saturating_mul(page_size);
    let (list_sql, count_sql, filter_binds, list_binds) = build_lifecycle_sql(
        "pending_destruction",
        "destroy_scheduled_at ASC NULLS LAST, master_data_id",
        &params,
        page_size,
        offset,
    );

    let mut count_query = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql));
    for bind in &filter_binds {
        count_query = count_query.bind(bind);
    }
    let total: i64 = match count_query.fetch_one(&mut **txn).await {
        Ok(total) => total,
        Err(e) => {
            tracing::error!("[erp-mdm] 统计待销毁主数据失败: {}", e);
            return ApiResponse::server_error("统计待销毁主数据失败");
        }
    };

    let mut query = sqlx::query_as::<_, MasterDataRow>(sqlx::AssertSqlSafe(list_sql));
    for bind in &list_binds {
        query = query.bind(bind);
    }

    match query.fetch_all(&mut **txn).await {
        Ok(data) => {
            let items: Vec<MasterDataRef> = data.into_iter().map(Into::into).collect();
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "待销毁主数据列表",
            )
        }
        Err(e) => {
            tracing::error!("[erp-mdm] 查询待销毁主数据失败: {}", e);
            ApiResponse::server_error("查询待销毁主数据失败")
        }
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_archive_request_deserialize() {
        let json = r#"{"reason": "数据过期", "archived_by": "admin"}"#;
        let request: ArchiveRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.reason, "数据过期");
        assert_eq!(request.archived_by.as_deref(), Some("admin"));
    }

    #[test]
    fn test_restore_request_deserialize() {
        let json = r#"{"restored_by": "admin", "reason": "需要恢复"}"#;
        let request: RestoreRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.restored_by.as_deref(), Some("admin"));
        assert_eq!(request.reason.as_deref(), Some("需要恢复"));
    }

    #[test]
    fn test_schedule_destruction_request_deserialize() {
        let json = r#"{"reason": "合规要求", "scheduled_by": "admin"}"#;
        let request: ScheduleDestructionRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.reason, "合规要求");
        assert_eq!(request.scheduled_by.as_deref(), Some("admin"));
        assert!(request.scheduled_at.is_none());
    }

    #[test]
    fn test_destroy_request_deserialize() {
        let json = r#"{"destroyed_by": "admin", "reason": "数据销毁"}"#;
        let request: DestroyRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.destroyed_by.as_deref(), Some("admin"));
        assert_eq!(request.reason.as_deref(), Some("数据销毁"));
    }

    #[test]
    fn test_lifecycle_query_deserialize() {
        let query = "domain=customer&keyword=test&page=1&page_size=20";
        let params: LifecycleQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.domain.as_deref(), Some("customer"));
        assert_eq!(params.keyword.as_deref(), Some("test"));
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
    }

    #[test]
    fn test_lifecycle_query_default() {
        let query = "";
        let params: LifecycleQuery = serde_urlencoded::from_str(query).unwrap();
        assert!(params.domain.is_none());
        assert!(params.keyword.is_none());
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
    }

    #[test]
    fn test_escape_like() {
        assert_eq!(escape_like("abc"), "abc");
        // 通配符与转义符都要转义，避免关键字变成模式
        assert_eq!(escape_like("100%"), "100\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
        assert_eq!(escape_like("c:d"), "c:d");
    }

    #[test]
    fn test_build_lifecycle_sql_with_filters() {
        let params = LifecycleQuery {
            domain: Some(" customer ".to_string()),
            keyword: Some("100%".to_string()),
            page: None,
            page_size: None,
        };
        let (list_sql, count_sql, filter_binds, list_binds) = build_lifecycle_sql(
            "archived",
            "archived_at DESC NULLS LAST, master_data_id",
            &params,
            20,
            0,
        );
        assert!(list_sql.contains("WHERE status = 'archived' AND deleted_at IS NULL"));
        assert!(list_sql.contains("AND domain = $1"));
        assert!(list_sql.contains("code ILIKE $2 OR name ILIKE $3"));
        assert!(list_sql.contains("LIMIT $4::bigint OFFSET $5::bigint"));
        assert!(list_sql.contains("ORDER BY archived_at DESC NULLS LAST, master_data_id"));
        // 计数 SQL 必须与列表同条件，且不带分页
        assert!(count_sql.starts_with("SELECT COUNT(*)"));
        assert!(count_sql.contains("AND domain = $1"));
        assert!(!count_sql.contains("LIMIT"));
        // 筛选绑定三项，分页绑定只进列表：计数查询不能多绑 LIMIT/OFFSET
        assert_eq!(
            filter_binds,
            vec![
                "customer".to_string(),
                "%100\\%%".to_string(),
                "%100\\%%".to_string()
            ]
        );
        assert_eq!(
            list_binds,
            vec![
                "customer".to_string(),
                "%100\\%%".to_string(),
                "%100\\%%".to_string(),
                "20".to_string(),
                "0".to_string()
            ]
        );
    }

    #[test]
    fn test_build_lifecycle_sql_without_filters() {
        let params = LifecycleQuery {
            domain: Some("   ".to_string()),
            keyword: None,
            page: None,
            page_size: None,
        };
        let (list_sql, _count_sql, filter_binds, list_binds) = build_lifecycle_sql(
            "pending_destruction",
            "destroy_scheduled_at ASC NULLS LAST, master_data_id",
            &params,
            10,
            10,
        );
        // 空白 domain 视同未筛选，占位符从 $1 起
        assert!(list_sql.contains("WHERE status = 'pending_destruction' AND deleted_at IS NULL"));
        assert!(list_sql.contains("LIMIT $1::bigint OFFSET $2::bigint"));
        assert!(filter_binds.is_empty());
        assert_eq!(list_binds, vec!["10".to_string(), "10".to_string()]);
    }
}
