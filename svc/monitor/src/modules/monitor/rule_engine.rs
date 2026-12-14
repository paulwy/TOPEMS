//! 告警规则执行引擎
//!
//! 背景：`monitor.alert_rules` 此前只有 CRUD，没有任何评估循环——规则配好也不会产生告警；
//! `public.monitor_thresholds` 同理只有手动 `POST /thresholds/evaluate`。
//! 本模块补上后台评估：
//!   · 每 `MONITOR_RULE_EVAL_SECS`（默认 60s，最小 15s）扫一次启用的规则与阈值；
//!   · 指标只取真实数据源（`sys_sampler` 系统采集 / 服务自身计数器 / 连接池统计），
//!     没有数据源的指标（如 `response_time`）直接跳过并记日志，不拿 0 冒充；
//!   · 命中后按租户写 `public.alerts`；同一标题在抑制窗口内已有 active/acknowledged
//!     告警则跳过，避免每分钟刷屏；
//!   · 动作里 `webhook` 走真实 HTTP POST（仅 http/https，5s 超时），
//!     `email` / `sms` / `internal` 因服务内没有投递通道，只记日志不假装发送。

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use topems_shared_core::error::TopemsError;

use serde_json::Value;
use sqlx::Row;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::modules::monitor::sys_sampler;
use crate::shared::AppState;
use topems_shared_db::PLATFORM_TENANT_ID;

/// 默认评估间隔（秒）
const DEFAULT_INTERVAL_SECS: u64 = 60;
/// 最小评估间隔，防止 env 配成 1s 把库打满
const MIN_INTERVAL_SECS: u64 = 15;
/// 规则未配置抑制时长时的默认去重窗口（分钟）
const DEFAULT_DEDUP_MINUTES: i32 = 10;

/// 一条启用中的规则（只取评估需要的列）
struct RuleRow {
    id: Uuid,
    tenant_id: Uuid,
    name: String,
    service_name: Option<String>,
    severity: String,
    condition: Value,
    actions: Value,
    suppression_minutes: i32,
}

/// 一条启用中的阈值
struct ThresholdRow {
    id: Uuid,
    tenant_id: Option<Uuid>,
    name: String,
    metric_type: String,
    operator: String,
    threshold_value: f64,
    severity: String,
    service_name: Option<String>,
}

/// 启动后台规则评估（幂等）
pub fn spawn_rule_engine(state: AppState) {
    static SPAWNED: OnceLock<()> = OnceLock::new();
    if SPAWNED.set(()).is_err() {
        return;
    }

    let interval_secs = std::env::var("MONITOR_RULE_EVAL_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_INTERVAL_SECS)
        .max(MIN_INTERVAL_SECS);

    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(interval_secs));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        info!(interval_secs, "告警规则评估引擎已启动");
        loop {
            ticker.tick().await;
            if let Err(e) = evaluate_once(&state).await {
                warn!(error = %e, "告警规则评估失败");
            }
        }
    });
}

/// 单轮评估（供循环调用，也便于测试/手工触发）
pub async fn evaluate_once(state: &AppState) -> Result<(), TopemsError> {
    let rules = load_rules(state).await?;
    let thresholds = load_thresholds(state).await?;
    if rules.is_empty() && thresholds.is_empty() {
        return Ok(());
    }

    let values = metric_values(state);
    let snapshot_service = "topems-monitor";

    for rule in &rules {
        if let Err(e) = evaluate_rule(state, rule, &values).await {
            warn!(rule_id = %rule.id, rule = %rule.name, error = %e, "规则评估失败");
        }
    }
    for threshold in &thresholds {
        if let Err(e) = evaluate_threshold_row(state, threshold, &values, snapshot_service).await {
            warn!(threshold_id = %threshold.id, error = %e, "阈值评估失败");
        }
    }
    Ok(())
}

/// 读全部启用规则（无请求上下文，必须走系统作用域）
async fn load_rules(state: &AppState) -> Result<Vec<RuleRow>, TopemsError> {
    let mut scope = state.db.scope_read_system().await?;
    let rows = sqlx::query(
        "SELECT id, tenant_id, name, service_name, severity, condition_json, actions, \
                COALESCE(suppression, '{}'::jsonb) AS suppression \
         FROM monitor.alert_rules \
         WHERE deleted_at IS NULL AND enabled = TRUE",
    )
    .fetch_all(&mut scope)
    .await?;
    scope.commit().await?;

    Ok(rows
        .iter()
        .map(|r| RuleRow {
            id: r.get("id"),
            tenant_id: r.get("tenant_id"),
            name: r.get("name"),
            service_name: r.try_get("service_name").ok().flatten(),
            severity: r
                .try_get("severity")
                .unwrap_or_else(|_| "warning".to_string()),
            condition: r
                .try_get("condition_json")
                .unwrap_or_else(|_| Value::Object(Default::default())),
            actions: r
                .try_get("actions")
                .unwrap_or_else(|_| Value::Array(Vec::new())),
            suppression_minutes: r
                .try_get::<Option<Value>, _>("suppression")
                .ok()
                .flatten()
                .and_then(|v| v.get("duration_minutes").and_then(Value::as_i64))
                .and_then(|v| i32::try_from(v).ok())
                .filter(|v| *v > 0)
                .unwrap_or(DEFAULT_DEDUP_MINUTES),
        })
        .collect())
}

