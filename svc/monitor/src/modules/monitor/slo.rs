//! SLO/SLA 看板处理器
//!
//! 提供服务等级目标(SLO)与等级协议(SLA)的管理、监控与错误预算评估。
//! Phase 4 可观测性增强：SLO 看板。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

// ==================== 类型定义 ====================

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Slo {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub service_name: String,
    pub slo_type: String, // availability, latency, throughput, error_rate
    pub target: f64,
    pub window: String, // 30d, 7d, 24h
    pub current_value: f64,
    pub compliance_rate: f64,
    pub error_budget_total: f64,
    pub error_budget_consumed: f64,
    pub error_budget_remaining: f64,
    pub burn_rate: f64,
    pub status: String, // healthy, warning, critical
    pub owner: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct SloRequest {
    pub name: String,
    pub description: Option<String>,
    pub service_name: String,
    pub slo_type: String,
    pub target: f64,
    pub window: String,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SloViolation {
    pub id: Uuid,
    pub slo_id: Uuid,
    pub slo_name: String,
    pub service_name: String,
    pub violation_type: String, // budget_exhausted, target_breach, fast_burn
    pub severity: String,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub duration_minutes: i64,
    pub current_value: f64,
    pub target_value: f64,
    pub description: String,
    pub resolved: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SloBudget {
    pub slo_id: Uuid,
    pub slo_name: String,
    pub service_name: String,
    pub window: String,
    pub total_budget: f64,
    pub consumed: f64,
    pub remaining: f64,
    pub remaining_percent: f64,
    pub burn_rate_1h: f64,
    pub burn_rate_6h: f64,
    pub burn_rate_24h: f64,
    pub projected_exhaustion: Option<DateTime<Utc>>,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SloSummary {
    pub total_slos: i64,
    pub healthy_count: i64,
    pub warning_count: i64,
    pub critical_count: i64,
    pub avg_compliance: f64,
    pub slos: Vec<Slo>,
    pub recent_violations: Vec<SloViolation>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SloTrendPoint {
    pub timestamp: DateTime<Utc>,
    pub compliance_rate: f64,
    pub error_budget_remaining: f64,
    pub current_value: f64,
    pub target_value: f64,
}

#[derive(Debug, Deserialize)]
pub struct SloQuery {
    pub service_name: Option<String>,
    pub slo_type: Option<String>,
    pub status: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SloTrendQuery {
    pub slo_id: Uuid,
    pub period: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SloViolationQuery {
    pub slo_id: Option<Uuid>,
    pub service_name: Option<String>,
    pub resolved: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ==================== 辅助函数 ====================

fn compute_status(compliance: f64, burn_rate: f64) -> String {
    if compliance >= 99.0 && burn_rate < 1.0 {
        "healthy".to_string()
    } else if compliance >= 95.0 && burn_rate < 3.0 {
        "warning".to_string()
    } else {
        "critical".to_string()
    }
}

// ==================== 纯函数（无副作用，便于单元测试） ====================

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 根据 SLO 目标与请求总数/错误数计算错误预算。
/// 返回 (budget_remaining, budget_consumed_pct)。
/// - slo_target: SLO 目标百分比，如 99.9 表示 99.9%
/// - total_requests: 窗口内总请求数
/// - error_count: 窗口内错误请求数
pub fn calculate_error_budget(
    slo_target: f64,
    total_requests: u64,
    error_count: u64,
) -> (f64, f64) {
    if total_requests == 0 {
        return (0.0, 0.0);
    }
    let allowed_error_rate = (100.0 - slo_target).max(0.0) / 100.0;
    let budget_total = total_requests as f64 * allowed_error_rate;
    let consumed = error_count as f64;
    let remaining = (budget_total - consumed).max(0.0);
    let consumed_pct = if budget_total > 0.0 {
        (consumed / budget_total) * 100.0
    } else {
        0.0
    };
    (remaining, consumed_pct)
}

/// 计算错误预算燃烧率。
/// burn_rate = current_error_rate / allowed_error_rate
/// - current_error_rate: 当前错误率（百分比，如 0.5 表示 0.5%）
/// - slo_target: SLO 目标百分比，如 99.9
pub fn calculate_burn_rate(current_error_rate: f64, slo_target: f64) -> f64 {
    let allowed = 100.0 - slo_target;
    if allowed <= 0.0 {
        return 0.0;
    }
    current_error_rate / allowed
}

/// 根据合规率与燃烧率判定 SLO 状态。
pub fn slo_status_from_compliance(compliance: f64, burn_rate: f64) -> &'static str {
    if compliance >= 99.0 && burn_rate < 1.0 {
        "healthy"
    } else if compliance >= 95.0 && burn_rate < 3.0 {
        "warning"
    } else {
        "critical"
    }
}

/// 计算错误预算剩余百分比。
pub fn budget_remaining_percent(remaining: f64, total: f64) -> f64 {
    if total <= 0.0 {
        0.0
    } else {
        (remaining / total) * 100.0
    }
}

// ==================== 路由处理器 ====================

const SLO_COLUMNS: &str = "id, tenant_id, name, description, service_name, slo_type, target, \
     time_window, current_value, compliance_rate, error_budget_total, error_budget_consumed, \
     error_budget_remaining, burn_rate, burn_rate_1h, burn_rate_6h, burn_rate_24h, status, owner, \
     created_at, updated_at";

const VIOLATION_COLUMNS: &str = "id, slo_id, slo_name, service_name, violation_type, severity, \
     start_time, end_time, duration_minutes, current_value, target_value, description, resolved";

fn empty_scope_error() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::internal(
        "数据库事务上下文缺失：请求事务未注入",
        sqlx::Error::Protocol("RLS 事务缺失".into()),
    ))
}

fn slo_not_found() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::ResourceNotFound("SLO 不存在".to_string()))
}

fn violation_not_found() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::ResourceNotFound(
        "SLO 违规记录不存在".to_string(),
    ))
}

fn row_to_slo(row: &sqlx::postgres::PgRow) -> Option<Slo> {
    use sqlx::Row;
    Some(Slo {
        id: row.try_get("id").ok()?,
        tenant_id: row.try_get("tenant_id").ok()?,
        name: row.try_get("name").ok()?,
        description: row.try_get("description").ok()?,
        service_name: row.try_get("service_name").ok()?,
        slo_type: row.try_get("slo_type").ok()?,
        target: row.try_get("target").ok()?,
        window: row.try_get("time_window").ok()?,
        current_value: row.try_get("current_value").ok()?,
        compliance_rate: row.try_get("compliance_rate").ok()?,
        error_budget_total: row.try_get("error_budget_total").ok()?,
        error_budget_consumed: row.try_get("error_budget_consumed").ok()?,
        error_budget_remaining: row.try_get("error_budget_remaining").ok()?,
        burn_rate: row.try_get("burn_rate").ok()?,
        status: row.try_get("status").ok()?,
        owner: row.try_get("owner").ok()?,
        created_at: row.try_get("created_at").ok()?,
        updated_at: row.try_get("updated_at").ok()?,
    })
}

fn row_to_violation(row: &sqlx::postgres::PgRow) -> Option<SloViolation> {
    use sqlx::Row;
    Some(SloViolation {
        id: row.try_get("id").ok()?,
        slo_id: row.try_get("slo_id").ok()?,
        slo_name: row.try_get("slo_name").ok()?,
        service_name: row.try_get("service_name").ok()?,
        violation_type: row.try_get("violation_type").ok()?,
        severity: row.try_get("severity").ok()?,
        start_time: row.try_get("start_time").ok()?,
        end_time: row.try_get("end_time").ok()?,
        duration_minutes: row.try_get("duration_minutes").ok()?,
        current_value: row.try_get("current_value").ok()?,
        target_value: row.try_get("target_value").ok()?,
        description: row.try_get("description").ok()?,
        resolved: row.try_get("resolved").ok()?,
    })
}

fn slo_burn_rate_columns(row: &sqlx::postgres::PgRow) -> (f64, f64, f64) {
    use sqlx::Row;
    (
        row.try_get("burn_rate_1h").unwrap_or(0.0),
        row.try_get("burn_rate_6h").unwrap_or(0.0),
        row.try_get("burn_rate_24h").unwrap_or(0.0),
    )
}

async fn fetch_slos(
    state: &AppState,
    claims: &Claims,
    txn_arc: &RlsTxnCell,
) -> Result<Vec<sqlx::postgres::PgRow>, ApiResponse<serde_json::Value>> {
    let tenant_id = get_tenant_id_from_claims(claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return Err(empty_scope_error());
    };
    let mut scope = state
        .db
        .scope_with(txn)
        .await
        .map_err(|e| ApiResponse::from(TopemsError::internal("查询 SLO 失败", e)))?;

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SLO_COLUMNS} FROM monitor.slos
         WHERE tenant_id = $1 AND deleted_at IS NULL
         ORDER BY created_at DESC"
    )))
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return Err(ApiResponse::from(TopemsError::internal("查询 SLO 失败", e)));
    }
    fetched.map_err(|e| ApiResponse::from(TopemsError::internal("查询 SLO 失败", e)))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:slo:read"])),
    path = "/api/monitor/slos",
    tag = "slo",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_slos(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<SloQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询 SLO 失败", e)),
    };

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SLO_COLUMNS} FROM monitor.slos
         WHERE tenant_id = $1 AND deleted_at IS NULL
           AND ($2::text IS NULL OR ($2 <> 'all' AND service_name = $2))
           AND ($3::text IS NULL OR ($3 <> 'all' AND slo_type = $3))
           AND ($4::text IS NULL OR ($4 <> 'all' AND status = $4))
           AND ($5::text IS NULL OR $5 = ''
                OR lower(name) LIKE '%' || lower($5) || '%'
                OR lower(service_name) LIKE '%' || lower($5) || '%')
         ORDER BY created_at DESC"
    )))
    .bind(tenant_id)
    .bind(query.service_name.as_deref())
    .bind(query.slo_type.as_deref())
    .bind(query.status.as_deref())
    .bind(query.keyword.as_deref())
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询 SLO 失败", e));
    }

    match fetched {
        Ok(rows) => {
            let slos: Vec<Slo> = rows.iter().filter_map(row_to_slo).collect();
            let total = i64::try_from(slos.len()).unwrap_or(i64::MAX);
            ApiResponse::success(
                serde_json::json!({ "items": slos, "total": total }),
                "获取 SLO 列表成功",
            )
        }
        Err(e) => {
            tracing::error!("查询 SLO 失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询 SLO 失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:slo:read"])),
    path = "/api/monitor/slos/{id}",
    tag = "slo",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_slo(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询 SLO 失败", e)),
    };

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SLO_COLUMNS} FROM monitor.slos
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    )))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询 SLO 失败", e));
    }

    match fetched {
        Ok(Some(row)) => match row_to_slo(&row) {
            Some(slo) => ApiResponse::success(serde_json::json!(slo), "获取 SLO 详情成功"),
            None => ApiResponse::from(TopemsError::internal(
                "查询 SLO 失败",
                sqlx::Error::Protocol("SLO 行字段解析失败".into()),
            )),
        },
        Ok(None) => slo_not_found(),
        Err(e) => {
            tracing::error!("查询 SLO 失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询 SLO 失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:slo:create"])),
    path = "/api/monitor/slos",
    request_body = SloRequest,
    tag = "slo",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_slo(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<SloRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    let service_name = req.service_name.trim().to_string();
    let slo_type = req.slo_type.trim().to_string();
    if name.is_empty() || service_name.is_empty() || slo_type.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "SLO 名称、服务名、类型均不能为空".to_string(),
        ));
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建 SLO 失败", e)),
    };

    let inserted = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO monitor.slos
           (tenant_id, name, description, service_name, slo_type, target, time_window, owner)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING {SLO_COLUMNS}"
    )))
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&service_name)
    .bind(&slo_type)
    .bind(req.target)
    .bind(req.window.trim())
    .bind(&req.owner)
    .fetch_one(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("创建 SLO 失败", e));
    }

    match inserted {
        Ok(row) => match row_to_slo(&row) {
            Some(slo) => ApiResponse::success(serde_json::json!(slo), "SLO 创建成功"),
            None => ApiResponse::from(TopemsError::internal(
                "创建 SLO 失败",
                sqlx::Error::Protocol("SLO 行字段解析失败".into()),
            )),
        },
        Err(e) => {
            tracing::error!("创建 SLO 失败: {}", e);
            ApiResponse::from(TopemsError::internal("创建 SLO 失败", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:slo:update"])),
    path = "/api/monitor/slos/{id}",
    request_body = SloRequest,
    tag = "slo",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_slo(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(req): Json<SloRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    let service_name = req.service_name.trim().to_string();
    let slo_type = req.slo_type.trim().to_string();
    if name.is_empty() || service_name.is_empty() || slo_type.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "SLO 名称、服务名、类型均不能为空".to_string(),
        ));
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新 SLO 失败", e)),
    };

    let updated = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE monitor.slos SET
           name = $3, description = $4, service_name = $5, slo_type = $6,
           target = $7, time_window = $8, owner = $9, updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
         RETURNING {SLO_COLUMNS}"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(&name)
    .bind(&req.description)
    .bind(&service_name)
    .bind(&slo_type)
    .bind(req.target)
    .bind(req.window.trim())
    .bind(&req.owner)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("更新 SLO 失败", e));
    }

    match updated {
        Ok(Some(row)) => match row_to_slo(&row) {
            Some(slo) => ApiResponse::success(serde_json::json!(slo), "SLO 更新成功"),
            None => ApiResponse::from(TopemsError::internal(
                "更新 SLO 失败",
                sqlx::Error::Protocol("SLO 行字段解析失败".into()),
            )),
        },
        Ok(None) => slo_not_found(),
        Err(e) => {
            tracing::error!("更新 SLO 失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新 SLO 失败", e))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:slo:delete"])),
    path = "/api/monitor/slos/{id}",
    tag = "slo",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_slo(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("删除 SLO 失败", e)),
    };

    let deleted = sqlx::query(
        "UPDATE monitor.slos SET deleted_at = now(), updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("删除 SLO 失败", e));
    }

    match deleted {
        Ok(Some(_)) => {
            ApiResponse::success(serde_json::json!({ "id": id.to_string() }), "SLO 删除成功")
        }
        Ok(None) => slo_not_found(),
        Err(e) => {
            tracing::error!("删除 SLO 失败: {}", e);
            ApiResponse::from(TopemsError::internal("删除 SLO 失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:slo:read"])),
    path = "/api/monitor/slos/summary",
    tag = "slo",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_slo_summary(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    let rows = match fetch_slos(&state, &claims, &txn_arc).await {
        Ok(rows) => rows,
        Err(resp) => return resp,
    };
    let slos: Vec<Slo> = rows.iter().filter_map(row_to_slo).collect();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询 SLO 摘要失败", e)),
    };

    let fetched_violations = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {VIOLATION_COLUMNS} FROM monitor.slo_violations
         WHERE tenant_id = $1 AND deleted_at IS NULL
         ORDER BY start_time DESC LIMIT 10"
    )))
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询 SLO 摘要失败", e));
    }

    let recent_violations: Vec<SloViolation> = match fetched_violations {
        Ok(rows) => rows.iter().filter_map(row_to_violation).collect(),
        Err(e) => {
            tracing::error!("查询 SLO 违规记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询 SLO 摘要失败", e));
        }
    };

    let mut healthy = 0i64;
    let mut warning = 0i64;
    let mut critical = 0i64;
    let mut compliance_sum = 0.0;
    for s in &slos {
        compliance_sum += s.compliance_rate;
        match s.status.as_str() {
            "healthy" => healthy += 1,
            "warning" => warning += 1,
            "critical" => critical += 1,
            _ => {}
        }
    }
    let avg_compliance = if slos.is_empty() {
        0.0
    } else {
        compliance_sum / f64::from(u32::try_from(slos.len()).unwrap_or(u32::MAX))
    };

    let summary = SloSummary {
        total_slos: i64::try_from(slos.len()).unwrap_or(i64::MAX),
        healthy_count: healthy,
        warning_count: warning,
        critical_count: critical,
        avg_compliance,
        slos,
        recent_violations,
    };

    ApiResponse::success(serde_json::json!(summary), "获取 SLO 摘要成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:slo:read"])),
    path = "/api/monitor/slos/budget",
    tag = "slo",
    responses(
        (status = 200, description = "OK"),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub async fn get_slo_budget(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let rows = match fetch_slos(&state, &claims, &txn_arc).await {
        Ok(rows) => rows,
        Err(resp) => return resp,
    };

    let now = Utc::now();
    let budgets: Vec<SloBudget> = rows
        .iter()
        .filter_map(|row| {
            let slo = row_to_slo(row)?;
            let (burn_1h, burn_6h, burn_24h) = slo_burn_rate_columns(row);
            let remaining_percent =
                budget_remaining_percent(slo.error_budget_remaining, slo.error_budget_total);
            let projected_exhaustion = if burn_24h > 0.0 && slo.error_budget_remaining > 0.0 {
                let hours = slo.error_budget_remaining / burn_24h;
                Some(now + chrono::Duration::minutes((hours * 60.0) as i64))
            } else {
                None
            };
            Some(SloBudget {
                slo_id: slo.id,
                slo_name: slo.name,
                service_name: slo.service_name,
                window: slo.window,
                total_budget: slo.error_budget_total,
                consumed: slo.error_budget_consumed,
                remaining: slo.error_budget_remaining,
                remaining_percent,
                burn_rate_1h: burn_1h,
                burn_rate_6h: burn_6h,
                burn_rate_24h: burn_24h,
                projected_exhaustion,
                status: slo.status,
            })
        })
        .collect();

    ApiResponse::success(serde_json::json!(budgets), "获取 SLO 错误预算成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:slo:read"])),
    path = "/api/monitor/slos/trend",
    tag = "slo",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_slo_trend(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<SloTrendQuery>,
) -> ApiResponse<Vec<SloTrendPoint>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let period = query.period.unwrap_or_else(|| "7d".to_string());
    let hours: i32 = match period.as_str() {
        "1h" => 1,
        "6h" => 6,
        "24h" => 24,
        "7d" => 168,
        "30d" => 720,
        _ => 168,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::internal(
            "数据库事务上下文缺失：请求事务未注入",
            sqlx::Error::Protocol("RLS 事务缺失".into()),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询 SLO 趋势失败", e)),
    };

    let fetched = sqlx::query(
        "SELECT compliance_rate, error_budget_remaining, current_value, target_value, recorded_at
         FROM monitor.slo_points
         WHERE tenant_id = $1 AND slo_id = $2
           AND recorded_at >= now() - make_interval(hours => $3)
         ORDER BY recorded_at ASC",
    )
    .bind(tenant_id)
    .bind(query.slo_id)
    .bind(hours)
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询 SLO 趋势失败", e));
    }

    match fetched {
        Ok(rows) => {
            use sqlx::Row;
            let points: Vec<SloTrendPoint> = rows
                .iter()
                .filter_map(|row| {
                    Some(SloTrendPoint {
                        timestamp: row.try_get("recorded_at").ok()?,
                        compliance_rate: row.try_get("compliance_rate").ok()?,
                        error_budget_remaining: row.try_get("error_budget_remaining").ok()?,
                        current_value: row.try_get("current_value").ok()?,
                        target_value: row.try_get("target_value").ok()?,
                    })
                })
                .collect();
            ApiResponse::success(points, "获取 SLO 趋势成功")
        }
        Err(e) => {
            tracing::error!("查询 SLO 趋势失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询 SLO 趋势失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:slo:read"])),
    path = "/api/monitor/slos/violations",
    tag = "slo",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_slo_violations(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<SloViolationQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询 SLO 违规记录失败", e)),
    };

    let filter_sql = "tenant_id = $1 AND deleted_at IS NULL
           AND ($2::uuid IS NULL OR slo_id = $2)
           AND ($3::text IS NULL OR service_name = $3)
           AND ($4::bool IS NULL OR resolved = $4)";

    let total_rows = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM monitor.slo_violations WHERE {filter_sql}"
    )))
    .bind(tenant_id)
    .bind(query.slo_id)
    .bind(query.service_name.as_deref())
    .bind(query.resolved)
    .fetch_one(&mut scope)
    .await;

    let total = match total_rows {
        Ok(total) => total,
        Err(e) => {
            let _ = scope.commit().await;
            tracing::error!("查询 SLO 违规记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询 SLO 违规记录失败", e));
        }
    };

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {VIOLATION_COLUMNS} FROM monitor.slo_violations
         WHERE {filter_sql}
         ORDER BY start_time DESC LIMIT $5 OFFSET $6"
    )))
    .bind(tenant_id)
    .bind(query.slo_id)
    .bind(query.service_name.as_deref())
    .bind(query.resolved)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询 SLO 违规记录失败", e));
    }

    match fetched {
        Ok(rows) => {
            let items: Vec<SloViolation> = rows.iter().filter_map(row_to_violation).collect();
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "获取 SLO 违规记录成功",
            )
        }
        Err(e) => {
            tracing::error!("查询 SLO 违规记录失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询 SLO 违规记录失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:slo:update"])),
    path = "/api/monitor/slos/violations/{id}/resolve",
    tag = "slo",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn resolve_slo_violation(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("处理 SLO 违规失败", e)),
    };

    let fetched = sqlx::query(
        "UPDATE monitor.slo_violations
         SET resolved = TRUE, resolved_at = now(), resolved_by = $3, updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND resolved = FALSE
         RETURNING id, resolved_at",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&claims.username)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("处理 SLO 违规失败", e));
    }

    match fetched {
        Ok(Some(row)) => {
            use sqlx::Row;
            let resolved_at: chrono::DateTime<Utc> =
                row.try_get("resolved_at").unwrap_or_else(|_| Utc::now());
            ApiResponse::success(
                serde_json::json!({
                    "id": id.to_string(),
                    "resolved": true,
                    "resolved_at": resolved_at.to_rfc3339(),
                }),
                "SLO 违规已处理",
            )
        }
        Ok(None) => violation_not_found(),
        Err(e) => {
            tracing::error!("处理 SLO 违规失败: {}", e);
            ApiResponse::from(TopemsError::internal("处理 SLO 违规失败", e))
        }
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/slos", get(list_slos).post(create_slo))
        .route("/slos/summary", get(get_slo_summary))
        .route("/slos/budget", get(get_slo_budget))
        .route("/slos/trend", get(get_slo_trend))
        .route("/slos/violations", get(list_slo_violations))
        .route("/slos/violations/{id}/resolve", post(resolve_slo_violation))
        .route(
            "/slos/{id}",
            get(get_slo).put(update_slo).delete(delete_slo),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- calculate_error_budget ----

    #[test]
    fn test_calculate_error_budget_normal() {
        // SLO 99.9%, 10000 请求, 允许错误 = 10000 * 0.001 = 10
        // 实际错误 5 => remaining=5, consumed_pct=50%
        let (remaining, pct) = calculate_error_budget(99.9, 10000, 5);
        assert!((remaining - 5.0).abs() < 0.001);
        assert!((pct - 50.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_error_budget_zero_requests() {
        let (remaining, pct) = calculate_error_budget(99.9, 0, 0);
        assert_eq!(remaining, 0.0);
        assert_eq!(pct, 0.0);
    }

    #[test]
    fn test_calculate_error_budget_no_errors() {
        let (remaining, pct) = calculate_error_budget(99.9, 10000, 0);
        assert!((remaining - 10.0).abs() < 0.001);
        assert!((pct - 0.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_error_budget_budget_exhausted() {
        // 10 errors exactly consumes all budget
        let (remaining, pct) = calculate_error_budget(99.9, 10000, 10);
        assert!((remaining - 0.0).abs() < 0.001);
        assert!((pct - 100.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_error_budget_over_consumed() {
        // 20 errors > 10 budget => remaining clamped to 0, pct=200%
        let (remaining, pct) = calculate_error_budget(99.9, 10000, 20);
        assert_eq!(remaining, 0.0);
        assert!((pct - 200.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_error_budget_100_percent_slo() {
        // SLO 100% => allowed_error_rate = 0 => budget_total = 0
        let (remaining, pct) = calculate_error_budget(100.0, 1000, 1);
        assert_eq!(remaining, 0.0);
        assert_eq!(pct, 0.0);
    }

    #[test]
    fn test_calculate_error_budget_low_target() {
        // SLO 90%, 1000 请求, 允许错误 = 100
        let (remaining, pct) = calculate_error_budget(90.0, 1000, 25);
        assert!((remaining - 75.0).abs() < 0.001);
        assert!((pct - 25.0).abs() < 0.001);
    }

    // ---- calculate_burn_rate ----

    #[test]
    fn test_calculate_burn_rate_normal() {
        // error_rate=0.5%, target=99.9% => allowed=0.1% => burn=5.0
        let burn = calculate_burn_rate(0.5, 99.9);
        assert!((burn - 5.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_burn_rate_zero_error() {
        let burn = calculate_burn_rate(0.0, 99.9);
        assert_eq!(burn, 0.0);
    }

    #[test]
    fn test_calculate_burn_rate_within_budget() {
        // error_rate=0.05%, target=99.9% => allowed=0.1% => burn=0.5
        let burn = calculate_burn_rate(0.05, 99.9);
        assert!((burn - 0.5).abs() < 0.001);
    }

    #[test]
    fn test_calculate_burn_rate_100_percent_slo() {
        // target=100% => allowed=0 => return 0
        let burn = calculate_burn_rate(1.0, 100.0);
        assert_eq!(burn, 0.0);
    }

    #[test]
    fn test_calculate_burn_rate_high_error() {
        // error_rate=5%, target=99% => allowed=1% => burn=5.0
        let burn = calculate_burn_rate(5.0, 99.0);
        assert!((burn - 5.0).abs() < 0.001);
    }

    // ---- slo_status_from_compliance ----

    #[test]
    fn test_slo_status_healthy() {
        assert_eq!(slo_status_from_compliance(99.5, 0.5), "healthy");
        assert_eq!(slo_status_from_compliance(99.0, 0.99), "healthy");
    }

    #[test]
    fn test_slo_status_warning() {
        assert_eq!(slo_status_from_compliance(97.0, 2.0), "warning");
        assert_eq!(slo_status_from_compliance(95.0, 2.99), "warning");
    }

    #[test]
    fn test_slo_status_critical_low_compliance() {
        assert_eq!(slo_status_from_compliance(90.0, 0.5), "critical");
    }

    #[test]
    fn test_slo_status_critical_high_burn() {
        // compliance >= 99 but burn >= 1.0 => not healthy
        assert_eq!(slo_status_from_compliance(99.5, 1.5), "warning");
        // compliance < 95 and burn >= 3.0 => critical
        assert_eq!(slo_status_from_compliance(94.0, 3.0), "critical");
    }

    #[test]
    fn test_slo_status_boundary_healthy_warning() {
        // compliance exactly 99.0, burn exactly 1.0 => not healthy (burn not < 1.0)
        assert_eq!(slo_status_from_compliance(99.0, 1.0), "warning");
    }

    #[test]
    fn test_slo_status_boundary_warning_critical() {
        // compliance exactly 95.0, burn exactly 3.0 => not warning (burn not < 3.0)
        assert_eq!(slo_status_from_compliance(95.0, 3.0), "critical");
    }

    // ---- budget_remaining_percent ----

    #[test]
    fn test_budget_remaining_percent_normal() {
        assert!((budget_remaining_percent(30.0, 100.0) - 30.0).abs() < 0.001);
    }

    #[test]
    fn test_budget_remaining_percent_zero_total() {
        assert_eq!(budget_remaining_percent(10.0, 0.0), 0.0);
    }

    #[test]
    fn test_budget_remaining_percent_full() {
        assert!((budget_remaining_percent(100.0, 100.0) - 100.0).abs() < 0.001);
    }

    #[test]
    fn test_budget_remaining_percent_empty() {
        assert!((budget_remaining_percent(0.0, 100.0) - 0.0).abs() < 0.001);
    }

    #[test]
    fn test_budget_remaining_percent_negative_total() {
        assert_eq!(budget_remaining_percent(10.0, -5.0), 0.0);
    }
}
