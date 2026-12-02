//! 业务指标查询处理器
//!
//! 提供业务关键指标(KPI)查询、趋势分析与下钻能力。
//! Phase 4 可观测性增强：业务指标大盘。

use axum::{
    extract::{Extension, Query, State},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::AppState;
use prometheus::{GaugeVec, Opts};
use std::sync::OnceLock;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

// ==================== Prometheus 业务指标注册 ====================

fn business_metric_gauge(name: &str, help: &str) -> GaugeVec {
    GaugeVec::new(
        Opts::new(name, help)
            .namespace("topems")
            .subsystem("business"),
        &["tenant_id", "category", "service", "code", "name", "unit"],
    )
    .expect("business metric gauge should be valid")
}

fn current_value_gauge() -> &'static GaugeVec {
    static GAUGE: OnceLock<GaugeVec> = OnceLock::new();
    GAUGE.get_or_init(|| {
        let gauge = business_metric_gauge("metric_current_value", "业务指标当前值");
        prometheus::default_registry()
            .register(Box::new(gauge.clone()))
            .expect("current_value gauge registration failed");
        gauge
    })
}

fn target_value_gauge() -> &'static GaugeVec {
    static GAUGE: OnceLock<GaugeVec> = OnceLock::new();
    GAUGE.get_or_init(|| {
        let gauge = business_metric_gauge("metric_target_value", "业务指标目标值");
        prometheus::default_registry()
            .register(Box::new(gauge.clone()))
            .expect("target_value gauge registration failed");
        gauge
    })
}

fn change_percent_gauge() -> &'static GaugeVec {
    static GAUGE: OnceLock<GaugeVec> = OnceLock::new();
    GAUGE.get_or_init(|| {
        let gauge = business_metric_gauge("metric_change_percent", "业务指标环比变化百分比");
        prometheus::default_registry()
            .register(Box::new(gauge.clone()))
            .expect("change_percent gauge registration failed");
        gauge
    })
}

fn ensure_business_metrics_registered() {
    let _ = current_value_gauge();
    let _ = target_value_gauge();
    let _ = change_percent_gauge();
}

fn update_business_metric_gauges(tenant_id: Uuid, metrics: &[BusinessMetric]) {
    ensure_business_metrics_registered();

    for m in metrics {
        let tenant = tenant_id.to_string();
        let category = m.category.clone();
        let service = m.service_name.clone().unwrap_or_default();
        let code = m.code.clone();
        let name = m.name.clone();
        let unit = m.unit.clone();

        current_value_gauge()
            .with_label_values(&[&tenant, &category, &service, &code, &name, &unit])
            .set(m.current_value);

        if let Some(target) = m.target_value {
            target_value_gauge()
                .with_label_values(&[&tenant, &category, &service, &code, &name, &unit])
                .set(target);
        }

        if let Some(pct) = m.change_percent {
            change_percent_gauge()
                .with_label_values(&[&tenant, &category, &service, &code, &name, &unit])
                .set(pct);
        }
    }
}

