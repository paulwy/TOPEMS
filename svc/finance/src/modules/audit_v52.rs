#![allow(dead_code)] // Reserved: V52 智能审计模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V52.0 Finance 智能审计模块
//!
//! 提供自动审计引擎、异常检测和实时预警功能。
//! 支持审计规则管理、凭证自动审计、异常统计检测和多渠道预警推送。
//!
//! 路由：
//! - POST   /audit-v52/rules
//! - GET    /audit-v52/rules
//! - PUT    /audit-v52/rules/{id}
//! - DELETE /audit-v52/rules/{id}
//! - GET    /audit-v52/findings
//! - POST   /audit-v52/findings/{id}/resolve
//! - POST   /audit-v52/run
//! - POST   /audit-v52/anomaly/detect
//! - GET    /audit-v52/anomaly/alerts
//! - GET    /audit-v52/alerts
//! - POST   /audit-v52/alerts/config
//! - POST   /audit-v52/alerts/{id}/acknowledge

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{DateTime, Duration, Timelike, Utc};
use prometheus::{register_int_counter, IntCounter};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

// ==================== 枚举类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    Low,
    Medium,
    High,
    Critical,
}

impl AuditSeverity {
    pub const DB_VALUES: [&'static str; 4] = ["low", "medium", "high", "critical"];

    pub fn as_str(&self) -> &'static str {
        match self {
            AuditSeverity::Low => "low",
            AuditSeverity::Medium => "medium",
            AuditSeverity::High => "high",
            AuditSeverity::Critical => "critical",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim() {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }
}

/// 审计规则类别白名单。
///
/// 每个类别对应一条**内置**检测 SQL（见 [`AutoAuditEngine::evaluate_rule`]）。
/// 白名单之外的类别一律拒绝写入、并在执行期直接跳过——历史上
/// `condition.sql` 被当作可执行 SQL 直接拼进查询（任意 SQL 执行），
/// 该回退分支已删除；规则类别是封闭集合，不允许扩展成「SQL 承载器」。
pub const RULE_CATEGORIES: [&str; 5] = [
    "duplicate_voucher",
    "amount_mismatch",
    "unauthorized_access",
    "unusual_time",
    "round_amount",
];

/// 检测类型白名单（`finance_detection_configs_v52.detection_type` /
/// `finance_anomaly_alerts_v52.detection_type` 的取值集合）。
pub const DETECTION_TYPES: [&str; 5] = [
    "z_score",
    "benford",
    "time_based",
    "frequency",
    "amount_velocity",
];

fn validate_rule_category(raw: &str) -> Result<(), String> {
    let normalized = raw.trim();
    if RULE_CATEGORIES.contains(&normalized) {
        Ok(())
    } else {
        Err(format!("category 仅支持 {}", RULE_CATEGORIES.join("/")))
    }
}

fn validate_severity(raw: &str) -> Result<(), String> {
    if AuditSeverity::from_db_str(raw).is_some() {
        Ok(())
    } else {
        Err(format!(
            "severity 仅支持 {}",
            AuditSeverity::DB_VALUES.join("/")
        ))
    }
}

fn validate_detection_type(raw: &str) -> Result<(), String> {
    let normalized = raw.trim();
    if DETECTION_TYPES.contains(&normalized) {
        Ok(())
    } else {
        Err(format!(
            "detection_type 仅支持 {}",
            DETECTION_TYPES.join("/")
        ))
    }
}

/// 分页归一：`page` 最小 1，`page_size` 收敛到 1..=200。
///
/// 原实现直接把 `page-1) * page_size` 当 OFFSET，`page=0` 会算出负偏移、
/// `page_size=100000` 会全表拉取。
fn normalize_pagination(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 200);
    (page, page_size)
}

/// 把「业务实体键」派生成稳定 UUID。
///
/// `finance_anomaly_alerts_v52.entity_id` 与 `finance_alert_history_v52.entity_id`
/// 都是 `uuid` 列，而检测器产出的桶键（`hour_14`、`benford_digit_3`、
/// 日期、用户名）并不是 UUID。直接写字符串会因类型不符整条 INSERT 失败；
/// 这里按 `tenant + detection_type + 桶键` 派生 128 位 FNV-1a 摘要当 UUID：
/// 同一桶每次得到同一值，既满足列类型，也能作为「同租户同类型同实体已存在
/// 未解决预警」的去重键。人类可读的桶键仍保留在 `description` / `expected_range` 里。
///
/// 不用 `Uuid::new_v5` 是因为 workspace 的 uuid 只开了 `serde`/`v4` feature，
/// 为这一个函数给全仓加 `v5`（连带 sha1 依赖）不划算；FNV-1a 同样确定性且无依赖。
fn derive_entity_uuid(tenant_id: Uuid, detection_type: &str, bucket: &str) -> Uuid {
    const FNV_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const FNV_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

    let mut hash = FNV_OFFSET_BASIS;
    let material = format!("finance-v52|{tenant_id}|{detection_type}|{bucket}");
    for byte in material.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    // 全零会变成 nil UUID（等于跨租户共用一行），挪开
    if hash == 0 {
        hash = 1;
    }
    Uuid::from_u128(hash)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    Resolved,
    Ignored,
}

impl FindingStatus {
    pub const DB_VALUES: [&'static str; 3] = ["open", "resolved", "ignored"];
    pub const DEFAULT: Self = Self::Open;

    pub fn as_str(&self) -> &'static str {
        match self {
            FindingStatus::Open => "open",
            FindingStatus::Resolved => "resolved",
            FindingStatus::Ignored => "ignored",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim() {
            "open" => Some(Self::Open),
            "resolved" => Some(Self::Resolved),
            "ignored" => Some(Self::Ignored),
            _ => None,
        }
    }

    /// open → resolved / ignored；resolved、ignored 为终态；同态幂等。
    pub fn can_transition_to(self, target: Self) -> Result<(), String> {
        if self == target {
            return Ok(());
        }
        if self == Self::Open && matches!(target, Self::Resolved | Self::Ignored) {
            return Ok(());
        }
        Err(format!(
            "审计发现状态不允许从 {} 流转到 {}",
            self.as_str(),
            target.as_str()
        ))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertChannel {
    WebSocket,
    Email,
    DingTalk,
    Webhook,
}

impl AlertChannel {
    pub const DB_VALUES: [&'static str; 4] = ["websocket", "email", "dingtalk", "webhook"];

    pub fn as_str(&self) -> &'static str {
        match self {
            AlertChannel::WebSocket => "websocket",
            AlertChannel::Email => "email",
            AlertChannel::DingTalk => "dingtalk",
            AlertChannel::Webhook => "webhook",
        }
    }

    #[must_use]
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "websocket" => Some(AlertChannel::WebSocket),
            "email" => Some(AlertChannel::Email),
            "dingtalk" => Some(AlertChannel::DingTalk),
            "webhook" => Some(AlertChannel::Webhook),
            _ => None,
        }
    }
}

fn validate_alert_channel(raw: &str) -> Result<(), String> {
    if AlertChannel::from_db_str(raw).is_some() {
        Ok(())
    } else {
        Err(format!(
            "channel 仅支持 {}",
            AlertChannel::DB_VALUES.join("/")
        ))
    }
}

/// 预警阈值。
///
/// `finance_alert_configs_v52.threshold` 的列类型是 `numeric(18,2)`，
/// 而接口/前端把它当字符串传（历史契约写的是 severity 之类的词）。
/// 不校验的后果是「传 high」在数据库层炸成 500；这里提前收敛为 400，
/// 并明确契约：threshold 是数值阈值，不是严重级别词。
fn validate_threshold(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("threshold 不能为空".to_string());
    }
    let parsed = trimmed
        .parse::<Decimal>()
        .map_err(|_| "threshold 必须是十进制数字（列类型 numeric(18,2)）".to_string())?;
    if parsed.scale() > 2 {
        return Err("threshold 最多两位小数（列类型 numeric(18,2)）".to_string());
    }
    Ok(())
}

/// 冷却秒数上限 24 小时：再长就等于「渠道永久静音」，应当直接停用配置。
const MAX_COOLDOWN_SECS: i32 = 86_400;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DetectionType {
    ZScore,
    Benford,
    TimeBased,
    Frequency,
    AmountVelocity,
}

// ==================== 数据模型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AuditRule {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub category: String,
    pub condition: serde_json::Value,
    pub severity: String,
    pub schedule: String,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateAuditRuleRequest {
    pub name: String,
    pub category: String,
    pub condition: serde_json::Value,
    pub severity: String,
    pub schedule: String,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateAuditRuleRequest {
    pub name: Option<String>,
    pub category: Option<String>,
    pub condition: Option<serde_json::Value>,
    pub severity: Option<String>,
    pub schedule: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct AuditRuleQueryParams {
    pub category: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AuditFinding {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub rule_id: Uuid,
    pub entity_type: String,
    pub entity_id: String,
    pub finding_type: String,
    pub severity: String,
    pub description: String,
    pub evidence: serde_json::Value,
    pub status: String,
    pub detected_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolved_by: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct AuditFindingQueryParams {
    pub status: Option<String>,
    pub severity: Option<String>,
    pub entity_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AnomalyAlert {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub detection_type: String,
    pub entity_type: String,
    pub entity_id: String,
    // money 口径（2026-12-26 定稿）：numeric 列不得经 ::float8 落成 JSON number，
    // 统一用 Decimal 承载、序列化为字符串，避免前端按 f64 解析丢精度。
    #[serde(serialize_with = "crate::models::money_str::serialize")]
    pub metric_value: Decimal,
    pub expected_range: String,
    #[serde(serialize_with = "crate::models::money_str::serialize")]
    pub confidence: Decimal,
    pub severity: String,
    pub description: String,
    pub is_resolved: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct DetectAnomalyRequest {
    pub detection_type: Option<String>,
    pub entity_type: Option<String>,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct AnomalyAlertQueryParams {
    pub detection_type: Option<String>,
    pub severity: Option<String>,
    pub is_resolved: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct DetectionSummaryQueryParams {
    /// 只统计某一类检测（前端 `getAnomalySummary({ detection_type })` 会带这个参数，
    /// 原 handler 完全不读，等于筛选条件被静默丢弃）
    pub detection_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AlertConfig {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub channel: String,
    pub threshold: String,
    pub cooldown: i32,
    pub recipients: serde_json::Value,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateAlertConfigRequest {
    pub channel: String,
    pub threshold: String,
    pub cooldown: Option<i32>,
    pub recipients: serde_json::Value,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AlertHistory {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub channel: String,
    pub alert_type: String,
    pub entity_id: String,
    pub severity: String,
    pub message: String,
    pub is_delivered: bool,
    pub is_acknowledged: bool,
    pub acknowledged_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct AlertHistoryQueryParams {
    pub channel: Option<String>,
    pub is_delivered: Option<bool>,
    pub is_acknowledged: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ResolveFindingRequest {
    pub resolution: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct AcknowledgeAlertRequest {
    /// 兼容字段：确认人一律以登录态（`claims.username`）为准，
    /// 请求体里的值只用于兼容老前端，不参与落库（否则任何人都能把确认人写成别人）。
    pub acknowledged_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectionSummary {
    pub total_alerts: i64,
    pub critical_count: i64,
    pub high_count: i64,
    pub medium_count: i64,
    pub low_count: i64,
    pub by_type: HashMap<String, i64>,
    pub resolved_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RunAuditRequest {
    pub rule_ids: Option<Vec<Uuid>>,
}

// ==================== 1. 自动审计引擎 ====================

/// amount_mismatch 规则的扫描计数：用于区分「比过了没有差异」与「源表为空/没有可比数据」。
/// 后者只返回空列表会被误读为审计通过，因此单独计数并配 warn 日志。
/// 计数走 Prometheus 默认 registry，由 `/metrics` 的 `prometheus::gather()` 导出。
fn amount_mismatch_scans() -> &'static IntCounter {
    static METRIC: OnceLock<IntCounter> = OnceLock::new();
    METRIC.get_or_init(|| {
        register_int_counter!(
            "finance_audit_amount_mismatch_scans_total",
            "amount_mismatch 规则执行次数（含源表为空的空扫描）"
        )
        .expect("failed to register finance_audit_amount_mismatch_scans_total")
    })
}

fn amount_mismatch_empty_source() -> &'static IntCounter {
    static METRIC: OnceLock<IntCounter> = OnceLock::new();
    METRIC.get_or_init(|| {
        register_int_counter!(
            "finance_audit_amount_mismatch_empty_source_total",
            "amount_mismatch 规则因源表无任何可比凭证而未执行金额勾稽的次数"
        )
        .expect("failed to register finance_audit_amount_mismatch_empty_source_total")
    })
}

fn amount_mismatch_findings() -> &'static IntCounter {
    static METRIC: OnceLock<IntCounter> = OnceLock::new();
    METRIC.get_or_init(|| {
        register_int_counter!(
            "finance_audit_amount_mismatch_findings_total",
            "amount_mismatch 规则检出的差异条数"
        )
        .expect("failed to register finance_audit_amount_mismatch_findings_total")
    })
}

pub struct AutoAuditEngine;

impl AutoAuditEngine {
    pub async fn create_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateAuditRuleRequest,
        created_by: &str,
    ) -> Result<AuditRule, sqlx::Error> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let is_active = req.is_active.unwrap_or(true);

        let mut scope = db.scope_with(txn).await?;
        // `condition` 列是 text（历史骨架壳表），结构体是 serde_json::Value：
        // 写入走 `$5::jsonb::text`（参数以 jsonb 发送再转文本），读出统一 `condition::jsonb`。
        let rule = sqlx::query_as::<_, AuditRule>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_audit_rules_v52
                (id, tenant_id, name, category, condition, severity, schedule, is_active, created_by, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5::jsonb::text, $6, $7, $8, $9, $10, $11)
            RETURNING id, tenant_id, name, category, condition::jsonb AS condition, severity, schedule, is_active, created_by, created_at, updated_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&req.category)
        .bind(&req.condition)
        .bind(&req.severity)
        .bind(&req.schedule)
        .bind(is_active)
        .bind(created_by)
        .bind(now)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(rule)
    }

    pub async fn list_rules(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        category: Option<String>,
        is_active: Option<bool>,
    ) -> Result<Vec<AuditRule>, sqlx::Error> {
        // 固定占位符：tenant $1、category $2、is_active $3。
        // 平台超管（tenant = None）显式放宽为「不过滤租户」，普通租户必须带租户谓词，
        // 不依赖 RLS 单独兜底（RLS 只是第二道闸）。LIMIT 上限防止规则无界增长时拉全表。
        let query = "SELECT id, tenant_id, name, category, condition::jsonb AS condition, severity, schedule, is_active, created_by, created_at, updated_at FROM finance.finance_audit_rules_v52 WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1) AND ($2::text IS NULL OR category = $2) AND ($3::bool IS NULL OR is_active = $3) ORDER BY created_at DESC LIMIT 500";

        let mut scope = db.scope_with(txn).await?;
        let items = sqlx::query_as::<_, AuditRule>(query)
            .bind(tenant_id)
            .bind(category.as_deref())
            .bind(is_active)
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(items)
    }

    pub async fn update_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        id: Uuid,
        tenant_id: Uuid,
        req: UpdateAuditRuleRequest,
    ) -> Result<AuditRule, TopemsError> {
        let now = Utc::now();

        let has_name = req.name.is_some();
        let has_category = req.category.is_some();
        let has_condition = req.condition.is_some();
        let has_severity = req.severity.is_some();
        let has_schedule = req.schedule.is_some();
        let has_is_active = req.is_active.is_some();

        if !has_name
            && !has_category
            && !has_condition
            && !has_severity
            && !has_schedule
            && !has_is_active
        {
            return Self::get_rule(db, txn, id, tenant_id).await;
        }

        let mut set_parts: Vec<String> = Vec::new();
        let mut arg_idx = 3i32;

        if has_name {
            set_parts.push(format!("name = ${}", arg_idx));
            arg_idx += 1;
        }
        if has_category {
            set_parts.push(format!("category = ${}", arg_idx));
            arg_idx += 1;
        }
        if has_condition {
            // condition 列为 text，参数以 jsonb 发送后转文本
            set_parts.push(format!("condition = ${}::jsonb::text", arg_idx));
            arg_idx += 1;
        }
        if has_severity {
            set_parts.push(format!("severity = ${}", arg_idx));
            arg_idx += 1;
        }
        if has_schedule {
            set_parts.push(format!("schedule = ${}", arg_idx));
            arg_idx += 1;
        }
        if has_is_active {
            set_parts.push(format!("is_active = ${}", arg_idx));
            arg_idx += 1;
        }

        set_parts.push(format!("updated_at = ${}", arg_idx));

        // deleted_at IS NULL：已软删规则不可再改（否则前端「已删除」的规则还能被 PUT 复活字段）
        let query = format!(
            "UPDATE finance.finance_audit_rules_v52 SET {} WHERE id = ${} AND tenant_id = ${} AND deleted_at IS NULL RETURNING id, tenant_id, name, category, condition::jsonb AS condition, severity, schedule, is_active, created_by, created_at, updated_at",
            set_parts.join(", "),
            arg_idx + 1,
            arg_idx + 2
        );

        let mut scope = db.scope_with(txn).await?;
        let mut q = sqlx::query_as::<_, AuditRule>(sqlx::AssertSqlSafe(query));
        q = q.bind(id);
        q = q.bind(tenant_id);

        if let Some(ref name) = req.name {
            q = q.bind(name);
        }
        if let Some(ref category) = req.category {
            q = q.bind(category);
        }
        if let Some(condition) = req.condition {
            q = q.bind(condition);
        }
        if let Some(ref severity) = req.severity {
            q = q.bind(severity);
        }
        if let Some(ref schedule) = req.schedule {
            q = q.bind(schedule);
        }
        if let Some(is_active) = req.is_active {
            q = q.bind(is_active);
        }
        q = q.bind(now);

        let rule = q
            .fetch_optional(&mut scope)
            .await?
            .ok_or_else(|| TopemsError::NotFound("审计规则不存在或已删除".to_string()))?;
        scope.commit().await?;
        Ok(rule)
    }

    /// 软删除。返回 `false` 表示目标不存在 / 已删除 / 不属于该租户。
    pub async fn delete_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        id: Uuid,
        tenant_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let affected = sqlx::query(only_own_schema_query!("finance", "UPDATE finance.finance_audit_rules_v52 SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"))
            .bind(id)
            .bind(tenant_id)
            .execute(&mut scope)
            .await?
            .rows_affected();
        scope.commit().await?;
        Ok(affected > 0)
    }

    pub async fn get_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        id: Uuid,
        tenant_id: Uuid,
    ) -> Result<AuditRule, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let rule = sqlx::query_as::<_, AuditRule>(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, category, condition::jsonb AS condition, severity, schedule, is_active, created_by, created_at, updated_at FROM finance.finance_audit_rules_v52 WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"),
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("审计规则不存在".to_string()))?;
        scope.commit().await?;
        Ok(rule)
    }

    pub async fn run_audit(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule_ids: Option<Vec<Uuid>>,
    ) -> Result<Vec<AuditFinding>, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let rules = if let Some(ids) = rule_ids {
            sqlx::query_as::<_, AuditRule>(
                only_own_schema_query!("finance", "SELECT id, tenant_id, name, category, condition::jsonb AS condition, severity, schedule, is_active, created_by, created_at, updated_at FROM finance.finance_audit_rules_v52 WHERE deleted_at IS NULL AND tenant_id = $1 AND id = ANY($2) AND is_active = TRUE"),
            )
            .bind(tenant_id)
            .bind(ids)
            .fetch_all(&mut scope)
            .await?
        } else {
            sqlx::query_as::<_, AuditRule>(
                only_own_schema_query!("finance", "SELECT id, tenant_id, name, category, condition::jsonb AS condition, severity, schedule, is_active, created_by, created_at, updated_at FROM finance.finance_audit_rules_v52 WHERE deleted_at IS NULL AND tenant_id = $1 AND is_active = TRUE"),
            )
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await?
        };
        scope.commit().await?;

        let mut findings = Vec::new();

        for rule in &rules {
            let rule_findings = Self::evaluate_rule(db, txn, tenant_id, rule).await?;
            findings.extend(rule_findings);
        }

        // 落库：此前 `run_audit` 只在内存里构造 Vec 后直接返回，
        // `finance_audit_findings_v52` 从不写入 → `GET /findings` 永远空列表，
        // 前端「审计发现」页等于假数据。这里补上写入，并按
        // (tenant, rule, entity_id, finding_type) 且 status='open' 去重：
        // 同一问题在未处置前重复跑审计不再刷出新行。
        let mut persisted = Vec::with_capacity(findings.len());
        if findings.is_empty() {
            return Ok(persisted);
        }

        let mut scope = db.scope_with(txn).await?;
        for finding in &findings {
            let inserted = sqlx::query_as::<_, AuditFinding>(
                only_own_schema_query!("finance", r#"INSERT INTO finance.finance_audit_findings_v52
                    (id, tenant_id, rule_id, entity_type, entity_id, finding_type, severity, description, evidence, status, detected_at, created_at, updated_at)
                SELECT $1::uuid, $2::uuid, $3::uuid, $4::varchar, $5::uuid, $6::varchar, $7::varchar, $8::text, $9::jsonb::text, $10::varchar, $11::timestamptz, $11::timestamptz, $11::timestamptz
                WHERE NOT EXISTS (
                    SELECT 1 FROM finance.finance_audit_findings_v52 f
                    WHERE f.tenant_id = $2 AND f.rule_id = $3
                      AND f.entity_id = $5::uuid AND f.finding_type = $6
                      AND f.status = 'open'
                )
                RETURNING id, tenant_id, rule_id, entity_type, entity_id::text AS entity_id, finding_type, severity, description, evidence::jsonb AS evidence, status, detected_at, resolved_at, resolved_by"#),
            )
            .bind(finding.id)
            .bind(tenant_id)
            .bind(finding.rule_id)
            .bind(&finding.entity_type)
            .bind(&finding.entity_id)
            .bind(&finding.finding_type)
            .bind(&finding.severity)
            .bind(&finding.description)
            .bind(finding.evidence.clone())
            .bind(FindingStatus::Open.as_str())
            .bind(finding.detected_at)
            .fetch_optional(&mut scope)
            .await?;

            if let Some(row) = inserted {
                persisted.push(row);
            }
        }
        scope.commit().await?;

        Ok(persisted)
    }

    async fn evaluate_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule: &AuditRule,
    ) -> Result<Vec<AuditFinding>, TopemsError> {
        let mut findings = Vec::new();

        let category = rule.category.trim();
        match category {
            "duplicate_voucher" => {
                let dupes = Self::detect_duplicate_vouchers(db, txn, tenant_id, rule).await?;
                findings.extend(dupes);
            }
            "amount_mismatch" => {
                let mismatches = Self::detect_amount_mismatches(db, txn, tenant_id, rule).await?;
                findings.extend(mismatches);
            }
            "unauthorized_access" => {
                let unauthorized =
                    Self::detect_unauthorized_access(db, txn, tenant_id, rule).await?;
                findings.extend(unauthorized);
            }
            "unusual_time" => {
                let unusual = Self::detect_unusual_transactions(db, txn, tenant_id, rule).await?;
                findings.extend(unusual);
            }
            "round_amount" => {
                let round = Self::detect_round_amounts(db, txn, tenant_id, rule).await?;
                findings.extend(round);
            }
            _ => {
                // 未知类别不执行任何 SQL：历史上这里会把 rule.condition.sql
                // 原样拼进查询（任意 SQL 执行 + 任意表内容经 description 外带），
                // 该回退分支已删除，改为跳过并留痕。
                tracing::warn!(
                    tenant_id = %tenant_id,
                    rule_id = %rule.id,
                    category = %rule.category,
                    "审计规则类别不在白名单内，本次跳过执行（规则需改为内置类别）"
                );
            }
        }

        Ok(findings)
    }

    async fn detect_duplicate_vouchers(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule: &AuditRule,
    ) -> Result<Vec<AuditFinding>, sqlx::Error> {
        let threshold: i64 = rule
            .condition
            .get("threshold")
            .and_then(|v| v.as_i64())
            .unwrap_or(2);

        let mut scope = db.scope_with(txn).await?;
        let rows: Vec<(Uuid, String, String, i64)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT (array_agg(id))[1] as id, voucher_no, status::text as status, COUNT(*) as cnt FROM finance.core_finance_vouchers
               WHERE tenant_id = $1 AND deleted_at IS NULL
               GROUP BY voucher_no, status
               HAVING COUNT(*) > $2
               LIMIT 100"#
        ))
        .bind(tenant_id)
        .bind(threshold)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut findings = Vec::new();
        for (voucher_id, voucher_no, status, cnt) in &rows {
            findings.push(Self::create_finding(
                tenant_id,
                rule.id,
                "voucher",
                &voucher_id.to_string(),
                "duplicate_voucher",
                &rule.severity,
                &format!(
                    "凭证号 {} 在状态 {} 下出现 {} 次，可能存在重复凭证",
                    voucher_no, status, cnt
                ),
                serde_json::json!({
                    "voucher_no": voucher_no,
                    "status": status,
                    "count": cnt,
                }),
            ));
        }
        Ok(findings)
    }

    async fn detect_amount_mismatches(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule: &AuditRule,
    ) -> Result<Vec<AuditFinding>, sqlx::Error> {
        let tolerance: f64 = rule
            .condition
            .get("tolerance")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.01);
        // 金额/容差一律走 Decimal：f64 参数是 float8，与 numeric 列比较依赖
        // PG 的赋值级转换（不是隐式转换），跨版本行为不稳。
        let tolerance_dec = Decimal::from_f64_retain(tolerance)
            .filter(|d| *d >= Decimal::ZERO)
            .unwrap_or(Decimal::new(1, 2));

        let mut scope = db.scope_with(txn).await?;

        // 先确认源表是否有可比凭证：为 0 时「空结果」不代表勾稽通过。
        let scanned: i64 = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"SELECT COUNT(*)
               FROM finance.core_finance_vouchers
               WHERE tenant_id = $1 AND deleted_at IS NULL AND status NOT IN ('draft', 'cancelled')"#
        ))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        amount_mismatch_scans().inc();
        if scanned == 0 {
            amount_mismatch_empty_source().inc();
            tracing::warn!(
                tenant_id = %tenant_id,
                rule_id = %rule.id,
                scanned,
                scans_total = amount_mismatch_scans().get(),
                empty_source_total = amount_mismatch_empty_source().get(),
                "amount_mismatch 规则没有可比凭证（源表为空），本次未执行金额勾稽，不能视为审计通过"
            );
            scope.commit().await?;
            return Ok(Vec::new());
        }

        // 借贷两侧分别与分录勾稽，另外校验分录自身借贷平衡：
        // - header_lines_debit/credit 抓「凭证头金额与分录不一致」（分录缺失、被改、串户）；
        // - line_balance 抓「分录自身借贷不平」（头部两边都错或两边都为空时也能暴露）。
        let rows: Vec<(Uuid, String, Decimal, Decimal, Decimal, Decimal)> =
            sqlx::query_as(only_own_schema_query!(
                "finance",
                r#"SELECT v.id, v.voucher_no, v.total_debit, v.total_credit,
                          COALESCE(SUM(vl.debit), 0) as line_debit,
                          COALESCE(SUM(vl.credit), 0) as line_credit
                   FROM finance.core_finance_vouchers v
                   LEFT JOIN finance.core_finance_voucher_lines vl
                          ON vl.voucher_id = v.id
                         AND vl.tenant_id = v.tenant_id
                         AND vl.deleted_at IS NULL
                   WHERE v.tenant_id = $1 AND v.deleted_at IS NULL
                     AND v.status NOT IN ('draft', 'cancelled')
                   GROUP BY v.id, v.voucher_no, v.total_debit, v.total_credit
                   HAVING ABS(v.total_debit - COALESCE(SUM(vl.debit), 0)) > $2
                       OR ABS(v.total_credit - COALESCE(SUM(vl.credit), 0)) > $2
                       OR ABS(COALESCE(SUM(vl.debit), 0) - COALESCE(SUM(vl.credit), 0)) > $2
                   LIMIT 100"#
            ))
            .bind(tenant_id)
            .bind(tolerance_dec)
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;

        let mut findings = Vec::new();
        for (voucher_id, voucher_no, total_debit, total_credit, line_debit, line_credit) in &rows {
            let checks = [
                (
                    total_debit - line_debit,
                    format!(
                        "凭证 {} 头部借方合计 {:.2} 与分录借方合计 {:.2} 不一致",
                        voucher_no, total_debit, line_debit
                    ),
                    serde_json::json!({
                        "check": "header_lines_debit",
                        "voucher_no": voucher_no,
                        "header_total": total_debit,
                        "line_total": line_debit,
                        "difference": total_debit - line_debit,
                    }),
                ),
                (
                    total_credit - line_credit,
                    format!(
                        "凭证 {} 头部贷方合计 {:.2} 与分录贷方合计 {:.2} 不一致",
                        voucher_no, total_credit, line_credit
                    ),
                    serde_json::json!({
                        "check": "header_lines_credit",
                        "voucher_no": voucher_no,
                        "header_total": total_credit,
                        "line_total": line_credit,
                        "difference": total_credit - line_credit,
                    }),
                ),
                (
                    line_debit - line_credit,
                    format!(
                        "凭证 {} 分录借贷不平（借 {:.2} / 贷 {:.2}）",
                        voucher_no, line_debit, line_credit
                    ),
                    serde_json::json!({
                        "check": "line_balance",
                        "voucher_no": voucher_no,
                        "line_debit": line_debit,
                        "line_credit": line_credit,
                        "difference": line_debit - line_credit,
                    }),
                ),
            ];

            for (difference, description, evidence) in checks {
                if difference.abs() > tolerance_dec {
                    findings.push(Self::create_finding(
                        tenant_id,
                        rule.id,
                        "voucher",
                        &voucher_id.to_string(),
                        "amount_mismatch",
                        &rule.severity,
                        &description,
                        evidence,
                    ));
                }
            }
        }

        if !findings.is_empty() {
            amount_mismatch_findings().inc_by(u64::try_from(findings.len()).unwrap_or(0));
        }
        Ok(findings)
    }

    #[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
    async fn detect_unauthorized_access(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule: &AuditRule,
    ) -> Result<Vec<AuditFinding>, sqlx::Error> {
        let days: i32 = rule
            .condition
            .get("days")
            .and_then(|v| v.as_i64())
            .unwrap_or(7) as i32;

        let mut scope = db.scope_with(txn).await?;
        let rows: Vec<(Uuid, String, String, DateTime<Utc>)> =
            sqlx::query_as(only_own_schema_query!(
                "finance",
                r#"SELECT id, entity_type, action, created_at
               FROM finance.finance_audit_log
               WHERE tenant_id = $1 AND action = 'delete'
               AND created_at > NOW() - INTERVAL '1 day' * $2
               ORDER BY created_at DESC
               LIMIT 100"#
            ))
            .bind(tenant_id)
            .bind(days)
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;

        let mut findings = Vec::new();
        for (log_id, entity_type, action, created_at) in &rows {
            findings.push(Self::create_finding(
                tenant_id,
                rule.id,
                entity_type,
                &log_id.to_string(),
                "unauthorized_access",
                &rule.severity,
                &format!("检测到 {} 操作 {} 在 {}", entity_type, action, created_at),
                serde_json::json!({
                    "log_id": log_id,
                    "entity_type": entity_type,
                    "action": action,
                    "created_at": created_at,
                }),
            ));
        }
        Ok(findings)
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    async fn detect_unusual_transactions(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule: &AuditRule,
    ) -> Result<Vec<AuditFinding>, sqlx::Error> {
        let night_start: u32 = rule
            .condition
            .get("night_start")
            .and_then(|v| v.as_i64())
            .unwrap_or(22) as u32;
        let night_end: u32 = rule
            .condition
            .get("night_end")
            .and_then(|v| v.as_i64())
            .unwrap_or(6) as u32;

        let cutoff = Utc::now() - Duration::days(30);

        let mut findings = Vec::new();
        let mut scope = db.scope_with(txn).await?;
        let rows: Vec<(Uuid, String, DateTime<Utc>)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT id, voucher_no, created_at
               FROM finance.core_finance_vouchers
               WHERE tenant_id = $1 AND deleted_at IS NULL AND created_at > $2
               ORDER BY created_at DESC
               LIMIT 500"#
        ))
        .bind(tenant_id)
        .bind(cutoff)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        // created_at 以 UTC 入库，而「夜间」是业务语义（北京时间）。
        // 直接取 UTC 小时会让判定整体偏 8 小时（22:00 北京时间被当成 14:00）。
        const BUSINESS_HOUR_OFFSET: i64 = 8;

        for (voucher_id, voucher_no, created_at) in &rows {
            let local = *created_at + Duration::hours(BUSINESS_HOUR_OFFSET);
            let hour = local.hour();
            if hour >= night_start || hour < night_end {
                findings.push(Self::create_finding(
                    tenant_id,
                    rule.id,
                    "voucher",
                    &voucher_id.to_string(),
                    "unusual_time",
                    &rule.severity,
                    &format!(
                        "凭证 {} 在非常规时间（UTC+8）{:02}:{:02} 创建",
                        voucher_no,
                        hour,
                        local.minute()
                    ),
                    serde_json::json!({
                        "voucher_no": voucher_no,
                        "created_at_utc": created_at,
                        "created_at_business_tz": local,
                        "business_hour": hour,
                    }),
                ));
            }
        }
        Ok(findings)
    }

