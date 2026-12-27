//! Accident handlers - Reporting, investigation, treatment, and review

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    routing::*,
    Extension, Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::resolve_create_tenant;
use topems_shared_core::response::ApiResponse;
use topems_shared_event::event::commit_retry;
use utoipa::ToSchema;

use uuid::Uuid;

use crate::modules::accident_status::AccidentStatus;
use crate::modules::incident_action_status::IncidentActionStatus;
use crate::modules::investigation_status::InvestigationStatus;
use crate::modules::treatment_status::{TreatmentActionStatus, TreatmentStatus};
use crate::shared::permission::{dual_scope, open_read_scope, open_write_scope};
use crate::shared::AppState;
pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/accidents", get(list_accidents_alias))
        .route("/incidents", get(list_accidents).post(report_accident))
        .route(
            "/incidents/{id}",
            get(get_accident)
                .put(update_accident)
                .delete(delete_accident),
        )
        .route(
            "/incidents/{id}/investigation",
            post(start_investigation).put(update_investigation),
        )
        .route(
            "/incidents/{id}/investigation/complete",
            post(complete_investigation),
        )
        .route("/incidents/{id}/treatment", post(create_treatment))
        .route(
            "/incidents/{id}/treatment/actions/{action_id}",
            put(update_treatment_action),
        )
        .route(
            "/incidents/{id}/treatment/complete",
            post(complete_treatment),
        )
        .route("/incidents/{id}/review", post(create_review))
        .route("/incidents/{id}/close", post(close_accident))
        .route(
            "/incidents/{id}/actions",
            get(list_incident_actions).post(create_incident_action),
        )
        .route(
            "/incidents/{id}/actions/{action_id}",
            put(update_incident_action),
        )
}

/// 事故类别码（DB 列 accident_type），与前端 accidentSchema 选项一一对应。
pub const ACCIDENT_TYPE_CODES: &[&str] = &["safety", "environment", "health", "property"];
/// 事故等级码（DB 列 severity），从轻到重：general < larger < major < particularly_major。
pub const ACCIDENT_SEVERITY_CODES: &[&str] = &["general", "larger", "major", "particularly_major"];

/// 词表校验：类别允许为空（历史行），等级必填；非法值由调用方转 400。
fn validate_accident_vocab(
    accident_type: Option<&str>,
    severity: &str,
) -> Result<(), &'static str> {
    if let Some(t) = accident_type {
        if !ACCIDENT_TYPE_CODES.contains(&t) {
            return Err("无效的事故类别");
        }
    }
    if !ACCIDENT_SEVERITY_CODES.contains(&severity) {
        return Err("无效的事故等级");
    }
    Ok(())
}

/// 兼容两种入参：完整 RFC3339 时间戳，或 `YYYY-MM-DD` 纯日期（按 UTC 零点落库）。
fn parse_occurred_at(raw: &str) -> Option<DateTime<Utc>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Some(dt.with_timezone(&Utc));
    }
    let date_part = raw.get(..10).unwrap_or(raw);
    NaiveDate::parse_from_str(date_part, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|dt| DateTime::from_naive_utc_and_offset(dt, Utc))
}