// ==================== 类型定义 ====================

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BusinessMetric {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub code: String,
    pub category: String,
    pub unit: String,
    pub current_value: f64,
    pub target_value: Option<f64>,
    pub previous_value: Option<f64>,
    pub change_percent: Option<f64>,
    pub trend_direction: String,
    pub service_name: Option<String>,
    pub description: Option<String>,
    pub last_updated: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BusinessMetricCategory {
    pub code: String,
    pub name: String,
    pub metric_count: i64,
    pub healthy_count: i64,
    pub warning_count: i64,
    pub critical_count: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BusinessMetricTrend {
    pub metric_code: String,
    pub metric_name: String,
    pub unit: String,
    pub timestamp: DateTime<Utc>,
    pub value: f64,
    pub target_value: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BusinessMetricSummary {
    pub total_metrics: i64,
    pub healthy_count: i64,
    pub warning_count: i64,
    pub critical_count: i64,
    pub categories: Vec<BusinessMetricCategory>,
    pub top_metrics: Vec<BusinessMetric>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BusinessMetricKpi {
    pub code: String,
    pub name: String,
    pub value: f64,
    pub unit: String,
    pub target: f64,
    pub achievement_rate: f64,
    pub period: String,
    pub service_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BusinessMetricQuery {
    pub category: Option<String>,
    pub service_name: Option<String>,
    pub status: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TrendQuery {
    pub metric_code: String,
    pub period: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct KpiRequest {
    pub period: Option<String>,
    pub service_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema)]
pub struct BusinessMetricRequest {
    pub name: String,
    pub code: String,
    pub category: String,
    pub unit: String,
    pub target_value: Option<f64>,
    pub service_name: Option<String>,
    pub description: Option<String>,
}

// ==================== 辅助函数 ====================

fn metric_status(metric: &BusinessMetric) -> &'static str {
    if let Some(target) = metric.target_value {
        if metric.code.contains("rate") || metric.unit == "%" {
            if metric.current_value >= target {
                return "healthy";
            }
            if metric.current_value >= target * 0.95 {
                return "warning";
            }
            return "critical";
        }
    }
    if let Some(pct) = metric.change_percent {
        if pct.abs() < 1.0 {
            return "healthy";
        }
        if pct.abs() < 5.0 {
            return "warning";
        }
    }
    "healthy"
}

// ==================== 纯函数（无副作用，便于单元测试） ====================

/// 计算环比变化百分比：(current - previous) / previous * 100。
/// previous 为 0 时返回 None（无法计算）。
pub fn calculate_change_percent(current: f64, previous: f64) -> Option<f64> {
    if previous == 0.0 {
        return None;
    }
    Some((current - previous) / previous * 100.0)
}

/// 计算达成率：current / target * 100。
/// target <= 0 时返回 0.0。
pub fn calculate_achievement_rate(current: f64, target: f64) -> f64 {
    if target <= 0.0 {
        return 0.0;
    }
    (current / target) * 100.0
}

/// 根据原始参数判定业务指标状态（与 metric_status 逻辑一致，但接受基本类型）。
/// - 当有目标值且 code 含 "rate" 或 unit 为 "%" 时，按目标达成率分级
/// - 否则按 change_percent 绝对值分级
pub fn classify_metric_status(
    current: f64,
    target: Option<f64>,
    change_percent: Option<f64>,
    code: &str,
    unit: &str,
) -> &'static str {
    if let Some(target) = target {
        if code.contains("rate") || unit == "%" {
            if current >= target {
                return "healthy";
            }
            if current >= target * 0.95 {
                return "warning";
            }
            return "critical";
        }
    }
    if let Some(pct) = change_percent {
        if pct.abs() < 1.0 {
            return "healthy";
        }
        if pct.abs() < 5.0 {
            return "warning";
        }
    }
    "healthy"
}

// ==================== 路由处理器 ====================

const METRIC_COLUMNS: &str = "id, tenant_id, name, code, category, unit, current_value, \
     target_value, previous_value, change_percent, trend_direction, service_name, description, \
     last_updated";

fn empty_scope_error() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::internal(
        "数据库事务上下文缺失：请求事务未注入",
        sqlx::Error::Protocol("RLS 事务缺失".into()),
    ))
}

fn metric_not_found() -> ApiResponse<serde_json::Value> {
    ApiResponse::from(TopemsError::ResourceNotFound("业务指标不存在".to_string()))
}

fn row_to_metric(row: &sqlx::postgres::PgRow) -> Option<BusinessMetric> {
    use sqlx::Row;
    Some(BusinessMetric {
        id: row.try_get("id").ok()?,
        tenant_id: row.try_get("tenant_id").ok()?,
        name: row.try_get("name").ok()?,
        code: row.try_get("code").ok()?,
        category: row.try_get("category").ok()?,
        unit: row.try_get("unit").ok()?,
        current_value: row.try_get("current_value").ok()?,
        target_value: row.try_get("target_value").ok()?,
        previous_value: row.try_get("previous_value").ok()?,
        change_percent: row.try_get("change_percent").ok()?,
        trend_direction: row.try_get("trend_direction").ok()?,
        service_name: row.try_get("service_name").ok()?,
        description: row.try_get("description").ok()?,
        last_updated: row.try_get("last_updated").ok()?,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:business:read"])),
    path = "/api/monitor/business-metrics",
    tag = "business_metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_business_metrics(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<BusinessMetricQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询业务指标失败", e)),
    };

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {METRIC_COLUMNS} FROM monitor.business_metrics
         WHERE tenant_id = $1 AND deleted_at IS NULL
           AND ($2::text IS NULL OR ($2 <> 'all' AND category = $2))
           AND ($3::text IS NULL OR ($3 <> 'all' AND service_name = $3))
           AND ($4::text IS NULL OR $4 = ''
                OR lower(name) LIKE '%' || lower($4) || '%'
                OR lower(code) LIKE '%' || lower($4) || '%')
         ORDER BY created_at DESC"
    )))
    .bind(tenant_id)
    .bind(query.category.as_deref())
    .bind(query.service_name.as_deref())
    .bind(query.keyword.as_deref())
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询业务指标失败", e));
    }

    match fetched {
        Ok(rows) => {
            let mut metrics: Vec<BusinessMetric> = rows.iter().filter_map(row_to_metric).collect();
            if let Some(status) = query.status.as_deref() {
                if status != "all" {
                    metrics.retain(|m| metric_status(m) == status);
                }
            }
            let total = i64::try_from(metrics.len()).unwrap_or(i64::MAX);
            ApiResponse::success(
                serde_json::json!({ "items": metrics, "total": total }),
                "获取业务指标列表成功",
            )
        }
        Err(e) => {
            tracing::error!("查询业务指标失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询业务指标失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:business:read"])),
    path = "/api/monitor/business-metrics/{id}",
    tag = "business_metrics",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_business_metric(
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
        Err(e) => return ApiResponse::from(TopemsError::internal("查询业务指标失败", e)),
    };

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {METRIC_COLUMNS} FROM monitor.business_metrics
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    )))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询业务指标失败", e));
    }

    match fetched {
        Ok(Some(row)) => match row_to_metric(&row) {
            Some(metric) => ApiResponse::success(serde_json::json!(metric), "获取业务指标详情成功"),
            None => ApiResponse::from(TopemsError::internal(
                "查询业务指标失败",
                sqlx::Error::Protocol("指标行字段解析失败".into()),
            )),
        },
        Ok(None) => metric_not_found(),
        Err(e) => {
            tracing::error!("查询业务指标失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询业务指标失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["monitor:business:read"])),
    path = "/api/monitor/business-metrics",
    request_body = BusinessMetricRequest,
    tag = "business_metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_business_metric(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<BusinessMetricRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    let code = req.code.trim().to_string();
    let category = req.category.trim().to_string();
    if name.is_empty() || code.is_empty() || category.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "指标名称、编码、分类均不能为空".to_string(),
        ));
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建业务指标失败", e)),
    };

    let duplicated = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM monitor.business_metrics
         WHERE tenant_id = $1 AND code = $2 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .bind(&code)
    .fetch_one(&mut scope)
    .await;

    match duplicated {
        Ok(n) if n > 0 => {
            let _ = scope.commit().await;
            return ApiResponse::from(TopemsError::ResourceAlreadyExists(format!(
                "指标编码 {code} 已存在"
            )));
        }
        Ok(_) => {}
        Err(e) => return ApiResponse::from(TopemsError::internal("创建业务指标失败", e)),
    }

    let inserted = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO monitor.business_metrics
           (tenant_id, name, code, category, unit, target_value, service_name, description, last_updated)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now())
         RETURNING {METRIC_COLUMNS}"
    )))
    .bind(tenant_id)
    .bind(&name)
    .bind(&code)
    .bind(&category)
    .bind(req.unit.trim())
    .bind(req.target_value)
    .bind(&req.service_name)
    .bind(&req.description)
    .fetch_one(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("创建业务指标失败", e));
    }

    match inserted {
        Ok(row) => match row_to_metric(&row) {
            Some(metric) => ApiResponse::success(serde_json::json!(metric), "业务指标创建成功"),
            None => ApiResponse::from(TopemsError::internal(
                "创建业务指标失败",
                sqlx::Error::Protocol("指标行字段解析失败".into()),
            )),
        },
        Err(e) => {
            tracing::error!("创建业务指标失败: {}", e);
            ApiResponse::from(TopemsError::internal("创建业务指标失败", e))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["monitor:business:read"])),
    path = "/api/monitor/business-metrics/{id}",
    request_body = BusinessMetricRequest,
    tag = "business_metrics",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_business_metric(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(req): Json<BusinessMetricRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let name = req.name.trim().to_string();
    let code = req.code.trim().to_string();
    let category = req.category.trim().to_string();
    if name.is_empty() || code.is_empty() || category.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "指标名称、编码、分类均不能为空".to_string(),
        ));
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return empty_scope_error();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("更新业务指标失败", e)),
    };

    let updated = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE monitor.business_metrics SET
           name = $3, code = $4, category = $5, unit = $6,
           target_value = $7, service_name = $8, description = $9, updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
         RETURNING {METRIC_COLUMNS}"
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(&name)
    .bind(&code)
    .bind(&category)
    .bind(req.unit.trim())
    .bind(req.target_value)
    .bind(&req.service_name)
    .bind(&req.description)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("更新业务指标失败", e));
    }

    match updated {
        Ok(Some(row)) => match row_to_metric(&row) {
            Some(metric) => ApiResponse::success(serde_json::json!(metric), "业务指标更新成功"),
            None => ApiResponse::from(TopemsError::internal(
                "更新业务指标失败",
                sqlx::Error::Protocol("指标行字段解析失败".into()),
            )),
        },
        Ok(None) => metric_not_found(),
        Err(e) => {
            tracing::error!("更新业务指标失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新业务指标失败", e))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["monitor:business:read"])),
    path = "/api/monitor/business-metrics/{id}",
    tag = "business_metrics",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_business_metric(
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
        Err(e) => return ApiResponse::from(TopemsError::internal("删除业务指标失败", e)),
    };

    let deleted = sqlx::query(
        "UPDATE monitor.business_metrics SET deleted_at = now(), updated_at = now()
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("删除业务指标失败", e));
    }

    match deleted {
        Ok(Some(_)) => ApiResponse::success(
            serde_json::json!({ "id": id.to_string() }),
            "业务指标删除成功",
        ),
        Ok(None) => metric_not_found(),
        Err(e) => {
            tracing::error!("删除业务指标失败: {}", e);
            ApiResponse::from(TopemsError::internal("删除业务指标失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:business:read"])),
    path = "/api/monitor/business-metrics/summary",
    tag = "business_metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_business_metric_summary(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<BusinessMetricSummary> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::internal(
            "数据库事务上下文缺失：请求事务未注入",
            sqlx::Error::Protocol("RLS 事务缺失".into()),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询业务指标摘要失败", e)),
    };

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {METRIC_COLUMNS} FROM monitor.business_metrics
         WHERE tenant_id = $1 AND deleted_at IS NULL
         ORDER BY created_at DESC"
    )))
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询业务指标摘要失败", e));
    }

    let rows = match fetched {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询业务指标摘要失败", e)),
    };
    let metrics: Vec<BusinessMetric> = rows.iter().filter_map(row_to_metric).collect();
    update_business_metric_gauges(tenant_id, &metrics);

    let mut healthy = 0i64;
    let mut warning = 0i64;
    let mut critical = 0i64;
    for m in &metrics {
        match metric_status(m) {
            "healthy" => healthy += 1,
            "warning" => warning += 1,
            "critical" => critical += 1,
            _ => {}
        }
    }

    let mut category_map: std::collections::HashMap<String, BusinessMetricCategory> =
        std::collections::HashMap::new();
    for m in &metrics {
        let entry =
            category_map
                .entry(m.category.clone())
                .or_insert_with(|| BusinessMetricCategory {
                    code: m.category.clone(),
                    name: m.category.clone(),
                    metric_count: 0,
                    healthy_count: 0,
                    warning_count: 0,
                    critical_count: 0,
                });
        entry.metric_count += 1;
        match metric_status(m) {
            "healthy" => entry.healthy_count += 1,
            "warning" => entry.warning_count += 1,
            "critical" => entry.critical_count += 1,
            _ => {}
        }
    }

    let mut top_metrics: Vec<BusinessMetric> = metrics.clone();
    top_metrics.sort_by(|a, b| {
        b.change_percent
            .unwrap_or(0.0)
            .abs()
            .partial_cmp(&a.change_percent.unwrap_or(0.0).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    top_metrics.truncate(5);

    let total_metrics = i64::try_from(metrics.len()).unwrap_or(i64::MAX);
    let summary = BusinessMetricSummary {
        total_metrics,
        healthy_count: healthy,
        warning_count: warning,
        critical_count: critical,
        categories: category_map.into_values().collect(),
        top_metrics,
    };

    ApiResponse::success(summary, "获取业务指标摘要成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:business:read"])),
    path = "/api/monitor/business-metrics/trend",
    tag = "business_metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_business_metric_trend(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<TrendQuery>,
) -> ApiResponse<Vec<BusinessMetricTrend>> {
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
        Err(e) => return ApiResponse::from(TopemsError::internal("查询指标趋势失败", e)),
    };

    let fetched = sqlx::query(
        "SELECT metric_code, metric_name, unit, value, target_value, recorded_at
         FROM monitor.business_metric_points
         WHERE tenant_id = $1 AND metric_code = $2
           AND recorded_at >= now() - make_interval(hours => $3)
         ORDER BY recorded_at ASC",
    )
    .bind(tenant_id)
    .bind(&query.metric_code)
    .bind(hours)
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询指标趋势失败", e));
    }

    match fetched {
        Ok(rows) => {
            use sqlx::Row;
            let trends: Vec<BusinessMetricTrend> = rows
                .iter()
                .filter_map(|row| {
                    Some(BusinessMetricTrend {
                        metric_code: row.try_get("metric_code").ok()?,
                        metric_name: row.try_get("metric_name").ok()?,
                        unit: row.try_get("unit").ok()?,
                        timestamp: row.try_get("recorded_at").ok()?,
                        value: row.try_get("value").ok()?,
                        target_value: row.try_get("target_value").ok()?,
                    })
                })
                .collect();
            ApiResponse::success(trends, "获取业务指标趋势成功")
        }
        Err(e) => {
            tracing::error!("查询指标趋势失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询指标趋势失败", e))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:dashboard:read"])),
    path = "/api/monitor/business-metrics/kpi",
    tag = "business_metrics",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_kpi_dashboard(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<KpiRequest>,
) -> ApiResponse<Vec<BusinessMetricKpi>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let period = query.period.unwrap_or_else(|| "monthly".to_string());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::internal(
            "数据库事务上下文缺失：请求事务未注入",
            sqlx::Error::Protocol("RLS 事务缺失".into()),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询 KPI 看板失败", e)),
    };

    let fetched = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {METRIC_COLUMNS} FROM monitor.business_metrics
         WHERE tenant_id = $1 AND deleted_at IS NULL
           AND ($2::text IS NULL OR ($2 <> 'all' AND service_name = $2))
         ORDER BY category, created_at DESC"
    )))
    .bind(tenant_id)
    .bind(query.service_name.as_deref())
    .fetch_all(&mut scope)
    .await;

    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询 KPI 看板失败", e));
    }

    match fetched {
        Ok(rows) => {
            let kpis: Vec<BusinessMetricKpi> = rows
                .iter()
                .filter_map(row_to_metric)
                .map(|m| {
                    let target = m.target_value.unwrap_or(0.0);
                    BusinessMetricKpi {
                        code: m.code,
                        name: m.name,
                        value: m.current_value,
                        unit: m.unit,
                        target,
                        achievement_rate: calculate_achievement_rate(m.current_value, target),
                        period: period.clone(),
                        service_name: m.service_name,
                    }
                })
                .collect();
            ApiResponse::success(kpis, "获取KPI看板成功")
        }
        Err(e) => {
            tracing::error!("查询 KPI 看板失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询 KPI 看板失败", e))
        }
    }
}

