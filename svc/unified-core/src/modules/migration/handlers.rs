use axum::extract::{Extension, Json, Path, State};
use axum::response::IntoResponse;
use std::time::Instant;

use super::models::*;
use super::service::MigrationServiceLayer;
use crate::{AppState, CoreResponse};
use topems_shared_auth::middleware::tenant::RlsTxnCell;

/// 错误分支必须带回真实 HTTP 状态：CoreResponse 自身不带状态码，外面套 Json 恒为 200。
fn core_err(status: axum::http::StatusCode, message: &str) -> axum::response::Response {
    let body = CoreResponse::<serde_json::Value>::error(message);
    (status, Json(body)).into_response()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:migration"])),
    path = "/api/core/api/migrations/services",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误")
    ),
    tag = "Migration"
)]
pub async fn list_services(State(_state): State<AppState>) -> axum::response::Response {
    let start_time = Instant::now();
    tracing::info!("[Migration] list_services START");

    let service_layer = MigrationServiceLayer::new();

    let result = match service_layer.list_services().await {
        Ok(services) => {
            let elapsed = start_time.elapsed();
            tracing::info!(
                "[Migration] list_services END - count: {}, elapsed: {:?}",
                services.len(),
                elapsed
            );
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(services, "Services retrieved")),
            )
                .into_response()
        }
        Err(e) => {
            let elapsed = start_time.elapsed();
            tracing::error!(
                "[Migration] list_services ERROR - elapsed: {:?}, error: {}",
                elapsed,
                e
            );
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to list services: {}", e),
            )
        }
    };

    result
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:migration"])),
    request_body = ApplyMigrationRequest,
    path = "/api/core/api/migrations/services/{name}/apply",
    params(
        ("name" = String, Path, description = "服务名（如 topems-core）")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误")
    ),
    tag = "Migration"
)]
pub async fn apply_migration(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(service_name): Path<String>,
    Json(req): Json<ApplyMigrationRequest>,
) -> axum::response::Response {
    tracing::info!(
        "[Migration] Applying migration for service: {}, type: {}",
        service_name,
        req.r#type
    );

    let service_layer = MigrationServiceLayer::new();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };
    let migration_type = req.r#type.as_str();

    match service_layer
        .apply_migration(txn, &service_name, migration_type)
        .await
    {
        Ok(result) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(result, "Migration applied")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(
                "[Migration] Failed to apply migration for {}: {}",
                service_name,
                e
            );
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to apply migration: {}", e),
            )
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:migration"])),
    request_body = RollbackMigrationRequest,
    path = "/api/core/api/migrations/services/{name}/rollback",
    params(
        ("name" = String, Path, description = "服务名（如 topems-core）")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "服务内部错误")
    ),
    tag = "Migration"
)]
pub async fn rollback_migration(
    State(_state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(service_name): Path<String>,
    Json(req): Json<RollbackMigrationRequest>,
) -> axum::response::Response {
    tracing::info!(
        "[Migration] Rolling back migration for service: {}, version: {:?}",
        service_name,
        req.version
    );

    let service_layer = MigrationServiceLayer::new();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失",
        );
    };

    match service_layer
        .rollback_migration(txn, &service_name, req.version.as_deref())
        .await
    {
        Ok(result) => (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(result, "Rollback completed")),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(
                "[Migration] Failed to rollback migration for {}: {}",
                service_name,
                e
            );
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to rollback migration: {}", e),
            )
        }
    }
}