    async fn detect_round_amounts(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule: &AuditRule,
    ) -> Result<Vec<AuditFinding>, sqlx::Error> {
        // 金额全链 Decimal（money-type-convention）：阈值不再用 f64 与 numeric 比较
        let min_amount = rule
            .condition
            .get("min_amount")
            .and_then(|v| v.as_f64())
            .and_then(Decimal::from_f64_retain)
            .unwrap_or_else(|| Decimal::from(10_000));

        let mut scope = db.scope_with(txn).await?;
        // total_amount 是后补列（DECIMAL(18,2) 可空），新凭证可能只写了借贷合计：
        // 金额口径取 COALESCE(total_amount, total_debit)，避免 NULL 让整批解码失败。
        let rows: Vec<(Uuid, String, Decimal)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT id, voucher_no, COALESCE(total_amount, total_debit) AS amount
               FROM finance.core_finance_vouchers
               WHERE tenant_id = $1 AND deleted_at IS NULL
               AND COALESCE(total_amount, total_debit) >= $2
               AND ROUND(COALESCE(total_amount, total_debit), 0) = COALESCE(total_amount, total_debit)
               AND status NOT IN ('draft', 'cancelled')
               LIMIT 100"#
        ))
        .bind(tenant_id)
        .bind(min_amount)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut findings = Vec::new();
        for (voucher_id, voucher_no, amount) in &rows {
            findings.push(Self::create_finding(
                tenant_id,
                rule.id,
                "voucher",
                &voucher_id.to_string(),
                "round_amount",
                &rule.severity,
                &format!(
                    "凭证 {} 金额 {:.0} 为整数，可能存在风险",
                    voucher_no, amount
                ),
                serde_json::json!({
                    "voucher_no": voucher_no,
                    "amount": amount,
                }),
            ));
        }
        Ok(findings)
    }

    fn create_finding(
        tenant_id: Uuid,
        rule_id: Uuid,
        entity_type: &str,
        entity_id: &str,
        finding_type: &str,
        severity: &str,
        description: &str,
        evidence: serde_json::Value,
    ) -> AuditFinding {
        AuditFinding {
            id: Uuid::new_v4(),
            tenant_id,
            rule_id,
            entity_type: entity_type.to_string(),
            entity_id: entity_id.to_string(),
            finding_type: finding_type.to_string(),
            severity: severity.to_string(),
            description: description.to_string(),
            evidence,
            status: FindingStatus::Open.as_str().to_string(),
            detected_at: Utc::now(),
            resolved_at: None,
            resolved_by: None,
        }
    }

    pub async fn get_findings(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        status: Option<String>,
        severity: Option<String>,
        entity_type: Option<String>,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<AuditFinding>, i64), sqlx::Error> {
        let (page, page_size) = normalize_pagination(Some(page), Some(page_size));
        let offset = (page - 1) * page_size;

        // 固定占位符：tenant $1、status $2、severity $3、entity_type $4、LIMIT $5 / OFFSET $6
        let filter = "($1::uuid IS NULL OR tenant_id = $1) AND ($2::text IS NULL OR status = $2) AND ($3::text IS NULL OR severity = $3) AND ($4::text IS NULL OR entity_type = $4)";
        let count_query =
            format!("SELECT COUNT(*) FROM finance.finance_audit_findings_v52 WHERE {filter}");
        let data_query = format!(
            "SELECT id, tenant_id, rule_id, entity_type, entity_id::text AS entity_id, finding_type, severity, description, evidence::jsonb AS evidence, status, detected_at, resolved_at, resolved_by FROM finance.finance_audit_findings_v52 WHERE {filter} ORDER BY detected_at DESC LIMIT $5 OFFSET $6"
        );

        let mut scope = db.scope_with(txn).await?;
        let total: i64 = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_query))
            .bind(tenant_id)
            .bind(status.as_deref())
            .bind(severity.as_deref())
            .bind(entity_type.as_deref())
            .fetch_one(&mut scope)
            .await?;

        let items = sqlx::query_as::<_, AuditFinding>(sqlx::AssertSqlSafe(data_query))
            .bind(tenant_id)
            .bind(status.as_deref())
            .bind(severity.as_deref())
            .bind(entity_type.as_deref())
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;

        Ok((items, total))
    }

    pub async fn resolve_finding(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        id: Uuid,
        tenant_id: Uuid,
        resolution: &str,
        resolved_by: &str,
    ) -> Result<AuditFinding, TopemsError> {
        let now = Utc::now();

        let mut scope = db.scope_with(txn).await?;
        let finding = sqlx::query_as::<_, AuditFinding>(only_own_schema_query!(
            "finance",
            r#"SELECT id, tenant_id, rule_id, entity_type, entity_id::text AS entity_id, finding_type, severity, description, evidence::jsonb AS evidence, status, detected_at, resolved_at, resolved_by
               FROM finance.finance_audit_findings_v52 WHERE id = $1 AND tenant_id = $2"#
        ))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("审计发现不存在".to_string()))?;

        let current = FindingStatus::from_db_str(&finding.status).ok_or_else(|| {
            TopemsError::ValidationFailed("审计发现当前状态不在规范集合内".to_string())
        })?;
        current
            .can_transition_to(FindingStatus::Resolved)
            .map_err(TopemsError::ValidationFailed)?;

        // 已解决：幂等返回原记录，不重复写 resolved_at / resolution
        if current == FindingStatus::Resolved {
            scope.commit().await?;
            return Ok(finding);
        }

        let resolved = sqlx::query_as::<_, AuditFinding>(only_own_schema_query!("finance", r#"UPDATE finance.finance_audit_findings_v52
               SET status = 'resolved', resolved_at = $1, resolved_by = $2,
                   evidence = jsonb_set(COALESCE(NULLIF(evidence, '')::jsonb, '{}'::jsonb), '{resolution}', to_jsonb($3::text))::text,
                   updated_at = NOW()
               WHERE id = $4 AND tenant_id = $5 AND status = 'open'
               RETURNING id, tenant_id, rule_id, entity_type, entity_id::text AS entity_id, finding_type, severity, description, evidence::jsonb AS evidence, status, detected_at, resolved_at, resolved_by"#))
        .bind(now)
        .bind(resolved_by)
        .bind(resolution)
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("审计发现状态已被并发修改，处理失败".to_string())
        })?;
        scope.commit().await?;
        Ok(resolved)
    }
}