// ==================== /reports/performance ====================

#[derive(serde::Serialize)]
pub struct PerformanceReport {
    pub period: String,
    pub total_requests: i64,
    pub avg_response_time_ms: f64,
    pub error_rate: f64,
    pub p95_response_time_ms: f64,
    pub uptime_percent: f64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/monitor/reports/performance",
    responses(
        (status = 200, description = "性能报告", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "metrics"
)]
pub async fn get_performance_report(
    State(_state): State<AppState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let period = params
        .get("period")
        .cloned()
        .unwrap_or_else(|| "24h".to_string());
    let report = PerformanceReport {
        period,
        total_requests: 0,
        avg_response_time_ms: 0.0,
        error_rate: 0.0,
        p95_response_time_ms: 0.0,
        uptime_percent: 100.0,
    };
    ApiResponse::success(report, "性能报告获取成功")
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/business-metrics",
            get(list_business_metrics).post(create_business_metric),
        )
        .route(
            "/business-metrics/summary",
            get(get_business_metric_summary),
        )
        .route("/business-metrics/trend", get(get_business_metric_trend))
        .route("/business-metrics/kpi", get(get_kpi_dashboard))
        .route(
            "/business-metrics/{id}",
            get(get_business_metric)
                .put(update_business_metric)
                .delete(delete_business_metric),
        )
        .route("/reports/performance", get(get_performance_report))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- calculate_change_percent ----

