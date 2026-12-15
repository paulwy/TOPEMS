use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::models::{
    CreateExperimentRequest, Experiment, ExperimentPhase, ExperimentStatus, UpdateExperimentRequest,
};
use crate::modules::audit::log_audit_event;
use topems_shared_auth::auth::Claims;
use topems_shared_core::{response::ApiResponse, TopemsError};

#[derive(Debug, Deserialize)]
pub struct ListParams {
    /// 页码，默认 1
    #[serde(default, alias = "p")]
    pub page: Option<i64>,
    /// 每页大小，默认 20，最多 100
    #[serde(
        default,
        alias = "page_size",
        alias = "pageSize",
        alias = "size",
        alias = "limit"
    )]
    pub page_size: Option<i64>,
    /// 关键字搜索
    #[serde(default, alias = "q", alias = "keyword")]
    pub search: Option<String>,
    /// 排序字段
    #[serde(default, alias = "sort", alias = "sortBy")]
    pub sort_by: Option<String>,
    /// 排序方向：asc / desc
    #[serde(
        default,
        alias = "sortorder",
        alias = "sortOrder",
        alias = "sort_dir",
        alias = "dir"
    )]
    pub sort_dir: Option<String>,
    pub status: Option<String>,
    pub project_id: Option<Uuid>,
    pub experiment_type: Option<String>,
}
impl ListParams {
    pub fn page_or_default(&self) -> i64 {
        self.page.unwrap_or(1).max(1)
    }

    pub fn page_size_or_default(&self) -> i64 {
        self.page_size.unwrap_or(20).clamp(1, 100)
    }

    pub fn offset(&self) -> i64 {
        (self.page_or_default() - 1) * self.page_size_or_default()
    }
}

fn normalized_status_filter(raw: &Option<String>) -> Result<Option<&'static str>, &'static str> {
    match raw.as_deref() {
        None => Ok(None),
        Some(value) => match ExperimentStatus::normalize(value) {
            Some(status) => Ok(Some(status.as_db_str())),
            None => Err("status 仅支持 planned / in_progress / completed / paused / failed"),
        },
    }
}

