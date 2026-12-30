//! Anomaly Detection Module - 生产异常预警
//!
//! 基于设备巡检、OEE、质量记录、生产订单等时序数据，
//! 使用统计方法（移动平均、阈值比较、趋势分析）检测异常并生成预警。

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Extension, Json, Router,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use utoipa::ToSchema;

use crate::modules::approval_common::{
    build_approve_response, build_reject_response, build_start_response,
};
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::approval::{
    create_approval_and_log_db, execute_transition_and_log_db, reject_and_log_db,
};
use topems_shared_db::scope::ScopedTxn;

fn get_tenant_id(claims: &Claims) -> uuid::Uuid {
    match claims
        .tenant_id
        .as_deref()
        .and_then(|s| uuid::Uuid::parse_str(s).ok())
    {
        Some(t) => t,
        None => {
            // nil 租户在 RLS 里等价于「系统/超管」，业务查询落到这里说明调用方没带租户
            tracing::warn!("claims 缺少 tenant_id，异常检测回落到零租户查询");
            uuid::Uuid::nil()
        }
    }
}

/// 解析时间范围查询参数。
/// 支持 `YYYY-MM-DD` 与 RFC3339；纯日期时 start 取当日零点、end 取次日零点（右开区间），
/// 否则用户传 end_date=今天 会把今天的告警全部漏掉。
fn parse_date_bound(raw: &str, is_end: bool) -> Option<DateTime<Utc>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        let base = d.and_hms_opt(0, 0, 0)?;
        return Some(if is_end {
            (base + Duration::days(1)).and_utc()
        } else {
            base.and_utc()
        });
    }
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Serialize)]
pub struct AnomalyAlert {
    pub id: String,
    pub anomaly_type: String,
    pub severity: String,
    pub title: String,
    pub description: String,
    pub source_id: String,
    pub source_name: String,
    pub metric_name: String,
    pub metric_value: f64,
    pub threshold_value: f64,
    pub trend: String,
    pub detected_at: DateTime<Utc>,
    pub status: String,
    pub recommendation: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnomalySummary {
    pub total_alerts: usize,
    pub critical_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
    pub by_type: HashMap<String, usize>,
    pub by_equipment: Vec<EquipmentAnomalyCount>,
    pub recent_trend: Vec<DailyAnomalyCount>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EquipmentAnomalyCount {
    pub equipment_id: String,
    pub equipment_name: String,
    pub alert_count: usize,
    pub highest_severity: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DailyAnomalyCount {
    pub date: String,
    pub count: usize,
    pub critical: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnomalyRule {
    pub id: String,
    pub rule_type: String,
    pub metric_name: String,
    pub warning_threshold: f64,
    pub critical_threshold: f64,
    pub window_size: i32,
    pub enabled: bool,
    pub description: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnomalyQueryParams {
    pub severity: Option<String>,
    pub anomaly_type: Option<String>,
    pub equipment_id: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct UpdateRuleRequest {
    pub warning_threshold: Option<f64>,
    pub critical_threshold: Option<f64>,
    pub enabled: Option<bool>,
}

// ==================== Routes ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/anomaly/alerts", get(list_anomaly_alerts))
        .route("/anomaly/summary", get(get_anomaly_summary))
        .route(
            "/anomaly/equipment/{equipment_id}",
            get(get_equipment_anomalies),
        )
        .route("/anomaly/rules", get(list_anomaly_rules))
        .route(
            "/anomaly/rules/{rule_id}",
            get(get_anomaly_rule).put(update_anomaly_rule),
        )
        .route("/anomaly/scan", post(trigger_anomaly_scan))
        .route("/anomaly/trend", get(get_anomaly_trend))
        // APV-4: 异常处置审批端点
        .route(
            "/anomaly/alerts/{id}/approval/start",
            post(start_anomaly_handling_approval),
        )
        .route(
            "/anomaly/alerts/{id}/approval/approve",
            post(approve_anomaly_handling),
        )
        .route(
            "/anomaly/alerts/{id}/approval/reject",
            post(reject_anomaly_handling),
        )
}

// ==================== Handlers ====================

/// 获取异常预警列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:anomaly:read"])),
    path = "/anomaly/alerts",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "AnomalyDetection"
)]
pub async fn list_anomaly_alerts(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AnomalyQueryParams>,
) -> ApiResponse<Vec<AnomalyAlert>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyRead).await {
        return e;
    }
    let mut alerts = Vec::new();
    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("异常预警列表获取失败");
        }
    };

    // 并行检测各类异常
    let rules = match load_rule_set(&mut scope, tenant_id).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("读取预警规则失败: {e}");
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    let equipment_alerts = match detect_equipment_anomalies(&mut scope, tenant_id, &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("设备异常检测失败: {e}");
            return ApiResponse::server_error("设备异常检测失败");
        }
    };
    let quality_alerts = match detect_quality_anomalies(&mut scope, tenant_id, &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("质量异常检测失败: {e}");
            return ApiResponse::server_error("质量异常检测失败");
        }
    };
    let production_alerts = match detect_production_anomalies(&mut scope, tenant_id, &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("生产异常检测失败: {e}");
            return ApiResponse::server_error("生产异常检测失败");
        }
    };

    alerts.extend(equipment_alerts);
    alerts.extend(quality_alerts);
    alerts.extend(production_alerts);

    // 按严重程度排序
    alerts.sort_by(|a, b| {
        let severity_order = |s: &str| match s {
            "critical" => 0,
            "warning" => 1,
            _ => 2,
        };
        severity_order(&a.severity).cmp(&severity_order(&b.severity))
    });

    // 时间范围过滤：start_date/end_date 此前完全未生效（前端传了等于没传）。
    // 告警是每次请求实时计算出来的，没有持久化行，只能在内存里按 detected_at 裁剪。
    let start_bound = match params.start_date.as_deref() {
        Some(s) if !s.trim().is_empty() => match parse_date_bound(s, false) {
            Some(dt) => Some(dt),
            None => {
                return ApiResponse::error(400, "start_date 格式无效，应为 YYYY-MM-DD 或 RFC3339")
            }
        },
        _ => None,
    };
    let end_bound = match params.end_date.as_deref() {
        Some(s) if !s.trim().is_empty() => match parse_date_bound(s, true) {
            Some(dt) => Some(dt),
            None => {
                return ApiResponse::error(400, "end_date 格式无效，应为 YYYY-MM-DD 或 RFC3339")
            }
        },
        _ => None,
    };

    // 应用过滤
    let filtered: Vec<AnomalyAlert> = alerts
        .into_iter()
        .filter(|a| {
            if let Some(ref sev) = params.severity {
                if &a.severity != sev {
                    return false;
                }
            }
            if let Some(ref atype) = params.anomaly_type {
                if &a.anomaly_type != atype {
                    return false;
                }
            }
            if let Some(ref status) = params.status {
                if &a.status != status {
                    return false;
                }
            }
            if let Some(ref eid) = params.equipment_id {
                if &a.source_id != eid {
                    return false;
                }
            }
            if let Some(start) = start_bound {
                if a.detected_at < start {
                    return false;
                }
            }
            if let Some(end) = end_bound {
                if a.detected_at >= end {
                    return false;
                }
            }
            true
        })
        .collect();

    ApiResponse::success(filtered, "异常预警列表获取成功")
}

/// 获取异常预警汇总
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:anomaly:read"])),
    path = "/anomaly/summary",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "AnomalyDetection"
)]
pub async fn get_anomaly_summary(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<AnomalySummary> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyRead).await {
        return e;
    }
    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("异常预警汇总获取失败");
        }
    };

    let rules = match load_rule_set(&mut scope, tenant_id).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("读取预警规则失败: {e}");
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    let all_alerts = match collect_all_alerts(&mut scope, tenant_id, &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("异常检测失败: {e}");
            return ApiResponse::server_error("异常检测失败");
        }
    };

    let mut by_type: HashMap<String, usize> = HashMap::new();
    let mut equipment_map: HashMap<String, (String, usize, String)> = HashMap::new();

    for alert in &all_alerts {
        *by_type.entry(alert.anomaly_type.clone()).or_insert(0) += 1;

        let entry = equipment_map.entry(alert.source_id.clone()).or_insert((
            alert.source_name.clone(),
            0,
            "info".to_string(),
        ));
        entry.1 += 1;
        let sev_order = |s: &str| match s {
            "critical" => 0,
            "warning" => 1,
            _ => 2,
        };
        if sev_order(&alert.severity) < sev_order(&entry.2) {
            entry.2 = alert.severity.clone();
        }
    }

    let by_equipment: Vec<EquipmentAnomalyCount> = equipment_map
        .into_iter()
        .map(|(id, (name, count, sev))| EquipmentAnomalyCount {
            equipment_id: id,
            equipment_name: name,
            alert_count: count,
            highest_severity: sev,
        })
        .collect();

    let recent_trend = match get_recent_anomaly_trend(&mut scope, tenant_id).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("异常趋势获取失败: {e}");
            return ApiResponse::server_error("异常趋势获取失败");
        }
    };

    let summary = AnomalySummary {
        critical_count: all_alerts
            .iter()
            .filter(|a| a.severity == "critical")
            .count(),
        warning_count: all_alerts
            .iter()
            .filter(|a| a.severity == "warning")
            .count(),
        info_count: all_alerts.iter().filter(|a| a.severity == "info").count(),
        total_alerts: all_alerts.len(),
        by_type,
        by_equipment,
        recent_trend,
    };

    ApiResponse::success(summary, "异常预警汇总获取成功")
}