/// 读全部启用阈值（`tenant_id` 可空，NULL 视为全局配置）
async fn load_thresholds(state: &AppState) -> Result<Vec<ThresholdRow>, TopemsError> {
    let mut scope = state.db.scope_read_system().await?;
    let rows = sqlx::query(
        "SELECT id, tenant_id, name, metric_type, operator, threshold_value, severity, service_name \
         FROM public.monitor_thresholds \
         WHERE deleted_at IS NULL AND enabled = TRUE",
    )
    .fetch_all(&mut scope)
    .await?;
    scope.commit().await?;

    Ok(rows
        .iter()
        .map(|r| ThresholdRow {
            id: r.get("id"),
            tenant_id: r.try_get("tenant_id").ok().flatten(),
            name: r.get("name"),
            metric_type: r.get("metric_type"),
            operator: r.get("operator"),
            threshold_value: r.try_get("threshold_value").unwrap_or(0.0),
            severity: r
                .try_get("severity")
                .unwrap_or_else(|_| "warning".to_string()),
            service_name: r.try_get("service_name").ok().flatten(),
        })
        .collect())
}

/// 当前真实可用的指标值。缺失即不在 map 中——评估时跳过，绝不拿 0 冒充。
fn metric_values(state: &AppState) -> HashMap<&'static str, f64> {
    let mut values: HashMap<&'static str, f64> = HashMap::new();

    // 系统指标：sys_sampler 每 5s 一次 sysinfo 采集
    let sys = sys_sampler::latest_snapshot();
    if sys.ready {
        values.insert("cpu_usage", f64::from(sys.cpu_usage));
        values.insert("memory_usage", f64::from(sys.memory_usage));
        values.insert("disk_usage", f64::from(sys.disk_usage));
        if let Some(net_in) = num_traits::cast::<u64, f64>(sys.net_in) {
            values.insert("network_in", net_in);
        }
        if let Some(net_out) = num_traits::cast::<u64, f64>(sys.net_out) {
            values.insert("network_out", net_out);
        }
    }

    // 服务自身计数器
    let request_count = state.metrics.get_request_count();
    let error_count = state.metrics.get_error_count();
    if let Some(v) = num_traits::cast::<u64, f64>(request_count) {
        values.insert("request_count", v);
    }
    if let Some(v) = num_traits::cast::<u64, f64>(error_count) {
        values.insert("error_count", v);
    }
    if let Some(v) = num_traits::cast::<u64, f64>(state.metrics.get_active_connections()) {
        values.insert("active_connections", v);
    }
    if request_count > 0 {
        let rate = num_traits::cast::<u64, f64>(error_count).unwrap_or(0.0)
            / num_traits::cast::<u64, f64>(request_count).unwrap_or(1.0)
            * 100.0;
        values.insert("error_rate", rate);
    }

    // 连接池占用：池内已用连接 / 池大小
    let stats = state.db.stats();
    if stats.size > 0 {
        let size = f64::from(stats.size);
        let idle = num_traits::cast::<usize, f64>(stats.idle).unwrap_or(0.0);
        values.insert(
            "database_pool_usage",
            ((size - idle) / size * 100.0).clamp(0.0, 100.0),
        );
    }

    // response_time 暂无可信数据源（/performance 系列仍是空态），不出现在 map 中。
    values
}