// ==================== 2. 异常检测 ====================

pub struct AnomalyDetector;

/// 统计量（metric_value / confidence）出参保留的小数位数。
/// f64 统计值直接转 Decimal 会带二进制尾差，出参又是 JSON 字符串，必须先按固定位数收敛。
const STAT_METRIC_SCALE: u32 = 6;

impl AnomalyDetector {
    pub async fn detect(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: DetectAnomalyRequest,
    ) -> Result<Vec<AnomalyAlert>, sqlx::Error> {
        let mut alerts = Vec::new();
        let detection_type = req.detection_type.as_deref();

        match detection_type {
            Some("z_score") | None => {
                let z_score_alerts = Self::z_score_detection(db, txn, tenant_id).await?;
                alerts.extend(z_score_alerts);
            }
            _ => {}
        }

        match detection_type {
            Some("benford") | None => {
                let benford_alerts = Self::benford_detection(db, txn, tenant_id).await?;
                alerts.extend(benford_alerts);
            }
            _ => {}
        }

        match detection_type {
            Some("time_based") | None => {
                let time_alerts = Self::time_based_detection(db, txn, tenant_id).await?;
                alerts.extend(time_alerts);
            }
            _ => {}
        }

        match detection_type {
            Some("frequency") | None => {
                let freq_alerts = Self::frequency_detection(db, txn, tenant_id).await?;
                alerts.extend(freq_alerts);
            }
            _ => {}
        }

        match detection_type {
            Some("amount_velocity") | None => {
                let velocity_alerts = Self::amount_velocity_detection(db, txn, tenant_id).await?;
                alerts.extend(velocity_alerts);
            }
            _ => {}
        }

        // 落库并按「同租户 + 同检测类型 + 同实体 且未解决」去重：
        // 原实现每次 detect 都把全部预警重新 INSERT 一遍，跑两次就有两份，
        // 前端列表按 created_at 倒序看就是满屏重复。
        let mut scope = db.scope_with(txn).await?;
        let mut inserted_alerts = Vec::with_capacity(alerts.len());
        for alert in &alerts {
            let inserted = sqlx::query_as::<_, AnomalyAlert>(
                only_own_schema_query!("finance", r#"INSERT INTO finance.finance_anomaly_alerts_v52
                    (id, tenant_id, detection_type, entity_type, entity_id, metric_value, expected_range, confidence, severity, description, is_resolved, created_at)
                SELECT $1::uuid, $2::uuid, $3::varchar, $4::varchar, $5::uuid, $6::numeric, $7::text, $8::numeric, $9::varchar, $10::text, false, $11::timestamptz
                WHERE NOT EXISTS (
                    SELECT 1 FROM finance.finance_anomaly_alerts_v52 a
                    WHERE a.tenant_id = $2 AND a.detection_type = $3
                      AND a.entity_id = $5::uuid AND a.is_resolved = false
                )
                RETURNING id, tenant_id, detection_type, entity_type, entity_id::text AS entity_id,
                          metric_value, expected_range,
                          confidence, severity, description, is_resolved, created_at"#),
            )
            .bind(alert.id)
            .bind(alert.tenant_id)
            .bind(&alert.detection_type)
            .bind(&alert.entity_type)
            .bind(&alert.entity_id)
            .bind(alert.metric_value)
            .bind(&alert.expected_range)
            .bind(alert.confidence)
            .bind(&alert.severity)
            .bind(&alert.description)
            .bind(alert.created_at)
            .fetch_optional(&mut scope)
            .await?;

            if let Some(row) = inserted {
                inserted_alerts.push(row);
            }
        }
        scope.commit().await?;

        Ok(inserted_alerts)
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    async fn z_score_detection(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
    ) -> Result<Vec<AnomalyAlert>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 只取原始金额：原先还 SELECT 了 AVG()/STDDEV() OVER ()，但 Rust 侧把这两列
        // 直接丢弃后自己重算，且 SQL 是样本标准差（/n-1）、Rust 是总体标准差（/n），
        // 同一份数据两套口径。现在统计量只在 Rust 侧算一次。
        let rows: Vec<(Uuid, String, Decimal)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT id, voucher_no, COALESCE(total_amount, total_debit) AS amount
               FROM finance.core_finance_vouchers
               WHERE tenant_id = $1 AND deleted_at IS NULL
               AND status NOT IN ('draft', 'cancelled')
               AND COALESCE(total_amount, total_debit) > 0
               AND created_at > NOW() - INTERVAL '30 days'
               ORDER BY created_at DESC
               LIMIT 500"#
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut alerts = Vec::new();
        // 金额在 SQL 与解码层保持 numeric/Decimal（契约 §3），只在统计窗口内转 f64。
        let amounts: Vec<f64> = rows
            .iter()
            .map(|(_, _, v)| v.to_f64().unwrap_or(0.0))
            .collect();

        // 样本标准差至少需要 3 个样本才有区分度（2 个样本的 /n-1 会把两条都判成极端）
        if amounts.len() < 3 {
            return Ok(alerts);
        }

        let n = amounts.len() as f64;
        let mean: f64 = amounts.iter().sum::<f64>() / n;
        let variance: f64 = amounts.iter().map(|a| (a - mean).powi(2)).sum::<f64>() / (n - 1.0);
        let std_dev = variance.sqrt();

        if std_dev < 0.001 {
            return Ok(alerts);
        }

        for (idx, (voucher_id, voucher_no, _)) in rows.iter().enumerate() {
            let amt = amounts[idx];
            let z = (amt - mean).abs() / std_dev;
            if z > 3.0 {
                let severity = if z > 5.0 { "critical" } else { "high" };
                alerts.push(Self::create_alert(
                    tenant_id,
                    "z_score",
                    "voucher",
                    &voucher_id.to_string(),
                    amt,
                    &format!(
                        "{:.2} ± {:.2}（均值±3σ，样本 n={}）",
                        mean,
                        std_dev * 3.0,
                        rows.len()
                    ),
                    (z / 10.0).min(1.0),
                    severity,
                    &format!(
                        "凭证 {} 金额 {:.2} 偏离均值 {:.2} 达 {:.1} 个标准差",
                        voucher_no, amt, mean, z
                    ),
                ));
            }
        }
        Ok(alerts)
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    async fn benford_detection(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
    ) -> Result<Vec<AnomalyAlert>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 金额口径 COALESCE(total_amount, total_debit)：total_amount 可空。
        // 原写法 `ABS(total_amount) ... WHERE total_amount > 0` 里 ABS 恒等于原值，是噪声。
        let rows: Vec<(Uuid, String, Decimal)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT id, voucher_no, COALESCE(total_amount, total_debit) AS amount
               FROM finance.core_finance_vouchers
               WHERE tenant_id = $1 AND deleted_at IS NULL
               AND status NOT IN ('draft', 'cancelled')
               AND COALESCE(total_amount, total_debit) > 0
               ORDER BY created_at DESC
               LIMIT 1000"#
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut digit_counts = [0i64; 10];

        for (_, _, v) in &rows {
            let first_digit = Self::get_first_digit(v.to_f64().unwrap_or(0.0));
            if first_digit > 0 && first_digit < 10 {
                digit_counts[first_digit] += 1;
            }
        }

        // 分母只算「首位数字落在 1..=9」的样本：原实现用 rows.len()，
        // 把 0 / 负数 / 无法取首位（返回 0）的行也算进总数，
        // 9 个频次之和因此系统性小于 100%，偏差被整体放大。
        let total: f64 = digit_counts[1..].iter().sum::<i64>() as f64;

        let mut alerts = Vec::new();
        if total > 10.0 {
            let benford_expected = [
                0.301, 0.176, 0.125, 0.097, 0.079, 0.067, 0.058, 0.051, 0.046,
            ];

            for d in 1..=9 {
                let observed = digit_counts[d] as f64 / total;
                let expected = benford_expected[d - 1];
                let deviation = (observed - expected).abs() / expected;

                if deviation > 0.5 {
                    alerts.push(Self::create_alert(
                        tenant_id,
                        "benford",
                        "voucher",
                        &derive_entity_uuid(tenant_id, "benford", &format!("digit_{d}")).to_string(),
                        observed,
                        &format!("{expected:.3} (Benford 期望，首位 {d})"),
                        (1.0 - deviation).max(0.0),
                        "high",
                        &format!(
                            "首位数字 {} 出现频率 {:.1}% 偏离 Benford 定律期望值 {:.1}%（样本 {} 条）",
                            d,
                            observed * 100.0,
                            expected * 100.0,
                            total
                        ),
                    ));
                }
            }
        }
        Ok(alerts)
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    async fn time_based_detection(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
    ) -> Result<Vec<AnomalyAlert>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let row_limit = 500;
        // created_at 是「无时区 TIMESTAMP + 以 UTC 写入」，业务时段要按 Asia/Shanghai 判：
        // 先把它标成 UTC 再转上海（直接 `created_at AT TIME ZONE 'Asia/Shanghai'`
        // 会把它当成上海本地时间，等于不偏移）。
        let hour_rows: Vec<(i32, i64)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT EXTRACT(HOUR FROM (created_at AT TIME ZONE 'UTC') AT TIME ZONE 'Asia/Shanghai')::int AS biz_hour,
                      COUNT(*) AS cnt
               FROM (
                   SELECT created_at
                   FROM finance.core_finance_vouchers
                   WHERE tenant_id = $1 AND deleted_at IS NULL
                   AND status NOT IN ('draft', 'cancelled')
                   AND created_at > NOW() - INTERVAL '30 days'
                   ORDER BY created_at DESC
                   LIMIT 500
               ) t
               GROUP BY biz_hour"#
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let total: f64 = hour_rows.iter().map(|(_, cnt)| *cnt as f64).sum();

        let mut alerts = Vec::new();
        if total > 50.0 {
            let expected_per_hour = total / 24.0;
            for (hour, count) in &hour_rows {
                let ratio = *count as f64 / expected_per_hour;
                if ratio > 3.0 {
                    alerts.push(Self::create_alert(
                        tenant_id,
                        "time_based",
                        "voucher",
                        &derive_entity_uuid(tenant_id, "time_based", &format!("hour_{hour}"))
                            .to_string(),
                        *count as f64,
                        &format!("预期 {expected_per_hour:.1} 条/小时"),
                        (1.0 - (ratio - 1.0) / 3.0).max(0.0),
                        "medium",
                        &format!(
                            "北京时间 {hour:02}:00 时段凭证 {count} 条，超出预期 {ratio:.1} 倍（样本上限 {row_limit}）"
                        ),
                    ));
                }
            }
        }
        Ok(alerts)
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    async fn frequency_detection(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
    ) -> Result<Vec<AnomalyAlert>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 均值必须在**全部**用户上算（原实现先 LIMIT 20 再对 20 个里算平均，
        // 均值被头部用户抬高了，普通用户几乎永远不会被判超标 = 系统性漏报）。
        let rows: Vec<(String, i64, Decimal)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"WITH per_user AS (
                   SELECT created_by, COUNT(*) AS cnt
                   FROM finance.core_finance_vouchers
                   WHERE tenant_id = $1 AND deleted_at IS NULL
                     AND status NOT IN ('draft', 'cancelled')
                     AND created_at > NOW() - INTERVAL '7 days'
                   GROUP BY created_by
               )
               SELECT created_by, cnt, (SELECT AVG(cnt) FROM per_user) AS avg_cnt
               FROM per_user
               ORDER BY cnt DESC
               LIMIT 20"#
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut alerts = Vec::new();
        if let Some((_, _, avg_dec)) = rows.first() {
            // AVG(cnt) 是 numeric，直接以 Decimal 解码（不再 `::float8` 中转：
            // svc/ 内 `::float8` 只降不升）。算术比较仍按 f64 做，只在展示/比较时取用。
            let avg = avg_dec.to_f64().unwrap_or(0.0);
            if avg > 0.0 {
                for (user, count, _) in &rows {
                    if *count as f64 > avg * 3.0 {
                        alerts.push(Self::create_alert(
                            tenant_id,
                            "frequency",
                            "user",
                            &derive_entity_uuid(tenant_id, "frequency", user).to_string(),
                            *count as f64,
                            &format!("全体用户平均 {avg:.1} 条/周"),
                            0.8,
                            "medium",
                            &format!(
                                "用户 {} 本周创建凭证 {} 条，超出全体平均 {:.1} 倍",
                                user,
                                count,
                                *count as f64 / avg
                            ),
                        ));
                    }
                }
            }
        }
        Ok(alerts)
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    async fn amount_velocity_detection(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
    ) -> Result<Vec<AnomalyAlert>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 原来 `DATE_TRUNC('day', created_at)` 返回 timestamp 却按 String 解码，
        // 运行时必然类型不匹配（整条端点 500）。这里在 SQL 里就格式化成文本；
        // 日期按业务时区切分，金额口径 COALESCE(total_amount, total_debit)。
        let rows: Vec<(String, Decimal)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT to_char(DATE_TRUNC('day', (created_at AT TIME ZONE 'UTC') AT TIME ZONE 'Asia/Shanghai'), 'YYYY-MM-DD') AS day,
                      SUM(COALESCE(total_amount, total_debit)) AS daily_total
               FROM finance.core_finance_vouchers
               WHERE tenant_id = $1 AND deleted_at IS NULL
               AND status NOT IN ('draft', 'cancelled')
               AND created_at > NOW() - INTERVAL '30 days'
               GROUP BY 1
               ORDER BY 1 DESC
               LIMIT 30"#
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut alerts = Vec::new();
        if rows.len() >= 7 {
            // 金额在 SQL 与解码层都保持 numeric/Decimal（契约 §3），只在本函数内做统计时转 f64。
            let amounts: Vec<f64> = rows
                .iter()
                .map(|(_, v)| v.to_f64().unwrap_or(0.0))
                .collect();
            let mean: f64 = amounts.iter().sum::<f64>() / amounts.len() as f64;

            for (idx, (day, _)) in rows.iter().enumerate() {
                let amount = amounts[idx];
                if mean > 0.0 {
                    let ratio = amount / mean;
                    if !(0.1..=5.0).contains(&ratio) {
                        alerts.push(Self::create_alert(
                            tenant_id,
                            "amount_velocity",
                            "daily",
                            &derive_entity_uuid(tenant_id, "amount_velocity", day).to_string(),
                            amount,
                            &format!("日均 {mean:.2}"),
                            (1.0 - (ratio - 1.0).abs() / 5.0).max(0.0),
                            if ratio > 10.0 { "high" } else { "medium" },
                            &format!(
                                "{} 日交易额 {:.2} 较日均 {:.2} 变化 {:.1} 倍",
                                day, amount, mean, ratio
                            ),
                        ));
                    }
                }
            }
        }
        Ok(alerts)
    }