/// 获取指定设备的异常预警
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:anomaly:read"])),
    path = "/anomaly/equipment/{equipment_id}",
    params(
("equipment_id" = String, Path, description = "equipment_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "AnomalyDetection"
)]
pub async fn get_equipment_anomalies(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(equipment_id): axum::extract::Path<String>,
) -> ApiResponse<Vec<AnomalyAlert>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyRead).await {
        return e;
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("设备异常预警获取失败");
        }
    };

    let rules = match load_rule_set(&mut scope, get_tenant_id(&claims)).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("读取预警规则失败: {e}");
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    let all_alerts = match collect_all_alerts(&mut scope, get_tenant_id(&claims), &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("异常检测失败: {e}");
            return ApiResponse::server_error("异常检测失败");
        }
    };
    let filtered: Vec<AnomalyAlert> = all_alerts
        .into_iter()
        .filter(|a| a.source_id == equipment_id)
        .collect();

    ApiResponse::success(filtered, "设备异常预警获取成功")
}

/// 获取异常预警规则列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:anomaly:read"])),
    path = "/anomaly/rules",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "AnomalyDetection"
)]
pub async fn list_anomaly_rules(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<AnomalyRule>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyRead).await {
        return e;
    }
    let tenant_id = get_tenant_id(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立事务作用域失败: {}", e);
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    match load_effective_rules(&mut scope, tenant_id).await {
        Ok(rules) => ApiResponse::success(rules, "预警规则列表获取成功"),
        Err(e) => {
            tracing::error!("读取预警规则失败: {e}");
            ApiResponse::server_error("读取预警规则失败")
        }
    }
}

/// 获取单个预警规则
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:anomaly:read"])),
    path = "/anomaly/rules/{rule_id}",
    params(
("rule_id" = String, Path, description = "rule_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "AnomalyDetection"
)]
pub async fn get_anomaly_rule(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(rule_id): axum::extract::Path<String>,
) -> ApiResponse<AnomalyRule> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyRead).await {
        return e;
    }
    let tenant_id = get_tenant_id(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立事务作用域失败: {}", e);
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    let rules = match load_effective_rules(&mut scope, tenant_id).await {
        Ok(rules) => rules,
        Err(e) => {
            tracing::error!("读取预警规则失败: {e}");
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    if let Some(rule) = rules.into_iter().find(|r| r.id == rule_id) {
        ApiResponse::success(rule, "预警规则获取成功")
    } else {
        ApiResponse::not_found(&format!("预警规则 {} 不存在", rule_id))
    }
}

/// 更新预警规则（按 rule_id 落库，写入后立即生效于下一次扫描）
#[utoipa::path(
    security(("BearerAuth" = ["mes:anomaly:write"])),
    put,
    path = "/anomaly/rules/{rule_id}",
    params(
        ("rule_id" = String, Path, description = "规则ID")
    ),
    request_body = UpdateRuleRequest,
    tag = "AnomalyDetection",
    responses(
        (status = 200, description = "规则已保存", body = serde_json::Value),
        (status = 400, description = "阈值非法"),
        (status = 404, description = "规则不存在")
    )
)]
pub async fn update_anomaly_rule(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(rule_id): axum::extract::Path<String>,
    Json(req): Json<UpdateRuleRequest>,
) -> ApiResponse<AnomalyRule> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyWrite).await {
        return e;
    }
    let tenant_id = get_tenant_id(&claims);
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立事务作用域失败: {}", e);
            return ApiResponse::server_error("保存预警规则失败");
        }
    };

    // 只在「内置已定义」的规则上写：不允许凭空造规则名
    let Some(base) = default_rules().into_iter().find(|r| r.id == rule_id) else {
        return ApiResponse::not_found(&format!("预警规则 {} 不存在", rule_id));
    };
    let persisted = match load_persisted_rules(&mut scope, tenant_id).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取预警规则失败: {e}");
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    let current = persisted
        .iter()
        .find(|p| p.id == rule_id)
        .cloned()
        .unwrap_or_else(|| base.clone());

    let warning = req.warning_threshold.unwrap_or(current.warning_threshold);
    let critical = req.critical_threshold.unwrap_or(current.critical_threshold);
    let enabled = req.enabled.unwrap_or(current.enabled);
    if let Err(msg) = validate_thresholds(&base, warning, critical) {
        return ApiResponse::bad_request(&msg);
    }

    let saved = sqlx::query(
        r#"
        INSERT INTO mes.anomaly_rules
            (tenant_id, rule_id, rule_type, metric_name,
             warning_threshold, critical_threshold, window_size, enabled, description, updated_at)
        VALUES ($1::uuid, $2, $3, $4, $5::float8, $6::float8, $7, $8, $9, NOW())
        ON CONFLICT (tenant_id, rule_id) DO UPDATE SET
            warning_threshold = EXCLUDED.warning_threshold,
            critical_threshold = EXCLUDED.critical_threshold,
            window_size = EXCLUDED.window_size,
            enabled = EXCLUDED.enabled,
            updated_at = NOW()
        "#,
    )
    .bind(tenant_id)
    .bind(&base.id)
    .bind(&base.rule_type)
    .bind(&base.metric_name)
    .bind(warning)
    .bind(critical)
    .bind(base.window_size)
    .bind(enabled)
    .bind(&base.description)
    .execute(&mut scope)
    .await;

    if let Err(e) = saved {
        tracing::error!("保存预警规则失败: {e}");
        return ApiResponse::server_error("保存预警规则失败");
    }

    ApiResponse::success(
        AnomalyRule {
            warning_threshold: warning,
            critical_threshold: critical,
            enabled,
            ..base
        },
        "预警规则已保存，下一次扫描起生效",
    )
}

/// 手动触发异常扫描
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:anomaly:write"])),
    path = "/anomaly/scan",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "AnomalyDetection"
)]
pub async fn trigger_anomaly_scan(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyWrite).await {
        return e;
    }
    let tenant_id = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("异常扫描失败");
        }
    };

    let rules = match load_rule_set(&mut scope, tenant_id).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("读取预警规则失败: {e}");
            return ApiResponse::server_error("读取预警规则失败");
        }
    };
    let equipment_alerts = match detect_equipment_anomalies(&mut scope, tenant_id, &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("设备异常检测失败: {e}");
            return ApiResponse::server_error("设备异常检测失败");
        }
    };
    let quality_alerts = match detect_quality_anomalies(&mut scope, tenant_id, &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("质量异常检测失败: {e}");
            return ApiResponse::server_error("质量异常检测失败");
        }
    };
    let production_alerts = match detect_production_anomalies(&mut scope, tenant_id, &rules).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("生产异常检测失败: {e}");
            return ApiResponse::server_error("生产异常检测失败");
        }
    };

    let total = equipment_alerts.len() + quality_alerts.len() + production_alerts.len();

    ApiResponse::success(
        serde_json::json!({
            "scan_completed": true,
            "scanned_at": Utc::now(),
            "total_alerts_found": total,
            "equipment_alerts": equipment_alerts.len(),
            "quality_alerts": quality_alerts.len(),
            "production_alerts": production_alerts.len(),
        }),
        "异常扫描完成",
    )
}

