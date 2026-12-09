use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::TenantScope;
use topems_shared_core::error::TopemsError;
use tracing::{info, warn};
use utoipa::ToSchema;

use crate::shared::AppState;

use super::chart_service::quote_identifier;
use super::dataset_whitelist::validate_columns;

/// 多维分析默认 BI 表，与 multidimensional_analysis.rs 保持一致。
const DEFAULT_BI_TABLE: &str = "analytics_data";

/// 校验排序方向合法性（ASC/DESC）。
fn validate_sort_order(order: &str) -> Result<String, TopemsError> {
    match order.to_uppercase().as_str() {
        "ASC" | "DESC" => Ok(order.to_uppercase()),
        _ => Err(TopemsError::ValidationFailed(format!(
            "Invalid sort order '{}': must be ASC or DESC",
            order
        ))),
    }
}

/// bi_datasets 白名单是全局元数据（不触达业务行），按仓库口径走裸池校验。
async fn validate_columns_meta(state: &AppState, columns: &[String]) -> Result<(), TopemsError> {
    let AppState { pool, .. } = state;
    validate_columns(pool, DEFAULT_BI_TABLE, columns).await
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateReportRequest {
    pub name: String,
    pub description: Option<String>,
    pub datasource_id: Uuid,
    pub fields: serde_json::Value,
    pub filters: Option<serde_json::Value>,
    pub config: Option<serde_json::Value>,
    pub owner_id: String,
    pub is_public: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateReportRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub datasource_id: Option<Uuid>,
    pub fields: Option<serde_json::Value>,
    pub filters: Option<serde_json::Value>,
    pub config: Option<serde_json::Value>,
    pub is_public: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ReportResponse {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub datasource_id: Uuid,
    pub fields: serde_json::Value,
    pub filters: Option<serde_json::Value>,
    pub config: Option<serde_json::Value>,
    pub owner_id: String,
    pub is_public: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct ReportListResponse {
    pub items: Vec<ReportResponse>,
    pub total: i64,
}

#[derive(Debug, Deserialize)]
pub struct ReportQueryRequest {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub filters: Option<serde_json::Value>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReportExportQuery {
    pub format: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/api/bi/report",
    tag = "Report",
    responses(
        (status = 200, description = "List of reports", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn list_reports(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
) -> Json<serde_json::Value> {
    info!("Listing self-service reports");

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.report.list_reports",
        "bi.analytics_self_service_reports",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to list reports: {}", e),
            ));
        }
    };

    let rows = match sqlx::query!(
        r#"
        SELECT id, name, description, datasource_id, fields, filters, config, owner_id, is_public, created_at, updated_at
        FROM bi.analytics_self_service_reports
        ORDER BY created_at DESC
        "#,
    )
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(500, &format!("Failed to list reports: {}", e)));
        }
    };

    let items: Vec<ReportResponse> = rows
        .into_iter()
        .map(|row| ReportResponse {
            id: row.id,
            name: row.name,
            description: row.description,
            datasource_id: row.datasource_id,
            fields: row.fields.unwrap_or(serde_json::json!([])),
            filters: row.filters,
            config: row.config,
            owner_id: row.owner_id,
            is_public: row.is_public.unwrap_or(false),
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
        .collect();

    let total = items.len() as i64;
    Json(serde_json::json!({
        "success": true,
        "message": "List reports",
        "data": ReportListResponse {
            items,
            total,
        }
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:write"])),
    path = "/api/bi/report",
    tag = "Report",
    request_body(
        content = CreateReportRequest,
        content_type = "application/json",
        description = "创建自助报表请求"
    ),
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn create_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Json(req): Json<CreateReportRequest>,
) -> Json<serde_json::Value> {
    info!("Creating self-service report: {}", req.name);

    // 报表是业务数据，必须落调用方租户：超管/服务令牌走系统通道。
    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.report.create_report",
        "bi.analytics_self_service_reports",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_write_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to create report: {}", e),
            ));
        }
    };

    let id = Uuid::new_v4();
    let now = Utc::now();

    let result = sqlx::query!(
        r#"
        INSERT INTO bi.analytics_self_service_reports 
        (id, name, description, datasource_id, fields, filters, config, owner_id, is_public, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING id, name, description, datasource_id, fields, filters, config, owner_id, is_public, created_at, updated_at
        "#,
        id,
        req.name,
        req.description,
        req.datasource_id,
        req.fields,
        req.filters,
        req.config,
        req.owner_id,
        req.is_public.unwrap_or(false),
now,
now,
        tenant_scope.create_tenant_id(),
    )
    .fetch_one(&mut db_scope)
    .await;

    match result {
        Ok(row) => {
            if let Err(e) = db_scope.commit().await {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Failed to create report: {}", e),
                ));
            }
            Json(serde_json::json!({
                                "success": true,
                                "message": "Create report",
                                "data": ReportResponse {
                                    id: row.id,
                                    name: row.name,
                                    description: row.description,
                                    datasource_id: row.datasource_id,
                                    fields: row.fields.unwrap_or(serde_json::json!([])),
                                    filters: row.filters,
                                    config: row.config,
                                    owner_id: row.owner_id,
                                    is_public: row.is_public.unwrap_or(false),
            created_at: row.created_at,
            updated_at: row.updated_at,
                                }
                            }))
        }
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to create report: {}", e),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/api/bi/report/{id}",
    tag = "Report",
    params(
        ("id" = uuid::Uuid, Path, description = "Report ID")
    ),
    responses(
        (status = 200, description = "Report details", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn get_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Getting self-service report: {}", id);

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.report.get_report",
        "bi.analytics_self_service_reports",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to get report: {}", e),
            ));
        }
    };

    let row = match sqlx::query!(
        r#"
        SELECT id, name, description, datasource_id, fields, filters, config, owner_id, is_public, created_at, updated_at
        FROM bi.analytics_self_service_reports
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(500, &format!("Failed to get report: {}", e)));
        }
    };

    match row {
        Some(row) => Json(serde_json::json!({
                            "success": true,
                            "message": "Get report",
                            "data": ReportResponse {
                                id: row.id,
                                name: row.name,
                                description: row.description,
                                datasource_id: row.datasource_id,
                                fields: row.fields.unwrap_or(serde_json::json!([])),
                                filters: row.filters,
                                config: row.config,
                                owner_id: row.owner_id,
                                is_public: row.is_public.unwrap_or(false),
        created_at: row.created_at,
        updated_at: row.updated_at,
                            }
                        })),
        None => Json(topems_shared_core::response::error_value(
            404,
            "Report not found",
        )),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/api/bi/report/{id}",
    tag = "Report",
    params(
        ("id" = uuid::Uuid, Path, description = "Report ID")
    ),
    request_body(
        content = UpdateReportRequest,
        content_type = "application/json",
        description = "更新自助报表请求"
    ),
    responses(
        (status = 200, description = "更新成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn update_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateReportRequest>,
) -> Json<serde_json::Value> {
    info!("Updating self-service report: {}", id);

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.report.update_report",
        "bi.analytics_self_service_reports",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_write_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to update report: {}", e),
            ));
        }
    };

    let now = Utc::now();

    let result = sqlx::query!(
        r#"
        UPDATE bi.analytics_self_service_reports
        SET name = COALESCE($1, name),
            description = COALESCE($2, description),
            datasource_id = COALESCE($3, datasource_id),
            fields = COALESCE($4, fields),
            filters = COALESCE($5, filters),
            config = COALESCE($6, config),
            is_public = COALESCE($7, is_public),
            updated_at = $8
        WHERE id = $9
          AND ($10::uuid IS NULL OR tenant_id = $10::uuid)
        RETURNING id, name, description, datasource_id, fields, filters, config, owner_id, is_public, created_at, updated_at
        "#,
        req.name,
        req.description,
        req.datasource_id,
        req.fields,
        req.filters,
        req.config,
        req.is_public,
now,
        id,
        tenant_scope.tenant_id(),
    )
    .fetch_optional(&mut db_scope)
    .await;

    match result {
        Ok(Some(row)) => {
            if let Err(e) = db_scope.commit().await {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Failed to update report: {}", e),
                ));
            }
            Json(serde_json::json!({
                                "success": true,
                                "message": "Update report",
                                "data": ReportResponse {
                                    id: row.id,
                                    name: row.name,
                                    description: row.description,
                                    datasource_id: row.datasource_id,
                                    fields: row.fields.unwrap_or(serde_json::json!([])),
                                    filters: row.filters,
                                    config: row.config,
                                    owner_id: row.owner_id,
                                    is_public: row.is_public.unwrap_or(false),
            created_at: row.created_at,
            updated_at: row.updated_at,
                                }
                            }))
        }
        Ok(None) => Json(topems_shared_core::response::error_value(
            404,
            "Report not found",
        )),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to update report: {}", e),
        )),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/api/bi/report/{id}",
    tag = "Report",
    params(
        ("id" = uuid::Uuid, Path, description = "Report ID")
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn delete_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> Json<serde_json::Value> {
    info!("Deleting self-service report: {}", id);

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.report.delete_report",
        "bi.analytics_self_service_reports",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_write_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to delete report: {}", e),
            ));
        }
    };

    let result = sqlx::query!(
        r#"
        UPDATE bi.analytics_self_service_reports SET deleted_at = NOW()
        WHERE id = $1
          AND ($2::uuid IS NULL OR tenant_id = $2::uuid)
        RETURNING id
        "#,
        id,
        tenant_scope.tenant_id(),
    )
    .fetch_optional(&mut db_scope)
    .await;

    match result {
        Ok(Some(_)) => {
            if let Err(e) = db_scope.commit().await {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Failed to delete report: {}", e),
                ));
            }
            Json(serde_json::json!({
                "success": true,
                "message": "Delete report"
            }))
        }
        Ok(None) => Json(topems_shared_core::response::error_value(
            404,
            "Report not found",
        )),
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to delete report: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/report/{id}/query",
    tag = "Reports",
    operation_id = "query_report_data",
    responses((status = 200, description = "OK")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn query_report_data(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<ReportQueryRequest>,
) -> Json<serde_json::Value> {
    info!("Querying report data for: {}", id);

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.report.query_report_data",
        "bi.analytics_self_service_reports",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to query report data: {}", e),
            ));
        }
    };

    let report = match sqlx::query!(
        r#"
        SELECT id, name, datasource_id, fields, filters
        FROM bi.analytics_self_service_reports
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return Json(topems_shared_core::response::error_value(
                404,
                "Report not found",
            ));
        }
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to get report: {}", e),
            ));
        }
    };

    let page = req.page.unwrap_or(1);
    let page_size = req.page_size.unwrap_or(50).clamp(1, 10_000);
    let offset = (page - 1) * page_size;

    let fields = report.fields.unwrap_or(serde_json::json!([]));
    let dimensions: Vec<String> = fields
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter(|f| f.get("type").and_then(|t| t.as_str()) == Some("dimension"))
        .map(|f| {
            f.get("field")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect();
    let metrics: Vec<String> = fields
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter(|f| f.get("type").and_then(|t| t.as_str()) == Some("metric"))
        .map(|f| {
            f.get("field")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect();

    // S1.2: identifier 白名单校验（L1 层）
    let (dim_ok, met_ok): (Vec<String>, Vec<String>) = {
        let mut dim_q = Vec::with_capacity(dimensions.len());
        for d in &dimensions {
            match quote_identifier(d) {
                Ok(q) => dim_q.push(q),
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("Invalid dimension field: {}", e),
                    ));
                }
            }
        }
        let mut met_q = Vec::with_capacity(metrics.len());
        for m in &metrics {
            match quote_identifier(m) {
                Ok(q) => met_q.push(q),
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("Invalid metric field: {}", e),
                    ));
                }
            }
        }
        (dim_q, met_q)
    };

    // S1.3: 白名单表校验（L2 层）— report.fields 中所有字段必须在 bi_datasets 中已注册
    {
        let mut whitelist_cols: Vec<String> = dimensions.clone();
        whitelist_cols.extend(metrics.clone());
        let sort_by_raw = req.sort_by.clone().unwrap_or_else(|| "id".to_string());
        if !whitelist_cols.is_empty() {
            // sort_by 也作为 SELECT 列参与校验（若在列表中）
            if whitelist_cols.contains(&sort_by_raw) {
                if let Err(msg) = validate_columns_meta(&state, &whitelist_cols).await {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &msg.to_string(),
                    ));
                }
            } else {
                // sort_by 必须是已注册列或保留 id
                let check = vec![sort_by_raw.clone()];
                if let Err(msg) = validate_columns_meta(&state, &check).await {
                    // strict 模式下若 sort_by 未注册，报错；warn 模式放行并记录日志
                    tracing::warn!(
                        "query_report_data sort_by '{}' 未在白名单中：{}",
                        sort_by_raw,
                        msg
                    );
                }
                if let Err(msg) = validate_columns_meta(&state, &whitelist_cols).await {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &msg.to_string(),
                    ));
                }
            }
        }
    }

    let select_clause = if dimensions.is_empty() && metrics.is_empty() {
        "*".to_string()
    } else {
        let mut cols: Vec<String> = Vec::new();
        cols.extend(dim_ok.iter().cloned());
        cols.extend(met_ok.iter().cloned());
        cols.join(", ")
    };

    let sort_by_raw = req.sort_by.clone().unwrap_or_else(|| "id".to_string());
    let sort_by = match quote_identifier(&sort_by_raw) {
        Ok(q) => q,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Invalid sort column: {}", e),
            ));
        }
    };
    let sort_order = req.sort_order.unwrap_or_else(|| "DESC".to_string());
    let sort_order = match validate_sort_order(&sort_order) {
        Ok(o) => o,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &e.to_string(),
            ));
        }
    };

    // S1.1: LIMIT/OFFSET 参数化绑定，杜绝 format! 拼接用户可控数值。
    let query = format!(
        "SELECT {} FROM bi.analytics_data WHERE ($3::uuid IS NULL OR tenant_id = $3::uuid) ORDER BY {} {} LIMIT $1 OFFSET $2",
        select_clause, sort_by, sort_order
    );

    // 结果列用 PG 原生 json_agg(to_json(t)) 取回，避免逐列 try_get 丢失数值/时间类型。
    let query = crate::shared::wrap_rows_as_json(&query);

    let data_result = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(page_size)
        .bind(offset)
        .bind(tenant_scope.tenant_id())
        .fetch_one(&mut db_scope)
        .await;

    match data_result {
        Ok(row) => {
            let raw_rows = match crate::shared::read_json_rows(&row) {
                Ok(v) => v,
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("读取报表数据失败: {}", e),
                    ));
                }
            };
            let data: Vec<serde_json::Value> = raw_rows
                .iter()
                .map(|r| {
                    let mut map = serde_json::Map::new();
                    for col in &dimensions {
                        map.insert(
                            col.clone(),
                            r.get(col).cloned().unwrap_or(serde_json::Value::Null),
                        );
                    }
                    for col in &metrics {
                        map.insert(
                            col.clone(),
                            r.get(col).cloned().unwrap_or(serde_json::Value::Null),
                        );
                    }
                    serde_json::Value::Object(map)
                })
                .collect();

            // total 保持历史口径：等于本页返回条数，不是全量总数。
            let total = data.len() as i64;

            Json(serde_json::json!({
                "success": true,
                "message": "Query report data",
                "data": {
                    "report_id": id,
                    "report_name": report.name,
                    "data": data,
                    "page": page,
                    "page_size": page_size,
                    "total": total,
                    "dimensions": dimensions,
                    "metrics": metrics,
                }
            }))
        }
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to query report data: {}", e),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["analytics:report:read"])),
    path = "/report/{id}/export",
    tag = "Reports",
    operation_id = "export_report",
    responses((status = 200, description = "OK")),
)]
pub async fn export_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Query(query): Query<ReportExportQuery>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    info!("Exporting report: {} format: {:?}", id, query.format);

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.report.export_report",
        "bi.analytics_self_service_reports",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "code": 400,
                    "success": false,
                    "message": message,
                    "data": null,
                })),
            ))
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "code": 500,
                "success": false,
                "message": "数据库事务上下文缺失",
                "data": null,
            })),
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            warn!("Failed to open read scope for export: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "code": 500,
                    "success": false,
                    "message": "导出失败",
                    "data": null,
                })),
            ));
        }
    };

    let report = match sqlx::query!(
        r#"
        SELECT id, name, fields
        FROM bi.analytics_self_service_reports
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({
                    "code": 404,
                    "success": false,
                    "message": "报表不存在或已删除",
                    "data": null,
                })),
            ))
        }
        Err(e) => {
            warn!("Failed to get report for export: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "code": 500,
                    "success": false,
                    "message": "导出失败",
                    "data": null,
                })),
            ));
        }
    };

    let format = query.format.unwrap_or_else(|| "csv".to_string());

    // 当前只装了 csv 生成能力，xlsx 生成库未接入；不再用 CSV 字节冒充 xlsx。
    if matches!(format.as_str(), "excel" | "xlsx") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "code": 400,
                "success": false,
                "message": "excel 导出未接入，请使用 format=csv",
                "data": null,
            })),
        ));
    }

    let fields = report.fields.unwrap_or(serde_json::json!([]));
    let field_names: Vec<String> = fields
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .map(|f| {
            f.get("field")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect();

    // 取数：与 /report/{id}/query 同源（bi.analytics_data + 租户过滤），
    // 列按报表 fields 投影；未配置字段时导出全部列，列名取自结果行。
    const EXPORT_ROW_LIMIT: i64 = 10_000;
    let select_clause = if field_names.is_empty() {
        "*".to_string()
    } else {
        let mut quoted: Vec<String> = Vec::with_capacity(field_names.len());
        for name in &field_names {
            match quote_identifier(name) {
                Ok(q) => quoted.push(q),
                Err(e) => {
                    return Err((
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({
                            "code": 400,
                            "success": false,
                            "message": format!("报表字段不合法: {}", e),
                            "data": null,
                        })),
                    ))
                }
            }
        }
        quoted.join(", ")
    };
    let sql = format!(
        "SELECT {} FROM bi.analytics_data WHERE ($2::uuid IS NULL OR tenant_id = $2::uuid) ORDER BY id DESC LIMIT $1",
        select_clause
    );
    let sql = crate::shared::wrap_rows_as_json(&sql);
    let rows = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(EXPORT_ROW_LIMIT)
        .bind(tenant_scope.tenant_id())
        .fetch_one(&mut db_scope)
        .await
    {
        Ok(row) => match crate::shared::read_json_rows(&row) {
            Ok(v) => v,
            Err(e) => {
                warn!("Failed to read export rows: {}", e);
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "code": 500,
                        "success": false,
                        "message": "导出失败",
                        "data": null,
                    })),
                ));
            }
        },
        Err(e) => {
            warn!("Failed to query export rows: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "code": 500,
                    "success": false,
                    "message": "导出失败",
                    "data": null,
                })),
            ));
        }
    };

    let mut csv_writer = csv::Writer::from_writer(Vec::new());

    let header_cols: Vec<String> = if field_names.is_empty() {
        rows.first()
            .and_then(|r| r.as_object())
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_else(|| vec!["id".to_string()])
    } else {
        field_names.clone()
    };

    let _ = csv_writer.write_record(header_cols.iter().map(|s| s.as_str()));

    for row in &rows {
        let record: Vec<String> = header_cols
            .iter()
            .map(|col| {
                row.get(col)
                    .map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => String::new(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default()
            })
            .collect();
        let _ = csv_writer.write_record(record.iter().map(|s| s.as_str()));
    }

    let csv_data = match csv_writer.into_inner() {
        Ok(data) => data,
        Err(e) => {
            warn!("Failed to generate CSV: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "code": 500,
                    "success": false,
                    "message": "导出失败",
                    "data": null,
                })),
            ));
        }
    };

    // excel/xlsx 已在上面明确拒绝，这里只会走 csv。
    let content_type = "text/csv; charset=utf-8";
    let filename = format!("report_{}.csv", id);

    Ok((
        [(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static(content_type),
        )],
        [(
            header::CONTENT_DISPOSITION,
            header::HeaderValue::from_str(&format!("attachment; filename=\"{}\"", filename))
                .unwrap_or_else(|_| header::HeaderValue::from_static("attachment")),
        )],
        csv_data,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- validate_sort_order ----
    #[test]
    fn sort_order_asc() {
        assert_eq!(validate_sort_order("asc").unwrap(), "ASC");
        assert_eq!(validate_sort_order("ASC").unwrap(), "ASC");
    }

    #[test]
    fn sort_order_desc() {
        assert_eq!(validate_sort_order("desc").unwrap(), "DESC");
        assert_eq!(validate_sort_order("Desc").unwrap(), "DESC");
    }

    #[test]
    fn sort_order_invalid() {
        assert!(validate_sort_order("random").is_err());
        assert!(validate_sort_order("").is_err());
    }
}