async fn evaluate_rule(
    state: &AppState,
    rule: &RuleRow,
    values: &HashMap<&'static str, f64>,
) -> Result<(), TopemsError> {
    let Some(field) = rule.condition.get("field").and_then(Value::as_str) else {
        debug!(rule_id = %rule.id, "规则缺少 condition.field，跳过");
        return Ok(());
    };
    let Some(operator) = rule.condition.get("operator").and_then(Value::as_str) else {
        debug!(rule_id = %rule.id, "规则缺少 condition.operator，跳过");
        return Ok(());
    };
    let Some(target) = rule.condition.get("value").and_then(value_to_f64) else {
        debug!(rule_id = %rule.id, field, "规则阈值不是数值，跳过");
        return Ok(());
    };
    let Some(current) = values.get(field).copied() else {
        debug!(rule_id = %rule.id, field, "指标无真实数据源，跳过");
        return Ok(());
    };
    let Some(matched) = compare(current, operator, target) else {
        debug!(rule_id = %rule.id, operator, "不支持的比较符，跳过");
        return Ok(());
    };
    if !matched {
        return Ok(());
    }

    let service_name = rule
        .service_name
        .clone()
        .unwrap_or_else(|| "monitor".to_string());
    let severity = normalize_severity(&rule.severity);
    let title = rule.name.clone();
    let message = format!("触发条件 {field} {operator} {target}，当前值 {current:.2}");

    let Some(alert_id) = insert_alert_if_absent(
        state,
        rule.tenant_id,
        &service_name,
        severity,
        &title,
        &message,
        rule.suppression_minutes,
    )
    .await?
    else {
        debug!(rule_id = %rule.id, "抑制窗口内已有同类告警，跳过");
        return Ok(());
    };

    info!(rule_id = %rule.id, alert_id = %alert_id, field, operator, current, target, "规则命中，已生成告警");
    dispatch_actions(
        state,
        rule.tenant_id,
        alert_id,
        &title,
        &message,
        &rule.actions,
    )
    .await;
    Ok(())
}

async fn evaluate_threshold_row(
    state: &AppState,
    threshold: &ThresholdRow,
    values: &HashMap<&'static str, f64>,
    snapshot_service: &str,
) -> Result<(), TopemsError> {
    // 全量阈值已统一归属租户（迁移 20261202000500）：tenant_id 为平台租户即全局阈值，
    // 命中后落平台级告警，所有租户只读可见。NULL 仅为防御旧数据，同样按平台处理。
    let tenant_id = threshold.tenant_id.unwrap_or(PLATFORM_TENANT_ID);
    if tenant_id.is_nil() {
        debug!(threshold_id = %threshold.id, "全局阈值命中，将写入平台租户告警");
    }
    if let Some(svc) = &threshold.service_name {
        if svc != snapshot_service {
            return Ok(());
        }
    }
    let Some(current) = values.get(threshold.metric_type.as_str()).copied() else {
        debug!(threshold_id = %threshold.id, metric = %threshold.metric_type, "指标无真实数据源，跳过");
        return Ok(());
    };
    let Some(matched) = compare(current, &threshold.operator, threshold.threshold_value) else {
        debug!(threshold_id = %threshold.id, operator = %threshold.operator, "不支持的比较符，跳过");
        return Ok(());
    };
    if !matched {
        return Ok(());
    }

    let severity = normalize_severity(&threshold.severity);
    let message = format!(
        "阈值触发 {} {} {}，当前值 {:.2}",
        threshold.metric_type, threshold.operator, threshold.threshold_value, current
    );
    let Some(alert_id) = insert_alert_if_absent(
        state,
        tenant_id,
        snapshot_service,
        severity,
        &threshold.name,
        &message,
        DEFAULT_DEDUP_MINUTES,
    )
    .await?
    else {
        debug!(threshold_id = %threshold.id, "抑制窗口内已有同类告警，跳过");
        return Ok(());
    };

    info!(threshold_id = %threshold.id, alert_id = %alert_id, current, "阈值命中，已生成告警");
    Ok(())
}