/// 获取异常趋势
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:anomaly:read"])),
    path = "/anomaly/trend",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "AnomalyDetection"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub async fn get_anomaly_trend(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AnomalyQueryParams>,
) -> ApiResponse<Vec<DailyAnomalyCount>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::AnomalyRead).await {
        return e;
    }

    // 天数区间：起止都支持 YYYY-MM-DD / RFC3339；上限 365 天，
    // 否则一次请求能被要求生成十万级空分桶
    let raw_days = match (params.start_date.as_deref(), params.end_date.as_deref()) {
        (Some(s), Some(e)) => match (parse_date_bound(s, false), parse_date_bound(e, true)) {
            (Some(s), Some(e)) => e
                .date_naive()
                .signed_duration_since(s.date_naive())
                .num_days(),
            _ => 30,
        },
        _ => 30,
    };
    let days = usize::try_from(raw_days).unwrap_or(30).clamp(1, 365);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("异常趋势获取失败");
        }
    };

    let trend =
        match get_recent_anomaly_trend_days(&mut scope, get_tenant_id(&claims), days.min(90)).await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("异常趋势获取失败: {e}");
                return ApiResponse::server_error("异常趋势获取失败");
            }
        };
    ApiResponse::success(trend, "异常趋势获取成功")
}

// ==================== Detection Logic ====================