    #[test]
    fn test_calculate_change_percent_increase() {
        let pct = calculate_change_percent(120.0, 100.0);
        assert!((pct.unwrap() - 20.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_change_percent_decrease() {
        let pct = calculate_change_percent(80.0, 100.0);
        assert!((pct.unwrap() - (-20.0)).abs() < 0.001);
    }

    #[test]
    fn test_calculate_change_percent_no_change() {
        let pct = calculate_change_percent(100.0, 100.0);
        assert!((pct.unwrap() - 0.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_change_percent_zero_previous() {
        let pct = calculate_change_percent(100.0, 0.0);
        assert!(pct.is_none());
    }

    #[test]
    fn test_calculate_change_percent_negative_previous() {
        // (-50 - (-100)) / (-100) * 100 = 50 / -100 * 100 = -50.0
        let pct = calculate_change_percent(-50.0, -100.0);
        assert!((pct.unwrap() - (-50.0)).abs() < 0.001);
    }

    #[test]
    fn test_calculate_change_percent_zero_current() {
        let pct = calculate_change_percent(0.0, 100.0);
        assert!((pct.unwrap() - (-100.0)).abs() < 0.001);
    }

    // ---- calculate_achievement_rate ----

    #[test]
    fn test_calculate_achievement_rate_normal() {
        assert!((calculate_achievement_rate(80.0, 100.0) - 80.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_achievement_rate_exceeded() {
        assert!((calculate_achievement_rate(120.0, 100.0) - 120.0).abs() < 0.001);
    }

    #[test]
    fn test_calculate_achievement_rate_zero_target() {
        assert_eq!(calculate_achievement_rate(50.0, 0.0), 0.0);
    }

    #[test]
    fn test_calculate_achievement_rate_negative_target() {
        assert_eq!(calculate_achievement_rate(50.0, -10.0), 0.0);
    }

    #[test]
    fn test_calculate_achievement_rate_zero_current() {
        assert_eq!(calculate_achievement_rate(0.0, 100.0), 0.0);
    }

    #[test]
    fn test_calculate_achievement_rate_full() {
        assert!((calculate_achievement_rate(100.0, 100.0) - 100.0).abs() < 0.001);
    }

    // ---- classify_metric_status ----

    #[test]
    fn test_classify_metric_status_healthy_rate() {
        // current >= target, code contains "rate"
        assert_eq!(
            classify_metric_status(35.0, Some(30.0), None, "conversion_rate", "%"),
            "healthy"
        );
    }

    #[test]
    fn test_classify_metric_status_warning_rate() {
        // current >= target * 0.95 but < target
        assert_eq!(
            classify_metric_status(29.0, Some(30.0), None, "conversion_rate", "%"),
            "warning"
        );
    }

    #[test]
    fn test_classify_metric_status_critical_rate() {
        // current < target * 0.95
        assert_eq!(
            classify_metric_status(20.0, Some(30.0), None, "conversion_rate", "%"),
            "critical"
        );
    }

    #[test]
    fn test_classify_metric_status_healthy_by_change() {
        // non-rate code, no target, small change
        assert_eq!(
            classify_metric_status(100.0, None, Some(0.5), "order_total", "单"),
            "healthy"
        );
    }

    #[test]
    fn test_classify_metric_status_warning_by_change() {
        assert_eq!(
            classify_metric_status(100.0, None, Some(3.0), "order_total", "单"),
            "warning"
        );
    }

    #[test]
    fn test_classify_metric_status_large_change_defaults_healthy() {
        // change_percent >= 5.0 falls through to "healthy" (matches original metric_status)
        assert_eq!(
            classify_metric_status(100.0, None, Some(10.0), "order_total", "单"),
            "healthy"
        );
    }

    #[test]
    fn test_classify_metric_status_no_target_no_change() {
        assert_eq!(
            classify_metric_status(100.0, None, None, "order_total", "单"),
            "healthy"
        );
    }

    #[test]
    fn test_classify_metric_status_unit_percent_without_rate_code() {
        // unit == "%" triggers rate logic even if code doesn't contain "rate"
        assert_eq!(
            classify_metric_status(98.0, Some(100.0), None, "quality", "%"),
            "warning"
        );
    }

    #[test]
    fn test_classify_metric_status_boundary_95_percent() {
        // current exactly target * 0.95 => warning
        assert_eq!(
            classify_metric_status(28.5, Some(30.0), None, "rate_metric", "%"),
            "warning"
        );
    }
}