/// 写告警；抑制窗口内已有同标题 active/acknowledged 告警则返回 None。
#[allow(clippy::too_many_arguments)]
async fn insert_alert_if_absent(
    state: &AppState,
    tenant_id: Uuid,
    service_name: &str,
    severity: &str,
    title: &str,
    message: &str,
    window_minutes: i32,
) -> Result<Option<Uuid>, TopemsError> {
    // 平台行（全零租户）不在任何租户作用域内：写平台告警必须走系统通道，
    // 否则 scope_for_tenant(nil) 会按「缺少租户上下文」报 Protocol。
    let mut scope = if tenant_id.is_nil() {
        state.db.scope_system().await?
    } else {
        state.db.scope_for_tenant(tenant_id).await? // scope-exempt: bg-event
    };

    let existing = sqlx::query(
        "SELECT 1 FROM public.alerts \
         WHERE tenant_id = $1 AND title = $2 AND status IN ('active', 'acknowledged') \
           AND created_at > NOW() - make_interval(mins => $3) \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(title)
    .bind(window_minutes)
    .fetch_optional(&mut scope)
    .await?;
    if existing.is_some() {
        scope.commit().await?;
        return Ok(None);
    }

    let row = sqlx::query(
        "INSERT INTO public.alerts (tenant_id, service_name, severity, status, title, message) \
         VALUES ($1, $2, $3, 'active', $4, $5) RETURNING id",
    )
    .bind(tenant_id)
    .bind(service_name)
    .bind(severity)
    .bind(title)
    .bind(message)
    .fetch_one(&mut scope)
    .await?;

    let id: Uuid = row.get("id");
    scope.commit().await?;
    Ok(Some(id))
}

/// 动作分发：webhook 真实投递；其余通道服务内没有实现，如实记日志。
async fn dispatch_actions(
    _state: &AppState,
    tenant_id: Uuid,
    alert_id: Uuid,
    title: &str,
    message: &str,
    actions: &Value,
) {
    let Some(items) = actions.as_array() else {
        return;
    };
    for action in items {
        let action_type = action
            .get("action_type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let target = action.get("target").and_then(Value::as_str);
        match action_type {
            "webhook" => match target {
                Some(url) if url.starts_with("http://") || url.starts_with("https://") => {
                    let payload = serde_json::json!({
                        "alert_id": alert_id,
                        "tenant_id": tenant_id,
                        "title": title,
                        "message": message,
                    });
                    let client = match reqwest::Client::builder()
                        .timeout(Duration::from_secs(5))
                        .build()
                    {
                        Ok(c) => c,
                        Err(e) => {
                            warn!(error = %e, "webhook 客户端创建失败");
                            continue;
                        }
                    };
                    match client.post(url).json(&payload).send().await {
                        Ok(resp) => {
                            info!(%alert_id, status = resp.status().as_u16(), "webhook 已投递")
                        }
                        Err(e) => warn!(%alert_id, error = %e, "webhook 投递失败"),
                    }
                }
                _ => debug!(%alert_id, "webhook 动作缺少合法 http(s) 目标，跳过"),
            },
            "email" | "sms" | "internal" => {
                // 服务内没有邮件/短信/站内信投递通道，仅记录，避免假装发送。
                debug!(%alert_id, action_type, target, "通知通道未接入，仅记录");
            }
            other => debug!(%alert_id, action_type = other, "未知动作类型，跳过"),
        }
    }
}

/// JSON 值转数值（number / 数字字符串 / bool）
fn value_to_f64(value: &Value) -> Option<f64> {
    if let Some(n) = value.as_f64() {
        return Some(n);
    }
    if let Some(s) = value.as_str() {
        return s.trim().parse::<f64>().ok();
    }
    value.as_bool().map(|b| if b { 1.0 } else { 0.0 })
}

/// 比较符：兼容 UI 的 `>`/`>=` 写法和 DB 的 gt/gte 短码
fn compare(current: f64, operator: &str, target: f64) -> Option<bool> {
    match operator {
        ">" | "gt" | "GT" => Some(current > target),
        ">=" | "gte" | "ge" | "GT_OR_EQ" => Some(current >= target),
        "<" | "lt" | "LT" => Some(current < target),
        "<=" | "lte" | "le" | "LT_OR_EQ" => Some(current <= target),
        "==" | "=" | "eq" | "EQ" => Some((current - target).abs() < f64::EPSILON),
        "!=" | "<>" | "neq" | "NEQ" => Some((current - target).abs() >= f64::EPSILON),
        _ => None,
    }
}

/// 只允许契约内的等级，脏数据回落 warning
fn normalize_severity(severity: &str) -> &'static str {
    match severity {
        "critical" => "critical",
        "error" => "error",
        "warning" => "warning",
        "info" => "info",
        _ => "warning",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_supports_ui_and_db_operators() {
        assert_eq!(compare(91.0, ">", 90.0), Some(true));
        assert_eq!(compare(90.0, ">", 90.0), Some(false));
        assert_eq!(compare(90.0, "gte", 90.0), Some(true));
        assert_eq!(compare(89.0, "lt", 90.0), Some(true));
        assert_eq!(compare(90.0, "lte", 90.0), Some(true));
        assert_eq!(compare(90.0, "==", 90.0), Some(true));
        assert_eq!(compare(90.0, "neq", 90.0), Some(false));
        assert_eq!(compare(90.0, "~", 90.0), None);
    }

    #[test]
    fn value_to_f64_accepts_numbers_and_numeric_strings() {
        assert_eq!(value_to_f64(&serde_json::json!(90)), Some(90.0));
        assert_eq!(value_to_f64(&serde_json::json!("90.5")), Some(90.5));
        assert_eq!(value_to_f64(&serde_json::json!(true)), Some(1.0));
        assert_eq!(value_to_f64(&serde_json::json!("abc")), None);
        assert_eq!(value_to_f64(&serde_json::json!(null)), None);
    }

    #[test]
    fn normalize_severity_falls_back_to_warning() {
        assert_eq!(normalize_severity("critical"), "critical");
        assert_eq!(normalize_severity("high"), "warning");
        assert_eq!(normalize_severity(""), "warning");
    }
}