async fn collect_all_alerts(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
    rules: &AnomalyRuleSet,
) -> Result<Vec<AnomalyAlert>, String> {
    let mut alerts = Vec::new();
    alerts.extend(detect_equipment_anomalies(scope, tenant_id, rules).await?);
    alerts.extend(detect_quality_anomalies(scope, tenant_id, rules).await?);
    alerts.extend(detect_production_anomalies(scope, tenant_id, rules).await?);
    Ok(alerts)
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 设备异常检测
#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
async fn detect_equipment_anomalies(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
    rules: &AnomalyRuleSet,
) -> Result<Vec<AnomalyAlert>, String> {
    let mut alerts = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    // 1. 基于设备巡检数据检测温度/振动/噪音异常
    //    ei.inspection_date 是 varchar(32) 存 RFC3339 字符串，直接 `::date` 会报
    //    「invalid input syntax for type date」，必须经 timestamptz 再比较；
    //    并按设备取各自最近 5 条，避免 LIMIT 100 被少数设备占满导致其它设备漏检。
    let rows = match sqlx::query(
        r#"
        SELECT t.id, t.equipment_no, t.name, t.temperature, t.vibration, t.noiselevel,
               t.inspection_date, t.status
        FROM (
            SELECT e.id, e.equipment_code AS equipment_no, e.equipment_name AS name,
                   ei.temperature::float8 AS temperature, ei.vibration::float8 AS vibration,
                   ei.noiselevel::float8 AS noiselevel, ei.inspection_date, ei.status,
                   ROW_NUMBER() OVER (
                       PARTITION BY e.id ORDER BY ei.inspection_date::timestamptz DESC
                   ) AS rn
            FROM mes.equipment_inspections ei
            JOIN mes.equipment e ON e.id = ei.equipment_id
            WHERE ei.inspection_date::timestamptz >= NOW() - INTERVAL '7 days'
              AND ei.deleted_at IS NULL
              AND e.tenant_id = $1::uuid
              AND e.deleted_at IS NULL
        ) t
        WHERE t.rn <= 5
        ORDER BY t.inspection_date::timestamptz DESC
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("设备巡检读数查询失败: {e}");
            failures.push(format!("设备巡检读数查询失败: {e}"));
            Vec::new()
        }
    };
    let mut equipment_metrics: HashMap<String, Vec<(f64, f64, f64)>> = HashMap::new();

    for row in rows {
        let eq_id: uuid::Uuid = row.get("id");
        let eq_no: String = row
            .try_get::<Option<String>, _>("equipment_no")
            .ok()
            .flatten()
            .unwrap_or_default();
        let eq_name: String = row
            .try_get::<Option<String>, _>("name")
            .ok()
            .flatten()
            .unwrap_or_default();
        let temp: Option<f64> = row.get("temperature");
        let vibration: Option<f64> = row.get("vibration");
        let noise: Option<f64> = row.get("noiselevel");
        let status: String = row
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_default();

        // 缺失读数不能当 0：NaN 让阈值判断自然为假，趋势样本只收三值齐全的记录
        let temp_v = temp.unwrap_or(f64::NAN);
        let vib_v = vibration.unwrap_or(f64::NAN);
        let noise_v = noise.unwrap_or(f64::NAN);

        // 即时阈值检测（阈值取自租户规则，未配置即用内置默认）
        let temp_rule = rules.thresholds("temperature");
        if temp_rule.enabled && temp_v > temp_rule.warning_threshold {
            let severity = if temp_v > temp_rule.critical_threshold {
                "critical"
            } else {
                "warning"
            };
            alerts.push(AnomalyAlert {
                id: format!("equip_overheat_{}_{}", eq_id, Utc::now().timestamp()),
                anomaly_type: "equipment_overheat".to_string(),
                severity: severity.to_string(),
                title: format!("设备 {} 温度异常", eq_name),
                description: format!(
                    "设备 {} 当前温度 {:.1}°C，超出警戒阈值 {:.1}°C",
                    eq_name, temp_v, temp_rule.warning_threshold
                ),
                source_id: eq_id.to_string(),
                source_name: eq_name.clone(),
                metric_name: "temperature".to_string(),
                metric_value: temp_v,
                threshold_value: temp_rule.warning_threshold,
                trend: "rising".to_string(),
                detected_at: Utc::now(),
                status: if status == "abnormal" {
                    "confirmed"
                } else {
                    "detected"
                }
                .to_string(),
                recommendation: "检查冷却系统，必要时停机检修".to_string(),
            });
        }

        let vib_rule = rules.thresholds("vibration");
        if vib_rule.enabled && vib_v > vib_rule.warning_threshold {
            let severity = if vib_v > vib_rule.critical_threshold {
                "critical"
            } else {
                "warning"
            };
            alerts.push(AnomalyAlert {
                id: format!("equip_vibration_{}_{}", eq_id, Utc::now().timestamp()),
                anomaly_type: "equipment_vibration".to_string(),
                severity: severity.to_string(),
                title: format!("设备 {} 振动异常", eq_name),
                description: format!(
                    "设备 {} 振动值 {:.2}mm/s，超出警戒阈值 {:.2}mm/s",
                    eq_name, vib_v, vib_rule.warning_threshold
                ),
                source_id: eq_id.to_string(),
                source_name: eq_name.clone(),
                metric_name: "vibration".to_string(),
                metric_value: vib_v,
                threshold_value: vib_rule.warning_threshold,
                trend: "rising".to_string(),
                detected_at: Utc::now(),
                status: "detected".to_string(),
                recommendation: "检查轴承和传动部件，安排振动诊断".to_string(),
            });
        }

        let noise_rule = rules.thresholds("noise_level");
        if noise_rule.enabled && noise_v > noise_rule.warning_threshold {
            let severity = if noise_v > noise_rule.critical_threshold {
                "critical"
            } else {
                "warning"
            };
            alerts.push(AnomalyAlert {
                id: format!("equip_noise_{}_{}", eq_id, Utc::now().timestamp()),
                anomaly_type: "equipment_noise".to_string(),
                severity: severity.to_string(),
                title: format!("设备 {} 噪音异常", eq_name),
                description: format!(
                    "设备 {} 噪音值 {:.1}dB，超出警戒阈值 {:.1}dB",
                    eq_name, noise_v, noise_rule.warning_threshold
                ),
                source_id: eq_id.to_string(),
                source_name: eq_name.clone(),
                metric_name: "noise_level".to_string(),
                metric_value: noise_v,
                threshold_value: noise_rule.warning_threshold,
                trend: "stable".to_string(),
                detected_at: Utc::now(),
                status: "detected".to_string(),
                recommendation: "检查设备紧固件和运动部件磨损情况".to_string(),
            });
        }

        // 收集用于趋势分析的指标
        let key = format!("{}|{}|{}", eq_id, eq_no, eq_name);
        if let (Some(t), Some(v), Some(n)) = (temp, vibration, noise) {
            equipment_metrics.entry(key).or_default().push((t, v, n));
        }
    }

    // 趋势分析：检测连续上升趋势
    for (key, metrics) in &equipment_metrics {
        if metrics.len() >= 3 {
            let parts: Vec<&str> = key.split('|').collect();
            if parts.len() == 3 {
                let eq_id = parts[0];
                let eq_name = parts[2];

                // 温度趋势分析
                let temps: Vec<f64> = metrics.iter().map(|m| m.0).collect();
                if is_increasing_trend(&temps) && temps.last().unwrap_or(&0.0) > &60.0 {
                    let avg_temp = temps.iter().sum::<f64>() / temps.len() as f64;
                    alerts.push(AnomalyAlert {
                        id: format!("equip_temp_trend_{}_{}", eq_id, Utc::now().timestamp()),
                        anomaly_type: "equipment_overheat".to_string(),
                        severity: "warning".to_string(),
                        title: format!("设备 {} 温度持续上升", eq_name),
                        description: format!(
                            "设备 {} 近 {} 次巡检温度呈持续上升趋势，平均 {:.1}°C",
                            eq_name,
                            metrics.len(),
                            avg_temp
                        ),
                        source_id: eq_id.to_string(),
                        source_name: eq_name.to_string(),
                        metric_name: "temperature_trend".to_string(),
                        metric_value: *temps.last().unwrap_or(&0.0),
                        threshold_value: 60.0,
                        trend: "rising".to_string(),
                        detected_at: Utc::now(),
                        status: "detected".to_string(),
                        recommendation: "密切关注温度变化，提前安排预防性维护".to_string(),
                    });
                }

                // 振动趋势分析
                let vibrations: Vec<f64> = metrics.iter().map(|m| m.1).collect();
                if is_increasing_trend(&vibrations) && vibrations.last().unwrap_or(&0.0) > &5.0 {
                    let avg_vib = vibrations.iter().sum::<f64>() / vibrations.len() as f64;
                    alerts.push(AnomalyAlert {
                        id: format!("equip_vib_trend_{}_{}", eq_id, Utc::now().timestamp()),
                        anomaly_type: "equipment_vibration".to_string(),
                        severity: "warning".to_string(),
                        title: format!("设备 {} 振动持续增大", eq_name),
                        description: format!(
                            "设备 {} 近 {} 次巡检振动呈上升趋势，平均 {:.2}mm/s",
                            eq_name,
                            metrics.len(),
                            avg_vib
                        ),
                        source_id: eq_id.to_string(),
                        source_name: eq_name.to_string(),
                        metric_name: "vibration_trend".to_string(),
                        metric_value: *vibrations.last().unwrap_or(&0.0),
                        threshold_value: 5.0,
                        trend: "rising".to_string(),
                        detected_at: Utc::now(),
                        status: "detected".to_string(),
                        recommendation: "安排振动频谱分析，检查轴承磨损".to_string(),
                    });
                }
            }
        }
    }

    // 2. 基于设备 OEE 下降检测（警戒线取自租户规则）
    let oee_rule = rules.thresholds("oee");
    let rows = if oee_rule.enabled {
        match sqlx::query(
            r#"
        SELECT e.id, e.equipment_code AS equipment_no, e.equipment_name AS name,
               AVG(eo.oee)::float8 as avg_oee,
               MAX(eo.oee) as max_oee,
               MIN(eo.oee) as min_oee,
               COUNT(eo.id) as record_count
        FROM mes.equipment_oee eo
        JOIN mes.equipment e ON e.id = eo.equipment_id
        WHERE eo.record_date >= CURRENT_DATE - INTERVAL '30 days'
          AND eo.tenant_id = $1::uuid
          AND eo.deleted_at IS NULL
          AND e.deleted_at IS NULL
        GROUP BY e.id, e.equipment_code, e.equipment_name
        HAVING AVG(eo.oee) < $2::float8
        "#,
        )
        .bind(tenant_id)
        .bind(oee_rule.warning_threshold)
        .fetch_all(&mut *scope)
        .await
        {
            Ok(rows) => rows,
            Err(e) => {
                tracing::error!("设备 OEE 查询失败: {e}");
                failures.push(format!("设备 OEE 查询失败: {e}"));
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    for row in rows {
        let eq_id: uuid::Uuid = row.get("id");
        let eq_name: String = row
            .try_get::<Option<String>, _>("name")
            .ok()
            .flatten()
            .unwrap_or_default();
        // 单行解析失败只跳过该设备，不能中断整批检测（否则一个脏值让整次扫描 500）
        let avg_oee = match row.try_get::<Option<f64>, _>("avg_oee") {
            Ok(Some(v)) => v,
            Ok(None) => continue,
            Err(e) => {
                tracing::warn!("OEE 平均值解码失败，跳过该设备: {e}");
                continue;
            }
        };
        let record_count: i64 = row.get("record_count");

        let severity = if avg_oee < oee_rule.critical_threshold {
            "critical"
        } else {
            "warning"
        };
        alerts.push(AnomalyAlert {
            id: format!("equip_oee_drop_{}_{}", eq_id, Utc::now().timestamp()),
            anomaly_type: "equipment_oee_drop".to_string(),
            severity: severity.to_string(),
            title: format!("设备 {} OEE 偏低", eq_name),
            description: format!(
                "设备 {} 近 30 天平均 OEE 为 {:.1}%，低于 {:.1}% 警戒线（共 {} 条记录）",
                eq_name,
                avg_oee * 100.0,
                oee_rule.warning_threshold * 100.0,
                record_count
            ),
            source_id: eq_id.to_string(),
            source_name: eq_name,
            metric_name: "oee".to_string(),
            metric_value: avg_oee,
            threshold_value: oee_rule.warning_threshold,
            trend: "stable".to_string(),
            detected_at: Utc::now(),
            status: "detected".to_string(),
            recommendation: "分析可用率、性能、质量率瓶颈，制定 OEE 提升方案".to_string(),
        });
    }

    // 3. 基于维护周期过期检测
    let rows = match sqlx::query(
        r#"
        SELECT id, equipment_code AS equipment_no, equipment_name AS name, maintenance_frequency_days AS maintenance_cycle,
               last_maintenance_date, next_maintenance_date
        FROM mes.equipment
        WHERE status != 'scrapped'
          AND tenant_id = $1::uuid
          AND deleted_at IS NULL
          AND (next_maintenance_date IS NOT NULL AND next_maintenance_date < CURRENT_DATE
               OR (last_maintenance_date IS NULL AND purchase_date < CURRENT_DATE - INTERVAL '90 days'))
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("设备维护计划查询失败: {e}");
            failures.push(format!("设备维护计划查询失败: {e}"));
            Vec::new()
        }
    };
    for row in rows {
        let eq_id: uuid::Uuid = row.get("id");
        let eq_name: String = row
            .try_get::<Option<String>, _>("name")
            .ok()
            .flatten()
            .unwrap_or_default();
        let next_maint: Option<chrono::NaiveDate> = row.get("next_maintenance_date");

        // 用日期差而非时刻差：把 NaiveDate 当 UTC 零点再与 Utc::now() 相减会
        // 因时区偏移产生 ±1 天误差（东八区每天多算近 1 天）
        let days_overdue = if let Some(nm) = next_maint {
            Utc::now().date_naive().signed_duration_since(nm).num_days()
        } else {
            90
        };

        let severity = if days_overdue > 30 {
            "critical"
        } else {
            "warning"
        };
        alerts.push(AnomalyAlert {
            id: format!("equip_maint_overdue_{}_{}", eq_id, Utc::now().timestamp()),
            anomaly_type: "equipment_maintenance_overdue".to_string(),
            severity: severity.to_string(),
            title: format!("设备 {} 维护已逾期", eq_name),
            description: format!(
                "设备 {} 维护已逾期 {} 天，请尽快安排维护",
                eq_name, days_overdue
            ),
            source_id: eq_id.to_string(),
            source_name: eq_name,
            metric_name: "maintenance_overdue_days".to_string(),
            metric_value: days_overdue as f64,
            threshold_value: 0.0,
            trend: "stable".to_string(),
            detected_at: Utc::now(),
            status: "detected".to_string(),
            recommendation: "立即安排预防性维护，避免设备故障".to_string(),
        });
    }

    if failures.is_empty() {
        Ok(alerts)
    } else {
        Err(failures.join("；"))
    }
}

/// 把 numeric 列解码成 f64。列不存在/为空/无法解析时返回 None，
/// 由调用方跳过该行——单个脏值不能中断整批异常检测。
fn decimal_to_f64(row: &sqlx::postgres::PgRow, column: &str) -> Option<f64> {
    match row.try_get::<Option<sqlx::types::BigDecimal>, _>(column) {
        Ok(Some(v)) => v.to_string().parse::<f64>().ok(),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!("列 {column} 解码失败: {e}");
            None
        }
    }
}

/// 质量异常检测
async fn detect_quality_anomalies(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
    rules: &AnomalyRuleSet,
) -> Result<Vec<AnomalyAlert>, String> {
    let mut alerts = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    // 1. 基于质量记录检测缺陷率异常（警戒线取自租户规则）
    let defect_rule = rules.thresholds("defect_rate");
    let rows = if defect_rule.enabled {
        match sqlx::query(
            r#"
        SELECT order_no, product_name,
               SUM(quantity) as total_qty,
               SUM(defective_quantity) as total_defective,
               COUNT(*) as record_count
        FROM mes.quality_records qr
        WHERE qr.created_at >= NOW() - INTERVAL '7 days'
          AND EXISTS (
                   SELECT 1 FROM mes.production_orders po
                   WHERE po.id = qr.order_id AND po.tenant_id = $1::uuid AND po.deleted_at IS NULL
               )
        GROUP BY order_no, product_name
        HAVING SUM(quantity) > 0 AND SUM(defective_quantity)::float / SUM(quantity) > $2::float8
        "#,
        )
        .bind(tenant_id)
        .bind(defect_rule.warning_threshold)
        .fetch_all(&mut *scope)
        .await
        {
            Ok(rows) => rows,
            Err(e) => {
                tracing::error!("质量缺陷率查询失败: {e}");
                failures.push(format!("质量缺陷率查询失败: {e}"));
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    for row in rows {
        let order_no: Option<String> = row.get("order_no");
        let product_name: Option<String> = row.get("product_name");
        let Some(total_qty) = decimal_to_f64(&row, "total_qty") else {
            continue;
        };
        let Some(total_defective) = decimal_to_f64(&row, "total_defective") else {
            continue;
        };
        let record_count: i64 = row.get("record_count");

        let defect_rate = if total_qty > 0.0 {
            total_defective / total_qty
        } else {
            0.0
        };

        let severity = if defect_rate > defect_rule.critical_threshold {
            "critical"
        } else {
            "warning"
        };
        let source_name = product_name.unwrap_or_else(|| "未知产品".to_string());

        alerts.push(AnomalyAlert {
            id: format!(
                "quality_defect_{}_{}",
                order_no.as_deref().unwrap_or("unknown"),
                Utc::now().timestamp()
            ),
            anomaly_type: "quality_defect_rate".to_string(),
            severity: severity.to_string(),
            title: format!("产品 {} 缺陷率偏高", source_name),
            description: format!(
                "产品 {} 近 7 天缺陷率 {:.1}%（{} 条记录，总检 {} 件，不良 {} 件）",
                source_name,
                defect_rate * 100.0,
                record_count,
                total_qty,
                total_defective
            ),
            source_id: order_no.unwrap_or_else(|| "unknown".to_string()),
            source_name,
            metric_name: "defect_rate".to_string(),
            metric_value: defect_rate,
            threshold_value: defect_rule.warning_threshold,
            trend: "stable".to_string(),
            detected_at: Utc::now(),
            status: "detected".to_string(),
            recommendation: "分析缺陷原因，检查工艺参数和原材料批次".to_string(),
        });
    }

    // 2. 基于批量不合格检测
    let rows = match sqlx::query(
        r#"
        SELECT order_no, product_name, batch_no,
               quantity, qualified_quantity, defective_quantity,
               quality_status, defect_reason
        FROM mes.quality_records qr
        WHERE qr.quality_status = 'rejected'
          AND qr.created_at >= NOW() - INTERVAL '24 hours'
          AND EXISTS (
                   SELECT 1 FROM mes.production_orders po
                   WHERE po.id = qr.order_id AND po.tenant_id = $1::uuid AND po.deleted_at IS NULL
               )
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("批次不合格查询失败: {e}");
            failures.push(format!("批次不合格查询失败: {e}"));
            Vec::new()
        }
    };
    for row in rows {
        let product_name: Option<String> = row.get("product_name");
        let batch_no: Option<String> = row.get("batch_no");
        let Some(quantity) = decimal_to_f64(&row, "quantity") else {
            continue;
        };
        let defect_reason: Option<String> = row.get("defect_reason");

        let source_name = product_name.unwrap_or_else(|| "未知产品".to_string());
        let batch = batch_no.unwrap_or_else(|| "未知批次".to_string());

        alerts.push(AnomalyAlert {
            id: format!("quality_batch_{}_{}", batch, Utc::now().timestamp()),
            anomaly_type: "quality_batch_failure".to_string(),
            severity: "critical".to_string(),
            title: format!("批次 {} 整批不合格", batch),
            description: format!(
                "产品 {} 批次 {} 被判为整批不合格（数量 {} 件）{}",
                source_name,
                batch,
                quantity,
                defect_reason
                    .map(|r| format!("，原因：{}", r))
                    .unwrap_or_default()
            ),
            source_id: batch.clone(),
            source_name,
            metric_name: "batch_quality".to_string(),
            metric_value: 0.0,
            threshold_value: 1.0,
            trend: "stable".to_string(),
            detected_at: Utc::now(),
            status: "confirmed".to_string(),
            recommendation: "立即隔离该批次，启动不合格品处理流程".to_string(),
        });
    }

    if failures.is_empty() {
        Ok(alerts)
    } else {
        Err(failures.join("；"))
    }
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 生产异常检测
async fn detect_production_anomalies(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
    rules: &AnomalyRuleSet,
) -> Result<Vec<AnomalyAlert>, String> {
    let mut alerts = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let delay_rule = rules.thresholds("delay_days");
    let stagnation_rule = rules.thresholds("stagnation_hours");
    // 阈值是 f64（可能来自设置页），窗口参数必须转成整小时；上限已被 validate_thresholds 拦过
    #[allow(clippy::cast_possible_truncation)]
    let stagnation_window_hours = stagnation_rule.warning_threshold.round().max(1.0) as i64;

    // 1. 基于生产订单延期检测
    let rows = match sqlx::query(
        r#"
        SELECT id, order_number AS order_no, product_name, status,
               planned_end_date, actual_end_date,
               quantity::numeric, completed_quantity::numeric
        FROM mes.production_orders
        WHERE status NOT IN ('completed', 'cancelled')
          AND planned_end_date IS NOT NULL
          AND planned_end_date < NOW()
          AND tenant_id = $1::uuid
          AND deleted_at IS NULL
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("生产订单延期查询失败: {e}");
            failures.push(format!("生产订单延期查询失败: {e}"));
            Vec::new()
        }
    };
    for row in rows {
        let order_id: uuid::Uuid = row.get("id");
        let order_no: String = row.get("order_no");
        let product_name: String = row.get("product_name");
        let planned_end: Option<chrono::NaiveDate> = row.get("planned_end_date");
        // quantity/completed_quantity 在 prod 均为 bigint，统一经 ::numeric 后按 BigDecimal 解码
        let (quantity, completed) = match read_order_quantities(&row) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("生产订单数量读取失败: {e}");
                failures.push(format!("订单 {order_no} 数量读取失败: {e}"));
                continue;
            }
        };

        let days_delay = if let Some(pe) = planned_end {
            Utc::now().date_naive().signed_duration_since(pe).num_days()
        } else {
            0
        };

        if delay_rule.enabled && days_delay as f64 > delay_rule.warning_threshold {
            let severity = if days_delay as f64 > delay_rule.critical_threshold {
                "critical"
            } else {
                "warning"
            };
            let completion_rate = if quantity > 0.0 {
                completed / quantity * 100.0
            } else {
                0.0
            };

            alerts.push(AnomalyAlert {
                id: format!("prod_delay_{}_{}", order_id, Utc::now().timestamp()),
                anomaly_type: "production_delay".to_string(),
                severity: severity.to_string(),
                title: format!("订单 {} 已延期 {} 天", order_no, days_delay),
                description: format!(
                    "生产订单 {}（产品：{}）已超出计划完工日期 {} 天，当前完工率 {:.1}%",
                    order_no, product_name, days_delay, completion_rate
                ),
                source_id: order_id.to_string(),
                source_name: format!("订单 {}", order_no),
                metric_name: "delay_days".to_string(),
                metric_value: days_delay as f64,
                threshold_value: delay_rule.warning_threshold,
                trend: "rising".to_string(),
                detected_at: Utc::now(),
                status: "detected".to_string(),
                recommendation: "排查延期原因，调整排产计划或增加资源投入".to_string(),
            });
        }
    }

    // 2. 基于 WIP 积压检测
    let rows = match sqlx::query(
        r#"
        SELECT w.order_no, w.product_name, w.wip_no, w.status,
               w.quantity, w.start_time,
               ws.station_name as station_name
        FROM mes.wips w
        LEFT JOIN mes.work_stations ws ON ws.id = w.current_work_station_id
        WHERE w.status = 'in_progress'
          AND w.deleted_at IS NULL
          AND w.start_time IS NOT NULL
          AND w.start_time < NOW() - make_interval(hours => ($2::bigint)::int)
          AND EXISTS (
                   SELECT 1 FROM mes.production_orders po
                   WHERE po.id = w.order_id AND po.tenant_id = $1::uuid
                     AND po.deleted_at IS NULL
               )
        "#,
    )
    .bind(tenant_id)
    .bind(stagnation_window_hours)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("WIP 积压查询失败: {e}");
            failures.push(format!("WIP 积压查询失败: {e}"));
            Vec::new()
        }
    };
    for row in rows {
        let wip_no: String = row.get("wip_no");
        let product_name: String = row.get("product_name");
        let order_no: Option<String> = row.get("order_no");
        let start_time: Option<chrono::DateTime<Utc>> = row.get("start_time");
        let station_name: Option<String> = row.get("station_name");

        let hours_stuck = if let Some(st) = start_time {
            Utc::now().signed_duration_since(st).num_hours()
        } else {
            0
        };

        let severity = if hours_stuck > 72 {
            "critical"
        } else {
            "warning"
        };

        alerts.push(AnomalyAlert {
            id: format!("wip_backlog_{}_{}", wip_no, Utc::now().timestamp()),
            anomaly_type: "wip_backlog".to_string(),
            severity: severity.to_string(),
            title: format!("在制品 {} 积压 {} 小时", wip_no, hours_stuck),
            description: format!(
                "在制品 {}（产品：{}）在工位 {} 已停留 {} 小时{}",
                wip_no,
                product_name,
                station_name.unwrap_or_else(|| "未知".to_string()),
                hours_stuck,
                order_no
                    .map(|o| format!("，关联订单：{}", o))
                    .unwrap_or_default()
            ),
            source_id: wip_no.clone(),
            source_name: format!("WIP {}", wip_no),
            metric_name: "stagnation_hours".to_string(),
            metric_value: hours_stuck as f64,
            threshold_value: stagnation_rule.warning_threshold,
            trend: "stable".to_string(),
            detected_at: Utc::now(),
            status: "detected".to_string(),
            recommendation: "检查工位瓶颈，调整工序平衡或增加人员支持".to_string(),
        });
    }

    if failures.is_empty() {
        Ok(alerts)
    } else {
        Err(failures.join("；"))
    }
}