    fn create_alert(
        tenant_id: Uuid,
        detection_type: &str,
        entity_type: &str,
        entity_id: &str,
        metric_value: f64,
        expected_range: &str,
        confidence: f64,
        severity: &str,
        description: &str,
    ) -> AnomalyAlert {
        // 检测内部用 f64 做统计，落库/出参前转 Decimal。f64→Decimal 会原样带进二进制尾差
        // （0.95 会变成 0.9499999999999999555910790146），而这两个字段的出参是 JSON 字符串，
        // 必须按固定 6 位小数收敛后再序列化，否则前端拿到的是无意义的长尾数字串。
        // 取整一律 MidpointAwayFromZero，禁止 round_dp 默认的银行家舍入。
        let metric_value = Decimal::from_f64_retain(metric_value)
            .unwrap_or(Decimal::ZERO)
            .round_dp_with_strategy(STAT_METRIC_SCALE, RoundingStrategy::MidpointAwayFromZero)
            .normalize();
        let confidence = Decimal::from_f64_retain(confidence)
            .unwrap_or(Decimal::ZERO)
            .round_dp_with_strategy(STAT_METRIC_SCALE, RoundingStrategy::MidpointAwayFromZero)
            .normalize();
        AnomalyAlert {
            id: Uuid::new_v4(),
            tenant_id,
            detection_type: detection_type.to_string(),
            entity_type: entity_type.to_string(),
            entity_id: entity_id.to_string(),
            metric_value,
            expected_range: expected_range.to_string(),
            confidence,
            severity: severity.to_string(),
            description: description.to_string(),
            is_resolved: false,
            created_at: Utc::now(),
        }
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn get_first_digit(n: f64) -> usize {
        if n <= 0.0 {
            return 0;
        }
        let mut x = n;
        while x >= 10.0 {
            x /= 10.0;
        }
        while x < 1.0 {
            x *= 10.0;
        }
        x as usize
    }

    pub async fn get_alerts(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        detection_type: Option<String>,
        severity: Option<String>,
        is_resolved: Option<bool>,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<AnomalyAlert>, i64), sqlx::Error> {
        let (page, page_size) = normalize_pagination(Some(page), Some(page_size));
        let offset = (page - 1) * page_size;

        // 固定占位符：tenant $1、detection_type $2、severity $3、is_resolved $4、LIMIT $5 / OFFSET $6
        let filter = "($1::uuid IS NULL OR tenant_id = $1) AND ($2::text IS NULL OR detection_type = $2) AND ($3::text IS NULL OR severity = $3) AND ($4::bool IS NULL OR is_resolved = $4)";
        let count_query =
            format!("SELECT COUNT(*) FROM finance.finance_anomaly_alerts_v52 WHERE {filter}");
        // metric_value / confidence 是 numeric(18,2)，结构体同为 Decimal：
        // 直接按 numeric 取回，不做 ::float8 中转（money 口径禁止 numeric 走 float8）。
        let data_query = format!(
            "SELECT id, tenant_id, detection_type, entity_type, entity_id::text AS entity_id, metric_value, expected_range, confidence, severity, description, is_resolved, created_at FROM finance.finance_anomaly_alerts_v52 WHERE {filter} ORDER BY created_at DESC LIMIT $5 OFFSET $6"
        );

        let mut scope = db.scope_with(txn).await?;
        let total: i64 = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_query))
            .bind(tenant_id)
            .bind(detection_type.as_deref())
            .bind(severity.as_deref())
            .bind(is_resolved)
            .fetch_one(&mut scope)
            .await?;