#[derive(Debug, Deserialize)]
pub struct AccidentQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub severity: Option<String>,
    pub accident_type: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Accident {
    pub id: String,
    pub accident_no: String,
    pub title: String,
    pub description: Option<String>,
    pub accident_type: Option<String>,
    pub severity: String,
    pub location: Option<String>,
    pub occurred_at: Option<DateTime<Utc>>,
    pub casualties: Option<i32>,
    pub economic_loss: Option<f64>,
    pub status: String,
    pub reported_by: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct AccidentDetail {
    pub accident: Accident,
    pub investigation: Option<Investigation>,
    pub treatment: Option<Treatment>,
    pub review: Option<Review>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct Investigation {
    pub id: String,
    pub accident_id: String,
    pub team: Option<Vec<String>>,
    pub findings: Option<String>,
    pub root_cause: Option<String>,
    pub timeline: Option<Vec<Event>>,
    pub status: String,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Event {
    pub time: String,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct Treatment {
    pub id: String,
    pub accident_id: String,
    pub actions: Vec<TreatmentAction>,
    pub responsible: Option<String>,
    pub status: String,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct TreatmentAction {
    pub id: String,
    pub description: String,
    pub responsible: Option<String>,
    pub deadline: Option<String>,
    pub status: String,
    pub completed_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct Review {
    pub id: String,
    pub accident_id: String,
    pub summary: Option<String>,
    pub lessons_learned: Option<Vec<String>>,
    pub recommendations: Option<Vec<String>>,
    pub reviewer: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAccidentRequest {
    pub title: String,
    pub description: Option<String>,
    pub accident_type: Option<String>,
    pub severity: String,
    pub location: Option<String>,
    pub occurred_at: Option<String>,
    pub casualties: Option<i32>,
    pub economic_loss: Option<f64>,
    pub reported_by: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateInvestigationRequest {
    pub team: Option<Vec<String>>,
    pub findings: Option<String>,
    pub root_cause: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateInvestigationRequest {
    pub findings: Option<String>,
    pub root_cause: Option<String>,
    pub timeline: Option<Vec<Event>>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTreatmentRequest {
    pub actions: Vec<CreateTreatmentActionRequest>,
    pub responsible: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTreatmentActionRequest {
    pub description: String,
    pub responsible: Option<String>,
    pub deadline: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTreatmentActionRequest {
    pub status: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateReviewRequest {
    pub summary: Option<String>,
    pub lessons_learned: Option<Vec<String>>,
    pub recommendations: Option<Vec<String>>,
    pub reviewer: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/incidents",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_accidents(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(q): Query<AccidentQuery>,
) -> ApiResponse<Vec<Accident>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.list_accidents",
        "ehs.qa_ehs_accidents",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open accident scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let status_filter = match q.status.as_deref() {
        Some(raw) => match AccidentStatus::from_db_str(raw) {
            Some(v) => Some(v),
            None => return ApiResponse::bad_request("无效的事故状态过滤值"),
        },
        None => None,
    };
    // 租户通道显式绑定 tenant_id；系统通道（超管跨租户）SQL 里显式不含任何 tenant_id 谓词。
    let mut params: Vec<String> = Vec::new();
    let (mut where_clause, filter_base) = match tenant_scope.tenant_id() {
        Some(_) => (
            String::from(" WHERE tenant_id = $1::uuid AND deleted_at IS NULL"),
            2,
        ),
        None => (String::from(" WHERE deleted_at IS NULL"), 1),
    };
    if let Some(status) = status_filter {
        where_clause.push_str(&format!(" AND status = ${}", params.len() + filter_base));
        params.push(status.as_db_str().to_string());
    }
    if let Some(severity) = &q.severity {
        where_clause.push_str(&format!(" AND severity = ${}", params.len() + filter_base));
        params.push(severity.clone());
    }
    if let Some(accident_type) = &q.accident_type {
        where_clause.push_str(&format!(
            " AND accident_type = ${}",
            params.len() + filter_base
        ));
        params.push(accident_type.clone());
    }

    let sql = format!(
        r#"
        SELECT id::text AS id, accident_no, title, description, accident_type, severity,
               location, occurred_at AS occurred_at, casualties,
               economic_loss::text AS economic_loss, status, reported_by,
               created_at AS created_at, updated_at AS updated_at,
               tenant_id::text AS tenant_id
        FROM ehs.qa_ehs_accidents
        {where_clause}
        ORDER BY created_at DESC
        LIMIT {page_size} OFFSET {offset}
        "#
    );

    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    for p in &params {
        query = query.bind(p);
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list accidents: {}", e);
            return ApiResponse::server_error("获取事故列表失败");
        }
    };

    let list: Vec<Accident> = rows.iter().map(accident_from_row).collect();
    ApiResponse::success(list, "获取事故列表成功")
}

/// 行映射（SELECT 列均对齐 accident_from_row 别名）
fn accident_from_row(r: &sqlx::postgres::PgRow) -> Accident {
    let tenant_id: String = r
        .try_get::<Option<String>, _>("tenant_id")
        .ok()
        .flatten()
        .unwrap_or_default();
    Accident {
        id: r.try_get("id").unwrap_or_default(),
        accident_no: r.try_get("accident_no").unwrap_or_default(),
        title: r
            .try_get::<Option<String>, _>("title")
            .ok()
            .flatten()
            .unwrap_or_default(),
        description: r.try_get("description").ok().flatten(),
        accident_type: r.try_get("accident_type").ok().flatten(),
        severity: r.try_get("severity").unwrap_or_else(|_| "一般".to_string()),
        location: r.try_get("location").ok().flatten(),
        occurred_at: r.try_get("occurred_at").ok().flatten(),
        casualties: r.try_get("casualties").ok().flatten(),
        economic_loss: r
            .try_get::<Option<String>, _>("economic_loss")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<f64>().ok()),
        status: r
            .try_get("status")
            .unwrap_or_else(|_| AccidentStatus::DEFAULT.as_db_str().to_string()),
        reported_by: r.try_get("reported_by").ok().flatten(),
        created_at: r.try_get("created_at").ok().flatten(),
        updated_at: r.try_get("updated_at").ok().flatten(),
        tenant_id: Uuid::parse_str(&tenant_id).unwrap_or_default(),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents",
    request_body = CreateAccidentRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn report_accident(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateAccidentRequest>,
) -> ApiResponse<Accident> {
    // 先验词表，非法码不落库（severity 必填、accident_type 可空）
    if let Err(msg) = validate_accident_vocab(req.accident_type.as_deref(), &req.severity) {
        return ApiResponse::bad_request(msg);
    }
    // 生产端契约：事故上报必须带租户；无租户的公共行无法产生可归属的 EhsAccidentReported，
    // 直接拒绝，禁止落 nil 租户行或用 nil 发事件。
    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(Some(t)) => t,
        Ok(None) => return ApiResponse::bad_request("缺少租户上下文，拒绝上报事故"),
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut scope = match state.db.scope_for_tenant(tenant_id).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    tracing::debug!("Reporting accident: {:?}", req);
    let accident_no = format!(
        "ACC-{}",
        uuid::Uuid::new_v4().to_string()[..8].to_uppercase()
    );
    let id = uuid::Uuid::new_v4();
    let occurred_at = req.occurred_at.as_deref().and_then(parse_occurred_at);
    let accident = Accident {
        id: id.to_string(),
        accident_no: accident_no.clone(),
        title: req.title.clone(),
        description: req.description.clone(),
        accident_type: req.accident_type.clone(),
        severity: req.severity.clone(),
        location: req.location.clone(),
        occurred_at: occurred_at.clone(),
        casualties: req.casualties.or(Some(0)),
        economic_loss: req.economic_loss.or(Some(0.0)),
        status: AccidentStatus::DEFAULT.as_db_str().to_string(),
        reported_by: req.reported_by.clone(),
        created_at: Some(chrono::Utc::now()),
        updated_at: Some(chrono::Utc::now()),
        tenant_id,
    };

    // 真写入：INSERT ehs.qa_ehs_accidents
    let insert = sqlx::query(
        r#"INSERT INTO ehs.qa_ehs_accidents
            (id, accident_no, title, description, accident_type, severity, location,
             occurred_at, casualties, economic_loss, status, reported_by, tenant_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)"#,
    )
    .bind(id)
    .bind(&accident.accident_no)
    .bind(&accident.title)
    .bind(&accident.description)
    .bind(&accident.accident_type)
    .bind(&accident.severity)
    .bind(&accident.location)
    .bind(accident.occurred_at)
    .bind(accident.casualties)
    .bind(accident.economic_loss)
    .bind(AccidentStatus::DEFAULT.as_db_str())
    .bind(&accident.reported_by)
    .bind(tenant_id);
    if let Err(e) = insert.execute(&mut scope).await {
        tracing::error!("Failed to insert accident: {}", e);
        return ApiResponse::server_error("事故上报失败");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    // 发布端补全：EhsAccidentReported（→ integration → LIMS 建样/任务联动）
    if let Some(ref publisher) = state.event_publisher {
        let publisher = publisher.clone();
        let accident_id = Uuid::parse_str(&accident.id).unwrap_or_else(|_| Uuid::nil());
        let accident_no = accident.accident_no.clone();
        let title = accident.title.clone();
        let severity = accident.severity.clone();
        let location = accident.location.clone();
        let occurred_at = accident.occurred_at.map(|d| d.to_rfc3339());
        tokio::spawn(async move {
            let payload = topems_shared_event::event::EhsAccidentReportedPayload {
                tenant_id,
                accident_id,
                accident_no,
                title,
                severity,
                location,
                occurred_at,
            };
            let et = topems_shared_event::event::EventType::EhsAccidentReported;
            if let Err(e) = publisher.publish_event(et, &payload).await {
                tracing::warn!("[ehs] EhsAccidentReported 事件发布失败: {}，入重试队列", e);
                // D6：发布失败入 Redis ZSET，由 main.rs 15s run_relay 重发（typed 通道直重发 payload）。
                commit_retry::push_retry_typed("ehs", et, &payload).await;
            }
        });
    }

    ApiResponse::success(accident, "事故报告成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/incidents/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "事故 ID")),
    responses((status = 200, description = "OK")),
)]
pub async fn get_accident(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<AccidentDetail> {
    let tenant_scope =
        match dual_scope(&claims, "ehs.accident.get_accident", "ehs.qa_ehs_accidents") {
            Ok(s) => s,
            Err(resp) => return resp,
        };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open accident scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    tracing::debug!("Getting accident detail: {}", id);

    let sql = if tenant_scope.tenant_id().is_some() {
        r#"SELECT id::text AS id, accident_no, title, description, accident_type, severity,
                  location, occurred_at AS occurred_at, casualties,
                  economic_loss::text AS economic_loss, status, reported_by,
                  created_at AS created_at, updated_at AS updated_at,
                  tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_accidents
           WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL"#
    } else {
        r#"SELECT id::text AS id, accident_no, title, description, accident_type, severity,
                  location, occurred_at AS occurred_at, casualties,
                  economic_loss::text AS economic_loss, status, reported_by,
                  created_at AS created_at, updated_at AS updated_at,
                  tenant_id::text AS tenant_id
           FROM ehs.qa_ehs_accidents
           WHERE id = $1::uuid AND deleted_at IS NULL"#
    };
    let mut query = sqlx::query(sql).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = query.fetch_optional(&mut scope).await;

    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("事故不存在"),
        Err(e) => {
            tracing::error!("Failed to get accident: {}", e);
            return ApiResponse::server_error("获取事故详情失败");
        }
    };
    let accident = accident_from_row(&row);

    ApiResponse::success(
        AccidentDetail {
            accident,
            investigation: None,
            treatment: None,
            review: None,
            tenant_id: tenant_id_from_row(&row),
        },
        "获取事故详情成功",
    )
}

fn tenant_id_from_row(r: &sqlx::postgres::PgRow) -> Uuid {
    let t: String = r
        .try_get::<Option<String>, _>("tenant_id")
        .ok()
        .flatten()
        .unwrap_or_default();
    Uuid::parse_str(&t).unwrap_or_default()
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "事故 ID")),
    request_body = CreateAccidentRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn update_accident(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<CreateAccidentRequest>,
) -> ApiResponse<Accident> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.update_accident",
        "ehs.qa_ehs_accidents",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open accident scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    if let Err(msg) = validate_accident_vocab(req.accident_type.as_deref(), &req.severity) {
        return ApiResponse::bad_request(msg);
    }
    tracing::debug!("Updating accident {}: {:?}", id, req);

    let sql = if tenant_scope.tenant_id().is_some() {
        r#"UPDATE ehs.qa_ehs_accidents
           SET title=$1, description=$2, accident_type=$3, severity=$4, location=$5,
               occurred_at=$6, casualties=$7, economic_loss=$8, updated_at=now()
           WHERE id = $9::uuid AND tenant_id = $10::uuid AND deleted_at IS NULL
           RETURNING id::text AS id, accident_no, title, description, accident_type, severity,
                     location, occurred_at AS occurred_at, casualties,
                     economic_loss::text AS economic_loss, status, reported_by,
                     created_at AS created_at, updated_at AS updated_at,
                     tenant_id::text AS tenant_id"#
    } else {
        r#"UPDATE ehs.qa_ehs_accidents
           SET title=$1, description=$2, accident_type=$3, severity=$4, location=$5,
               occurred_at=$6, casualties=$7, economic_loss=$8, updated_at=now()
           WHERE id = $9::uuid AND deleted_at IS NULL
           RETURNING id::text AS id, accident_no, title, description, accident_type, severity,
                     location, occurred_at AS occurred_at, casualties,
                     economic_loss::text AS economic_loss, status, reported_by,
                     created_at AS created_at, updated_at AS updated_at,
                     tenant_id::text AS tenant_id"#
    };
    let mut query = sqlx::query(sql)
        .bind(&req.title)
        .bind(&req.description)
        .bind(&req.accident_type)
        .bind(&req.severity)
        .bind(&req.location)
        .bind(req.occurred_at.as_deref().and_then(parse_occurred_at))
        .bind(req.casualties.unwrap_or(0))
        .bind(req.economic_loss.unwrap_or(0.0))
        .bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = query.fetch_optional(&mut scope).await;
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("事故不存在"),
        Err(e) => {
            tracing::error!("Failed to update accident: {}", e);
            return ApiResponse::server_error("事故更新失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(accident_from_row(&row), "事故更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "事故 ID")),
    responses((status = 200, description = "OK")),
)]
pub async fn delete_accident(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    tracing::debug!("Deleting accident: {}", id);

    let mut scope = match state.db.scope_for_tenant(tenant_id).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!(
                "Failed to open tenant write scope for accident delete: {}",
                e
            );
            return ApiResponse::server_error("事故删除失败");
        }
    };

    let r = sqlx::query(
        "UPDATE ehs.qa_ehs_accidents SET deleted_at=now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(&id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    let r = match r {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete accident: {}", e);
            return ApiResponse::server_error("事故删除失败");
        }
    };

    if r.rows_affected() == 0 {
        return ApiResponse::not_found("事故不存在");
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit accident delete: {}", e);
        return ApiResponse::server_error("事故删除失败");
    }

    ApiResponse::success(serde_json::json!({}), "事故删除成功")
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:investigation:admin"])),
    path = "/api/ehs/incidents/{id}/investigation",
    tag = "ehs",
    params(("id" = String, Path, description = "事故 ID")),
    request_body = CreateInvestigationRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn start_investigation(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<CreateInvestigationRequest>,
) -> ApiResponse<Investigation> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let tenant_id = tenant;
    // 显式租户写作用域：单条连接 + 事务级租户 GUC；提交由本函数显式完成。
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let accident_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("事故 ID 不合法"),
    };
    // 之前直接 Uuid::parse_str(&id).unwrap_or_default() → 非法 id 变 nil，
    // 且不校验事故存在，空体 {} 能落一条挂空事故的调查/复盘（脏数据）。
    match sqlx::query_scalar::<_, i64>(
        "SELECT 1::int8 FROM ehs.qa_ehs_accidents WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(accident_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(_)) => {}
        Ok(None) => return ApiResponse::not_found("事故不存在"),
        Err(e) => {
            tracing::error!("校验事故存在失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    }
    if req.team.as_ref().map(|t| t.is_empty()).unwrap_or(true) {
        return ApiResponse::bad_request("调查组成员（team）不能为空");
    }
    tracing::debug!("Starting investigation for accident {}: {:?}", id, req);
    let inv_id = uuid::Uuid::new_v4();
    let row = sqlx::query(
        r#"INSERT INTO ehs.qa_ehs_investigations (id, accident_id, team, findings, root_cause, status, started_at, tenant_id)
           VALUES ($1, $2, $3::jsonb, $4, $5, $6, now(), $7)
           RETURNING id::text AS id, accident_id::text AS accident_id, team, findings, root_cause,
                     timeline, status, started_at AS started_at, completed_at AS completed_at,
                     created_at AS created_at, updated_at AS updated_at, tenant_id::text AS tenant_id"#,
    )
    .bind(inv_id)
    .bind(accident_id)
    .bind(serde_json::to_string(&req.team).unwrap_or_else(|_| "null".into()))
    .bind(&req.findings)
    .bind(&req.root_cause)
    .bind(InvestigationStatus::DEFAULT.as_db_str())
    .bind(tenant_id);
    let row = match row.fetch_one(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to start investigation: {}", e);
            return ApiResponse::server_error("调查启动失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit investigation: {}", e);
        return ApiResponse::server_error("调查启动失败");
    }
    ApiResponse::success(investigation_from_row(&row), "调查已启动")
}

fn investigation_from_row(r: &sqlx::postgres::PgRow) -> Investigation {
    Investigation {
        id: r.try_get("id").unwrap_or_default(),
        accident_id: r.try_get("accident_id").unwrap_or_default(),
        team: r
            .try_get::<Option<serde_json::Value>, _>("team")
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value(v).ok()),
        findings: r.try_get("findings").ok().flatten(),
        root_cause: r.try_get("root_cause").ok().flatten(),
        timeline: r
            .try_get::<Option<serde_json::Value>, _>("timeline")
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value(v).ok()),
        status: r
            .try_get("status")
            .unwrap_or_else(|_| InvestigationStatus::DEFAULT.as_db_str().to_string()),
        started_at: r.try_get("started_at").ok().flatten(),
        completed_at: r.try_get("completed_at").ok().flatten(),
        created_at: r.try_get("created_at").ok().flatten(),
        updated_at: r.try_get("updated_at").ok().flatten(),
        tenant_id: Uuid::parse_str(
            &r.try_get::<Option<String>, _>("tenant_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
        )
        .unwrap_or_default(),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:investigation:admin"])),
    path = "/api/ehs/incidents/{id}/investigation",
    tag = "ehs",
    params(("id" = String, Path, description = "事故 ID")),
    request_body = UpdateInvestigationRequest,
    responses((status = 200, description = "OK")),
)]
// gate: admin-only
pub async fn update_investigation(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateInvestigationRequest>,
) -> ApiResponse<Investigation> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.update_investigation",
        "ehs.qa_ehs_investigations",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open investigation scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    tracing::debug!("Updating investigation for accident {}: {:?}", id, req);
    let status_target = match req.status.as_deref() {
        Some(raw) => match InvestigationStatus::from_db_str(raw) {
            Some(v) => Some(v),
            None => return ApiResponse::bad_request("无效的事故调查状态"),
        },
        None => None,
    };
    let allowed_from: Vec<String> = match status_target {
        Some(target) => InvestigationStatus::update_from(target)
            .iter()
            .map(|v| v.as_db_str().to_string())
            .collect(),
        None => InvestigationStatus::DB_VALUES
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    };
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"UPDATE ehs.qa_ehs_investigations
           SET findings=COALESCE($1, findings), root_cause=COALESCE($2, root_cause),
               timeline=$3::jsonb, status=COALESCE($4, status), updated_at=now()
           WHERE accident_id = $5::uuid AND tenant_id = $6::uuid AND deleted_at IS NULL
             AND (status = ANY($7::text[]) OR status IS NULL)
           RETURNING id::text AS id, accident_id::text AS accident_id, team, findings, root_cause,
                     timeline, status, started_at AS started_at, completed_at AS completed_at,
                     created_at AS created_at, updated_at AS updated_at, tenant_id::text AS tenant_id"#
    } else {
        r#"UPDATE ehs.qa_ehs_investigations
           SET findings=COALESCE($1, findings), root_cause=COALESCE($2, root_cause),
               timeline=$3::jsonb, status=COALESCE($4, status), updated_at=now()
           WHERE accident_id = $5::uuid AND deleted_at IS NULL
             AND (status = ANY($6::text[]) OR status IS NULL)
           RETURNING id::text AS id, accident_id::text AS accident_id, team, findings, root_cause,
                     timeline, status, started_at AS started_at, completed_at AS completed_at,
                     created_at AS created_at, updated_at AS updated_at, tenant_id::text AS tenant_id"#
    };
    let mut query = sqlx::query(sql)
        .bind(&req.findings)
        .bind(&req.root_cause)
        .bind(serde_json::to_string(&req.timeline).unwrap_or_else(|_| "null".into()))
        .bind(&req.status)
        .bind(&id)
        .bind(&allowed_from);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = query.fetch_optional(&mut scope).await;
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("调查记录不存在或状态不允许更新"),
        Err(e) => {
            tracing::error!("Failed to update investigation: {}", e);
            return ApiResponse::server_error("调查更新失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(investigation_from_row(&row), "调查更新成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents/{id}/treatment",
    tag = "ehs",
    params(("id" = String, Path, description = "事故 ID")),
    request_body = CreateTreatmentRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn create_treatment(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<CreateTreatmentRequest>,
) -> ApiResponse<Treatment> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_id = tenant;
    tracing::debug!("Creating treatment for accident {}: {:?}", id, req);
    let tx_id = uuid::Uuid::new_v4();
    // 之前直接 Uuid::parse_str(&id).unwrap_or_default() → 非法 id 变 nil，
    // 治疗记录会挂到全零事故上（有外键则 500，无外键则孤儿行）。
    let accident_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("事故 ID 不合法"),
    };
    match sqlx::query_scalar::<_, i64>(
        "SELECT 1::int8 FROM ehs.qa_ehs_accidents WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(accident_uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(_)) => {}
        Ok(None) => return ApiResponse::not_found("事故不存在"),
        Err(e) => {
            tracing::error!("校验事故存在失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    }

    // INSERT treatment 主行
    if let Err(e) = sqlx::query(
        r#"INSERT INTO ehs.qa_ehs_treatments (id, accident_id, responsible, status, started_at, tenant_id)
           VALUES ($1, $2, $3, $4, now(), $5)"#,
    )
    .bind(tx_id)
    .bind(accident_uuid)
    .bind(&req.responsible)
    .bind(TreatmentStatus::DEFAULT.as_db_str())
    .bind(tenant_id)
    .execute(&mut scope)
    .await
    {
        tracing::error!("Failed to insert treatment: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("处理方案创建失败");
    }

    // INSERT treatment_actions（多行）
    let mut actions = Vec::with_capacity(req.actions.len());
    for a in req.actions {
        let act_id = uuid::Uuid::new_v4();
        if let Err(e) = sqlx::query(
            r#"INSERT INTO ehs.qa_ehs_treatment_actions (id, treatment_id, description, responsible, deadline, status, tenant_id)
               VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(act_id)
        .bind(tx_id)
        .bind(&a.description)
        .bind(&a.responsible)
        .bind(a.deadline.clone().and_then(|d| chrono::DateTime::parse_from_rfc3339(&d).ok().map(|t| t.with_timezone(&chrono::Utc))))
        .bind(TreatmentActionStatus::DEFAULT.as_db_str())
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        {
            tracing::error!("Failed to insert treatment action: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("处理动作创建失败");
        }
        actions.push(TreatmentAction {
            id: act_id.to_string(),
            description: a.description,
            responsible: a.responsible,
            deadline: a.deadline,
            status: TreatmentActionStatus::DEFAULT.as_db_str().to_string(),
            completed_at: None,
            tenant_id,
        });
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(
        Treatment {
            id: tx_id.to_string(),
            accident_id: id,
            actions,
            responsible: req.responsible,
            status: TreatmentStatus::DEFAULT.as_db_str().to_string(),
            started_at: Some(chrono::Utc::now()),
            completed_at: None,
            created_at: Some(chrono::Utc::now()),
            updated_at: Some(chrono::Utc::now()),
            tenant_id,
        },
        "处理方案已创建",
    )
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents/{id}/treatment/actions/{action_id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "事故 ID"),
        ("action_id" = String, Path, description = "处置行动 ID")
    ),
    request_body = UpdateTreatmentActionRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn update_treatment_action(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path((_id, action_id)): axum::extract::Path<(String, String)>,
    Json(req): Json<UpdateTreatmentActionRequest>,
) -> ApiResponse<TreatmentAction> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.update_treatment_action",
        "ehs.qa_ehs_treatment_actions",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open treatment action scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    tracing::debug!("Updating treatment action {}: {:?}", action_id, req);
    let status_target = match req.status.as_deref() {
        Some(raw) => match TreatmentActionStatus::from_db_str(raw) {
            Some(v) => Some(v),
            None => return ApiResponse::bad_request("无效的处置行动状态"),
        },
        None => None,
    };
    let allowed_from: Vec<String> = match status_target {
        Some(target) => TreatmentActionStatus::update_from(target)
            .iter()
            .map(|v| v.as_db_str().to_string())
            .collect(),
        None => TreatmentActionStatus::DB_VALUES
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    };
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"UPDATE ehs.qa_ehs_treatment_actions
           SET status=COALESCE($1, status),
               completed_at=CASE WHEN $1 = $5 THEN COALESCE($2, completed_at, now()) ELSE COALESCE($2, completed_at) END,
               updated_at=now()
           WHERE id = $3::uuid AND tenant_id = $4::uuid AND deleted_at IS NULL
             AND (status = ANY($6::text[]) OR status IS NULL)
           RETURNING id::text AS id, description, responsible, deadline::text AS deadline,
                     status, completed_at AS completed_at, tenant_id::text AS tenant_id"#
    } else {
        r#"UPDATE ehs.qa_ehs_treatment_actions
           SET status=COALESCE($1, status),
               completed_at=CASE WHEN $1 = $4 THEN COALESCE($2, completed_at, now()) ELSE COALESCE($2, completed_at) END,
               updated_at=now()
           WHERE id = $3::uuid AND deleted_at IS NULL
             AND (status = ANY($5::text[]) OR status IS NULL)
           RETURNING id::text AS id, description, responsible, deadline::text AS deadline,
                     status, completed_at AS completed_at, tenant_id::text AS tenant_id"#
    };
    let mut query = sqlx::query(sql)
        .bind(&req.status)
        .bind(req.completed_at.and_then(|d| {
            chrono::DateTime::parse_from_rfc3339(&d)
                .ok()
                .map(|t| t.with_timezone(&chrono::Utc))
        }))
        .bind(&action_id)
        .bind(TreatmentActionStatus::Completed.as_db_str())
        .bind(&allowed_from);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = query.fetch_optional(&mut scope).await;
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("处置行动不存在或状态不允许更新"),
        Err(e) => {
            tracing::error!("Failed to update treatment action: {}", e);
            return ApiResponse::server_error("处置行动更新失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(
        TreatmentAction {
            id: row.try_get("id").unwrap_or_default(),
            description: row.try_get("description").unwrap_or_default(),
            responsible: row.try_get("responsible").ok().flatten(),
            deadline: row.try_get("deadline").ok().flatten(),
            status: row
                .try_get("status")
                .unwrap_or_else(|_| "pending".to_string()),
            completed_at: row.try_get("completed_at").ok().flatten(),
            tenant_id: Uuid::parse_str(
                &row.try_get::<Option<String>, _>("tenant_id")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            )
            .unwrap_or_default(),
        },
        "处置行动更新成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents/{id}/close",
    tag = "ehs",
    params(("id" = String, Path, description = "事故 ID")),
    responses((status = 200, description = "OK")),
)]
pub async fn close_accident(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<Accident> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.close_accident",
        "ehs.qa_ehs_accidents",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open accident scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    tracing::info!("Closing accident: {}", id);

    let close_from: Vec<String> = AccidentStatus::close_from()
        .iter()
        .map(|s| s.as_db_str().to_string())
        .collect();
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"UPDATE ehs.qa_ehs_accidents SET status=$3, updated_at=now()
           WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
             AND (status = ANY($4::text[]) OR status IS NULL)
           RETURNING id::text AS id, accident_no, title, description, accident_type, severity,
                     location, occurred_at AS occurred_at, casualties,
                     economic_loss::text AS economic_loss, status, reported_by,
                     created_at AS created_at, updated_at AS updated_at,
                     tenant_id::text AS tenant_id"#
    } else {
        r#"UPDATE ehs.qa_ehs_accidents SET status=$2, updated_at=now()
           WHERE id = $1::uuid AND deleted_at IS NULL
             AND (status = ANY($3::text[]) OR status IS NULL)
           RETURNING id::text AS id, accident_no, title, description, accident_type, severity,
                     location, occurred_at AS occurred_at, casualties,
                     economic_loss::text AS economic_loss, status, reported_by,
                     created_at AS created_at, updated_at AS updated_at,
                     tenant_id::text AS tenant_id"#
    };
    let mut query = sqlx::query(sql)
        .bind(&id)
        .bind(AccidentStatus::Closed.as_db_str());
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant).bind(&close_from);
    } else {
        query = query.bind(&close_from);
    }
    let row = query.fetch_optional(&mut scope).await;
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("事故不存在或当前状态不允许结案"),
        Err(e) => {
            tracing::error!("Failed to close accident: {}", e);
            return ApiResponse::server_error("事故关闭失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(accident_from_row(&row), "事故已关闭")
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:investigation:admin"])),
    path = "/api/ehs/incidents/{id}/investigation/complete",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
// gate: admin-only
pub async fn complete_investigation(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<Investigation> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.complete_investigation",
        "ehs.qa_ehs_investigations",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open investigation scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    tracing::info!("Completing investigation for accident: {}", id);
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"UPDATE ehs.qa_ehs_investigations
           SET status=$3, completed_at=now(), updated_at=now()
           WHERE accident_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
             AND (status = ANY($4::text[]) OR status IS NULL)
           RETURNING id::text AS id, accident_id::text AS accident_id, team, findings, root_cause,
                     timeline, status, started_at AS started_at, completed_at AS completed_at,
                     created_at AS created_at, updated_at AS updated_at, tenant_id::text AS tenant_id"#
    } else {
        r#"UPDATE ehs.qa_ehs_investigations
           SET status=$2, completed_at=now(), updated_at=now()
           WHERE accident_id = $1::uuid AND deleted_at IS NULL
             AND (status = ANY($3::text[]) OR status IS NULL)
           RETURNING id::text AS id, accident_id::text AS accident_id, team, findings, root_cause,
                     timeline, status, started_at AS started_at, completed_at AS completed_at,
                     created_at AS created_at, updated_at AS updated_at, tenant_id::text AS tenant_id"#
    };
    let allowed_from: Vec<String> = InvestigationStatus::complete_from()
        .iter()
        .map(|v| v.as_db_str().to_string())
        .collect();
    let mut query = sqlx::query(sql)
        .bind(&id)
        .bind(InvestigationStatus::Completed.as_db_str())
        .bind(&allowed_from);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = query.fetch_optional(&mut scope).await;
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("调查记录不存在或已完成"),
        Err(e) => {
            tracing::error!("Failed to complete investigation: {}", e);
            return ApiResponse::server_error("调查完成失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(investigation_from_row(&row), "调查完成")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents/{id}/treatment/complete",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn complete_treatment(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<Treatment> {
    let tenant_id = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    tracing::info!("Completing treatment for accident: {}", id);

    let mut scope = match state.db.scope_for_tenant(tenant_id).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!(
                "Failed to open tenant write scope for complete treatment: {}",
                e
            );
            return ApiResponse::server_error("处理完成失败");
        }
    };

    // UPDATE treatments 主行 + 其下 actions 全部置 completed（同一事务）
    let result = sqlx::query(
        r#"UPDATE ehs.qa_ehs_treatments SET status=$3, completed_at=now(), updated_at=now()
           WHERE tenant_id = $2
             AND accident_id = $1::uuid AND deleted_at IS NULL
             AND (status = ANY($4::text[]) OR status IS NULL)
           RETURNING id::text AS id, accident_id::text AS accident_id, responsible, status,
                     started_at AS started_at, completed_at AS completed_at,
                     created_at AS created_at, updated_at AS updated_at, tenant_id::text AS tenant_id"#,
    )
    .bind(&id)
    .bind(tenant_id)
    .bind(TreatmentStatus::Completed.as_db_str())
    .bind(
        TreatmentStatus::complete_from()
            .iter()
            .map(|v| v.as_db_str().to_string())
            .collect::<Vec<_>>(),
    )
    .fetch_optional(&mut scope)
    .await;
    let row = match result {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("处理方案不存在或已完成"),
        Err(e) => {
            tracing::error!("Failed to complete treatment: {}", e);
            return ApiResponse::server_error("处理完成失败");
        }
    };

    let actions = sqlx::query(
        "UPDATE ehs.qa_ehs_treatment_actions SET status=$3, completed_at=COALESCE(completed_at, now()) \
         WHERE treatment_id = (SELECT id FROM ehs.qa_ehs_treatments \
                               WHERE accident_id=$1::uuid AND tenant_id=$2 AND deleted_at IS NULL LIMIT 1) \
           AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(&id)
    .bind(tenant_id)
    .bind(TreatmentActionStatus::Completed.as_db_str())
    .execute(&mut scope)
    .await;

    match actions {
        Ok(_) => {}
        Err(e) => {
            tracing::error!("Failed to complete treatment actions: {}", e);
            return ApiResponse::server_error("处理完成失败");
        }
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit complete treatment: {}", e);
        return ApiResponse::server_error("处理完成失败");
    }

    ApiResponse::success(
        Treatment {
            id: row.try_get("id").unwrap_or_default(),
            accident_id: row.try_get("accident_id").unwrap_or_default(),
            actions: Vec::new(),
            responsible: row.try_get("responsible").ok().flatten(),
            status: row
                .try_get("status")
                .unwrap_or_else(|_| "completed".to_string()),
            started_at: row.try_get("started_at").ok().flatten(),
            completed_at: row.try_get("completed_at").ok().flatten(),
            created_at: row.try_get("created_at").ok().flatten(),
            updated_at: row.try_get("updated_at").ok().flatten(),
            tenant_id: Uuid::parse_str(
                &row.try_get::<Option<String>, _>("tenant_id")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            )
            .unwrap_or_default(),
        },
        "处理完成",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/incidents/{id}/review",
    request_body = CreateReviewRequest,
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn create_review(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<CreateReviewRequest>,
) -> ApiResponse<Review> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let tenant_id = tenant;
    // 显式租户写作用域：单条连接 + 事务级租户 GUC；提交由本函数显式完成。
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let accident_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("事故 ID 不合法"),
    };
    // 之前直接 Uuid::parse_str(&id).unwrap_or_default() → 非法 id 变 nil，
    // 且不校验事故存在，空体 {} 能落一条挂空事故的调查/复盘（脏数据）。
    match sqlx::query_scalar::<_, i64>(
        "SELECT 1::int8 FROM ehs.qa_ehs_accidents WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(accident_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(_)) => {}
        Ok(None) => return ApiResponse::not_found("事故不存在"),
        Err(e) => {
            tracing::error!("校验事故存在失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    }
    match req.summary.as_deref() {
        Some(v) if !v.trim().is_empty() => {}
        _ => return ApiResponse::bad_request("复盘结论（summary）不能为空"),
    }
    tracing::debug!("Creating review for accident {}: {:?}", id, req);
    let rev_id = uuid::Uuid::new_v4();
    let row = sqlx::query(
        r#"INSERT INTO ehs.qa_ehs_reviews (id, accident_id, summary, lessons_learned, recommendations, reviewer, reviewed_at, tenant_id)
           VALUES ($1, $2, $3, $4::jsonb, $5::jsonb, $6, now(), $7)
           RETURNING id::text AS id, accident_id::text AS accident_id, summary,
                     lessons_learned, recommendations, reviewer,
                     reviewed_at AS reviewed_at, created_at AS created_at, tenant_id::text AS tenant_id"#,
    )
    .bind(rev_id)
    .bind(accident_id)
    .bind(&req.summary)
    .bind(serde_json::to_string(&req.lessons_learned).unwrap_or_else(|_| "null".into()))
    .bind(serde_json::to_string(&req.recommendations).unwrap_or_else(|_| "null".into()))
    .bind(&req.reviewer)
    .bind(tenant_id);
    let row = match row.fetch_one(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create review: {}", e);
            return ApiResponse::server_error("复盘创建失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit review: {}", e);
        return ApiResponse::server_error("复盘创建失败");
    }
    ApiResponse::success(
        Review {
            id: row.try_get("id").unwrap_or_default(),
            accident_id: row.try_get("accident_id").unwrap_or_default(),
            summary: row.try_get("summary").ok().flatten(),
            lessons_learned: row
                .try_get::<Option<serde_json::Value>, _>("lessons_learned")
                .ok()
                .flatten()
                .and_then(|v| serde_json::from_value(v).ok()),
            recommendations: row
                .try_get::<Option<serde_json::Value>, _>("recommendations")
                .ok()
                .flatten()
                .and_then(|v| serde_json::from_value(v).ok()),
            reviewer: row.try_get("reviewer").ok().flatten(),
            reviewed_at: row.try_get("reviewed_at").ok().flatten(),
            created_at: row.try_get("created_at").ok().flatten(),
            tenant_id: Uuid::parse_str(
                &row.try_get::<Option<String>, _>("tenant_id")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
            )
            .unwrap_or_default(),
        },
        "复盘完成",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["ehs:read"])),
    get,
    path = "/incidents/{id}/actions",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
pub async fn list_incident_actions(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.list_incident_actions",
        "ehs.qa_ehs_incident_actions",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open incident action scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"SELECT id::text AS id, title, status, created_at AS created_at
           FROM ehs.qa_ehs_incident_actions
           WHERE accident_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
           ORDER BY created_at DESC"#
    } else {
        r#"SELECT id::text AS id, title, status, created_at AS created_at
           FROM ehs.qa_ehs_incident_actions
           WHERE accident_id = $1::uuid AND deleted_at IS NULL
           ORDER BY created_at DESC"#
    };
    let mut query = sqlx::query(sql).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let rows = query.fetch_all(&mut scope).await;
    match rows {
        Ok(r) => {
            let list: Vec<serde_json::Value> = r
                .iter()
                .map(|row| {
                    serde_json::json!({
                        "id": row.try_get::<String, _>("id").unwrap_or_default(),
                        "title": row.try_get::<Option<String>, _>("title").ok().flatten().unwrap_or_default(),
                        "status": row.try_get::<String, _>("status").unwrap_or_default(),
                        "created_at": row.try_get::<DateTime<Utc>, _>("created_at").ok(),
                    })
                })
                .collect();
            ApiResponse::success(list, "获取事故行动列表成功")
        }
        Err(e) => {
            tracing::error!("Failed to list incident actions: {}", e);
            ApiResponse::server_error("获取事故行动列表失败")
        }
    }
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    security(("BearerAuth" = ["ehs:admin"])),
    post,
    path = "/incidents/{id}/actions",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
pub async fn create_incident_action(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let tenant_id = tenant;
    // 显式租户写作用域：单条连接 + 事务级租户 GUC；提交由本函数显式完成。
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let act_id = uuid::Uuid::new_v4();
    // 非法 id 早退 400，不让 nil 参与写入（同 create_treatment 口径）。
    let accident_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("事故 ID 不合法"),
    };
    match sqlx::query_scalar::<_, i64>(
        "SELECT 1::int8 FROM ehs.qa_ehs_accidents WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(accident_uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(_)) => {}
        Ok(None) => return ApiResponse::not_found("事故不存在"),
        Err(e) => {
            tracing::error!("校验事故存在失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    }
    let title = req
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("处置行动");
    if let Err(e) = sqlx::query(
        r#"INSERT INTO ehs.qa_ehs_incident_actions (id, accident_id, title, status, tenant_id)
           VALUES ($1, $2, $3, $4, $5)"#,
    )
    .bind(act_id)
    .bind(accident_uuid)
    .bind(title)
    .bind(IncidentActionStatus::DEFAULT.as_db_str())
    .bind(tenant_id)
    .execute(&mut scope)
    .await
    {
        tracing::error!("Failed to insert incident action: {}", e);
        return ApiResponse::server_error("事故行动创建失败");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit incident action: {}", e);
        return ApiResponse::server_error("事故行动创建失败");
    }
    ApiResponse::success(
        serde_json::json!({
            "id": act_id.to_string(),
            "incident_id": id,
            "title": title,
            "status": IncidentActionStatus::DEFAULT.as_db_str(),
            "tenant_id": tenant_id.to_string(),
            "created_at": chrono::Utc::now(),
        }),
        "事故行动创建成功",
    )
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    security(("BearerAuth" = ["ehs:admin"])),
    put,
    path = "/incidents/{id}/actions/{action_id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
pub async fn update_incident_action(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path((_id, action_id)): axum::extract::Path<(String, String)>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.accident.update_incident_action",
        "ehs.qa_ehs_incident_actions",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open incident action scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let status_target = match req.get("status").and_then(|v| v.as_str()) {
        Some(raw) => match IncidentActionStatus::from_db_str(raw) {
            Some(v) => v,
            None => return ApiResponse::bad_request("无效的事故行动状态"),
        },
        None => return ApiResponse::bad_request("缺少事故行动状态"),
    };
    let allowed_from: Vec<String> = IncidentActionStatus::update_from(status_target)
        .iter()
        .map(|v| v.as_db_str().to_string())
        .collect();
    let sql = if tenant_scope.tenant_id().is_some() {
        "UPDATE ehs.qa_ehs_incident_actions SET status=$1, updated_at=now() \
         WHERE id = $2::uuid AND tenant_id = $3::uuid AND deleted_at IS NULL \
           AND (status = ANY($4::text[]) OR status IS NULL) \
         RETURNING status"
    } else {
        "UPDATE ehs.qa_ehs_incident_actions SET status=$1, updated_at=now() \
         WHERE id = $2::uuid AND deleted_at IS NULL \
           AND (status = ANY($3::text[]) OR status IS NULL) \
         RETURNING status"
    };
    let mut query = sqlx::query(sql)
        .bind(status_target.as_db_str())
        .bind(&action_id)
        .bind(&allowed_from);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let r = query.fetch_optional(&mut scope).await;
    match r {
        Ok(Some(row)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("Failed to commit tenant write: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
            ApiResponse::success(
                serde_json::json!({
                    "id": action_id,
                    "status": row.try_get::<String, _>("status").unwrap_or_default(),
                    "updated_at": chrono::Utc::now(),
                }),
                "事故行动更新成功",
            )
        }
        Ok(None) => ApiResponse::conflict("事故行动不存在或状态不允许回退"),
        Err(e) => {
            tracing::error!("Failed to update incident action: {}", e);
            ApiResponse::server_error("事故行动更新失败")
        }
    }
}

/// 按《生产安全事故报告和调查处理条例》阈值给出等级码（与 severity 列同词表）。
pub fn classify_accident(
    deaths: u32,
    serious_injuries: u32,
    direct_loss_yuan: f64,
) -> &'static str {
    if deaths >= 30 || serious_injuries >= 100 || direct_loss_yuan >= 100_000_000.0 {
        "particularly_major"
    } else if deaths >= 10 || serious_injuries >= 50 || direct_loss_yuan >= 50_000_000.0 {
        "major"
    } else if deaths >= 3 || serious_injuries >= 10 || direct_loss_yuan >= 10_000_000.0 {
        "larger"
    } else {
        "general"
    }
}

/// 响应时限只按等级码分支，未知码统一按最宽时限，避免拿中文文本做匹配。
pub fn response_target_hours(level: &str) -> f64 {
    match level {
        "particularly_major" => 1.0,
        "major" => 2.0,
        "larger" => 4.0,
        _ => 8.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_general() {
        assert_eq!(classify_accident(0, 0, 0.0), "general");
        assert_eq!(classify_accident(1, 2, 100_000.0), "general");
        assert_eq!(classify_accident(2, 9, 9_999_999.0), "general");
    }

    #[test]
    fn test_classify_larger_boundary() {
        assert_eq!(classify_accident(3, 0, 0.0), "larger");
        assert_eq!(classify_accident(0, 10, 0.0), "larger");
        assert_eq!(classify_accident(0, 0, 10_000_000.0), "larger");
        assert_eq!(classify_accident(9, 49, 49_999_999.0), "larger");
    }

    #[test]
    fn test_classify_major() {
        assert_eq!(classify_accident(10, 0, 0.0), "major");
        assert_eq!(classify_accident(0, 50, 0.0), "major");
        assert_eq!(classify_accident(0, 0, 50_000_000.0), "major");
        assert_eq!(classify_accident(29, 99, 99_999_999.0), "major");
    }

    #[test]
    fn test_classify_especially_major() {
        assert_eq!(classify_accident(30, 0, 0.0), "particularly_major");
        assert_eq!(classify_accident(0, 100, 0.0), "particularly_major");
        assert_eq!(classify_accident(0, 0, 100_000_000.0), "particularly_major");
        assert_eq!(
            classify_accident(100, 200, 500_000_000.0),
            "particularly_major"
        );
    }

    #[test]
    fn test_classify_combined_conditions() {
        assert_eq!(classify_accident(5, 20, 20_000_000.0), "larger");
        assert_eq!(classify_accident(15, 30, 30_000_000.0), "major");
        assert_eq!(classify_accident(25, 80, 80_000_000.0), "major");
    }

    #[test]
    fn test_response_target() {
        assert_eq!(response_target_hours("particularly_major"), 1.0);
        assert_eq!(response_target_hours("major"), 2.0);
        assert_eq!(response_target_hours("larger"), 4.0);
        assert_eq!(response_target_hours("general"), 8.0);
        assert_eq!(response_target_hours("unknown_level"), 8.0);
        assert_eq!(response_target_hours(""), 8.0);
    }

    #[test]
    fn test_parse_occurred_at_accepts_date_and_rfc3339() {
        let d = parse_occurred_at("2026-12-08").expect("纯日期必须可解析");
        assert_eq!(d.to_string(), "2026-12-08 00:00:00 UTC");
        let t = parse_occurred_at("2026-12-08T10:20:30+08:00").expect("RFC3339 必须可解析");
        assert_eq!(t.to_string(), "2026-12-08 02:20:30 UTC");
        assert!(parse_occurred_at("2026/12/08").is_none());
        assert!(parse_occurred_at("中文日期").is_none());
    }

    #[test]
    fn test_validate_accident_vocab() {
        assert!(validate_accident_vocab(Some("safety"), "general").is_ok());
        assert!(validate_accident_vocab(None, "particularly_major").is_ok());
        assert_eq!(
            validate_accident_vocab(Some("安全事故"), "general"),
            Err("无效的事故类别")
        );
        assert_eq!(
            validate_accident_vocab(Some("safety"), "一般"),
            Err("无效的事故等级")
        );
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/accidents",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn list_accidents_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(q): Query<AccidentQuery>,
) -> ApiResponse<Vec<Accident>> {
    list_accidents(State(state), Extension(claims), _headers, Query(q)).await
}