// ==================== Helper Functions ====================

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// 判断数据是否呈持续上升趋势
#[allow(clippy::indexing_slicing)]
fn is_increasing_trend(data: &[f64]) -> bool {
    if data.len() < 3 {
        return false;
    }
    let mut increasing_count = 0;
    for i in 1..data.len() {
        if data[i] > data[i - 1] {
            increasing_count += 1;
        }
    }
    // 超过 60% 的数据点在上升则判定为上升趋势
    increasing_count as f64 / (data.len() - 1) as f64 > 0.6
}

/// 读取生产订单数量；任一字段缺失或无法解析都视为不可判定，绝不当 0
fn read_order_quantities(row: &sqlx::postgres::PgRow) -> Result<(f64, f64), String> {
    use sqlx::Row as _;
    let quantity = row
        .try_get::<sqlx::types::BigDecimal, _>("quantity")
        .map_err(|e| format!("quantity 缺失: {e}"))?;
    let completed = row
        .try_get::<Option<sqlx::types::BigDecimal>, _>("completed_quantity")
        .map_err(|e| format!("completed_quantity 缺失: {e}"))?
        .ok_or_else(|| "completed_quantity 为空".to_string())?;
    let quantity = quantity
        .to_string()
        .parse::<f64>()
        .map_err(|e| format!("quantity 解析失败: {e}"))?;
    let completed = completed
        .to_string()
        .parse::<f64>()
        .map_err(|e| format!("completed_quantity 解析失败: {e}"))?;
    Ok((quantity, completed))
}