        let items = sqlx::query_as::<_, AnomalyAlert>(sqlx::AssertSqlSafe(data_query))
            .bind(tenant_id)
            .bind(detection_type.as_deref())
            .bind(severity.as_deref())
            .bind(is_resolved)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;

        Ok((items, total))
    }

    pub async fn configure(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        detection_type: &str,
        enabled: bool,
        parameters: serde_json::Value,
    ) -> Result<(), sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // parameters 列为 text：参数以 jsonb 发送后转文本落地
        sqlx::query(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_detection_configs_v52
                (tenant_id, detection_type, is_enabled, parameters, updated_at)
            VALUES ($1, $2, $3, $4::jsonb::text, $5)
            ON CONFLICT (tenant_id, detection_type) DO UPDATE
            SET is_enabled = EXCLUDED.is_enabled,
                parameters = EXCLUDED.parameters,
                updated_at = EXCLUDED.updated_at"#
        ))
        .bind(tenant_id)
        .bind(detection_type)
        .bind(enabled)
        .bind(parameters)
        .bind(Utc::now())
        .execute(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(())
    }

    #[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
    pub async fn get_summary(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        detection_type: Option<String>,
    ) -> Result<DetectionSummary, sqlx::Error> {
        // 原实现把整表 `finance_anomaly_alerts_v52` 全拉进内存再 filter().count()：
        // 无 WHERE、无租户、无上限，大租户下直接 OOM，且聚合口径分散在 Rust 里。
        // 改为 SQL 聚合（带租户 / 检测类型谓词）。
        let filter =
            "($1::uuid IS NULL OR tenant_id = $1) AND ($2::text IS NULL OR detection_type = $2)";
        let totals_query = format!(
            r#"SELECT COUNT(*)::int8 AS total,
                      COUNT(*) FILTER (WHERE severity = 'critical')::int8 AS critical,
                      COUNT(*) FILTER (WHERE severity = 'high')::int8 AS high,
                      COUNT(*) FILTER (WHERE severity = 'medium')::int8 AS medium,
                      COUNT(*) FILTER (WHERE severity = 'low')::int8 AS low,
                      COUNT(*) FILTER (WHERE is_resolved)::int8 AS resolved
               FROM finance.finance_anomaly_alerts_v52 WHERE {filter}"#
        );
        let by_type_query = format!(
            "SELECT detection_type, COUNT(*)::int8 FROM finance.finance_anomaly_alerts_v52 WHERE {filter} GROUP BY detection_type"
        );

        let mut scope = db.scope_with(txn).await?;
        let (total, critical, high, medium, low, resolved): (i64, i64, i64, i64, i64, i64) =
            sqlx::query_as(sqlx::AssertSqlSafe(totals_query))
                .bind(tenant_id)
                .bind(detection_type.as_deref())
                .fetch_one(&mut scope)
                .await?;

        let by_type_rows: Vec<(String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(by_type_query))
            .bind(tenant_id)
            .bind(detection_type.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;

        Ok(DetectionSummary {
            total_alerts: total,
            critical_count: critical,
            high_count: high,
            medium_count: medium,
            low_count: low,
            by_type: by_type_rows.into_iter().collect(),
            resolved_count: resolved,
        })
    }
}

// ==================== 3. 实时预警 ====================

pub struct AlertManager;

impl AlertManager {
    pub async fn create_config(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateAlertConfigRequest,
    ) -> Result<AlertConfig, sqlx::Error> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let cooldown = req.cooldown.unwrap_or(300);
        let is_active = req.is_active.unwrap_or(true);

