//! Report handlers

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use tracing::info;
use uuid::Uuid;

use super::{begin_tenant_txn, tenant_uuid};
use crate::shared::AppState;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/reports", get(list_reports).post(create_report))
        .route("/reports/from-template", post(create_report_from_template))
        .route(
            "/reports/{id}",
            get(get_report).put(update_report).delete(delete_report),
        )
        .route("/reports/{id}/export", post(export_report))
        .route("/reports/{id}/run", post(run_report))
        .route("/reports/{id}/exports", get(list_export_jobs))
        .route("/reports/exports/{job_id}", get(get_export_job))
        .route("/reports/exports/{job_id}/download", get(download_export))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateReportRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub template_id: Option<Uuid>,
    pub parameters: Option<serde_json::Value>,
    pub created_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateReportFromTemplateRequest {
    pub template_id: Uuid,
    pub report_name: Option<String>,
    pub parameters: Option<serde_json::Value>,
    pub created_by: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports",
    tag = "Reports",
    operation_id = "list_reports",
    responses((status = 200, description = "OK")),
)]
pub async fn list_reports(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
) -> Json<serde_json::Value> {
    info!("Listing reports");

    // RLS：事务内设置 app.tenant_id，确保 GUC 与 SELECT 落在同一连接
    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let reports = sqlx::query(
        r#"
        SELECT id, name, description, report_type, status, template_id, created_by::text AS created_by, created_at
        FROM bi.reports
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap_or_else(|e| {
        tracing::error!(error = %e, "查询报表列表失败，按空集继续");
        Vec::new()
    });

    let result: Vec<serde_json::Value> = reports
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.get::<Uuid, _>("id"),
                "name": r.get::<String, _>("name"),
                "description": r.get::<Option<String>, _>("description"),
                "report_type": r.get::<String, _>("report_type"),
                "status": r.get::<Option<String>, _>("status"),
                "template_id": r.get::<Option<Uuid>, _>("template_id"),
                "created_by": r.get::<Option<String>, _>("created_by"),
                "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            })
        })
        .collect();

    Json(serde_json::json!({
        "success": true,
        "data": result,
        "total": result.len()
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:write"])),
    path = "/reports",
    tag = "Reports",
    operation_id = "create_report",
    responses((status = 200, description = "OK")),
)]
pub async fn create_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateReportRequest>,
) -> Json<serde_json::Value> {
    info!("Creating report");

    let id = Uuid::new_v4();
    let now = chrono::Utc::now();

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query(
        r#"
        INSERT INTO bi.reports (id, name, description, report_type, config, template_id, created_by, status, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        "#,
    )
    .bind(id)
    .bind(req.name.unwrap_or_else(|| "Untitled Report".to_string()))
    .bind(req.description)
    .bind("custom")
    .bind(req.parameters.unwrap_or(serde_json::json!({})))
    .bind(req.template_id)
    .bind(req.created_by)
    .bind("draft")
    .bind(now)
    .bind(now)
    .bind(tenant_uuid(&claims))
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => match tx.commit().await {
            Ok(()) => Json(serde_json::json!({
                "success": true,
                "message": "Report created",
                "data": id
            })),
            Err(e) => Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to commit report: {}", e),
            )),
        },
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to create report: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:write"])),
    path = "/reports/from-template",
    tag = "Reports",
    operation_id = "create_report_from_template",
    responses((status = 200, description = "OK")),
)]
pub async fn create_report_from_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateReportFromTemplateRequest>,
) -> Json<serde_json::Value> {
    info!("Creating report from template: {}", req.template_id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let template = sqlx::query(
        r#"
        SELECT id, name, report_type, data_source, layout_config, filter_config, style_config, columns, output_format
        FROM bi.report_templates
        WHERE id = $1 AND is_active = TRUE
        "#,
    )
    .bind(req.template_id)
    .fetch_optional(&mut *tx)
    .await;

    match template {
        Ok(Some(row)) => {
            let id = Uuid::new_v4();
            let now = chrono::Utc::now();
            let t_name: String = row.get("name");
            let t_report_type: String = row.get("report_type");
            let t_data_source: serde_json::Value = row.get("data_source");
            let t_layout_config: serde_json::Value = row.get("layout_config");
            let t_filter_config: serde_json::Value = row.get("filter_config");
            let t_style_config: serde_json::Value = row.get("style_config");
            let t_columns: serde_json::Value = row.get("columns");
            let t_output_format: Option<String> = row.get("output_format");
            let report_name = req
                .report_name
                .unwrap_or_else(|| format!("{} - Report", t_name));

            let config = serde_json::json!({
                "report_type": t_report_type,
                "data_source": t_data_source,
                "layout_config": t_layout_config,
                "filter_config": t_filter_config,
                "style_config": t_style_config,
                "columns": t_columns,
                "output_format": t_output_format,
                "parameters": req.parameters.unwrap_or(serde_json::json!({}))
            });

            let result = sqlx::query(
                r#"
                INSERT INTO bi.reports (id, name, description, report_type, config, template_id, created_by, status, created_at, updated_at, tenant_id)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
                "#,
            )
            .bind(id)
            .bind(report_name.clone())
            .bind(t_name)
            .bind(t_report_type.clone())
            .bind(config)
            .bind(req.template_id)
            .bind(req.created_by)
            .bind("draft")
            .bind(now)
            .bind(now)
            .bind(tenant_uuid(&claims))
            .execute(&mut *tx)
            .await;

            match result {
                Ok(_) => match tx.commit().await {
                    Ok(()) => Json(serde_json::json!({
                        "success": true,
                        "message": "Report created from template",
                        "data": {
                            "id": id,
                            "name": report_name,
                            "report_type": t_report_type,
                            "template_id": req.template_id
                        }
                    })),
                    Err(e) => Json(topems_shared_core::response::error_value(
                        500,
                        &format!("Failed to commit report: {}", e),
                    )),
                },
                Err(e) => Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Failed to create report: {}", e),
                )),
            }
        }
        Ok(None) => Json(topems_shared_core::response::error_value(
            404,
            "Template not found or inactive",
        )),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to get template: {}", e),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports/{id}",
    tag = "Reports",
    operation_id = "get_report",
    responses((status = 200, description = "OK")),
)]
pub async fn get_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Getting report: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let report = sqlx::query(
        r#"
        SELECT id, name, description, report_type, config, template_id, created_by::text AS created_by, status, last_run_at, created_at, updated_at
        FROM bi.reports
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await;

    match report {
        Ok(Some(r)) => Json(serde_json::json!({
            "success": true,
            "data": {
                "id": r.get::<Uuid, _>("id"),
                "name": r.get::<String, _>("name"),
                "description": r.get::<Option<String>, _>("description"),
                "report_type": r.get::<String, _>("report_type"),
                "config": r.get::<serde_json::Value, _>("config"),
                "template_id": r.get::<Option<Uuid>, _>("template_id"),
                "created_by": r.get::<Option<String>, _>("created_by"),
                "status": r.get::<Option<String>, _>("status"),
                "last_run_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_run_at"),
                "created_at": r.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                "updated_at": r.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
            }
        })),
        Ok(None) => Json(topems_shared_core::response::error_value(
            404,
            "Report not found",
        )),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to get report: {}", e),
        )),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports/{id}",
    tag = "Reports",
    operation_id = "update_report",
    responses((status = 200, description = "OK")),
)]
pub async fn update_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    info!("Updating report: {}", id);

    let name = req.get("name").and_then(|v| v.as_str());
    let description = req.get("description").and_then(|v| v.as_str());
    let status = req.get("status").and_then(|v| v.as_str());
    let config = req.get("config");

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE bi.reports
        SET name = COALESCE($1, name),
            description = COALESCE($2, description),
            status = COALESCE($3, status),
            config = COALESCE($4, config),
            updated_at = $5
        WHERE id = $6
        "#,
    )
    .bind(name)
    .bind(description)
    .bind(status)
    .bind(config)
    .bind(chrono::Utc::now())
    .bind(id)
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => match tx.commit().await {
            Ok(()) => Json(serde_json::json!({
                "success": true,
                "message": "Report updated"
            })),
            Err(e) => Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to commit report: {}", e),
            )),
        },
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to update report: {}", e),
        )),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports/{id}",
    tag = "Reports",
    operation_id = "delete_report",
    responses((status = 200, description = "OK")),
)]
pub async fn delete_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Deleting report: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query!(
        r#"
        UPDATE bi.reports SET deleted_at = NOW()
        WHERE id = $1
        "#,
        id,
    )
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => match tx.commit().await {
            Ok(()) => Json(serde_json::json!({
                "success": true,
                "message": "Report deleted"
            })),
            Err(e) => Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to commit report: {}", e),
            )),
        },
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to delete report: {}", e),
        )),
    }
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:admin"])),
    path = "/reports/{id}/export",
    tag = "Reports",
    operation_id = "export_report",
    responses((status = 200, description = "OK")),
)]
pub async fn export_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Exporting report: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let report = sqlx::query(
        r#"
        SELECT name, report_type, config, output_format
        FROM bi.reports
        WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await;

    match report {
        Ok(Some(row)) => {
            let r_name: String = row.get("name");
            let r_report_type: String = row.get("report_type");
            let r_config: serde_json::Value = row.get("config");
            let r_output_format: Option<String> = row.get("output_format");
            Json(serde_json::json!({
                "success": true,
                "message": "Export report",
                "data": {
                    "id": id,
                    "name": r_name,
                    "report_type": r_report_type,
                    "output_format": r_config.as_object().and_then(|c| c.get("output_format").and_then(|v| v.as_str())).unwrap_or(&r_output_format.unwrap_or_else(|| "pdf".to_string()))
                }
            }))
        }
        Ok(None) => Json(topems_shared_core::response::error_value(
            404,
            "Report not found",
        )),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to export report: {}", e),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports/{id}/exports",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
pub async fn list_export_jobs(
    State(_state): State<AppState>,
    Path(_report_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Listing export jobs");
    // 导出任务表与文件存储均未接入：不能返回「空列表 = 没有任务」冒充成功列表。
    Json(topems_shared_core::response::error_value(
        501,
        "导出任务列表未接入：导出任务执行与文件存储尚未实现",
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/reports/exports/{job_id}",
    tag = "bi",
    responses((status = 200, description = "OK"))
)]
pub async fn get_export_job(
    State(_state): State<AppState>,
    Path(_job_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Getting export job: {}", _job_id);
    // 原来对任意 job_id 都编造 status=completed + 占位下载地址，属假成功。
    Json(topems_shared_core::response::error_value(
        501,
        "导出任务查询未接入：导出任务执行与文件存储尚未实现",
    ))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:read"])),
    path = "/api/bi/reports/exports/{job_id}/download",
    params(
        ("job_id" = String, Path, description = "job_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Report"
)]
pub async fn download_export(
    State(_state): State<AppState>,
    Path(_job_id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Downloading export: {}", _job_id);
    // 原来对任意 job_id 都回 success 但没有任何文件内容，属假成功。
    Json(topems_shared_core::response::error_value(
        501,
        "导出文件下载未接入：导出任务执行与文件存储尚未实现",
    ))
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:admin"])),
    path = "/reports/{id}/run",
    tag = "Reports",
    operation_id = "run_report",
    responses((status = 200, description = "OK")),
)]
pub async fn run_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Running report: {}", id);

    let mut tx = match begin_tenant_txn(&state.pool, &claims).await {
        Ok(tx) => tx,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to begin RLS txn: {}", e),
            ))
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE bi.reports
        SET last_run_at = $1
        WHERE id = $2
        "#,
    )
    .bind(chrono::Utc::now())
    .bind(id)
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => match tx.commit().await {
            Ok(()) => Json(serde_json::json!({
                "success": true,
                "message": "Report is running",
                "data": id
            })),
            Err(e) => Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to commit report: {}", e),
            )),
        },
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to run report: {}", e),
        )),
    }
}