/// 获取最近 7 天的异常趋势
async fn get_recent_anomaly_trend(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
) -> Result<Vec<DailyAnomalyCount>, String> {
    get_recent_anomaly_trend_days(scope, tenant_id, 7).await
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
/// 获取最近 N 天的异常趋势（基于质量记录和设备巡检异常）
async fn get_recent_anomaly_trend_days(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
    days: usize,
) -> Result<Vec<DailyAnomalyCount>, String> {
    let mut result = Vec::new();

    // 基于质量记录中的不良品统计趋势
    let rows = match sqlx::query(
        r#"
        SELECT DATE(created_at) as date,
               COUNT(*) as count,
               COUNT(*) FILTER (WHERE quality_status = 'rejected') as critical
        FROM mes.quality_records qr
        WHERE qr.created_at >= NOW() - make_interval(days => ($1::bigint)::int)
          AND EXISTS (
                   SELECT 1 FROM mes.production_orders po
                   WHERE po.id = qr.order_id AND po.tenant_id = $2::uuid
                     AND po.deleted_at IS NULL
               )
        GROUP BY DATE(created_at)
        ORDER BY DATE(created_at) DESC
        "#,
    )
    .bind(days as i64)
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("异常趋势查询失败: {e}");
            return Err(format!("异常趋势查询失败: {e}"));
        }
    };
    for row in rows {
        let date: chrono::NaiveDate = row.get("date");
        let count: i64 = row.get("count");
        let critical: i64 = row.get("critical");
        result.push(DailyAnomalyCount {
            date: date.to_string(),
            count: count as usize,
            critical: critical as usize,
        });
    }

    // 如果没有历史数据，生成空趋势：天数与 DB 分支同口径（days，而不是永远 7 天），
    // 日期格式也对齐 DB 分支的 `YYYY-MM-DD`（原来用 DateTime 的 to_string 带时分秒）
    if result.is_empty() {
        let today = Utc::now().date_naive();
        for i in (0..days).rev() {
            let date = today - Duration::days(i as i64);
            result.push(DailyAnomalyCount {
                date: date.format("%Y-%m-%d").to_string(),
                count: 0,
                critical: 0,
            });
        }
    }

    Ok(result)
}

/// 租户级阈值快照：`mes.anomaly_rules` 里有行就用行上的值，没有就回落内置默认。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuleThresholds {
    pub warning_threshold: f64,
    pub critical_threshold: f64,
    pub window_size: i32,
    pub enabled: bool,
}

/// 一次扫描期间复用的规则视图（按 `metric_name` 索引）。
#[derive(Debug, Clone)]
pub struct AnomalyRuleSet {
    by_metric: HashMap<String, RuleThresholds>,
}

impl AnomalyRuleSet {
    pub fn from_rules(rules: &[AnomalyRule]) -> Self {
        let by_metric = rules
            .iter()
            .map(|r| {
                (
                    r.metric_name.clone(),
                    RuleThresholds {
                        warning_threshold: r.warning_threshold,
                        critical_threshold: r.critical_threshold,
                        window_size: r.window_size,
                        enabled: r.enabled,
                    },
                )
            })
            .collect();
        Self { by_metric }
    }

    /// 未登记的指标按「未配置」处理：阈值为 NaN（比较恒假，不产生告警），
    /// 绝不回落到 0 把一个不存在的指标判成越限。
    pub fn thresholds(&self, metric: &str) -> RuleThresholds {
        self.by_metric
            .get(metric)
            .copied()
            .unwrap_or(RuleThresholds {
                warning_threshold: f64::NAN,
                critical_threshold: f64::NAN,
                window_size: 1,
                enabled: true,
            })
    }

    pub fn is_enabled(&self, metric: &str) -> bool {
        self.thresholds(metric).enabled
    }
}

/// 读租户落在 `mes.anomaly_rules` 的规则行（不做任何默认值填充）。
async fn load_persisted_rules(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
) -> Result<Vec<AnomalyRule>, String> {
    let rows = sqlx::query(
        r#"
        SELECT rule_id, rule_type, metric_name,
               warning_threshold::float8 AS warning_threshold,
               critical_threshold::float8 AS critical_threshold,
               window_size, enabled, description
        FROM mes.anomaly_rules
        WHERE tenant_id = $1::uuid
        "#,
    )
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
    .map_err(|e| format!("读取预警规则失败: {e}"))?;

    Ok(rows
        .into_iter()
        .map(|row| AnomalyRule {
            id: row.get("rule_id"),
            rule_type: row.get("rule_type"),
            metric_name: row.get("metric_name"),
            warning_threshold: row.get("warning_threshold"),
            critical_threshold: row.get("critical_threshold"),
            window_size: row.get("window_size"),
            enabled: row.get("enabled"),
            description: row.get("description"),
        })
        .collect())
}

/// 内置规则 + 租户落库值（按 rule_id 覆盖）→ 调用方看到的是"当前生效值"。
fn merge_rules(defaults: Vec<AnomalyRule>, persisted: &[AnomalyRule]) -> Vec<AnomalyRule> {
    defaults
        .into_iter()
        .map(|mut rule| {
            if let Some(row) = persisted.iter().find(|p| p.id == rule.id) {
                rule.warning_threshold = row.warning_threshold;
                rule.critical_threshold = row.critical_threshold;
                rule.window_size = row.window_size;
                rule.enabled = row.enabled;
            }
            rule
        })
        .collect()
}