        let mut scope = db.scope_with(txn).await?;
        // threshold 列是 numeric(18,2)（历史骨架壳表），结构体是 String：
        // 参数以 text 发送后显式 `::numeric`，读出时 `threshold::text`。
        // recipients 列是 text，参数以 jsonb 发送后转文本。
        let config = sqlx::query_as::<_, AlertConfig>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_alert_configs_v52
                (id, tenant_id, channel, threshold, cooldown, recipients, is_active, created_at, updated_at)
            VALUES ($1, $2, $3, $4::numeric, $5, $6::jsonb::text, $7, $8, $9)
            RETURNING id, tenant_id, channel, threshold::text AS threshold, cooldown, recipients::jsonb AS recipients, is_active, created_at, updated_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.channel)
        .bind(&req.threshold)
        .bind(cooldown)
        .bind(&req.recipients)
        .bind(is_active)
        .bind(now)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(config)
    }

    pub async fn list_configs(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<AlertConfig>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let configs = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, channel, threshold::text AS threshold, cooldown, recipients::jsonb AS recipients, is_active, created_at, updated_at FROM finance.finance_alert_configs_v52 WHERE ($1::uuid IS NULL OR tenant_id = $1) ORDER BY created_at DESC"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(configs)
    }

    /// 投递一条预警并落 history。
    ///
    /// `entity_id` 走 `Uuid`：`finance_alert_history_v52.entity_id` 是 uuid 列，
    /// 原签名收 `&str` 时任何非 UUID 的实体键都会让整条 INSERT 因类型不符失败。
    ///
    /// 冷却：`AlertConfig.cooldown`（秒）此前从未被读取，等于配置形同虚设。
    /// 现在按「同租户 + 同渠道 + 同预警类型 + 同实体」在冷却窗口内只保留一条，
    /// 窗口内的重复触发直接返回已有记录，不重复投递、不重复写 history。
    pub async fn send(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        channel: &str,
        alert_type: &str,
        entity_id: Uuid,
        severity: &str,
        message: &str,
    ) -> Result<AlertHistory, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let configs = sqlx::query_as::<_, AlertConfig>(
            only_own_schema_query!("finance", "SELECT id, tenant_id, channel, threshold::text AS threshold, cooldown, recipients::jsonb AS recipients, is_active, created_at, updated_at FROM finance.finance_alert_configs_v52 WHERE tenant_id = $1 AND channel = $2 AND is_active = TRUE"),
        )
        .bind(tenant_id)
        .bind(channel)
        .fetch_all(&mut scope)
        .await?;

        // 多条同渠道配置时取最短冷却，避免某条配置把其它配置的冷却放大
        let cooldown_secs = configs
            .iter()
            .map(|c| i64::from(c.cooldown.max(0)))
            .min()
            .unwrap_or(0);

        if cooldown_secs > 0 {
            if let Some(recent) = sqlx::query_as::<_, AlertHistory>(
                only_own_schema_query!("finance", r#"SELECT id, tenant_id, channel, alert_type, entity_id::text AS entity_id, severity, message, is_delivered, is_acknowledged, acknowledged_by, created_at
                   FROM finance.finance_alert_history_v52
                   WHERE tenant_id = $1 AND channel = $2 AND alert_type = $3 AND entity_id = $4
                     AND created_at > NOW() - ($5::bigint * INTERVAL '1 second')
                   ORDER BY created_at DESC LIMIT 1"#),
            )
            .bind(tenant_id)
            .bind(channel)
            .bind(alert_type)
            .bind(entity_id)
            .bind(cooldown_secs)
            .fetch_optional(&mut scope)
            .await?
            {
                scope.commit().await?;
                return Ok(recent);
            }
        }

        let delivered = if configs.is_empty() {
            false
        } else {
            Self::deliver_alert(channel, message, &configs).await
        };

        let history_id = Uuid::new_v4();
        let now = Utc::now();

        let history = sqlx::query_as::<_, AlertHistory>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_alert_history_v52
                (id, tenant_id, channel, alert_type, entity_id, severity, message, is_delivered, is_acknowledged, acknowledged_by, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5::uuid, $6, $7, $8, $9, $10, $11, $11)
            RETURNING id, tenant_id, channel, alert_type, entity_id::text AS entity_id, severity, message, is_delivered, is_acknowledged, acknowledged_by, created_at"#),
        )
        .bind(history_id)
        .bind(tenant_id)
        .bind(channel)
        .bind(alert_type)
        .bind(entity_id)
        .bind(severity)
        .bind(message)
        .bind(delivered)
        .bind(false)
        .bind(None::<String>)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(history)
    }

    /// 投递实现。当前**没有**任何真实出口（websocket / SMTP / 钉钉 / webhook 都未接线），
    /// 原实现只打一行 info 就 `return true`，把 `is_delivered` 写成 `true`——
    /// 于是「已送达」全是真的假象。这里如实返回 `false` 并留 warn，
    /// 等真实渠道接入后再改。
    async fn deliver_alert(channel: &str, message: &str, configs: &[AlertConfig]) -> bool {
        if configs.is_empty() {
            return false;
        }
        tracing::warn!(
            channel,
            recipients = configs.len(),
            message,
            "finance audit-v52 预警投递渠道尚未接线，本条标记为未送达（is_delivered=false）"
        );
        false
    }

    pub async fn get_history(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        channel: Option<String>,
        is_delivered: Option<bool>,
        is_acknowledged: Option<bool>,
        page: i64,
        page_size: i64,
    ) -> Result<(Vec<AlertHistory>, i64), sqlx::Error> {
        let (page, page_size) = normalize_pagination(Some(page), Some(page_size));
        let offset = (page - 1) * page_size;

        // 固定占位符：tenant $1、channel $2、is_delivered $3、is_acknowledged $4、LIMIT $5 / OFFSET $6
        let filter = "($1::uuid IS NULL OR tenant_id = $1) AND ($2::text IS NULL OR channel = $2) AND ($3::bool IS NULL OR is_delivered = $3) AND ($4::bool IS NULL OR is_acknowledged = $4)";
        let count_query =
            format!("SELECT COUNT(*) FROM finance.finance_alert_history_v52 WHERE {filter}");
        let data_query = format!(
            "SELECT id, tenant_id, channel, alert_type, entity_id::text AS entity_id, severity, message, is_delivered, is_acknowledged, acknowledged_by, created_at FROM finance.finance_alert_history_v52 WHERE {filter} ORDER BY created_at DESC LIMIT $5 OFFSET $6"
        );

        let mut scope = db.scope_with(txn).await?;
        let total: i64 = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_query))
            .bind(tenant_id)
            .bind(channel.as_deref())
            .bind(is_delivered)
            .bind(is_acknowledged)
            .fetch_one(&mut scope)
            .await?;

        let items = sqlx::query_as::<_, AlertHistory>(sqlx::AssertSqlSafe(data_query))
            .bind(tenant_id)
            .bind(channel.as_deref())
            .bind(is_delivered)
            .bind(is_acknowledged)
            .bind(page_size)
            .bind(offset)
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;

        Ok((items, total))
    }

    /// 确认预警。
    ///
    /// 幂等：已确认的记录再次确认返回原记录，不覆盖 `acknowledged_by`
    /// （原实现无终态保护，任何持写权限的人都能反复改写确认人，等于没有留痕）。
    /// `acknowledged_by` 由调用方从登录态取，不接受请求体自报。
    pub async fn acknowledge(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        id: Uuid,
        tenant_id: Uuid,
        acknowledged_by: &str,
    ) -> Result<AlertHistory, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let history = sqlx::query_as::<_, AlertHistory>(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_alert_history_v52
               SET is_acknowledged = TRUE, acknowledged_by = $1, updated_at = NOW()
               WHERE id = $2 AND tenant_id = $3 AND is_acknowledged = FALSE
               RETURNING id, tenant_id, channel, alert_type, entity_id::text AS entity_id, severity, message, is_delivered, is_acknowledged, acknowledged_by, created_at"#),
        )
        .bind(acknowledged_by)
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;

        if let Some(history) = history {
            scope.commit().await?;
            return Ok(history);
        }

        // 未更新：要么不存在，要么已经确认过 —— 已确认的按幂等返回原记录
        let existing = sqlx::query_as::<_, AlertHistory>(
            only_own_schema_query!("finance", r#"SELECT id, tenant_id, channel, alert_type, entity_id::text AS entity_id, severity, message, is_delivered, is_acknowledged, acknowledged_by, created_at
               FROM finance.finance_alert_history_v52 WHERE id = $1 AND tenant_id = $2"#),
        )
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("预警记录不存在".to_string()))?;

        scope.commit().await?;
        Ok(existing)
    }
}

// ==================== 自动审计调度器 ====================

pub async fn auto_audit_scheduler(db: Db) {
    let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(3600));

    loop {
        interval.tick().await;

        // 系统通道：无请求上下文（启动/后台），登记 §2.1
        let tenants = match db.scope_read_system().await {
            Ok(mut scope) => {
                let rows = match sqlx::query_scalar::<_, Uuid>(
                    only_own_schema_query!("finance", "SELECT DISTINCT tenant_id FROM finance.finance_audit_rules_v52 WHERE deleted_at IS NULL AND is_active = TRUE"),
                )
                .fetch_all(&mut scope)
                .await
                {
                    Ok(rows) => rows,
                    Err(e) => {
                        tracing::error!("[audit_v52] 调度器查询待审计租户失败: {}", e);
                        Vec::new()
                    }
                };
                if let Err(e) = scope.commit().await {
                    tracing::error!("[audit_v52] 调度器读作用域提交失败: {}", e);
                }
                rows
            }
            Err(e) => {
                tracing::error!("[audit_v52] 系统通道创建失败: {}", e);
                Vec::new()
            }
        };

        if tenants.is_empty() {
            continue;
        }

        // 后台自动审计尚未接线：`run_audit` 需要请求侧的 `RlsTxnCell` 事务，
        // 而调度器没有独立事务入口（`Db::scope_with` 要外部 &mut Transaction）。
        // 原实现每小时对每个租户打一条 debug「跳过」——debug 级别在生产默认不可见，
        // 等于「没有任何人知道自动审计其实没在跑」。这里改为 warn，且只提示一次。
        static NOT_WIRED_LOGGED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        NOT_WIRED_LOGGED.get_or_init(|| {
            tracing::warn!(
                tenants = tenants.len(),
                "finance audit-v52 后台自动审计未启用（缺独立事务入口）：{} 个租户的审计规则不会按计划执行，需经 POST /audit-v52/run 手动触发",
                tenants.len()
            );
        });
    }
}

// ==================== API Handlers ====================