pub fn create_routes() -> Router<super::ApiState> {
    Router::<super::ApiState>::new()
        .route(
            "/experiments",
            get(list_experiments).post(create_experiment),
        )
        .route(
            "/experiments/{id}",
            get(get_experiment)
                .put(update_experiment)
                .delete(delete_experiment),
        )
        .route(
            "/experiments/{id}/records",
            get(get_experiment_records).post(create_experiment_record),
        )
        .route("/experiments/phase/lab", get(list_lab_experiments))
        .route("/experiments/phase/pilot", get(list_pilot_experiments))
        .route("/experiments/phase/scaleup", get(list_scaleup_experiments))
        .route(
            "/experiments/project/{project_id}",
            get(list_experiments_by_project),
        )
        .route("/experiments/{id}/advance-phase", post(advance_phase))
        .route("/batch-trace/{batch_number}", get(trace_batch))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/experiments",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn list_experiments(
    State(_state): State<super::ApiState>,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<ListParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let page = params.page_or_default();
    let page_size = params.page_size_or_default();
    let offset = params.offset();
    let status_filter = match normalized_status_filter(&params.status) {
        Ok(value) => value,
        Err(message) => return ApiResponse::bad_request(message),
    };

    let result = sqlx::query_as::<_, Experiment>(
        r#"
        SELECT id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
               objective, method, results, conclusions, experimenter,
               batch_number, scale, scale_unit, started_at, completed_at,
               created_by, created_at, updated_at
        FROM rs.experiments
          WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::uuid IS NULL OR project_id = $3)
          AND ($4::text IS NULL OR experiment_type = $4)
        ORDER BY created_at DESC
        LIMIT $5 OFFSET $6
        "#,
    )
    .bind(&params.search)
    .bind(status_filter)
    .bind(params.project_id)
    .bind(&params.experiment_type)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(experiments) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM rs.experiments
                WHERE deleted_at IS NULL
                  AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::uuid IS NULL OR project_id = $3)
                  AND ($4::text IS NULL OR experiment_type = $4)
                "#,
            )
            .bind(&params.search)
            .bind(status_filter)
            .bind(params.project_id)
            .bind(&params.experiment_type)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "experiments": experiments,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取试验列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取试验列表失败: {}", e);
            ApiResponse::server_error("获取试验列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/experiments",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn create_experiment(
    State(state): State<super::ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateExperimentRequest>,
) -> ApiResponse<Experiment> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
    };
    let tenant_id = tenant_opt
        .unwrap_or_else(|| Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap());
    if req.name.is_empty() {
        return ApiResponse::bad_request("试验名称不能为空");
    }

    if req.code.is_empty() {
        return ApiResponse::bad_request("试验编码不能为空");
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let phase = if req.phase.trim().is_empty() {
        ExperimentPhase::DEFAULT
    } else {
        match ExperimentPhase::normalize(&req.phase) {
            Some(phase) => phase,
            None => {
                return ApiResponse::bad_request("phase 仅支持 lab / pilot / scaleup / production")
            }
        }
    };
    let status = match req.status.as_deref() {
        None => ExperimentStatus::DEFAULT,
        Some(raw) => match ExperimentStatus::normalize(raw) {
            Some(status) => status,
            None => {
                return ApiResponse::bad_request(
                    "status 仅支持 planned / in_progress / completed / paused / failed",
                )
            }
        },
    };

    let result = sqlx::query_as::<_, Experiment>(
        r#"
        INSERT INTO rs.experiments (
            id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
            objective, method, results, conclusions, experimenter,
            batch_number, scale, scale_unit, started_at, completed_at,
            created_by, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22)
        RETURNING id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
                  objective, method, results, conclusions, experimenter,
                  batch_number, scale, scale_unit, started_at, completed_at,
                  created_by, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&req.name)
    .bind(&req.code)
    .bind(req.project_id)
    .bind(req.formula_id)
    .bind(&req.experiment_type)
    .bind(phase.as_db_str())
    .bind(status.as_db_str())
    .bind(&req.objective)
    .bind(&req.method)
    .bind(serde_json::json!({}))
    .bind::<Option<String>>(None)
    .bind(&req.experimenter)
    .bind(&req.batch_number)
    .bind(req.scale)
    .bind(&req.scale_unit)
    .bind(now)
    .bind::<Option<chrono::DateTime<chrono::Utc>>>(None)
    .bind(&req.experimenter)
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(experiment) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(experiment.clone(), "试验创建成功"),
                "success".to_string(),
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建试验失败: {}", e);
            (
                ApiResponse::server_error("试验创建失败"),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(experiment) = &result {
        serde_json::to_value(experiment).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "experiment".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str,
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/experiments/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn get_experiment(
    State(_state): State<super::ApiState>,
    Path(id): Path<Uuid>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Experiment> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let result = sqlx::query_as::<_, Experiment>(
        r#"
        SELECT id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
               objective, method, results, conclusions, experimenter,
               batch_number, scale, scale_unit, started_at, completed_at,
               created_by, created_at, updated_at
        FROM rs.experiments WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(experiment)) => ApiResponse::success(experiment, "获取试验成功"),
        Ok(None) => ApiResponse::not_found("试验不存在"),
        Err(e) => {
            tracing::error!("获取试验失败: {}", e);
            ApiResponse::server_error("获取试验失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["rd:write"])),
    path = "/experiments/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn update_experiment(
    State(state): State<super::ApiState>,
    Path(id): Path<Uuid>,
    Extension(_claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateExperimentRequest>,
) -> ApiResponse<Experiment> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let existing = sqlx::query_as::<_, Experiment>(
        "SELECT id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status, objective, method, results, conclusions, experimenter, batch_number, scale, scale_unit, started_at, completed_at, created_by, created_at, updated_at FROM rs.experiments WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(e)) => e,
        Ok(None) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            return ApiResponse::not_found("试验不存在");
        }

        Err(e) => return ApiResponse::from(TopemsError::internal("查询试验失败", e)),
    };

    let request_data = serde_json::to_value(&req).ok();

    let name = req.name.unwrap_or(existing.name);
    let code = req.code.unwrap_or(existing.code);
    let project_id = req.project_id.or(existing.project_id);
    let formula_id = req.formula_id.or(existing.formula_id);
    let experiment_type = req.experiment_type.unwrap_or(existing.experiment_type);
    let phase = req.phase.unwrap_or(existing.phase);
    let objective = req.objective.unwrap_or(existing.objective);
    let method = req.method.unwrap_or(existing.method);
    let experimenter = req.experimenter.or(existing.experimenter);
    let current = match ExperimentStatus::from_db_str(&existing.status) {
        Some(status) => status,
        None => match ExperimentStatus::normalize(&existing.status) {
            Some(status) => status,
            None => return ApiResponse::server_error("试验状态未标准化，拒绝写入"),
        },
    };
    let status = match req.status.as_deref() {
        None => current,
        Some(raw) => match ExperimentStatus::normalize(raw) {
            Some(target) if current.can_transition_to(target) => target,
            Some(_) => {
                return ApiResponse::bad_request(&format!(
                    "非法试验状态流转: {} -> {raw}",
                    current.as_db_str()
                ))
            }
            None => {
                return ApiResponse::bad_request(
                    "status 仅支持 planned / in_progress / completed / paused / failed",
                )
            }
        },
    };
    let results = req
        .results
        .or(existing.results)
        .unwrap_or(serde_json::json!({}));
    let conclusions = req.conclusions.or(existing.conclusions);
    let completed_at = req.completed_at.or(existing.completed_at);
    let batch_number = req.batch_number.or(existing.batch_number);
    let scale = req.scale.or(existing.scale);
    let scale_unit = req.scale_unit.or(existing.scale_unit);
    let now = Utc::now();

    let result = sqlx::query_as::<_, Experiment>(
        r#"
        UPDATE rs.experiments SET
            name = $2, code = $3, project_id = $4, formula_id = $5,
            experiment_type = $6, phase = $7, objective = $8, method = $9,
            experimenter = $10, status = $11, results = $12, conclusions = $13,
            completed_at = $14, batch_number = $15, scale = $16, scale_unit = $17,
            updated_at = $18
        WHERE id = $1
        RETURNING id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
                  objective, method, results, conclusions, experimenter,
                  batch_number, scale, scale_unit, started_at, completed_at,
                  created_by, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(&name)
    .bind(&code)
    .bind(project_id)
    .bind(formula_id)
    .bind(&experiment_type)
    .bind(&phase)
    .bind(&objective)
    .bind(&method)
    .bind(&experimenter)
    .bind(status.as_db_str())
    .bind(&results)
    .bind(&conclusions)
    .bind(completed_at)
    .bind(batch_number)
    .bind(scale)
    .bind(scale_unit)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(experiment) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(experiment.clone(), "试验更新成功"),
                "success".to_string(),
                None,
            )
        }
        Err(e) => {
            tracing::error!("更新试验失败: {}", e);
            (
                ApiResponse::server_error("试验更新失败"),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(experiment) = &result {
        serde_json::to_value(experiment).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "update".to_string(),
        "experiment".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str,
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["rd:write"])),
    path = "/experiments/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn delete_experiment(
    State(state): State<super::ApiState>,
    Path(id): Path<Uuid>,
    Extension(_claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let result = sqlx::query("UPDATE rs.experiments SET deleted_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut **txn)
        .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success("".to_string(), "试验删除成功"),
            "success".to_string(),
            None,
        ),
        Ok(_) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::not_found("试验不存在"),
                "error".to_string(),
                Some("试验不存在".to_string()),
            )
        }
        Err(e) => {
            tracing::error!("删除试验失败: {}", e);
            (
                ApiResponse::server_error("试验删除失败"),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "delete".to_string(),
        "experiment".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str,
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/experiments/{id}/records",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn get_experiment_records(
    State(_state): State<super::ApiState>,
    Path(id): Path<Uuid>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let result = sqlx::query_as::<_, (Option<serde_json::Value>,)>(
        r#"
        SELECT json_agg(
            json_build_object(
                'id', er.id,
                'experiment_id', er.experiment_id,
                'record_type', er.record_type,
                'content', er.content,
                'attachments', er.attachments,
                'recorded_by', er.recorded_by,
                'recorded_at', er.recorded_at
            )
            ORDER BY er.recorded_at ASC
        ) as records
        FROM rs.experiment_records er
        JOIN rs.experiments e ON er.experiment_id = e.id
        WHERE er.experiment_id = $1
          AND e.deleted_at IS NULL
        "#,
    )
    .bind(id)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok((records,)) => {
            let records = records.unwrap_or(serde_json::json!([]));
            ApiResponse::success(
                records.as_array().unwrap_or(&vec![]).clone(),
                "获取试验记录成功",
            )
        }
        Err(e) => {
            tracing::error!("获取试验记录失败: {}", e);
            ApiResponse::server_error("获取试验记录失败")
        }
    }
}

/// 真缺口补实现：按项目 ID 查询试验列表（前端 experiment.ts listExperimentsByProject）。
/// 复用 rs.experiments 现有列，返回扁平数组，与 `ApiResponse<Experiment[]>` 契约一致。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/api/rd/experiments/project/{project_id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn list_experiments_by_project(
    State(_state): State<super::ApiState>,
    Path(project_id): Path<Uuid>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<Experiment>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let result = sqlx::query_as::<_, Experiment>(
        r#"
        SELECT id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
               objective, method, results, conclusions, experimenter,
               batch_number, scale, scale_unit, started_at, completed_at,
               created_by, created_at, updated_at
        FROM rs.experiments
        WHERE deleted_at IS NULL AND project_id = $1
        ORDER BY created_at DESC
        "#,
    )
    .bind(project_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(experiments) => ApiResponse::success(experiments, "按项目获取试验成功"),
        Err(e) => {
            tracing::error!("按项目获取试验失败: {}", e);
            ApiResponse::server_error("按项目获取试验失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/experiments/{id}/records",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn create_experiment_record(
    State(_state): State<super::ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateRecordRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let record_id = Uuid::new_v4();
    let now = Utc::now();

    let result = sqlx::query(
        r#"
        INSERT INTO rs.experiment_records (
            id, experiment_id, record_type, content, attachments, recorded_by, recorded_at
        ) VALUES ($1, $2, $3, $4, $5, $6::uuid, $7)
        "#,
    )
    .bind(record_id)
    .bind(id)
    .bind(&req.record_type)
    .bind(&req.content)
    .bind(serde_json::to_value(req.attachments).unwrap_or(serde_json::json!([])))
    .bind(&req.recorded_by)
    .bind(now)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(_) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({
                    "id": record_id,
                    "recorded_at": now
                }),
                "试验记录创建成功",
            )
        }
        Err(e) => {
            tracing::error!("创建试验记录失败: {}", e);
            ApiResponse::server_error("创建试验记录失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/experiments/phase/lab",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn list_lab_experiments(
    State(_state): State<super::ApiState>,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<ListParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let page = params.page_or_default();
    let page_size = params.page_size_or_default();
    let offset = params.offset();
    let status_filter = match normalized_status_filter(&params.status) {
        Ok(value) => value,
        Err(message) => return ApiResponse::bad_request(message),
    };

    let result = sqlx::query_as::<_, Experiment>(
        r#"
        SELECT id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
               objective, method, results, conclusions, experimenter,
               batch_number, scale, scale_unit, started_at, completed_at,
               created_by, created_at, updated_at
        FROM rs.experiments
          WHERE deleted_at IS NULL
          AND phase = 'lab'
          AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(&params.search)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(experiments) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM rs.experiments
                WHERE deleted_at IS NULL
                  AND phase = 'lab'
                  AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                "#,
            )
            .bind(&params.search)
            .bind(status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "experiments": experiments,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取小试试验列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取小试试验列表失败: {}", e);
            ApiResponse::server_error("获取小试试验列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/experiments/phase/pilot",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn list_pilot_experiments(
    State(_state): State<super::ApiState>,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<ListParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let page = params.page_or_default();
    let page_size = params.page_size_or_default();
    let offset = params.offset();
    let status_filter = match normalized_status_filter(&params.status) {
        Ok(value) => value,
        Err(message) => return ApiResponse::bad_request(message),
    };

    let result = sqlx::query_as::<_, Experiment>(
        r#"
        SELECT id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
               objective, method, results, conclusions, experimenter,
               batch_number, scale, scale_unit, started_at, completed_at,
               created_by, created_at, updated_at
        FROM rs.experiments
          WHERE deleted_at IS NULL
          AND phase = 'pilot'
          AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(&params.search)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(experiments) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM rs.experiments
                WHERE deleted_at IS NULL
                  AND phase = 'pilot'
                  AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                "#,
            )
            .bind(&params.search)
            .bind(status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "experiments": experiments,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取中试试验列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取中试试验列表失败: {}", e);
            ApiResponse::server_error("获取中试试验列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/experiments/phase/scaleup",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn list_scaleup_experiments(
    State(_state): State<super::ApiState>,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<ListParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let page = params.page_or_default();
    let page_size = params.page_size_or_default();
    let offset = params.offset();
    let status_filter = match normalized_status_filter(&params.status) {
        Ok(value) => value,
        Err(message) => return ApiResponse::bad_request(message),
    };

    let result = sqlx::query_as::<_, Experiment>(
        r#"
        SELECT id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
               objective, method, results, conclusions, experimenter,
               batch_number, scale, scale_unit, started_at, completed_at,
               created_by, created_at, updated_at
        FROM rs.experiments
          WHERE deleted_at IS NULL
          AND phase = 'scaleup'
          AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(&params.search)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(experiments) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM rs.experiments
                WHERE deleted_at IS NULL
                  AND phase = 'scaleup'
                  AND ($1::text IS NULL OR name ILIKE $1 OR code ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                "#,
            )
            .bind(&params.search)
            .bind(status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "experiments": experiments,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取放大试验列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取放大试验列表失败: {}", e);
            ApiResponse::server_error("获取放大试验列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/experiments/{id}/advance-phase",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn advance_phase(
    State(_state): State<super::ApiState>,
    Path(id): Path<Uuid>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AdvancePhaseRequest>,
) -> ApiResponse<Experiment> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let existing = sqlx::query_as::<_, Experiment>(
        "SELECT id, tenant_id, phase, status FROM rs.experiments WHERE deleted_at IS NULL AND id = $1",
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(e)) => e,
        Ok(None) => return ApiResponse::not_found("试验不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询试验失败", e)),
    };

    let current_phase = match ExperimentPhase::normalize(&existing.phase) {
        Some(phase) => phase,
        None => return ApiResponse::server_error("试验阶段未标准化，拒绝推进"),
    };
    let new_phase = match current_phase.next() {
        Some(phase) => phase,
        None => return ApiResponse::bad_request("已是最终试验阶段，无法继续推进"),
    };
    let current = match ExperimentStatus::from_db_str(&existing.status) {
        Some(status) => status,
        None => match ExperimentStatus::normalize(&existing.status) {
            Some(status) => status,
            None => return ApiResponse::server_error("试验状态未标准化，拒绝推进"),
        },
    };
    let target = match req.new_status.as_deref() {
        None => ExperimentStatus::InProgress,
        Some(raw) => match ExperimentStatus::normalize(raw) {
            Some(status) => status,
            None => {
                return ApiResponse::bad_request(
                    "new_status 仅支持 planned / in_progress / completed / paused / failed",
                )
            }
        },
    };
    if !current.can_transition_to(target) {
        return ApiResponse::bad_request(&format!(
            "非法试验状态流转: {} -> {}",
            current.as_db_str(),
            target.as_db_str()
        ));
    }

    let result = sqlx::query_as::<_, Experiment>(
        r#"
        UPDATE rs.experiments SET
            phase = $2, status = $3, updated_at = $4
        WHERE id = $1
        RETURNING id, tenant_id, name, code, project_id, formula_id, experiment_type, phase, status,
                  objective, method, results, conclusions, experimenter,
                  batch_number, scale, scale_unit, started_at, completed_at,
                  created_by, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(new_phase.as_db_str())
    .bind(target.as_db_str())
    .bind(Utc::now())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(experiment) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(experiment, "试验阶段推进成功")
        }
        Err(e) => {
            tracing::error!("推进试验阶段失败: {}", e);
            ApiResponse::server_error("推进试验阶段失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/batch-trace/{batch_number}",
    params(
("batch_number" = String, Path, description = "batch_number")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "experiment"
)]
pub async fn trace_batch(
    State(_state): State<super::ApiState>,
    Path(batch_number): Path<String>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let result = sqlx::query_as::<_, (Option<serde_json::Value>,)>(
        r#"
        SELECT json_agg(
            json_build_object(
                'id', e.id,
                'batch_number', e.batch_number,
                'experiment_id', e.id,
                'experiment_name', e.name,
                'phase', e.phase,
                'formula_id', f.id,
                'formula_name', f.name,
                'status', e.status,
                'started_at', e.started_at,
                'completed_at', e.completed_at
            ) ORDER BY e.started_at ASC
        ) as trace_items
        FROM rs.experiments e
        LEFT JOIN rs.formulas f ON e.formula_id = f.id
        WHERE e.batch_number = $1
          AND e.deleted_at IS NULL
        "#,
    )
    .bind(batch_number)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok((trace_items,)) => {
            let trace_items = trace_items.unwrap_or(serde_json::json!([]));
            ApiResponse::success(
                trace_items.as_array().unwrap_or(&vec![]).clone(),
                "批次追溯成功",
            )
        }
        Err(e) => {
            tracing::error!("批次追溯失败: {}", e);
            ApiResponse::server_error("批次追溯失败")
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateRecordRequest {
    pub record_type: String,
    pub content: String,
    pub attachments: Vec<String>,
    pub recorded_by: String,
}

#[derive(Debug, Deserialize)]
pub struct AdvancePhaseRequest {
    pub new_status: Option<String>,
}