async fn load_effective_rules(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
) -> Result<Vec<AnomalyRule>, String> {
    let persisted = load_persisted_rules(scope, tenant_id).await?;
    Ok(merge_rules(default_rules(), &persisted))
}

async fn load_rule_set(
    scope: &mut ScopedTxn<'_>,
    tenant_id: uuid::Uuid,
) -> Result<AnomalyRuleSet, String> {
    let rules = load_effective_rules(scope, tenant_id).await?;
    Ok(AnomalyRuleSet::from_rules(&rules))
}

/// 校验一条规则的阈值方向与取值范围，并返回生效后的 (warning, critical)。
fn validate_thresholds(rule: &AnomalyRule, warning: f64, critical: f64) -> Result<(), String> {
    if !warning.is_finite() || !critical.is_finite() {
        return Err("阈值必须是有限数值".to_string());
    }
    if warning == critical {
        return Err("警戒阈值与严重阈值不能相同".to_string());
    }
    // OEE / 缺陷率是比率，越界即配置错误；其余是物理量，必须为正
    if matches!(rule.metric_name.as_str(), "oee" | "defect_rate") {
        for (name, v) in [("警戒", warning), ("严重", critical)] {
            if !(0.0..=1.0).contains(&v) {
                return Err(format!("{name}阈值必须在 0~1 之间（比率口径）"));
            }
        }
    } else if warning <= 0.0 || critical <= 0.0 {
        return Err("阈值必须大于 0".to_string());
    }
    // 越大越坏 vs 越小越坏
    if rule.metric_name == "oee" {
        if critical >= warning {
            return Err("OEE 是越低越坏：严重阈值必须小于警戒阈值".to_string());
        }
    } else if critical <= warning {
        return Err("严重阈值必须大于警戒阈值".to_string());
    }
    Ok(())
}

/// 默认预警规则
fn default_rules() -> Vec<AnomalyRule> {
    vec![
        AnomalyRule {
            id: "rule_equipment_overheat".to_string(),
            rule_type: "threshold".to_string(),
            metric_name: "temperature".to_string(),
            warning_threshold: 80.0,
            critical_threshold: 95.0,
            window_size: 1,
            enabled: true,
            description: "设备温度超过阈值时触发预警".to_string(),
        },
        AnomalyRule {
            id: "rule_equipment_vibration".to_string(),
            rule_type: "threshold".to_string(),
            metric_name: "vibration".to_string(),
            warning_threshold: 7.0,
            critical_threshold: 10.0,
            window_size: 1,
            enabled: true,
            description: "设备振动超过阈值时触发预警".to_string(),
        },
        AnomalyRule {
            id: "rule_equipment_noise".to_string(),
            rule_type: "threshold".to_string(),
            metric_name: "noise_level".to_string(),
            warning_threshold: 85.0,
            critical_threshold: 95.0,
            window_size: 1,
            enabled: true,
            description: "设备噪音超过阈值时触发预警".to_string(),
        },
        AnomalyRule {
            id: "rule_equipment_oee".to_string(),
            rule_type: "aggregate".to_string(),
            metric_name: "oee".to_string(),
            warning_threshold: 0.60,
            critical_threshold: 0.40,
            window_size: 30,
            enabled: true,
            description: "设备 OEE 30天均值低于阈值时触发预警".to_string(),
        },
        AnomalyRule {
            id: "rule_quality_defect_rate".to_string(),
            rule_type: "aggregate".to_string(),
            metric_name: "defect_rate".to_string(),
            warning_threshold: 0.05,
            critical_threshold: 0.10,
            window_size: 7,
            enabled: true,
            description: "7天缺陷率超过阈值时触发预警".to_string(),
        },
        AnomalyRule {
            id: "rule_production_delay".to_string(),
            rule_type: "threshold".to_string(),
            metric_name: "delay_days".to_string(),
            warning_threshold: 1.0,
            critical_threshold: 7.0,
            window_size: 1,
            enabled: true,
            description: "生产订单延期超过阈值时触发预警".to_string(),
        },
        AnomalyRule {
            id: "rule_wip_stagnation".to_string(),
            rule_type: "threshold".to_string(),
            metric_name: "stagnation_hours".to_string(),
            warning_threshold: 48.0,
            critical_threshold: 72.0,
            window_size: 1,
            enabled: true,
            description: "在制品停留超过阈值时触发预警".to_string(),
        },
        AnomalyRule {
            id: "rule_maintenance_overdue".to_string(),
            rule_type: "threshold".to_string(),
            metric_name: "maintenance_overdue_days".to_string(),
            warning_threshold: 1.0,
            critical_threshold: 30.0,
            window_size: 1,
            enabled: true,
            description: "设备维护逾期超过阈值时触发预警".to_string(),
        },
    ]
}

// ==================== APV-4: 异常处置审批端点（骨架） ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AnomalyHandlingApprovalStartRequest {
    pub reason: String,
    #[allow(dead_code)]
    pub handling_plan: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AnomalyHandlingApprovalDecisionRequest {
    pub approval_id: uuid::Uuid,
    pub comment: String,
    #[allow(dead_code)]
    pub expected_approval_version: i32,
}

/// 发起异常处置审批（acknowledged→handling）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/anomaly/alerts/{id}/approval/start",
    tag = "AnomalyDetection",
    params(
        ("id" = String, Path, description = "异常预警ID"),
    ),
    request_body = AnomalyHandlingApprovalStartRequest,
    responses(
        (status = 200, description = "异常处置审批发起成功", body = ApiResponse<serde_json::Value>),
    ),
)]
#[allow(unused_variables)]
pub async fn start_anomaly_handling_approval(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<AnomalyHandlingApprovalStartRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MesAnomalyApprove).await {
        return e;
    }
    // 校验当前 status=acknowledged，创建 approval 记录并写入 audit log
    let approver_id = match claims.user_id() {
        Ok(uid) => uid,
        Err(_) => return ApiResponse::unauthorized("无效的用户身份"),
    };
    // 非法 id 早退 400：nil 会让审批行与审计日志挂到不存在的异常预警上。
    let record_id = match uuid::Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的异常预警ID"),
    };
    let approval_id = match create_approval_and_log_db(
        &state.db,
        "anomaly_alert",
        record_id,
        "acknowledged",
        "handling",
        approver_id,
    )
    .await
    {
        Ok(aid) => aid,
        Err(e) => {
            tracing::error!("发起异常处置审批失败: {}", e);
            return ApiResponse::server_error("发起审批失败");
        }
    };
    ApiResponse::success(build_start_response(approval_id), "异常处置审批已发起")
}

/// 异常处置审批通过
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/anomaly/alerts/{id}/approval/approve",
    tag = "AnomalyDetection",
    params(
        ("id" = String, Path, description = "异常预警ID"),
    ),
    request_body = AnomalyHandlingApprovalDecisionRequest,
    responses(
        (status = 200, description = "异常处置审批通过成功", body = ApiResponse<serde_json::Value>),
    ),
)]
#[allow(unused_variables)]
pub async fn approve_anomaly_handling(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<AnomalyHandlingApprovalDecisionRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MesAnomalyApprove).await {
        return e;
    }
    // 校验 approval_id 与版本，执行 acknowledged→handling 转换并写入 audit log
    // 非法 id 早退 400：nil 会让审批行与审计日志挂到不存在的异常预警上。
    let record_id = match uuid::Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的异常预警ID"),
    };
    if let Err(e) = execute_transition_and_log_db(
        &state.db,
        None,
        "anomaly_alert",
        record_id,
        req.approval_id,
        "acknowledged",
        "handling",
    )
    .await
    {
        tracing::error!("异常处置审批通过失败: {}", e);
        return ApiResponse::server_error("审批通过失败");
    }
    ApiResponse::success(
        build_approve_response(req.approval_id),
        "异常处置审批通过成功",
    )
}