// gate: 细码 —— 写端点按 B390 口径要求 finance:audit:write（router 层 require_permission("finance:audit:write") 强制执行；finance:admin 不再顺带放行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:write"])),
    post,
    path = "/api/finance/audit-v52/rules",
    tag = "Audit-V52",
    operation_id = "create_audit_rule_handler",
    request_body = CreateAuditRuleRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn create_audit_rule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateAuditRuleRequest>,
) -> ApiResponse<AuditRule> {
    if let Err(msg) = validate_rule_category(&req.category) {
        return ApiResponse::bad_request(&msg);
    }
    if let Err(msg) = validate_severity(&req.severity) {
        return ApiResponse::bad_request(&msg);
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    let created_by = claims.username.clone();
    match AutoAuditEngine::create_rule(&state.db, txn, tenant_id, req, &created_by).await {
        Ok(rule) => ApiResponse::success(rule, "审计规则创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:read"])),
    get,
    path = "/api/finance/audit-v52/rules",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /audit-v52/rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_audit_rules_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AuditRuleQueryParams>,
) -> ApiResponse<Vec<AuditRule>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match AutoAuditEngine::list_rules(&state.db, txn, tenant_id, params.category, params.is_active)
        .await
    {
        Ok(rules) => ApiResponse::success(rules, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: 细码 —— 写端点按 B390 口径要求 finance:audit:write（router 层 require_permission("finance:audit:write") 强制执行；finance:admin 不再顺带放行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:write"])),
    put,
    path = "/api/finance/audit-v52/rules/{id}",
    tag = "Auto-Backfill",
    request_body = UpdateAuditRuleRequest,
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /audit-v52/rules/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_audit_rule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAuditRuleRequest>,
) -> ApiResponse<AuditRule> {
    if let Some(ref category) = req.category {
        if let Err(msg) = validate_rule_category(category) {
            return ApiResponse::bad_request(&msg);
        }
    }
    if let Some(ref severity) = req.severity {
        if let Err(msg) = validate_severity(severity) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoAuditEngine::update_rule(&state.db, txn, id, tenant_id, req).await {
        Ok(rule) => ApiResponse::success(rule, "更新成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: 细码 —— 写端点按 B390 口径要求 finance:audit:write（router 层 require_permission("finance:audit:write") 强制执行；finance:admin 不再顺带放行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:write"])),
    delete,
    path = "/api/finance/audit-v52/rules/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "delete /audit-v52/rules/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_audit_rule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoAuditEngine::delete_rule(&state.db, txn, id, tenant_id).await {
        // 原实现对「不存在 / 已删除 / 他人租户」一律回「删除成功」，
        // 前端据此把行移出列表，实际库里什么都没变。
        Ok(true) => ApiResponse::success((), "删除成功"),
        Ok(false) => ApiResponse::not_found("审计规则不存在或已删除"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:read"])),
    get,
    path = "/api/finance/audit-v52/findings",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /audit-v52/findings"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_audit_findings_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AuditFindingQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    // 分页归一后回填到响应：原实现把客户端传的 page/page_size 原样回显，
    // 与实际 LIMIT/OFFSET 用的值不一致（page=0 时回显 0、实际按 1 查）。
    let (page, page_size) = normalize_pagination(params.page, params.page_size);
    let status_filter = match params.status {
        None => None,
        Some(ref raw) => match FindingStatus::from_db_str(raw) {
            Some(status) => Some(status.as_str().to_string()),
            None => return ApiResponse::bad_request("status 仅支持 open/resolved/ignored"),
        },
    };
    match AutoAuditEngine::get_findings(
        &state.db,
        txn,
        tenant_id,
        status_filter,
        params.severity,
        params.entity_type,
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => ApiResponse::success(
            serde_json::json!({
                "items": items,
                "total": total,
                "page": page,
                "page_size": page_size,
            }),
            "查询成功",
        ),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: 细码 —— 写端点按 B390 口径要求 finance:audit:write（router 层 require_permission("finance:audit:write") 强制执行；finance:admin 不再顺带放行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:write"])),
    post,
    path = "/api/finance/audit-v52/findings/{id}/resolve",
    tag = "Audit-V52",
    operation_id = "resolve_finding_handler",
    request_body = ResolveFindingRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn resolve_finding_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<ResolveFindingRequest>,
) -> ApiResponse<AuditFinding> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    let resolved_by = claims.username.clone();
    match AutoAuditEngine::resolve_finding(
        &state.db,
        txn,
        id,
        tenant_id,
        &req.resolution,
        &resolved_by,
    )
    .await
    {
        Ok(finding) => ApiResponse::success(finding, "问题已处理"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: 细码 —— 写端点按 B390 口径要求 finance:audit:write（router 层 require_permission("finance:audit:write") 强制执行；finance:admin 不再顺带放行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:write"])),
    post,
    path = "/api/finance/audit-v52/run",
    tag = "Auto-Backfill",
    request_body = RunAuditRequest,
    responses((status = 200, description = "post /audit-v52/run"), (status = 500, description = "服务内部错误")),
)]
pub async fn run_audit_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RunAuditRequest>,
) -> ApiResponse<Vec<AuditFinding>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoAuditEngine::run_audit(&state.db, txn, tenant_id, req.rule_ids).await {
        Ok(findings) => ApiResponse::success(findings, "审计执行完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

async fn detect_anomalies_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<DetectAnomalyRequest>,
) -> ApiResponse<Vec<AnomalyAlert>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AnomalyDetector::detect(&state.db, txn, tenant_id, req).await {
        Ok(alerts) => ApiResponse::success(alerts, "异常检测完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:read"])),
    get,
    path = "/api/finance/audit-v52/anomaly/alerts",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /audit-v52/anomaly/alerts"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_anomaly_alerts_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AnomalyAlertQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    // 分页归一后回填到响应：原实现把客户端传的 page/page_size 原样回显，
    // 与实际 LIMIT/OFFSET 用的值不一致（page=0 时回显 0、实际按 1 查）。
    let (page, page_size) = normalize_pagination(params.page, params.page_size);
    match AnomalyDetector::get_alerts(
        &state.db,
        txn,
        tenant_id,
        params.detection_type,
        params.severity,
        params.is_resolved,
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => ApiResponse::success(
            serde_json::json!({
                "items": items,
                "total": total,
                "page": page,
                "page_size": page_size,
            }),
            "查询成功",
        ),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:read"])),
    get,
    path = "/api/finance/audit-v52/anomaly/summary",
    tag = "Audit-V52",
    operation_id = "get_detection_summary_handler",
    params(DetectionSummaryQueryParams),
    responses((status = 200, description = "OK")),
)]
pub async fn get_detection_summary_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DetectionSummaryQueryParams>,
) -> ApiResponse<DetectionSummary> {
    if let Some(ref raw) = params.detection_type {
        if let Err(msg) = validate_detection_type(raw) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match AnomalyDetector::get_summary(&state.db, txn, tenant_id, params.detection_type).await {
        Ok(summary) => ApiResponse::success(summary, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: 细码 —— 写端点按 B390 口径要求 finance:audit:write（router 层 require_permission("finance:audit:write") 强制执行；finance:admin 不再顺带放行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:write"])),
    post,
    path = "/api/finance/audit-v52/anomaly/config",
    tag = "Auto-Backfill",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses((status = 200, description = "post /audit-v52/anomaly/config"), (status = 500, description = "服务内部错误")),
)]
pub async fn configure_detection_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<()> {
    // detection_type 是这张配置表的业务主键之一（唯一索引 tenant_id + detection_type），
    // 原实现缺省成空字符串直接写库：既造出 `''` 这条永远匹配不上的脏配置，
    // 也让「关闭检测」的调用悄悄变成「新增一条空类型配置」。
    let Some(raw_type) = req.get("detection_type").and_then(|v| v.as_str()) else {
        return ApiResponse::bad_request("detection_type 必填");
    };
    let detection_type = raw_type.trim().to_string();
    if let Err(msg) = validate_detection_type(&detection_type) {
        return ApiResponse::bad_request(&msg);
    }
    let Some(enabled) = req.get("is_enabled").and_then(|v| v.as_bool()) else {
        return ApiResponse::bad_request("is_enabled 必填（true/false）");
    };
    let parameters = req
        .get("parameters")
        .cloned()
        .unwrap_or(serde_json::json!({}));

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AnomalyDetector::configure(
        &state.db,
        txn,
        tenant_id,
        &detection_type,
        enabled,
        parameters,
    )
    .await
    {
        Ok(_) => ApiResponse::success((), "配置更新成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:read"])),
    get,
    path = "/api/finance/audit-v52/alerts",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /audit-v52/alerts"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_alerts_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertHistoryQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    // 分页归一后回填到响应：原实现把客户端传的 page/page_size 原样回显，
    // 与实际 LIMIT/OFFSET 用的值不一致（page=0 时回显 0、实际按 1 查）。
    let (page, page_size) = normalize_pagination(params.page, params.page_size);
    match AlertManager::get_history(
        &state.db,
        txn,
        tenant_id,
        params.channel,
        params.is_delivered,
        params.is_acknowledged,
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => ApiResponse::success(
            serde_json::json!({
                "items": items,
                "total": total,
                "page": page,
                "page_size": page_size,
            }),
            "查询成功",
        ),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: 细码 —— 写端点按 B390 口径要求 finance:audit:write（router 层 require_permission("finance:audit:write") 强制执行；finance:admin 不再顺带放行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:write"])),
    post,
    path = "/api/finance/audit-v52/alerts/config",
    tag = "Audit-V52",
    operation_id = "create_alert_config_handler",
    request_body = CreateAlertConfigRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn create_alert_config_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateAlertConfigRequest>,
) -> ApiResponse<AlertConfig> {
    if let Err(msg) = validate_alert_channel(&req.channel) {
        return ApiResponse::bad_request(&msg);
    }
    if let Err(msg) = validate_threshold(&req.threshold) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(cooldown) = req.cooldown {
        if !(0..=MAX_COOLDOWN_SECS).contains(&cooldown) {
            return ApiResponse::bad_request(&format!(
                "cooldown 取值范围 0..={MAX_COOLDOWN_SECS} 秒"
            ));
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AlertManager::create_config(&state.db, txn, tenant_id, req).await {
        Ok(config) => ApiResponse::success(config, "预警配置创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:audit:read"])),
    get,
    path = "/api/finance/audit-v52/alerts/config/list",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /audit-v52/alerts/config/list"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_alert_configs_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<AlertConfig>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match AlertManager::list_configs(&state.db, txn, tenant_id).await {
        Ok(configs) => ApiResponse::success(configs, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:audit:write"])),
    path = "/api/finance/audit-v52/alerts/{id}/acknowledge",
    tag = "Auto-Backfill",
    request_body = AcknowledgeAlertRequest,
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /audit-v52/alerts/{id}/acknowledge"), (status = 500, description = "服务内部错误")),
)]
pub async fn acknowledge_alert_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(_req): Json<AcknowledgeAlertRequest>,
) -> ApiResponse<AlertHistory> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    // 确认人取登录态，不采信请求体（原实现直接写 req.acknowledged_by = 可伪造留痕）
    let acknowledged_by = claims.username.clone();
    match AlertManager::acknowledge(&state.db, txn, id, tenant_id, &acknowledged_by).await {
        Ok(history) => ApiResponse::success(history, "预警已确认"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    // B375：此前整个 Router 只挂 `finance:audit:read`，
    // `POST/PUT/DELETE audit-v52/rules*`、`POST findings/{id}/resolve`、`POST audit-v52/run`、
    // `POST anomaly/detect`、`POST anomaly/config`、`POST alerts/config`、
    // `POST alerts/{id}/acknowledge` 这些写端点在独立部署（不经网关 `require_finance_write`）时
    // 对只读角色敞开。按 B390 口径下沉：读 = `finance:audit:read`，写 = `finance:audit:write`。
    let read_routes = Router::new()
        // A. 审计规则（读）
        .route(
            "/audit-v52/rules",
            axum::routing::get(list_audit_rules_handler),
        )
        // B. 审计发现（读）
        .route(
            "/audit-v52/findings",
            axum::routing::get(get_audit_findings_handler),
        )
        // D. 异常检测（读）
        .route(
            "/audit-v52/anomaly/alerts",
            axum::routing::get(get_anomaly_alerts_handler),
        )
        .route(
            "/audit-v52/anomaly/summary",
            axum::routing::get(get_detection_summary_handler),
        )
        // E. 实时预警（读）
        .route("/audit-v52/alerts", axum::routing::get(get_alerts_handler))
        .route(
            "/audit-v52/alerts/config/list",
            axum::routing::get(list_alert_configs_handler),
        )
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:audit:read"),
        ));

    let write_routes = Router::new()
        // A. 审计规则 CRUD（写）
        .route(
            "/audit-v52/rules",
            axum::routing::post(create_audit_rule_handler),
        )
        .route(
            "/audit-v52/rules/{id}",
            axum::routing::put(update_audit_rule_handler),
        )
        .route(
            "/audit-v52/rules/{id}",
            axum::routing::delete(delete_audit_rule_handler),
        )
        // B. 审计发现处置（写）
        .route(
            "/audit-v52/findings/{id}/resolve",
            axum::routing::post(resolve_finding_handler),
        )
        // C. 运行审计（写）
        .route("/audit-v52/run", axum::routing::post(run_audit_handler))
        // D. 异常检测（写）
        .route(
            "/audit-v52/anomaly/detect",
            axum::routing::post(detect_anomalies_handler),
        )
        .route(
            "/audit-v52/anomaly/config",
            axum::routing::post(configure_detection_handler),
        )
        // E. 实时预警（写）
        .route(
            "/audit-v52/alerts/config",
            axum::routing::post(create_alert_config_handler),
        )
        .route(
            "/audit-v52/alerts/{id}/acknowledge",
            axum::routing::post(acknowledge_alert_handler),
        )
        // 写 = finance:audit:write（与 utoipa 注解一致）：原先挂 finance:admin 过粗，
        // 让「能改审计规则/跑审计/处置发现」只能靠财务全权管理员，无法单独授予审计管理员；
        // 也不能回落到模块级 write 门（任何持 finance:account:update 的角色都能改审计）。
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:audit:write"),
        ));

    read_routes.merge(write_routes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde_json::Value;

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn enum_audit_severity() {
        roundtrip(&AuditSeverity::Low);
        roundtrip(&AuditSeverity::Medium);
        roundtrip(&AuditSeverity::High);
        roundtrip(&AuditSeverity::Critical);
    }

    #[test]
    fn enum_finding_status() {
        roundtrip(&FindingStatus::Open);
        roundtrip(&FindingStatus::Resolved);
        roundtrip(&FindingStatus::Ignored);
    }

    #[test]
    fn enum_alert_channel() {
        roundtrip(&AlertChannel::WebSocket);
        roundtrip(&AlertChannel::Email);
        roundtrip(&AlertChannel::DingTalk);
        roundtrip(&AlertChannel::Webhook);
    }

    #[test]
    fn enum_detection_type() {
        roundtrip(&DetectionType::ZScore);
        roundtrip(&DetectionType::Benford);
        roundtrip(&DetectionType::TimeBased);
        roundtrip(&DetectionType::Frequency);
        roundtrip(&DetectionType::AmountVelocity);
    }

    #[test]
    fn struct_audit_rule() {
        let v = AuditRule {
            id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            name: "rule-1".into(),
            category: "revenue".into(),
            condition: serde_json::json!({"op":">","val":10000}),
            severity: "high".into(),
            schedule: "daily".into(),
            is_active: true,
            created_by: "tester".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_audit_finding() {
        let v = AuditFinding {
            id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            rule_id: Uuid::new_v4(),
            entity_type: "invoice".into(),
            entity_id: "INV-001".into(),
            finding_type: "amount_anomaly".into(),
            severity: "medium".into(),
            description: "金额异常".into(),
            evidence: serde_json::json!({"expected":100,"actual":500}),
            status: "open".into(),
            detected_at: Utc::now(),
            resolved_at: None,
            resolved_by: None,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_anomaly_alert() {
        let v = AnomalyAlert {
            id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            detection_type: "z_score".into(),
            entity_type: "transaction".into(),
            entity_id: "TX-001".into(),
            metric_value: Decimal::new(999, 0),
            expected_range: "0-100".into(),
            confidence: Decimal::new(95, 2),
            severity: "high".into(),
            description: "统计异常".into(),
            is_resolved: false,
            created_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_alert_config() {
        let v = AlertConfig {
            id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            channel: "email".into(),
            threshold: "high".into(),
            cooldown: 300,
            recipients: serde_json::json!(["a@b.com"]),
            is_active: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_alert_history() {
        let v = AlertHistory {
            id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            channel: "webhook".into(),
            alert_type: "anomaly".into(),
            entity_id: "ENT-001".into(),
            severity: "critical".into(),
            message: "test alert".into(),
            is_delivered: true,
            is_acknowledged: false,
            acknowledged_by: None,
            created_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_detection_summary() {
        let v = DetectionSummary {
            total_alerts: 100,
            critical_count: 2,
            high_count: 10,
            medium_count: 30,
            low_count: 58,
            by_type: [("z_score".into(), 40i64)].into(),
            resolved_count: 50,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_run_audit_request() {
        roundtrip(&RunAuditRequest { rule_ids: None });
        roundtrip(&RunAuditRequest {
            rule_ids: Some(vec![Uuid::new_v4()]),
        });
    }

    // ===== as_str / from_str / create_finding / create_alert / get_first_digit tests =====

    #[test]
    fn audit_severity_as_str_all_variants() {
        assert_eq!(AuditSeverity::Low.as_str(), "low");
        assert_eq!(AuditSeverity::Medium.as_str(), "medium");
        assert_eq!(AuditSeverity::High.as_str(), "high");
        assert_eq!(AuditSeverity::Critical.as_str(), "critical");
    }

    #[test]
    fn finding_status_as_str_all_variants() {
        assert_eq!(FindingStatus::Open.as_str(), "open");
        assert_eq!(FindingStatus::Resolved.as_str(), "resolved");
        assert_eq!(FindingStatus::Ignored.as_str(), "ignored");
    }

    #[test]
    fn alert_channel_as_str_all_variants() {
        assert_eq!(AlertChannel::WebSocket.as_str(), "websocket");
        assert_eq!(AlertChannel::Email.as_str(), "email");
        assert_eq!(AlertChannel::DingTalk.as_str(), "dingtalk");
        assert_eq!(AlertChannel::Webhook.as_str(), "webhook");
    }

    #[test]
    fn alert_channel_from_str_all_variants() {
        assert_eq!(
            AlertChannel::from_db_str("websocket"),
            Some(AlertChannel::WebSocket)
        );
        assert_eq!(
            AlertChannel::from_db_str("email"),
            Some(AlertChannel::Email)
        );
        assert_eq!(
            AlertChannel::from_db_str("dingtalk"),
            Some(AlertChannel::DingTalk)
        );
        assert_eq!(
            AlertChannel::from_db_str("webhook"),
            Some(AlertChannel::Webhook)
        );
    }

    #[test]
    fn alert_channel_from_str_unknown_returns_none() {
        assert_eq!(AlertChannel::from_db_str("unknown"), None);
        assert_eq!(AlertChannel::from_db_str(""), None);
    }

    #[test]
    fn create_finding_builds_correct_struct() {
        let tenant_id = Uuid::new_v4();
        let rule_id = Uuid::new_v4();
        let evidence = serde_json::json!({"key": "val"});
        let finding = AutoAuditEngine::create_finding(
            tenant_id,
            rule_id,
            "invoice",
            "INV-001",
            "amount_anomaly",
            "high",
            "金额异常",
            evidence.clone(),
        );
        assert_eq!(finding.tenant_id, tenant_id);
        assert_eq!(finding.rule_id, rule_id);
        assert_eq!(finding.entity_type, "invoice");
        assert_eq!(finding.entity_id, "INV-001");
        assert_eq!(finding.finding_type, "amount_anomaly");
        assert_eq!(finding.severity, "high");
        assert_eq!(finding.description, "金额异常");
        assert_eq!(finding.evidence, evidence);
        assert_eq!(finding.status, "open");
        assert!(finding.resolved_at.is_none());
        assert!(finding.resolved_by.is_none());
    }

    #[test]
    fn create_finding_with_empty_strings() {
        let finding = AutoAuditEngine::create_finding(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "",
            "",
            "",
            "",
            "",
            serde_json::json!({}),
        );
        assert_eq!(finding.entity_type, "");
        assert_eq!(finding.entity_id, "");
        assert_eq!(finding.finding_type, "");
        assert_eq!(finding.severity, "");
        assert_eq!(finding.status, "open");
    }

    #[test]
    fn create_alert_builds_correct_struct() {
        let tenant_id = Uuid::new_v4();
        let alert = AnomalyDetector::create_alert(
            tenant_id,
            "z_score",
            "transaction",
            "TX-001",
            999.0,
            "0-100",
            0.95,
            "high",
            "统计异常",
        );
        assert_eq!(alert.tenant_id, tenant_id);
        assert_eq!(alert.detection_type, "z_score");
        assert_eq!(alert.entity_type, "transaction");
        assert_eq!(alert.entity_id, "TX-001");
        assert_eq!(alert.metric_value, Decimal::new(999, 0));
        assert_eq!(alert.expected_range, "0-100");
        assert_eq!(alert.confidence, Decimal::new(95, 2));
        assert_eq!(alert.severity, "high");
        assert_eq!(alert.description, "统计异常");
        assert!(!alert.is_resolved);
    }

    #[test]
    fn create_alert_with_zero_values() {
        let alert =
            AnomalyDetector::create_alert(Uuid::new_v4(), "benford", "", "", 0.0, "", 0.0, "", "");
        assert_eq!(alert.metric_value, Decimal::ZERO);
        assert_eq!(alert.confidence, Decimal::ZERO);
        assert!(!alert.is_resolved);
    }

    #[test]
    fn get_first_digit_single_digit() {
        assert_eq!(AnomalyDetector::get_first_digit(1.0), 1);
        assert_eq!(AnomalyDetector::get_first_digit(5.0), 5);
        assert_eq!(AnomalyDetector::get_first_digit(9.0), 9);
    }

    #[test]
    fn get_first_digit_multi_digit() {
        assert_eq!(AnomalyDetector::get_first_digit(10.0), 1);
        assert_eq!(AnomalyDetector::get_first_digit(25.0), 2);
        assert_eq!(AnomalyDetector::get_first_digit(99.0), 9);
        assert_eq!(AnomalyDetector::get_first_digit(100.0), 1);
        assert_eq!(AnomalyDetector::get_first_digit(999.0), 9);
    }

    #[test]
    fn get_first_digit_decimal() {
        assert_eq!(AnomalyDetector::get_first_digit(0.5), 5);
        assert_eq!(AnomalyDetector::get_first_digit(0.1), 1);
        assert_eq!(AnomalyDetector::get_first_digit(0.01), 1);
        assert_eq!(AnomalyDetector::get_first_digit(0.05), 5);
    }

    #[test]
    fn get_first_digit_zero_or_negative() {
        assert_eq!(AnomalyDetector::get_first_digit(0.0), 0);
        assert_eq!(AnomalyDetector::get_first_digit(-1.0), 0);
        assert_eq!(AnomalyDetector::get_first_digit(-100.0), 0);
    }

    #[test]
    fn get_first_digit_large_number() {
        assert_eq!(AnomalyDetector::get_first_digit(1_000_000.0), 1);
        assert_eq!(AnomalyDetector::get_first_digit(5_000_000.0), 5);
        assert_eq!(AnomalyDetector::get_first_digit(9_999_999.0), 9);
    }
    #[test]
    fn finding_status_roundtrips() {
        for raw in FindingStatus::DB_VALUES {
            assert_eq!(
                FindingStatus::from_db_str(raw).map(|s| s.as_str()),
                Some(raw)
            );
        }
        assert_eq!(FindingStatus::from_db_str("bogus"), None);
    }

    #[test]
    fn finding_status_transition_matrix() {
        assert!(FindingStatus::Open
            .can_transition_to(FindingStatus::Resolved)
            .is_ok());
        assert!(FindingStatus::Open
            .can_transition_to(FindingStatus::Ignored)
            .is_ok());
        assert!(FindingStatus::Resolved
            .can_transition_to(FindingStatus::Resolved)
            .is_ok());
        assert!(FindingStatus::Ignored
            .can_transition_to(FindingStatus::Resolved)
            .is_err());
        assert!(FindingStatus::Resolved
            .can_transition_to(FindingStatus::Ignored)
            .is_err());
    }

    // ===== 白名单 / 归一化 / 派生键 =====

    #[test]
    fn rule_category_whitelist_accepts_builtin_and_rejects_others() {
        for cat in RULE_CATEGORIES {
            assert!(validate_rule_category(cat).is_ok(), "内置类别应通过: {cat}");
        }
        // 带空白的输入按 trim 后判定
        assert!(validate_rule_category("  round_amount ").is_ok());
        // 任何自定义类别都不再被接受（自定义类别曾是任意 SQL 执行的入口）
        for bad in ["custom", "sql", "", "amount_mismatch' OR 1=1 --"] {
            assert!(validate_rule_category(bad).is_err(), "应拒绝: {bad}");
        }
    }

    #[test]
    fn severity_whitelist_rejects_unknown() {
        for s in AuditSeverity::DB_VALUES {
            assert!(validate_severity(s).is_ok(), "应接受: {s}");
        }
        for bad in ["", "HIGH", "warning", "fatal"] {
            assert!(validate_severity(bad).is_err(), "应拒绝: {bad}");
        }
    }

    #[test]
    fn detection_type_whitelist_rejects_empty_string() {
        for t in DETECTION_TYPES {
            assert!(validate_detection_type(t).is_ok(), "应接受: {t}");
        }
        // 空字符串正是原 configure 的缺省值，必须被拒
        assert!(validate_detection_type("").is_err());
        assert!(validate_detection_type("zscore").is_err());
    }

    #[test]
    fn alert_channel_whitelist_rejects_unknown() {
        for c in AlertChannel::DB_VALUES {
            assert!(validate_alert_channel(c).is_ok(), "应接受: {c}");
        }
        assert!(validate_alert_channel("sms").is_err());
        assert!(validate_alert_channel("").is_err());
    }

    #[test]
    fn threshold_requires_numeric_with_at_most_two_decimals() {
        assert!(validate_threshold("100").is_ok());
        assert!(validate_threshold(" 99.5 ").is_ok());
        assert!(validate_threshold("0.01").is_ok());
        // severity 词不能当阈值（列是 numeric(18,2)）
        assert!(validate_threshold("high").is_err());
        assert!(validate_threshold("").is_err());
        assert!(validate_threshold("1.001").is_err());
    }

    #[test]
    fn pagination_is_clamped() {
        assert_eq!(normalize_pagination(None, None), (1, 20));
        // page=0 曾算出负 OFFSET
        assert_eq!(normalize_pagination(Some(0), Some(20)), (1, 20));
        assert_eq!(normalize_pagination(Some(-5), Some(10)), (1, 10));
        // 超大 page_size 曾被原样下发
        assert_eq!(normalize_pagination(Some(2), Some(100_000)), (2, 200));
        assert_eq!(normalize_pagination(Some(3), Some(0)), (3, 1));
    }

    #[test]
    fn derive_entity_uuid_is_stable_and_scoped() {
        let tenant_a = Uuid::parse_str("00000000-0000-0000-0000-00000000000a").unwrap();
        let tenant_b = Uuid::parse_str("00000000-0000-0000-0000-00000000000b").unwrap();

        let a1 = derive_entity_uuid(tenant_a, "time_based", "hour_14");
        let a2 = derive_entity_uuid(tenant_a, "time_based", "hour_14");
        assert_eq!(a1, a2, "同一租户同一桶必须稳定（去重依赖它）");

        assert_ne!(
            a1,
            derive_entity_uuid(tenant_a, "time_based", "hour_15"),
            "不同桶必须不同"
        );
        assert_ne!(
            a1,
            derive_entity_uuid(tenant_a, "benford", "hour_14"),
            "不同检测类型必须不同"
        );
        assert_ne!(
            a1,
            derive_entity_uuid(tenant_b, "time_based", "hour_14"),
            "跨租户必须不同（防止跨租户去重）"
        );
    }

    #[test]
    fn audit_severity_from_db_str_trims_and_rejects_unknown() {
        assert_eq!(
            AuditSeverity::from_db_str(" high "),
            Some(AuditSeverity::High)
        );
        assert_eq!(
            AuditSeverity::from_db_str("critical"),
            Some(AuditSeverity::Critical)
        );
        assert_eq!(AuditSeverity::from_db_str(""), None);
        assert_eq!(AuditSeverity::from_db_str("nope"), None);
    }
}