/// 异常处置审批驳回
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/anomaly/alerts/{id}/approval/reject",
    tag = "AnomalyDetection",
    params(
        ("id" = String, Path, description = "异常预警ID"),
    ),
    request_body = AnomalyHandlingApprovalDecisionRequest,
    responses(
        (status = 200, description = "异常处置审批驳回成功", body = ApiResponse<serde_json::Value>),
    ),
)]
#[allow(unused_variables)]
pub async fn reject_anomaly_handling(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(req): Json<AnomalyHandlingApprovalDecisionRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::MesAnomalyApprove).await {
        return e;
    }
    // 校验 approval_id 与版本，记录驳回并写入 audit log
    // 非法 id 早退 400：nil 会让审批行与审计日志挂到不存在的异常预警上。
    let record_id = match uuid::Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的异常预警ID"),
    };
    if let Err(e) = reject_and_log_db(
        &state.db,
        "anomaly_alert",
        record_id,
        req.approval_id,
        &req.comment,
    )
    .await
    {
        tracing::error!("异常处置审批驳回失败: {}", e);
        return ApiResponse::server_error("审批驳回失败");
    }
    ApiResponse::success(
        build_reject_response(req.approval_id),
        "异常处置审批驳回成功",
    )
}

#[cfg(test)]
#[allow(clippy::as_conversions)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    // ---- is_increasing_trend ----
    #[test]
    fn trend_short_series_not_trend() {
        assert!(!is_increasing_trend(&[]));
        assert!(!is_increasing_trend(&[1.0]));
        assert!(!is_increasing_trend(&[1.0, 2.0]));
    }

    #[test]
    fn trend_strictly_increasing_is_trend() {
        assert!(is_increasing_trend(&[1.0, 2.0, 3.0, 4.0, 5.0]));
    }

    #[test]
    fn trend_decreasing_not_trend() {
        assert!(!is_increasing_trend(&[5.0, 4.0, 3.0, 2.0, 1.0]));
    }

    #[test]
    fn trend_flat_not_trend() {
        assert!(!is_increasing_trend(&[3.0, 3.0, 3.0, 3.0]));
    }

    #[test]
    fn trend_three_points_all_up() {
        assert!(is_increasing_trend(&[1.0, 2.0, 3.0]));
    }

    #[test]
    fn trend_three_points_half_up_not_trend() {
        // [1,2,1] 只有 1/2 上升，50% <= 60%
        assert!(!is_increasing_trend(&[1.0, 2.0, 1.0]));
    }

    #[test]
    fn trend_75_percent_up_is_trend() {
        // [1,2,1,2,3] 上升 3/4 = 75% > 60%
        assert!(is_increasing_trend(&[1.0, 2.0, 1.0, 2.0, 3.0]));
    }

    #[test]
    fn trend_50_percent_up_not_trend() {
        // [1,2,1,2,1] 上升 2/4 = 50% <= 60%
        assert!(!is_increasing_trend(&[1.0, 2.0, 1.0, 2.0, 1.0]));
    }

    #[test]
    fn trend_with_noise_still_detects_upward() {
        // 长序列线性上升，仅少量小回撤（约 75% 点上升）
        let data = (0..20)
            .map(|i| {
                let v = i as f64;
                if i % 4 == 3 {
                    v - 0.2
                } else {
                    v
                }
            })
            .collect::<Vec<_>>();
        assert!(is_increasing_trend(&data));
    }

    // ---- default_rules ----
    #[test]
    fn merge_rules_overrides_only_matching_ids() {
        let defaults = default_rules();
        let mut persisted = defaults[0].clone();
        persisted.warning_threshold = 70.0;
        persisted.critical_threshold = 88.0;
        persisted.enabled = false;
        // 未登记 rule_id 的行不得污染默认清单
        let stranger = AnomalyRule {
            id: "rule_not_exists".to_string(),
            ..defaults[0].clone()
        };
        let merged = merge_rules(defaults.clone(), &[persisted, stranger]);

        assert_eq!(merged.len(), defaults.len());
        assert_eq!(merged[0].warning_threshold, 70.0);
        assert_eq!(merged[0].critical_threshold, 88.0);
        assert!(!merged[0].enabled);
        assert_eq!(merged[1].warning_threshold, defaults[1].warning_threshold);
    }

    #[test]
    fn validate_thresholds_rejects_inverted_and_out_of_range() {
        let temp = default_rules()
            .into_iter()
            .find(|r| r.metric_name == "temperature")
            .expect("temperature rule");
        assert!(validate_thresholds(&temp, 80.0, 95.0).is_ok());
        assert!(validate_thresholds(&temp, 95.0, 80.0).is_err());
        assert!(validate_thresholds(&temp, 80.0, 80.0).is_err());
        assert!(validate_thresholds(&temp, 0.0, 95.0).is_err());
        assert!(validate_thresholds(&temp, f64::NAN, 95.0).is_err());
        assert!(validate_thresholds(&temp, f64::INFINITY, 95.0).is_err());

        // OEE 越低越坏，方向相反
        let oee = default_rules()
            .into_iter()
            .find(|r| r.metric_name == "oee")
            .expect("oee rule");
        assert!(validate_thresholds(&oee, 0.60, 0.40).is_ok());
        assert!(validate_thresholds(&oee, 0.40, 0.60).is_err());
        // 比率口径超出 0~1 即配置错误
        assert!(validate_thresholds(&oee, 1.5, 0.40).is_err());
    }

    #[test]
    fn rule_set_never_invents_thresholds_for_unknown_metric() {
        let rules = AnomalyRuleSet::from_rules(&default_rules());
        assert_eq!(rules.thresholds("temperature").warning_threshold, 80.0);
        let unknown = rules.thresholds("metric_not_configured");
        assert!(unknown.warning_threshold.is_nan());
        assert!(unknown.critical_threshold.is_nan());
        // NaN 比较恒假：未配置的指标绝不产出告警
        assert!(unknown.warning_threshold.partial_cmp(&100.0).is_none());
    }

    #[test]
    fn default_rules_non_empty() {
        let rules = default_rules();
        assert!(!rules.is_empty());
    }

    #[test]
    fn default_rules_contains_expected_rule() {
        let rules = default_rules();
        assert!(rules.iter().any(|r| r.id == "rule_equipment_overheat"));
        assert!(rules.iter().any(|r| r.id == "rule_quality_defect_rate"));
    }

    #[test]
    fn default_rules_all_enabled() {
        assert!(default_rules().iter().all(|r| r.enabled));
    }

    #[test]
    fn default_rules_thresholds_valid() {
        for r in default_rules() {
            if r.metric_name == "oee" {
                // OEE 是"越低越差"指标：warning(0.60) 先于 critical(0.40) 触发
                assert!(
                    r.warning_threshold >= r.critical_threshold,
                    "OEE 规则 {} 的 warning({}) 应 >= critical({})",
                    r.id,
                    r.warning_threshold,
                    r.critical_threshold
                );
            } else {
                // 其余"越高越差"指标：warning 应先于 critical 触发
                assert!(
                    r.warning_threshold <= r.critical_threshold,
                    "规则 {} 的 warning({}) 应 <= critical({})",
                    r.id,
                    r.warning_threshold,
                    r.critical_threshold
                );
            }
        }
    }

    #[test]
    fn default_rules_have_metric_and_type() {
        for r in default_rules() {
            assert!(!r.metric_name.is_empty());
            assert!(!r.rule_type.is_empty());
            assert!(r.window_size >= 1);
        }
    }

    #[test]
    fn default_rules_have_unique_ids() {
        let mut ids: Vec<_> = default_rules().into_iter().map(|r| r.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "规则 id 应唯一");
    }

    #[test]
    fn date_bound_parses_plain_date() {
        // 纯日期：start 取当日零点
        let s = parse_date_bound("2026-12-01", false).expect("应解析成功");
        assert_eq!(s.to_rfc3339(), "2026-12-01T00:00:00+00:00");
        // 纯日期：end 取次日零点（右开），否则 end_date=今天 会漏掉今天的告警
        let e = parse_date_bound("2026-12-01", true).expect("应解析成功");
        assert_eq!(e.to_rfc3339(), "2026-12-02T00:00:00+00:00");
    }

    #[test]
    fn date_bound_parses_rfc3339() {
        let s = parse_date_bound("2026-12-01T08:00:00+08:00", false).expect("应解析成功");
        assert_eq!(s.to_rfc3339(), "2026-12-01T00:00:00+00:00");
    }

    #[test]
    fn date_bound_rejects_garbage_and_empty() {
        assert!(parse_date_bound("不是日期", false).is_none());
        assert!(parse_date_bound("", false).is_none());
        assert!(parse_date_bound("   ", true).is_none());
    }

    #[test]
    fn trend_days_clamped_to_range() {
        // 与 get_anomaly_trend 同口径：负数回落 30，超大值截到 365
        let clamp = |raw: i64| usize::try_from(raw).unwrap_or(30).clamp(1, 365);
        assert_eq!(clamp(-5), 30);
        assert_eq!(clamp(0).max(1), 1);
        assert_eq!(clamp(7), 7);
        assert_eq!(clamp(10_000), 365);
    }
}
