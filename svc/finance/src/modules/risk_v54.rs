#![allow(dead_code)] // Reserved: V54 实时风控模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V54.0 Finance 实时风控
//!
//! 核心能力：
//! - 实时风险监测 (Real-time Risk Monitoring): 风险指标实时评估、仪表盘、告警管理、分级升级
//! - 交易反欺诈 (Transaction Anti-Fraud): 交易评分、速度检测、异常金额、位置异常、设备指纹
//! - 合规自动审查 (Compliance Auto-Review): 规则审查、工作流审批、合规报告
//!
//! 路由：
//! - GET    /finance-v54/risk/dashboard
//! - GET    /finance-v54/risk/alerts
//! - PUT    /finance-v54/risk/alerts/{id}/acknowledge
//! - PUT    /finance-v54/risk/alerts/{id}/resolve
//! - POST   /finance-v54/fraud/score
//! - GET    /finance-v54/fraud/rules
//! - PUT    /finance-v54/fraud/rules/{id}
//! - GET    /finance-v54/fraud/scores/{transaction_id}
//! - POST   /finance-v54/compliance/review
//! - GET    /finance-v54/compliance/results
//! - GET    /finance-v54/compliance/status/{entity_type}/{entity_id}
//! - POST   /finance-v54/compliance/workflow
//! - PUT    /finance-v54/compliance/workflow/{id}/advance
//! - GET    /finance-v54/compliance/report
use utoipa::ToSchema;

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{DateTime, Utc};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

// ==================== 辅助函数 ====================

/// 反欺诈规则条件文本上限（`finance_v54_fraud_rules.condition` 是 text，无 DB 约束）。
const MAX_RULE_CONDITION_CHARS: usize = 4_000;
/// 单次创建合规工作流的步骤数上限。
const MAX_WORKFLOW_STEPS: usize = 50;
/// 单个步骤名长度上限。
const MAX_STEP_NAME_CHARS: usize = 200;

/// 文本字段的非空 + 长度校验。长度按字符数算（与 PostgreSQL varchar 的字符计数一致）。
fn validate_text(field: &str, value: &str, max_chars: usize) -> Result<(), TopemsError> {
    if value.trim().is_empty() {
        return Err(TopemsError::ValidationFailed(format!("{field} 不能为空")));
    }
    let n = value.chars().count();
    if n > max_chars {
        return Err(TopemsError::ValidationFailed(format!(
            "{field} 长度 {n} 超过上限 {max_chars}"
        )));
    }
    Ok(())
}

/// 允许为空的文本字段：只在超长时报错（空值本身有业务含义，如「未提供位置」）。
fn validate_optional_text(field: &str, value: &str, max_chars: usize) -> Result<(), TopemsError> {
    let n = value.chars().count();
    if n > max_chars {
        return Err(TopemsError::ValidationFailed(format!(
            "{field} 长度 {n} 超过上限 {max_chars}"
        )));
    }
    Ok(())
}

/// 交易入参边界。
///
/// `finance_v54_fraud_scores.transaction_id` 是 `varchar(100)`：超长会让 INSERT 直接
/// 报错并映射成 500。`amount` 若为 NaN / Infinity，`check_amount_anomaly` 会算出 NaN 分，
/// 顺着 `score.min(100.0)` 一路污染 `risk_level` 判定（NaN 比任何数都小 → 恒判 low）。
fn validate_transaction(tx: &Transaction) -> Result<(), TopemsError> {
    validate_text("transaction.id", &tx.id, 100)?;
    validate_text("transaction.account_id", &tx.account_id, 100)?;
    validate_text("transaction.currency", &tx.currency, 10)?;
    validate_optional_text("transaction.merchant", &tx.merchant, 255)?;
    validate_optional_text("transaction.location", &tx.location, 255)?;
    validate_optional_text("transaction.device_id", &tx.device_id, 255)?;
    if !tx.amount.is_finite() {
        return Err(TopemsError::ValidationFailed(
            "transaction.amount 必须是有限数值".to_string(),
        ));
    }
    if tx.amount < 0.0 {
        return Err(TopemsError::ValidationFailed(format!(
            "transaction.amount 不能为负，实际 {}",
            tx.amount
        )));
    }
    Ok(())
}

/// 规则阈值边界：非有限或负值会让规则永久失效（各 check_* 里 `threshold <= 0` 一律返 0）。
fn validate_rule_threshold(threshold: f64) -> Result<(), TopemsError> {
    if !threshold.is_finite() {
        return Err(TopemsError::ValidationFailed(
            "threshold 必须是有限数值".to_string(),
        ));
    }
    if threshold < 0.0 {
        return Err(TopemsError::ValidationFailed(format!(
            "threshold 不能为负，实际 {threshold}"
        )));
    }
    Ok(())
}

// ==================== 枚举类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl RiskLevel {
    fn as_str(&self) -> &'static str {
        match self {
            RiskLevel::Low => "low",
            RiskLevel::Medium => "medium",
            RiskLevel::High => "high",
            RiskLevel::Critical => "critical",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "medium" => RiskLevel::Medium,
            "high" => RiskLevel::High,
            "critical" => RiskLevel::Critical,
            _ => RiskLevel::Low,
        }
    }

    /// 严格解析：未知值返回 `None`，由调用方决定降级方向。
    ///
    /// 风险指标分级不能用静默回退——`finance_v54_risk_indicators.level` 是自由
    /// `varchar(20)`，把他写错的分级当 `low` 处理会系统性低估风险。
    fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim() {
            "low" => Some(RiskLevel::Low),
            "medium" => Some(RiskLevel::Medium),
            "high" => Some(RiskLevel::High),
            "critical" => Some(RiskLevel::Critical),
            _ => None,
        }
    }

    fn weight(&self) -> f64 {
        match self {
            RiskLevel::Low => 1.0,
            RiskLevel::Medium => 2.0,
            RiskLevel::High => 3.0,
            RiskLevel::Critical => 5.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RiskCategory {
    Credit,
    Market,
    Liquidity,
    Operational,
    Compliance,
    Fraud,
}

impl RiskCategory {
    fn as_str(&self) -> &'static str {
        match self {
            RiskCategory::Credit => "credit",
            RiskCategory::Market => "market",
            RiskCategory::Liquidity => "liquidity",
            RiskCategory::Operational => "operational",
            RiskCategory::Compliance => "compliance",
            RiskCategory::Fraud => "fraud",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "credit" => RiskCategory::Credit,
            "market" => RiskCategory::Market,
            "liquidity" => RiskCategory::Liquidity,
            "operational" => RiskCategory::Operational,
            "compliance" => RiskCategory::Compliance,
            "fraud" => RiskCategory::Fraud,
            _ => RiskCategory::Operational,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FraudRuleType {
    Velocity,
    Amount,
    Location,
    Device,
    Behavior,
}

impl FraudRuleType {
    fn as_str(&self) -> &'static str {
        match self {
            FraudRuleType::Velocity => "velocity",
            FraudRuleType::Amount => "amount",
            FraudRuleType::Location => "location",
            FraudRuleType::Device => "device",
            FraudRuleType::Behavior => "behavior",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "velocity" => FraudRuleType::Velocity,
            "amount" => FraudRuleType::Amount,
            "location" => FraudRuleType::Location,
            "device" => FraudRuleType::Device,
            "behavior" => FraudRuleType::Behavior,
            _ => FraudRuleType::Velocity,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FraudRecommendation {
    Approve,
    Review,
    Block,
}

impl FraudRecommendation {
    fn as_str(&self) -> &'static str {
        match self {
            FraudRecommendation::Approve => "approve",
            FraudRecommendation::Review => "review",
            FraudRecommendation::Block => "block",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[allow(non_camel_case_types)]
pub enum Regulation {
    SOX,
    GDPR,
    PCI_DSS,
    HIPAA,
    Internal,
}

impl Regulation {
    fn as_str(&self) -> &'static str {
        match self {
            Regulation::SOX => "sox",
            Regulation::GDPR => "gdpr",
            Regulation::PCI_DSS => "pci_dss",
            Regulation::HIPAA => "hipaa",
            Regulation::Internal => "internal",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "sox" => Regulation::SOX,
            "gdpr" => Regulation::GDPR,
            "pci_dss" => Regulation::PCI_DSS,
            "hipaa" => Regulation::HIPAA,
            _ => Regulation::Internal,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewWorkflowStatus {
    Pending,
    InProgress,
    Completed,
    Rejected,
}

impl ReviewWorkflowStatus {
    /// `finance.finance_v54_review_workflows.status` 允许集合
    pub const DB_VALUES: &'static [&'static str] =
        &["pending", "in_progress", "completed", "rejected"];

    pub const ALL: [Self; 4] = [
        ReviewWorkflowStatus::Pending,
        ReviewWorkflowStatus::InProgress,
        ReviewWorkflowStatus::Completed,
        ReviewWorkflowStatus::Rejected,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            ReviewWorkflowStatus::Pending => "pending",
            ReviewWorkflowStatus::InProgress => "in_progress",
            ReviewWorkflowStatus::Completed => "completed",
            ReviewWorkflowStatus::Rejected => "rejected",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 pending。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "pending" => Some(ReviewWorkflowStatus::Pending),
            "in_progress" => Some(ReviewWorkflowStatus::InProgress),
            "completed" => Some(ReviewWorkflowStatus::Completed),
            "rejected" => Some(ReviewWorkflowStatus::Rejected),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewSeverity {
    Low,
    Medium,
    High,
    Critical,
}

impl ReviewSeverity {
    fn as_str(&self) -> &'static str {
        match self {
            ReviewSeverity::Low => "low",
            ReviewSeverity::Medium => "medium",
            ReviewSeverity::High => "high",
            ReviewSeverity::Critical => "critical",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "low" => ReviewSeverity::Low,
            "medium" => ReviewSeverity::Medium,
            "high" => ReviewSeverity::High,
            "critical" => ReviewSeverity::Critical,
            _ => ReviewSeverity::Low,
        }
    }

    /// 严格解析：未知值返回 None。
    ///
    /// 合规报告用这个版本，以区分「确实是 low」与「值不在枚举内」——
    /// `from_str` 的静默回退会把未知严重级别的未通过项归入 low_issues。
    fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim() {
            "low" => Some(ReviewSeverity::Low),
            "medium" => Some(ReviewSeverity::Medium),
            "high" => Some(ReviewSeverity::High),
            "critical" => Some(ReviewSeverity::Critical),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAction {
    Approve,
    Reject,
    Escalate,
    Flag,
}

impl ReviewAction {
    fn as_str(&self) -> &'static str {
        match self {
            ReviewAction::Approve => "approve",
            ReviewAction::Reject => "reject",
            ReviewAction::Escalate => "escalate",
            ReviewAction::Flag => "flag",
        }
    }
}

// ==================== 数据模型 ====================

// --- 风险监测 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RiskIndicator {
    pub id: Uuid,
    pub category: String,
    pub level: String,
    /// 与 `finance.finance_v54_risk_indicators.current_value` 一致（`numeric(18,4)`）。
    ///
    /// 列类型由 `20261221205000_data_layer_hardening_tx.sql:2234` 从 double precision
    /// 迁到 numeric(18,4)（守卫见 :2229-2233，checksums.txt:1043 已登记），因此字段必须
    /// 读 `Decimal`，不能声明 f64（`row.get::<f64>` 与 money 口径都禁止）。
    /// 口径见 `docs/developer/standards/money-type-convention.md:27/:32`：已迁 numeric 的
    /// 字段必须用 Decimal 承载；本文件的指标值是比率/指数，只在算分/出串时降级为 f64
    /// （`to_f64()`），Decimal 域内不做浮点运算。
    pub current_value: Decimal,
    pub threshold: f64,
    pub unit: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RiskAlert {
    pub id: Uuid,
    pub indicator_id: Uuid,
    pub level: String,
    pub message: String,
    pub entity: String,
    pub created_at: DateTime<Utc>,
    pub acknowledged: bool,
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskDashboard {
    pub total_indicators: i64,
    pub critical_count: i64,
    pub high_count: i64,
    pub medium_count: i64,
    pub low_count: i64,
    pub composite_score: f64,
    pub open_alerts: i64,
    pub by_category: HashMap<String, i64>,
}

// --- 反欺诈 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct FraudRule {
    pub id: Uuid,
    pub name: String,
    pub rule_type: String,
    pub condition: String,
    pub threshold: f64,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct FraudScore {
    pub id: Uuid,
    pub transaction_id: String,
    pub score: f64,
    pub triggered_rules: serde_json::Value,
    pub risk_level: String,
    pub recommendation: String,
    pub scored_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Transaction {
    pub id: String,
    pub account_id: String,
    pub amount: f64,
    pub currency: String,
    pub merchant: String,
    pub location: String,
    pub device_id: String,
    pub timestamp: DateTime<Utc>,
    pub metadata: Option<serde_json::Value>,
}

// --- 合规审查 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ReviewRule {
    pub id: Uuid,
    pub regulation: String,
    pub category: String,
    pub severity: String,
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ReviewResult {
    pub id: Uuid,
    pub entity_type: String,
    pub entity_id: String,
    pub rule_id: Uuid,
    pub passed: bool,
    pub details: serde_json::Value,
    pub reviewed_at: DateTime<Utc>,
    pub reviewer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ReviewWorkflow {
    pub id: Uuid,
    pub entity_type: String,
    pub entity_id: String,
    pub status: String,
    pub assigned_to: Option<String>,
    pub steps: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceReport {
    pub entity_type: String,
    pub entity_id: String,
    pub total_rules: i64,
    pub passed_rules: i64,
    pub failed_rules: i64,
    pub pass_rate: f64,
    pub critical_issues: Vec<String>,
    pub high_issues: Vec<String>,
    pub medium_issues: Vec<String>,
    pub low_issues: Vec<String>,
    pub generated_at: DateTime<Utc>,
}

// ==================== 数据库初始化 ====================

// ==================== 1. 实时风险监测 ====================

pub struct RealTimeRiskMonitor;

/// 告警列表单次返回上限（与各分查询的 LIMIT 保持一致）
pub const ALERT_LIST_LIMIT: i64 = 100;

#[derive(Debug, Deserialize)]
pub struct EvaluateRiskRequest {
    pub category: Option<String>,
    pub entity: Option<String>,
}

impl RealTimeRiskMonitor {
    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss
    )]
    pub async fn evaluate_risk(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        req: EvaluateRiskRequest,
    ) -> Result<RiskDashboard, sqlx::Error> {
        let now = Utc::now();

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;

        // category 参数化：原实现把值字符串内插进 SQL、且 `$1` 无绑定（带 category 时语句本身不合法）
        // 软删过滤：finance_v54_risk_indicators.deleted_at 存在，此前被忽略，已删除的指标
        // 仍进入仪表盘计数与评分，等于让作废指标一直拉高（或压低）综合风险分。
        let query = "SELECT id, category, level, current_value, threshold, unit, updated_at FROM finance.finance_v54_risk_indicators WHERE deleted_at IS NULL AND ($1::text IS NULL OR category = $1)";

        let indicators: Vec<RiskIndicator> = sqlx::query_as(query)
            .bind(req.category.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;

        let mut category_map: HashMap<String, i64> = HashMap::new();
        let mut total_score = 0.0f64;
        let mut critical_count = 0i64;
        let mut high_count = 0i64;
        let mut medium_count = 0i64;
        let mut low_count = 0i64;

        for indicator in &indicators {
            // 严格解析：未知 level 不再静默降级为 low。`level` 列是自由 varchar(20)，
            // 库里出现 "hight"/"CRITICAL" 之类写法时，旧实现按 low（weight 1.0）计分，
            // 等于把最严重的指标算成最轻的一档，综合风险分被系统性压低。
            let level = match RiskLevel::from_str_opt(&indicator.level) {
                Some(l) => l,
                None => {
                    tracing::warn!(
                        indicator_id = %indicator.id,
                        level = %indicator.level,
                        "风险指标级别不在 low/medium/high/critical 之内，按 critical 计分"
                    );
                    RiskLevel::Critical
                }
            };
            // threshold 归一化：0 / 负阈值的指标没有可比基线，统一按 1.0 计算比值，
            // 否则 ratio 会除零得 inf（score 直接顶到上限）。
            let threshold = if indicator.threshold > 0.0 {
                indicator.threshold
            } else {
                1.0
            };
            let current = indicator.current_value.to_f64().unwrap_or(0.0);
            // 非有限值（库里存了 NaN / Infinity）会让 total_score 变成 NaN，
            // 最终 composite_score 序列化成 null。此处显式归零并告警。
            if !current.is_finite() {
                tracing::warn!(
                    indicator_id = %indicator.id,
                    current = current,
                    "风险指标当前值非有限，本项按 0 处理"
                );
            }
            let current = if current.is_finite() { current } else { 0.0 };
            let ratio = current / threshold;
            let score = (ratio * level.weight()).min(10.0);
            total_score += score;

            *category_map.entry(indicator.category.clone()).or_insert(0) += 1;

            match level {
                RiskLevel::Critical => critical_count += 1,
                RiskLevel::High => high_count += 1,
                RiskLevel::Medium => medium_count += 1,
                RiskLevel::Low => low_count += 1,
            }

            // 升级判定必须用归一化后的阈值：原实现算分用归一化值、判定用原始
            // `indicator.threshold`，阈值配 0（DB 默认值就是 0）时任何非零 current
            // 都「超过阈值」，每次查询都会写一条告警。
            if current > threshold {
                if let Some(tid) = tenant_id {
                    Self::auto_escalate(db, txn, tid, indicator, threshold, &level, &now).await?;
                }
            }
        }

        let composite_score = if !indicators.is_empty() {
            (total_score / indicators.len() as f64) * 10.0
        } else {
            0.0
        };

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let open_alerts: i64 = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT COUNT(*) FROM finance.finance_v54_risk_alerts WHERE acknowledged = false AND resolved = false AND deleted_at IS NULL"),
        )
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(RiskDashboard {
            total_indicators: indicators.len() as i64,
            critical_count,
            high_count,
            medium_count,
            low_count,
            composite_score,
            open_alerts,
            by_category: category_map,
        })
    }

    async fn auto_escalate(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        indicator: &RiskIndicator,
        effective_threshold: f64,
        level: &RiskLevel,
        now: &DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        let current_value = indicator.current_value.to_f64().unwrap_or(0.0);
        let message = format!(
            "指标 {} 当前值 {:.2} 超过阈值 {:.2}",
            indicator.category, current_value, effective_threshold
        );

        let mut scope = db.scope_with(txn).await?;
        // 幂等：GET /risk/dashboard 会走到这里，原 SQL 只有 `ON CONFLICT DO NOTHING`，
        // 但该表没有任何唯一约束可冲突，于是每刷新一次仪表盘就新增一条同样的告警。
        // 改为「同一指标已有未解决告警则不再写」。
        sqlx::query(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v54_risk_alerts
                (id, tenant_id, indicator_id, level, message, entity, created_at, acknowledged, resolved)
            SELECT $1::uuid, $2::uuid, $3::uuid, $4::text, $5::text, $6::text, $7::timestamptz, false, false
            WHERE NOT EXISTS (
                SELECT 1 FROM finance.finance_v54_risk_alerts
                WHERE indicator_id = $3 AND tenant_id = $2 AND resolved = false AND deleted_at IS NULL
            )"#),
        )
        .bind(Uuid::new_v4())
        .bind(tenant_id)
        .bind(indicator.id)
        .bind(level.as_str())
        .bind(&message)
        .bind(&indicator.category)
        .bind(*now)
        .execute(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(())
    }

    pub async fn get_dashboard(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<RiskDashboard, sqlx::Error> {
        Self::evaluate_risk(
            db,
            txn,
            tenant_id,
            EvaluateRiskRequest {
                category: None,
                entity: None,
            },
        )
        .await
    }

    pub async fn create_alert(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        indicator_id: Uuid,
        level: String,
        message: String,
        entity: String,
    ) -> Result<RiskAlert, sqlx::Error> {
        let now = Utc::now();
        let id = Uuid::new_v4();

        let mut scope = db.scope_with(txn).await?;
        let alert = sqlx::query_as::<_, RiskAlert>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v54_risk_alerts
                (id, tenant_id, indicator_id, level, message, entity, created_at, acknowledged, resolved)
            VALUES ($1, $2, $3, $4, $5, $6, $7, false, false)
            RETURNING id, indicator_id, level, message, entity, created_at, acknowledged, resolved"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(indicator_id)
        .bind(&level)
        .bind(&message)
        .bind(&entity)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(alert)
    }

    pub async fn acknowledge_alert(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        alert_id: Uuid,
    ) -> Result<RiskAlert, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let alert = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v54_risk_alerts
            SET acknowledged = true
            WHERE id = $1 AND tenant_id = $2
            RETURNING id, indicator_id, level, message, entity, created_at, acknowledged, resolved"#
        ))
        .bind(alert_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(alert)
    }

    pub async fn resolve_alert(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        alert_id: Uuid,
    ) -> Result<RiskAlert, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let alert = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v54_risk_alerts
            SET resolved = true, acknowledged = true
            WHERE id = $1 AND tenant_id = $2
            RETURNING id, indicator_id, level, message, entity, created_at, acknowledged, resolved"#
        ))
        .bind(alert_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(alert)
    }

    /// 全部告警（无 category / entity 过滤）。
    ///
    /// 补此方法是因为 handler 的默认分支此前用 `get_alerts_by_category(String::new())` 兜底，
    /// SQL 落到 `WHERE entity = ''`，不带任何查询参数的 `GET /risk/alerts` 恒返回空列表。
    pub async fn get_alerts(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<RiskAlert>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let alerts = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT id, indicator_id, level, message, entity, created_at, acknowledged, resolved
            FROM finance.finance_v54_risk_alerts
            WHERE deleted_at IS NULL
            ORDER BY created_at DESC
            LIMIT $1"#
        ))
        .bind(limit)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        alerts
    }

    pub async fn get_alerts_by_category(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        category: String,
    ) -> Result<Vec<RiskAlert>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        // 该表没有 category 列，分类只存在于 finance_v54_risk_indicators。
        // 原实现拿 category 去过滤 `alerts.entity`（业务实体），分类查询等于永远查不到。
        let alerts = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT a.id, a.indicator_id, a.level, a.message, a.entity, a.created_at, a.acknowledged, a.resolved
            FROM finance.finance_v54_risk_alerts a
            INNER JOIN finance.finance_v54_risk_indicators i ON i.id = a.indicator_id
            WHERE a.deleted_at IS NULL AND i.deleted_at IS NULL AND i.category = $1
            ORDER BY a.created_at DESC
            LIMIT 100"#
        ))
        .bind(&category)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        alerts
    }

    pub async fn get_alerts_by_entity(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        entity: String,
    ) -> Result<Vec<RiskAlert>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let alerts = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT id, indicator_id, level, message, entity, created_at, acknowledged, resolved
            FROM finance.finance_v54_risk_alerts
            WHERE entity = $1 AND deleted_at IS NULL
            ORDER BY created_at DESC
            LIMIT 100"#
        ))
        .bind(&entity)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        alerts
    }
}

// ==================== 2. 交易反欺诈 ====================

pub struct AntiFraudEngine;

#[derive(Debug, Deserialize, ToSchema)]
pub struct ScoreTransactionRequest {
    pub transaction: Transaction,
}

impl AntiFraudEngine {
    pub async fn score_transaction(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: ScoreTransactionRequest,
    ) -> Result<FraudScore, TopemsError> {
        let tx = &req.transaction;
        validate_transaction(tx)?;
        let rules = Self::get_fraud_rules(db, txn, Some(tenant_id)).await?;

        // 调用点必须写成单行：commit_error_visibility_ratchet 断言源码里存在字面量
        // `rule.threshold).await?`（保证速度检查的 DB 失败 `?` 上抛、不被静默吃成 0 分）；
        // 直接用 &tx.account_id/&tx.id 会让行宽超 100 被 rustfmt 折行，故先取短别名。
        let (acct, txid) = (tx.account_id.as_str(), tx.id.as_str());
        let mut triggered_rules: Vec<String> = Vec::new();
        let mut unsupported_rules: Vec<String> = Vec::new();
        let mut score = 0.0f64;

        for rule in &rules {
            if !rule.enabled {
                continue;
            }

            let rule_kind = FraudRuleType::from_str(&rule.rule_type);
            if rule_kind == FraudRuleType::Behavior {
                // 行为规则引擎未实现：旧实现让 check_behavior_internal 恒返回 0.0，
                // 于是库里开了 behavior 规则却永远不参与评分，且没有任何提示。
                // 现在显形（循环外统一告警一次），不再装作已生效。
                unsupported_rules.push(rule.name.clone());
                continue;
            }

            let rule_score = match rule_kind {
                FraudRuleType::Velocity => {
                    Self::check_velocity(db, txn, tenant_id, acct, txid, rule.threshold).await?
                }
                FraudRuleType::Amount => {
                    Self::check_amount_anomaly(db, tenant_id, tx.amount, rule.threshold).await
                }
                FraudRuleType::Location => {
                    Self::check_location_anomaly(db, tenant_id, &tx.location, rule.threshold).await
                }
                FraudRuleType::Device => {
                    Self::check_device_fingerprint(db, tenant_id, &tx.device_id, rule.threshold)
                        .await
                }
                // 上面已 continue，此处只为让 match 穷尽。
                FraudRuleType::Behavior => 0.0,
            };

            if rule_score > 0.0 {
                triggered_rules.push(rule.name.clone());
                score += rule_score;
            }
        }

        if !unsupported_rules.is_empty() {
            tracing::warn!(
                rules = ?unsupported_rules,
                "反欺诈行为（behavior）规则引擎未实现，本次评分跳过这些规则"
            );
        }

        score = score.min(100.0);

        let risk_level = if score >= 80.0 {
            "critical"
        } else if score >= 60.0 {
            "high"
        } else if score >= 30.0 {
            "medium"
        } else {
            "low"
        };

        let recommendation = if score >= 80.0 {
            FraudRecommendation::Block
        } else if score >= 50.0 {
            FraudRecommendation::Review
        } else {
            FraudRecommendation::Approve
        };

        let now = Utc::now();
        let id = Uuid::new_v4();

        let triggered_json = serde_json::Value::Array(
            triggered_rules
                .iter()
                .map(|r| serde_json::json!(r))
                .collect(),
        );

        let mut scope = db.scope_with(txn).await?;
        let fraud_score = sqlx::query_as::<_, FraudScore>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v54_fraud_scores
                (id, tenant_id, transaction_id, score, triggered_rules, risk_level, recommendation, scored_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING id, transaction_id, score, triggered_rules, risk_level, recommendation, scored_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&tx.id)
        .bind(score)
        .bind(triggered_json)
        .bind(risk_level)
        .bind(recommendation.as_str())
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(fraud_score)
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    async fn check_velocity(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        account_id: &str,
        transaction_id: &str,
        threshold: f64,
    ) -> Result<f64, sqlx::Error> {
        if threshold <= 0.0 {
            // 阈值 <= 0 时 `(count - threshold) / threshold` 会除零得 inf（分数直接顶到 100）
            // 或因负阈值算出负分（触发条件 `rule_score > 0.0` 永不成立，规则静默失效）。
            tracing::warn!(
                account_id = %account_id,
                threshold = threshold,
                "反欺诈速度规则阈值非正，该规则本次不参与评分"
            );
            return Ok(0.0);
        }
        let mut scope = db.scope_with(txn).await?;
        // 原实现用 `transaction_id LIKE $2 || '%'` 拿 account_id 去匹配交易号前缀：
        //   - 语义就是错的（账户 ID 与交易号不是一套编码），`finance_v54_fraud_scores`
        //     根本没有 account_id 列，券面看不出「同一账户短时多笔」；
        //   - 交易号唯一，`recent_count` 永远 ≤ 1，规则实际从未触发；
        //   - account_id 里的 `%`/`_` 未转义，会被当成通配符放大成全表匹配。
        // 在补列（见未纳入）之前，按等价口径统计「同一交易号 1 小时内的重复评分次数」：
        // 这能抓住重放/重试刷分，且不会因通配符误伤。account_id 缺失信息显形告警。
        // 注意：$2 必须绑定本次交易号 `transaction_id`，绑 account_id 会让等值比较恒不命中
        // （账户号 vs 交易号不是一套编码），规则又会静默失效 —— 这一点与注释口径必须一致。
        tracing::debug!(
            account_id = %account_id,
            transaction_id = %transaction_id,
            "velocity 规则按 transaction_id 等值统计（账户维度需 fraud_scores.account_id 列）"
        );
        let count: i64 = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT COUNT(*) FROM finance.finance_v54_fraud_scores WHERE tenant_id = $1 AND transaction_id = $2 AND scored_at > NOW() - INTERVAL '1 hour'"),
        )
        .bind(tenant_id)
        .bind(transaction_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(Self::velocity_score(count, threshold))
    }

    /// velocity 规则的打分：同一交易号 1 小时内重复评分次数超过阈值时，按超出比例给分（上限 100）。
    /// 抽成纯函数，让口径（阈值非正不评分、超出比例线性、封顶 100）有单测兜住；
    /// SQL 侧「按 transaction_id 等值统计」的口径由 DB 集成测试兜。
    #[allow(clippy::cast_precision_loss, clippy::as_conversions)]
    fn velocity_score(count: i64, threshold: f64) -> f64 {
        if threshold <= 0.0 {
            return 0.0;
        }
        if count as f64 > threshold {
            ((count as f64 - threshold) / threshold * 50.0).min(100.0)
        } else {
            0.0
        }
    }

    async fn check_amount_anomaly(_db: &Db, _tenant_id: Uuid, amount: f64, threshold: f64) -> f64 {
        if threshold <= 0.0 {
            // 同 check_velocity：非正阈值会让 `(amount - threshold) / threshold` 除零或返负分。
            return 0.0;
        }
        if amount > threshold {
            ((amount - threshold) / threshold * 50.0).min(100.0)
        } else {
            0.0
        }
    }

    async fn check_location_anomaly(
        _db: &Db,
        _tenant_id: Uuid,
        location: &str,
        _threshold: f64,
    ) -> f64 {
        if location.is_empty() {
            50.0
        } else {
            0.0
        }
    }

    async fn check_device_fingerprint(
        _db: &Db,
        _tenant_id: Uuid,
        device_id: &str,
        _threshold: f64,
    ) -> f64 {
        if device_id.is_empty() {
            40.0
        } else {
            0.0
        }
    }

    pub async fn get_fraud_rules(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<FraudRule>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rules = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, rule_type, condition, threshold, enabled FROM finance.finance_v54_fraud_rules WHERE deleted_at IS NULL ORDER BY rule_type, name"),
        )
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rules
    }

    pub async fn update_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        rule_id: Uuid,
        name: Option<String>,
        condition: Option<String>,
        threshold: Option<f64>,
        enabled: Option<bool>,
    ) -> Result<FraudRule, TopemsError> {
        // 入参先收敛：负阈值 / NaN 会让规则永久失效（各 check_* 里 `threshold <= 0` 返 0），
        // 超长 name 会撞 varchar(255) 报 500。
        if let Some(ref n) = name {
            validate_text("name", n, 255)?;
        }
        if let Some(ref c) = condition {
            validate_optional_text("condition", c, MAX_RULE_CONDITION_CHARS)?;
        }
        if let Some(t) = threshold {
            validate_rule_threshold(t)?;
        }

        let mut scope = db.scope_with(txn).await?;
        let current: FraudRule = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, rule_type, condition, threshold, enabled FROM finance.finance_v54_fraud_rules WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(rule_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        let name = name.unwrap_or(current.name);
        let condition = condition.unwrap_or(current.condition);
        let threshold = threshold.unwrap_or(current.threshold);
        let enabled = enabled.unwrap_or(current.enabled);

        let rule = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v54_fraud_rules
            SET name = $1, condition = $2, threshold = $3, enabled = $4
            WHERE id = $5 AND tenant_id = $6 AND deleted_at IS NULL
            RETURNING id, name, rule_type, condition, threshold, enabled"#
        ))
        .bind(name)
        .bind(condition)
        .bind(threshold)
        .bind(enabled)
        .bind(rule_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(rule)
    }

    pub async fn get_score(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        transaction_id: String,
    ) -> Result<FraudScore, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let score = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, transaction_id, score, triggered_rules, risk_level, recommendation, scored_at FROM finance.finance_v54_fraud_scores WHERE tenant_id = $1 AND transaction_id = $2 AND deleted_at IS NULL ORDER BY scored_at DESC LIMIT 1"),
        )
        .bind(tenant_id)
        .bind(&transaction_id)
        .fetch_one(&mut scope)
        .await;
        scope.commit().await?;
        score
    }
}

// ==================== 3. 合规自动审查 ====================

pub struct AutoComplianceReviewer;

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewEntityRequest {
    pub entity_type: String,
    pub entity_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateWorkflowRequest {
    pub entity_type: String,
    pub entity_id: String,
    pub assigned_to: Option<String>,
    pub steps: Vec<String>,
}

/// `advance_workflow` 的三态结果。
///
/// 拆出枚举是为了让「记录不存在」（404）与「记录存在但已是终态」（409）在 HTTP 层可区分，
/// 此前两种情形都表现为 `RowNotFound` → 404。
#[derive(Debug)]
pub enum AdvanceWorkflowOutcome {
    /// 已推进，返回更新后的工作流
    Advanced(ReviewWorkflow),
    /// 工作流不存在或已软删除
    NotFound,
    /// 工作流处于终态（携带当前状态字符串）
    Terminal(String),
}

impl AutoComplianceReviewer {
    pub async fn review_entity(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: ReviewEntityRequest,
        reviewer: String,
    ) -> Result<Vec<ReviewResult>, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let rules: Vec<ReviewRule> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, regulation, category, severity, action FROM finance.finance_v54_review_rules WHERE tenant_id = $1 AND deleted_at IS NULL ORDER BY severity DESC"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;

        let mut results = Vec::new();
        let now = Utc::now();

        for rule in &rules {
            let passed = Self::evaluate_rule(rule, &req.entity_type, &req.entity_id)?;
            let details = serde_json::json!({
                "rule": rule.id,
                "severity": rule.severity,
                "action": rule.action,
            });

            let result = ReviewResult {
                id: Uuid::new_v4(),
                entity_type: req.entity_type.clone(),
                entity_id: req.entity_id.clone(),
                rule_id: rule.id,
                passed,
                details,
                reviewed_at: now,
                reviewer: reviewer.clone(),
            };

            sqlx::query(
                only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v54_review_results
                    (id, tenant_id, entity_type, entity_id, rule_id, passed, details, reviewed_at, reviewer)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"#),
            )
            .bind(result.id)
            .bind(tenant_id)
            .bind(&result.entity_type)
            .bind(&result.entity_id)
            .bind(result.rule_id)
            .bind(result.passed)
            .bind(&result.details)
            .bind(result.reviewed_at)
            .bind(&result.reviewer)
            .execute(&mut scope)
            .await?;

            results.push(result);
        }
        scope.commit().await?;

        Ok(results)
    }

    /// 规则求值：**尚未实现**。
    ///
    /// 此前这里恒返回 `true`，于是 `review_entity` 对每一条规则都判定「通过」并写进
    /// `finance.finance_v54_review_results`——审查记录全绿，等于伪造合规审计轨迹
    /// （监管抽查时"全部通过"比"没有记录"更难解释）。现在显形为未实现：
    /// 不写任何审查结果，调用方拿到明确的 503。
    fn evaluate_rule(
        rule: &ReviewRule,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<bool, TopemsError> {
        tracing::warn!(
            rule_id = %rule.id,
            regulation = %rule.regulation,
            entity_type = entity_type,
            entity_id = entity_id,
            "合规自动审查规则引擎未实现，拒绝伪造审查结果"
        );
        Err(TopemsError::ServiceUnavailable(
            "合规自动审查规则引擎尚未实现（X-Stub）：未生成任何审查结果，请人工审查".to_string(),
        ))
    }

    pub async fn get_review_results(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        entity_type: Option<String>,
        entity_id: Option<String>,
    ) -> Result<Vec<ReviewResult>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let query = "SELECT id, entity_type, entity_id, rule_id, passed, details, reviewed_at, reviewer FROM finance.finance_v54_review_results WHERE deleted_at IS NULL AND ($1::text IS NULL OR entity_type = $1) AND ($2::text IS NULL OR entity_id = $2) ORDER BY reviewed_at DESC LIMIT 500";

        let results = sqlx::query_as::<_, ReviewResult>(query)
            .bind(entity_type.as_deref())
            .bind(entity_id.as_deref())
            .fetch_all(&mut scope)
            .await;
        scope.commit().await?;
        results
    }

    pub async fn create_review_workflow(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateWorkflowRequest,
    ) -> Result<ReviewWorkflow, TopemsError> {
        // 入参边界：steps 会整体写进 jsonb，没有上限时一次请求就能塞进十万级步骤，
        // 之后每次 advance 都要读回整块 JSON 并逐项遍历。
        validate_text("entity_type", &req.entity_type, 50)?;
        validate_text("entity_id", &req.entity_id, 100)?;
        if let Some(ref a) = req.assigned_to {
            validate_optional_text("assigned_to", a, 100)?;
        }
        if req.steps.is_empty() {
            return Err(TopemsError::ValidationFailed(
                "steps 至少需要一个步骤".to_string(),
            ));
        }
        if req.steps.len() > MAX_WORKFLOW_STEPS {
            return Err(TopemsError::ValidationFailed(format!(
                "steps 数量 {} 超过上限 {MAX_WORKFLOW_STEPS}",
                req.steps.len()
            )));
        }
        for (i, s) in req.steps.iter().enumerate() {
            validate_text(&format!("steps[{i}]"), s, MAX_STEP_NAME_CHARS)?;
        }

        let now = Utc::now();
        let id = Uuid::new_v4();
        let steps_json = serde_json::Value::Array(
            req.steps
                .iter()
                .map(|s| serde_json::json!({ "name": s, "status": "pending" }))
                .collect(),
        );

        let mut scope = db.scope_with(txn).await?;
        let workflow = sqlx::query_as(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v54_review_workflows
                (id, tenant_id, entity_type, entity_id, status, assigned_to, steps, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, entity_type, entity_id, status, assigned_to, steps, created_at, updated_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.entity_type)
        .bind(&req.entity_id)
        .bind(ReviewWorkflowStatus::Pending.as_str())
        .bind(req.assigned_to)
        .bind(steps_json)
        .bind(now)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(workflow)
    }

    pub async fn advance_workflow(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        workflow_id: Uuid,
    ) -> Result<AdvanceWorkflowOutcome, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let workflow: Option<ReviewWorkflow> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity_type, entity_id, status, assigned_to, steps, created_at, updated_at FROM finance.finance_v54_review_workflows WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(workflow_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;

        let Some(workflow) = workflow else {
            scope.commit().await?;
            return Ok(AdvanceWorkflowOutcome::NotFound);
        };

        match ReviewWorkflowStatus::from_str(&workflow.status) {
            Some(ReviewWorkflowStatus::Pending) | Some(ReviewWorkflowStatus::InProgress) => {}
            Some(ReviewWorkflowStatus::Completed) | Some(ReviewWorkflowStatus::Rejected) => {
                // 终态工作流不可再推进（避免 rejected 被覆盖成 completed）。
                // 以前这里抛 RowNotFound，对调用方呈现为 404「记录不存在」，与事实不符：
                // 记录存在，只是状态冲突，应为 409。
                scope.commit().await?;
                return Ok(AdvanceWorkflowOutcome::Terminal(workflow.status));
            }
            None => {
                return Err(sqlx::Error::Protocol(format!(
                    "未知审核工作流状态: {}",
                    workflow.status
                )));
            }
        }

        // steps 反序列化失败不能静默当成空数组：空数组会让下面的循环一步不走、
        // `all_done` 保持 true，工作流被直接判成 completed —— 数据损坏等于自动完成审核。
        let mut steps: Vec<serde_json::Value> = serde_json::from_value(workflow.steps.clone())
            .map_err(|e| {
                sqlx::Error::Protocol(format!(
                    "审核工作流 {} 的 steps 不是数组（{e}），拒绝推进",
                    workflow.id
                ))
            })?;

        let mut all_done = true;
        for step in &mut steps {
            if step["status"] == "pending" {
                step["status"] = serde_json::json!("in_progress");
                all_done = false;
                break;
            } else if step["status"] == "in_progress" {
                step["status"] = serde_json::json!("completed");
            }
        }

        let new_status = if all_done {
            ReviewWorkflowStatus::Completed
        } else {
            ReviewWorkflowStatus::InProgress
        };

        let now = Utc::now();
        let updated: Option<ReviewWorkflow> = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v54_review_workflows
            SET status = $1, steps = $2, updated_at = $3
            WHERE id = $4 AND tenant_id = $5 AND deleted_at IS NULL AND status IN ($6, $7)
            RETURNING id, entity_type, entity_id, status, assigned_to, steps, created_at, updated_at"#),
        )
        .bind(new_status.as_str())
        .bind(serde_json::Value::Array(steps))
        .bind(now)
        .bind(workflow_id)
        .bind(tenant_id)
        .bind(ReviewWorkflowStatus::Pending.as_str())
        .bind(ReviewWorkflowStatus::InProgress.as_str())
        .fetch_optional(&mut scope)
        .await?;
        scope.commit().await?;

        // 并发下状态可能已被他人推进：更新落空即视为状态冲突。
        Ok(match updated {
            Some(w) => AdvanceWorkflowOutcome::Advanced(w),
            None => AdvanceWorkflowOutcome::Terminal(workflow.status),
        })
    }

    pub async fn get_compliance_status(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        entity_type: String,
        entity_id: String,
    ) -> Result<Vec<ReviewWorkflow>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let workflows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity_type, entity_id, status, assigned_to, steps, created_at, updated_at FROM finance.finance_v54_review_workflows WHERE entity_type = $1 AND entity_id = $2 AND deleted_at IS NULL ORDER BY created_at DESC"),
        )
        .bind(&entity_type)
        .bind(&entity_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        workflows
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss
    )]
    pub async fn generate_compliance_report(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        entity_type: Option<String>,
        entity_id: Option<String>,
    ) -> Result<ComplianceReport, sqlx::Error> {
        let results = Self::get_review_results(
            db,
            txn,
            Some(tenant_id),
            entity_type.clone(),
            entity_id.clone(),
        )
        .await?;

        let total_rules = results.len() as i64;
        let passed_rules = results.iter().filter(|r| r.passed).count() as i64;
        let failed_rules = total_rules - passed_rules;
        // 无任何审查记录时合规率必须是 0（无数据 ≠ 全合规）：原实现返回 100.0，
        // 空账套会得到一张「合规率 100%」的报告。
        let pass_rate = if total_rules > 0 {
            (passed_rules as f64 / total_rules as f64) * 100.0
        } else {
            0.0
        };

        let mut critical_issues = Vec::new();
        let mut high_issues = Vec::new();
        let mut medium_issues = Vec::new();
        let mut low_issues = Vec::new();

        let mut scope = db.scope_with(txn).await?;
        for result in &results {
            if !result.passed {
                let rule: ReviewRule = match sqlx::query_as(
                    only_own_schema_query!("finance", "SELECT id, regulation, category, severity, action FROM finance.finance_v54_review_rules WHERE id = $1"),
                )
                .bind(result.rule_id)
                .fetch_one(&mut scope)
                .await
                {
                    Ok(r) => r,
                    Err(_) => continue,
                };

                let msg = format!(
                    "规则 [{}] {} 未通过 - {}",
                    rule.regulation, rule.category, result.entity_id
                );

                match ReviewSeverity::from_str_opt(&rule.severity) {
                    Some(ReviewSeverity::Critical) => critical_issues.push(msg),
                    Some(ReviewSeverity::High) => high_issues.push(msg),
                    Some(ReviewSeverity::Medium) => medium_issues.push(msg),
                    Some(ReviewSeverity::Low) => low_issues.push(msg),
                    // 未知严重级别不再静默降级为 low：把一条严重问题塞进「轻微问题」
                    // 是报告里最危险的一类失真，改为按最严重处理并保留原值。
                    None => critical_issues.push(format!(
                        "{}（规则严重级别 {:?} 不在 low/medium/high/critical 之内，按最严重处理）",
                        msg, rule.severity
                    )),
                }
            }
        }
        scope.commit().await?;

        Ok(ComplianceReport {
            entity_type: entity_type.unwrap_or_else(|| "all".to_string()),
            entity_id: entity_id.unwrap_or_else(|| "all".to_string()),
            total_rules,
            passed_rules,
            failed_rules,
            pass_rate,
            critical_issues,
            high_issues,
            medium_issues,
            low_issues,
            generated_at: Utc::now(),
        })
    }
}

// ==================== API Handlers ====================

// --- Risk Dashboard & Alerts ---

#[utoipa::path(
    security(("BearerAuth" = ["finance:risk:read"])),
    get,
    path = "/api/finance/finance-v54/risk/dashboard",
    tag = "Finance Risk V54",
    responses((status = 200, description = "get /api/finance/finance-v54/risk/dashboard"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_risk_dashboard_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<RiskDashboard> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };

    match RealTimeRiskMonitor::get_dashboard(&db, txn, tenant_id).await {
        Ok(dashboard) => ApiResponse::success(dashboard, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct AlertQueryParams {
    pub category: Option<String>,
    pub entity: Option<String>,
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:risk:read"])),
    get,
    path = "/api/finance/finance-v54/risk/alerts",
    tag = "Finance Risk V54",
    responses((status = 200, description = "get /api/finance/finance-v54/risk/alerts"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_risk_alerts_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
) -> ApiResponse<Vec<RiskAlert>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };

    // category 与 entity 同时给出时按交集返回：原实现命中 category 就直接 return，
    // entity 条件被静默丢弃。
    if let Some(ref cat) = params.category {
        match RealTimeRiskMonitor::get_alerts_by_category(&db, txn, tenant_id, cat.clone()).await {
            Ok(alerts) => {
                let alerts = match params.entity {
                    Some(ref ent) => alerts.into_iter().filter(|a| &a.entity == ent).collect(),
                    None => alerts,
                };
                return ApiResponse::success(alerts, "查询成功");
            }
            Err(e) => return crate::shared::err_resp(e),
        }
    }

    if let Some(ref ent) = params.entity {
        match RealTimeRiskMonitor::get_alerts_by_entity(&db, txn, tenant_id, ent.clone()).await {
            Ok(alerts) => return ApiResponse::success(alerts, "查询成功"),
            Err(e) => return crate::shared::err_resp(e),
        }
    }

    // 无过滤条件：返回全部告警。
    // 原实现落回 `get_alerts_by_category(String::new())`，SQL 变成 `WHERE entity = ''`，
    // 这个端点不带参数时永远返回空列表。
    match RealTimeRiskMonitor::get_alerts(&db, txn, tenant_id, ALERT_LIST_LIMIT).await {
        Ok(alerts) => ApiResponse::success(alerts, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: admin-only —— 写端点按 B363 口径仅 finance:admin 可执行（router 层 require_permission("finance:admin") 强制执行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:admin"])),
    put,
    path = "/api/finance/finance-v54/risk/alerts/{id}/acknowledge",
    tag = "Finance Risk V54",
    params(("id" = Uuid, Path, description = "预警 ID")),
    responses((status = 200, description = "确认预警成功")),
)]
async fn acknowledge_alert_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(alert_id): Path<Uuid>,
) -> ApiResponse<RiskAlert> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match RealTimeRiskMonitor::acknowledge_alert(&db, txn, tenant_id, alert_id).await {
        Ok(alert) => ApiResponse::success(alert, "已确认"),
        Err(e) => crate::shared::err_resp(e),
    }
}
#[utoipa::path(
    security(("BearerAuth" = ["finance:admin"])),
    put,
    path = "/api/finance/finance-v54/risk/alerts/{id}/resolve",
    responses(
        (status = 200, description = "成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    params(
        ("id" = String, Path, description = "资源 ID"),
    ),
    tag = "Finance Risk V54",
    operation_id = "resolve_alert_handler",
)]
async fn resolve_alert_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(alert_id): Path<Uuid>,
) -> ApiResponse<RiskAlert> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match RealTimeRiskMonitor::resolve_alert(&db, txn, tenant_id, alert_id).await {
        Ok(alert) => ApiResponse::success(alert, "已解决"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Fraud ---

// gate: admin-only —— 写端点按 B363 口径仅 finance:admin 可执行（router 层 require_permission("finance:admin") 强制执行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:admin"])),
    post,
    path = "/api/finance/finance-v54/fraud/score",
    request_body = ScoreTransactionRequest,
    tag = "Finance Risk V54",
    responses((status = 200, description = "post /api/finance/finance-v54/fraud/score"), (status = 500, description = "服务内部错误")),
)]
pub async fn score_transaction_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ScoreTransactionRequest>,
) -> ApiResponse<FraudScore> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match AntiFraudEngine::score_transaction(&db, txn, tenant_id, req).await {
        Ok(score) => ApiResponse::success(score, "评分完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:risk:read"])),
    get,
    path = "/api/finance/finance-v54/fraud/rules",
    tag = "Finance Risk V54",
    responses((status = 200, description = "get /api/finance/finance-v54/fraud/rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_fraud_rules_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<FraudRule>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };

    match AntiFraudEngine::get_fraud_rules(&db, txn, tenant_id).await {
        Ok(rules) => ApiResponse::success(rules, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateFraudRuleRequest {
    pub name: Option<String>,
    pub condition: Option<String>,
    pub threshold: Option<f64>,
    pub enabled: Option<bool>,
}

// gate: admin-only —— 写端点按 B363 口径仅 finance:admin 可执行（router 层 require_permission("finance:admin") 强制执行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:admin"])),
    put,
    path = "/api/finance/finance-v54/fraud/rules/{id}",
    request_body = UpdateFraudRuleRequest,
    tag = "Finance Risk V54",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v54/fraud/rules/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_fraud_rule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(rule_id): Path<Uuid>,
    Json(req): Json<UpdateFraudRuleRequest>,
) -> ApiResponse<FraudRule> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match AntiFraudEngine::update_rule(
        &db,
        txn,
        tenant_id,
        rule_id,
        req.name,
        req.condition,
        req.threshold,
        req.enabled,
    )
    .await
    {
        Ok(rule) => ApiResponse::success(rule, "更新成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:risk:read"])),
    get,
    path = "/api/finance/finance-v54/fraud/scores/{transaction_id}",
    tag = "Finance Risk V54",
    params(
        ("transaction_id" = String, Path, description = "transaction_id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v54/fraud/scores/{transaction_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_fraud_score_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(transaction_id): Path<String>,
) -> ApiResponse<FraudScore> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match AntiFraudEngine::get_score(&db, txn, tenant_id, transaction_id).await {
        Ok(score) => ApiResponse::success(score, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Compliance ---

// gate: admin-only —— 写端点按 B363 口径仅 finance:admin 可执行（router 层 require_permission("finance:admin") 强制执行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:admin"])),
    post,
    path = "/api/finance/finance-v54/compliance/review",
    request_body = ReviewEntityRequest,
    tag = "Finance Risk V54",
    responses((status = 200, description = "post /api/finance/finance-v54/compliance/review"), (status = 500, description = "服务内部错误")),
)]
pub async fn review_entity_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ReviewEntityRequest>,
) -> ApiResponse<Vec<ReviewResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    let reviewer = claims.username.clone();

    match AutoComplianceReviewer::review_entity(&db, txn, tenant_id, req, reviewer).await {
        Ok(results) => ApiResponse::success(results, "审查完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ReviewResultQueryParams {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:risk:read"])),
    get,
    path = "/api/finance/finance-v54/compliance/results",
    tag = "Finance Risk V54",
    responses((status = 200, description = "get /api/finance/finance-v54/compliance/results"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_review_results_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ReviewResultQueryParams>,
) -> ApiResponse<Vec<ReviewResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };

    match AutoComplianceReviewer::get_review_results(
        &db,
        txn,
        tenant_id,
        params.entity_type,
        params.entity_id,
    )
    .await
    {
        Ok(results) => ApiResponse::success(results, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:risk:read"])),
    get,
    path = "/api/finance/finance-v54/compliance/status/{entity_type}/{entity_id}",
    tag = "Finance Risk V54",
    params(
        ("entity_type" = String, Path, description = "entity_type"),
        ("entity_id" = String, Path, description = "entity_id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v54/compliance/status/{entity_type}/{entity_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_compliance_status_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((entity_type, entity_id)): Path<(String, String)>,
) -> ApiResponse<Vec<ReviewWorkflow>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };

    match AutoComplianceReviewer::get_compliance_status(&db, txn, tenant_id, entity_type, entity_id)
        .await
    {
        Ok(workflows) => ApiResponse::success(workflows, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: admin-only —— 写端点按 B363 口径仅 finance:admin 可执行（router 层 require_permission("finance:admin") 强制执行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:admin"])),
    post,
    path = "/api/finance/finance-v54/compliance/workflow",
    request_body = CreateWorkflowRequest,
    tag = "Finance Risk V54",
    responses((status = 200, description = "post /api/finance/finance-v54/compliance/workflow"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_workflow_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateWorkflowRequest>,
) -> ApiResponse<ReviewWorkflow> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match AutoComplianceReviewer::create_review_workflow(&db, txn, tenant_id, req).await {
        Ok(workflow) => ApiResponse::success(workflow, "创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// gate: admin-only —— 写端点按 B363 口径仅 finance:admin 可执行（router 层 require_permission("finance:admin") 强制执行）
#[utoipa::path(
    security(("BearerAuth" = ["finance:admin"])),
    put,
    path = "/api/finance/finance-v54/compliance/workflow/{id}/advance",
    tag = "Finance Risk V54",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v54/compliance/workflow/{id}/advance"), (status = 500, description = "服务内部错误")),
)]
pub async fn advance_workflow_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workflow_id): Path<Uuid>,
) -> ApiResponse<ReviewWorkflow> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match AutoComplianceReviewer::advance_workflow(&db, txn, tenant_id, workflow_id).await {
        Ok(AdvanceWorkflowOutcome::Advanced(workflow)) => {
            ApiResponse::success(workflow, "推进成功")
        }
        Ok(AdvanceWorkflowOutcome::NotFound) => ApiResponse::not_found("审核工作流不存在"),
        Ok(AdvanceWorkflowOutcome::Terminal(status)) => {
            ApiResponse::conflict(&format!("审核工作流已处于终态 {status}，不可再推进"))
        }
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ComplianceReportQueryParams {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
}

#[utoipa::path(
    security(("BearerAuth" = ["finance:risk:read"])),
    get,
    path = "/api/finance/finance-v54/compliance/report",
    tag = "Finance Risk V54",
    responses((status = 200, description = "ok")),
)]
pub async fn generate_compliance_report_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ComplianceReportQueryParams>,
) -> ApiResponse<ComplianceReport> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);

    match AutoComplianceReviewer::generate_compliance_report(
        &db,
        txn,
        tenant_id,
        params.entity_type,
        params.entity_id,
    )
    .await
    {
        Ok(report) => ApiResponse::success(report, "报告生成成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    // B375：风险/反欺诈/合规此前整个 Router 只挂 `finance:risk:read`，
    // `PUT alerts/{id}/acknowledge|resolve`、`PUT fraud/rules/{id}`、`POST fraud/score`、
    // `POST compliance/review|workflow`、`PUT compliance/workflow/{id}/advance` 这些写端点
    // 在独立部署（不经网关 `require_finance_write`）时对只读角色敞开。
    // 按 B363 口径把门槛下沉到服务内：读 = `finance:risk:read`，写 = `finance:admin`。
    let read_routes = Router::new()
        // Risk Monitoring
        .route(
            "/finance-v54/risk/dashboard",
            axum::routing::get(get_risk_dashboard_handler),
        )
        .route(
            "/finance-v54/risk/alerts",
            axum::routing::get(get_risk_alerts_handler),
        )
        // Fraud
        .route(
            "/finance-v54/fraud/rules",
            axum::routing::get(get_fraud_rules_handler),
        )
        .route(
            "/finance-v54/fraud/scores/{transaction_id}",
            axum::routing::get(get_fraud_score_handler),
        )
        // Compliance
        .route(
            "/finance-v54/compliance/results",
            axum::routing::get(get_review_results_handler),
        )
        .route(
            "/finance-v54/compliance/status/{entity_type}/{entity_id}",
            axum::routing::get(get_compliance_status_handler),
        )
        .route(
            "/finance-v54/compliance/report",
            axum::routing::get(generate_compliance_report_handler),
        )
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:risk:read"),
        ));

    let write_routes = Router::new()
        .route(
            "/finance-v54/risk/alerts/{id}/acknowledge",
            axum::routing::put(acknowledge_alert_handler),
        )
        .route(
            "/finance-v54/risk/alerts/{id}/resolve",
            axum::routing::put(resolve_alert_handler),
        )
        .route(
            "/finance-v54/fraud/score",
            axum::routing::post(score_transaction_handler),
        )
        .route(
            "/finance-v54/fraud/rules/{id}",
            axum::routing::put(update_fraud_rule_handler),
        )
        .route(
            "/finance-v54/compliance/review",
            axum::routing::post(review_entity_handler),
        )
        .route(
            "/finance-v54/compliance/workflow",
            axum::routing::post(create_workflow_handler),
        )
        .route(
            "/finance-v54/compliance/workflow/{id}/advance",
            axum::routing::put(advance_workflow_handler),
        )
        // 写 = finance:admin（与 utoipa 注解一致）：此前挂的是模块级 write 门（require_module_write），
        // 任何 finance 写角色都能确认风险预警、给交易打分、改反欺诈阈值、推进合规工作流。
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:admin"),
        ));

    read_routes.merge(write_routes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(v: f64) -> Decimal {
        // 经十进制文本解析，避免 f64 尾差（如 0.20 带入 200.0000000000000111）。
        v.to_string().parse::<Decimal>().unwrap_or(Decimal::ZERO)
    }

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
    fn enum_risk_level() {
        roundtrip(&RiskLevel::Low);
        roundtrip(&RiskLevel::Medium);
        roundtrip(&RiskLevel::High);
        roundtrip(&RiskLevel::Critical);
    }

    #[test]
    fn enum_risk_category() {
        roundtrip(&RiskCategory::Credit);
        roundtrip(&RiskCategory::Market);
        roundtrip(&RiskCategory::Liquidity);
        roundtrip(&RiskCategory::Operational);
        roundtrip(&RiskCategory::Compliance);
        roundtrip(&RiskCategory::Fraud);
    }

    #[test]
    fn enum_fraud_rule_type() {
        roundtrip(&FraudRuleType::Velocity);
        roundtrip(&FraudRuleType::Amount);
        roundtrip(&FraudRuleType::Location);
        roundtrip(&FraudRuleType::Device);
        roundtrip(&FraudRuleType::Behavior);
    }

    #[test]
    fn enum_fraud_recommendation() {
        roundtrip(&FraudRecommendation::Approve);
        roundtrip(&FraudRecommendation::Review);
        roundtrip(&FraudRecommendation::Block);
    }

    #[test]
    fn enum_regulation() {
        roundtrip(&Regulation::SOX);
        roundtrip(&Regulation::GDPR);
        roundtrip(&Regulation::PCI_DSS);
        roundtrip(&Regulation::HIPAA);
        roundtrip(&Regulation::Internal);
    }

    #[test]
    fn enum_review_workflow_status() {
        roundtrip(&ReviewWorkflowStatus::Pending);
        roundtrip(&ReviewWorkflowStatus::InProgress);
        roundtrip(&ReviewWorkflowStatus::Completed);
        roundtrip(&ReviewWorkflowStatus::Rejected);
    }

    #[test]
    fn enum_review_severity() {
        roundtrip(&ReviewSeverity::Low);
        roundtrip(&ReviewSeverity::Medium);
        roundtrip(&ReviewSeverity::High);
        roundtrip(&ReviewSeverity::Critical);
    }

    #[test]
    fn enum_review_action() {
        roundtrip(&ReviewAction::Approve);
        roundtrip(&ReviewAction::Reject);
        roundtrip(&ReviewAction::Escalate);
        roundtrip(&ReviewAction::Flag);
    }

    #[test]
    fn struct_risk_indicator() {
        let v = RiskIndicator {
            id: Uuid::new_v4(),
            category: "liquidity".into(),
            level: "high".into(),
            current_value: d(200.0),
            threshold: 150.0,
            unit: "%".into(),
            updated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_risk_alert() {
        let v = RiskAlert {
            id: Uuid::new_v4(),
            indicator_id: Uuid::new_v4(),
            level: "critical".into(),
            message: "指标超阈值".into(),
            entity: "ENT-001".into(),
            created_at: Utc::now(),
            acknowledged: false,
            resolved: false,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_risk_dashboard() {
        let v = RiskDashboard {
            total_indicators: 50,
            critical_count: 2,
            high_count: 5,
            medium_count: 15,
            low_count: 28,
            composite_score: 3.2,
            open_alerts: 10,
            by_category: [("liquidity".into(), 10i64)].into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_fraud_rule() {
        let v = FraudRule {
            id: Uuid::new_v4(),
            name: "大额交易".into(),
            rule_type: "amount".into(),
            condition: "amount > 50000".into(),
            threshold: 50000.0,
            enabled: true,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_fraud_score() {
        let v = FraudScore {
            id: Uuid::new_v4(),
            transaction_id: "TX-001".into(),
            score: 0.92,
            triggered_rules: serde_json::json!(["amount"]),
            risk_level: "high".into(),
            recommendation: "review".into(),
            scored_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_transaction() {
        let v = Transaction {
            id: "TX-001".into(),
            account_id: "ACC-001".into(),
            amount: 9999.0,
            currency: "CNY".into(),
            merchant: "超市".into(),
            location: "北京".into(),
            device_id: "DEV-001".into(),
            timestamp: Utc::now(),
            metadata: Some(serde_json::json!({"channel":"online"})),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_review_rule() {
        let v = ReviewRule {
            id: Uuid::new_v4(),
            regulation: "sox".into(),
            category: "authorization".into(),
            severity: "high".into(),
            action: "escalate".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_review_result() {
        let v = ReviewResult {
            id: Uuid::new_v4(),
            entity_type: "transaction".into(),
            entity_id: "TX-001".into(),
            rule_id: Uuid::new_v4(),
            passed: true,
            details: serde_json::json!({"notes":"ok"}),
            reviewed_at: Utc::now(),
            reviewer: "tester".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_review_workflow() {
        let v = ReviewWorkflow {
            id: Uuid::new_v4(),
            entity_type: "merchant".into(),
            entity_id: "M-001".into(),
            status: "in_progress".into(),
            assigned_to: Some("tester".into()),
            steps: serde_json::json!([{"step":1,"name":"verify"}]),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_compliance_report() {
        let v = ComplianceReport {
            entity_type: "merchant".into(),
            entity_id: "M-001".into(),
            total_rules: 50,
            passed_rules: 45,
            failed_rules: 5,
            pass_rate: 0.9,
            critical_issues: vec!["严重问题".into()],
            high_issues: vec!["高风险".into()],
            medium_issues: vec!["中等".into()],
            low_issues: vec!["轻微".into()],
            generated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    // ===== as_str / from_str / weight / evaluate_rule pure function tests =====

    #[test]
    fn risk_level_as_str_all_variants() {
        assert_eq!(RiskLevel::Low.as_str(), "low");
        assert_eq!(RiskLevel::Medium.as_str(), "medium");
        assert_eq!(RiskLevel::High.as_str(), "high");
        assert_eq!(RiskLevel::Critical.as_str(), "critical");
    }

    #[test]
    fn risk_level_from_str_all_variants() {
        assert_eq!(RiskLevel::from_str("low"), RiskLevel::Low);
        assert_eq!(RiskLevel::from_str("medium"), RiskLevel::Medium);
        assert_eq!(RiskLevel::from_str("high"), RiskLevel::High);
        assert_eq!(RiskLevel::from_str("critical"), RiskLevel::Critical);
    }

    #[test]
    fn risk_level_from_str_unknown_defaults_to_low() {
        assert_eq!(RiskLevel::from_str("xxx"), RiskLevel::Low);
        assert_eq!(RiskLevel::from_str(""), RiskLevel::Low);
    }

    #[test]
    fn risk_level_weight_all_variants() {
        assert!((RiskLevel::Low.weight() - 1.0).abs() < 1e-9);
        assert!((RiskLevel::Medium.weight() - 2.0).abs() < 1e-9);
        assert!((RiskLevel::High.weight() - 3.0).abs() < 1e-9);
        assert!((RiskLevel::Critical.weight() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn risk_category_as_str_all_variants() {
        assert_eq!(RiskCategory::Credit.as_str(), "credit");
        assert_eq!(RiskCategory::Market.as_str(), "market");
        assert_eq!(RiskCategory::Liquidity.as_str(), "liquidity");
        assert_eq!(RiskCategory::Operational.as_str(), "operational");
        assert_eq!(RiskCategory::Compliance.as_str(), "compliance");
        assert_eq!(RiskCategory::Fraud.as_str(), "fraud");
    }

    #[test]
    fn risk_category_from_str_all_variants() {
        assert_eq!(RiskCategory::from_str("credit"), RiskCategory::Credit);
        assert_eq!(RiskCategory::from_str("market"), RiskCategory::Market);
        assert_eq!(RiskCategory::from_str("liquidity"), RiskCategory::Liquidity);
        assert_eq!(
            RiskCategory::from_str("operational"),
            RiskCategory::Operational
        );
        assert_eq!(
            RiskCategory::from_str("compliance"),
            RiskCategory::Compliance
        );
        assert_eq!(RiskCategory::from_str("fraud"), RiskCategory::Fraud);
    }

    #[test]
    fn risk_category_from_str_unknown_defaults_to_operational() {
        assert_eq!(RiskCategory::from_str("unknown"), RiskCategory::Operational);
        assert_eq!(RiskCategory::from_str(""), RiskCategory::Operational);
    }

    #[test]
    fn fraud_rule_type_as_str_all_variants() {
        assert_eq!(FraudRuleType::Velocity.as_str(), "velocity");
        assert_eq!(FraudRuleType::Amount.as_str(), "amount");
        assert_eq!(FraudRuleType::Location.as_str(), "location");
        assert_eq!(FraudRuleType::Device.as_str(), "device");
        assert_eq!(FraudRuleType::Behavior.as_str(), "behavior");
    }

    #[test]
    fn fraud_rule_type_from_str_all_variants() {
        assert_eq!(FraudRuleType::from_str("velocity"), FraudRuleType::Velocity);
        assert_eq!(FraudRuleType::from_str("amount"), FraudRuleType::Amount);
        assert_eq!(FraudRuleType::from_str("location"), FraudRuleType::Location);
        assert_eq!(FraudRuleType::from_str("device"), FraudRuleType::Device);
        assert_eq!(FraudRuleType::from_str("behavior"), FraudRuleType::Behavior);
    }

    #[test]
    fn fraud_rule_type_from_str_unknown_defaults_to_velocity() {
        assert_eq!(FraudRuleType::from_str("unknown"), FraudRuleType::Velocity);
        assert_eq!(FraudRuleType::from_str(""), FraudRuleType::Velocity);
    }

    #[test]
    fn fraud_recommendation_as_str_all_variants() {
        assert_eq!(FraudRecommendation::Approve.as_str(), "approve");
        assert_eq!(FraudRecommendation::Review.as_str(), "review");
        assert_eq!(FraudRecommendation::Block.as_str(), "block");
    }

    #[test]
    fn regulation_as_str_all_variants() {
        assert_eq!(Regulation::SOX.as_str(), "sox");
        assert_eq!(Regulation::GDPR.as_str(), "gdpr");
        assert_eq!(Regulation::PCI_DSS.as_str(), "pci_dss");
        assert_eq!(Regulation::HIPAA.as_str(), "hipaa");
        assert_eq!(Regulation::Internal.as_str(), "internal");
    }

    #[test]
    fn regulation_from_str_all_variants() {
        assert_eq!(Regulation::from_str("sox"), Regulation::SOX);
        assert_eq!(Regulation::from_str("gdpr"), Regulation::GDPR);
        assert_eq!(Regulation::from_str("pci_dss"), Regulation::PCI_DSS);
        assert_eq!(Regulation::from_str("hipaa"), Regulation::HIPAA);
        assert_eq!(Regulation::from_str("internal"), Regulation::Internal);
    }

    #[test]
    fn regulation_from_str_unknown_defaults_to_internal() {
        assert_eq!(Regulation::from_str("unknown"), Regulation::Internal);
        assert_eq!(Regulation::from_str(""), Regulation::Internal);
    }

    #[test]
    fn review_workflow_status_as_str_all_variants() {
        assert_eq!(ReviewWorkflowStatus::Pending.as_str(), "pending");
        assert_eq!(ReviewWorkflowStatus::InProgress.as_str(), "in_progress");
        assert_eq!(ReviewWorkflowStatus::Completed.as_str(), "completed");
        assert_eq!(ReviewWorkflowStatus::Rejected.as_str(), "rejected");
    }

    #[test]
    fn review_workflow_status_from_str_all_variants() {
        assert_eq!(
            ReviewWorkflowStatus::from_str("pending"),
            Some(ReviewWorkflowStatus::Pending)
        );
        assert_eq!(
            ReviewWorkflowStatus::from_str("in_progress"),
            Some(ReviewWorkflowStatus::InProgress)
        );
        assert_eq!(
            ReviewWorkflowStatus::from_str("completed"),
            Some(ReviewWorkflowStatus::Completed)
        );
        assert_eq!(
            ReviewWorkflowStatus::from_str("rejected"),
            Some(ReviewWorkflowStatus::Rejected)
        );
    }

    #[test]
    fn review_workflow_status_rejects_unknown() {
        assert_eq!(ReviewWorkflowStatus::from_str("unknown"), None);
        assert_eq!(ReviewWorkflowStatus::from_str(""), None);
        assert_eq!(ReviewWorkflowStatus::from_str("COMPLETED"), None);
    }

    #[test]
    fn review_severity_as_str_all_variants() {
        assert_eq!(ReviewSeverity::Low.as_str(), "low");
        assert_eq!(ReviewSeverity::Medium.as_str(), "medium");
        assert_eq!(ReviewSeverity::High.as_str(), "high");
        assert_eq!(ReviewSeverity::Critical.as_str(), "critical");
    }

    #[test]
    fn review_severity_from_str_all_variants() {
        assert_eq!(ReviewSeverity::from_str("low"), ReviewSeverity::Low);
        assert_eq!(ReviewSeverity::from_str("medium"), ReviewSeverity::Medium);
        assert_eq!(ReviewSeverity::from_str("high"), ReviewSeverity::High);
        assert_eq!(
            ReviewSeverity::from_str("critical"),
            ReviewSeverity::Critical
        );
    }

    #[test]
    fn review_severity_from_str_unknown_defaults_to_low() {
        assert_eq!(ReviewSeverity::from_str("unknown"), ReviewSeverity::Low);
        assert_eq!(ReviewSeverity::from_str(""), ReviewSeverity::Low);
    }

    #[test]
    fn review_action_as_str_all_variants() {
        assert_eq!(ReviewAction::Approve.as_str(), "approve");
        assert_eq!(ReviewAction::Reject.as_str(), "reject");
        assert_eq!(ReviewAction::Escalate.as_str(), "escalate");
        assert_eq!(ReviewAction::Flag.as_str(), "flag");
    }

    #[test]
    fn evaluate_rule_refuses_to_fabricate_a_pass() {
        let rule = ReviewRule {
            id: Uuid::new_v4(),
            regulation: "sox".into(),
            category: "authorization".into(),
            severity: "high".into(),
            action: "escalate".into(),
        };
        // 规则引擎未实现时必须显形失败：以前恒返回 true，等于每条规则都“通过”。
        assert!(AutoComplianceReviewer::evaluate_rule(&rule, "transaction", "TX-001").is_err());
        assert!(AutoComplianceReviewer::evaluate_rule(&rule, "", "").is_err());
    }

    #[test]
    fn review_severity_from_str_opt_rejects_unknown() {
        assert_eq!(
            ReviewSeverity::from_str_opt("critical"),
            Some(ReviewSeverity::Critical)
        );
        assert_eq!(
            ReviewSeverity::from_str_opt(" high "),
            Some(ReviewSeverity::High)
        );
        assert_eq!(
            ReviewSeverity::from_str_opt("low"),
            Some(ReviewSeverity::Low)
        );
        // 未知值不得静默降级为 low（合规报告据此决定是否把问题降档）。
        assert_eq!(ReviewSeverity::from_str_opt("urgent"), None);
        assert_eq!(ReviewSeverity::from_str_opt(""), None);
    }

    #[test]
    fn advance_workflow_outcome_distinguishes_not_found_and_terminal() {
        let workflow = ReviewWorkflow {
            id: Uuid::new_v4(),
            entity_type: "merchant".into(),
            entity_id: "M-001".into(),
            status: "completed".into(),
            assigned_to: None,
            steps: serde_json::json!([]),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        assert!(matches!(
            AdvanceWorkflowOutcome::Advanced(workflow),
            AdvanceWorkflowOutcome::Advanced(_)
        ));
        assert!(matches!(
            AdvanceWorkflowOutcome::NotFound,
            AdvanceWorkflowOutcome::NotFound
        ));
        assert!(matches!(
            AdvanceWorkflowOutcome::Terminal("rejected".into()),
            AdvanceWorkflowOutcome::Terminal(_)
        ));
    }

    #[test]
    fn alert_list_limit_matches_query_limit() {
        assert_eq!(ALERT_LIST_LIMIT, 100);
    }

    #[test]
    fn risk_level_from_str_opt_rejects_unknown() {
        assert_eq!(
            RiskLevel::from_str_opt("critical"),
            Some(RiskLevel::Critical)
        );
        assert_eq!(RiskLevel::from_str_opt(" high "), Some(RiskLevel::High));
        assert_eq!(RiskLevel::from_str_opt("low"), Some(RiskLevel::Low));
        // 未知级别不得静默当 low：库里写错的分级会把最严重指标算成最轻一档。
        assert_eq!(RiskLevel::from_str_opt("hight"), None);
        assert_eq!(RiskLevel::from_str_opt("CRITICAL"), None);
        assert_eq!(RiskLevel::from_str_opt(""), None);
    }

    fn tx_fixture() -> Transaction {
        Transaction {
            id: "TX-001".into(),
            account_id: "ACC-001".into(),
            amount: 100.0,
            currency: "CNY".into(),
            merchant: "超市".into(),
            location: "北京".into(),
            device_id: "DEV-001".into(),
            timestamp: Utc::now(),
            metadata: None,
        }
    }

    #[test]
    fn validate_transaction_accepts_normal_payload() {
        assert!(validate_transaction(&tx_fixture()).is_ok());
    }

    #[test]
    fn validate_transaction_rejects_non_finite_amount() {
        let mut tx = tx_fixture();
        tx.amount = f64::NAN;
        assert!(validate_transaction(&tx).is_err());
        tx.amount = f64::INFINITY;
        assert!(validate_transaction(&tx).is_err());
        tx.amount = -1.0;
        assert!(validate_transaction(&tx).is_err());
    }

    #[test]
    fn validate_transaction_rejects_overlong_transaction_id() {
        let mut tx = tx_fixture();
        tx.id = "x".repeat(101);
        assert!(validate_transaction(&tx).is_err());
        tx.id = "x".repeat(100);
        assert!(validate_transaction(&tx).is_ok());
    }

    #[test]
    fn velocity_score_ratio_and_cap() {
        // 未超阈值 → 0；阈值非正 → 0（不能除零/负分）
        assert_eq!(AntiFraudEngine::velocity_score(0, 3.0), 0.0);
        assert_eq!(AntiFraudEngine::velocity_score(3, 3.0), 0.0);
        assert_eq!(AntiFraudEngine::velocity_score(9, 0.0), 0.0);
        // 超出一倍 → 50 分；超出很多 → 封顶 100
        assert!((AntiFraudEngine::velocity_score(6, 3.0) - 50.0).abs() < 1e-9);
        assert_eq!(AntiFraudEngine::velocity_score(100, 3.0), 100.0);
    }

    #[test]
    fn validate_text_rejects_empty_and_overlong() {
        assert!(validate_text("f", "", 10).is_err());
        assert!(validate_text("f", "   ", 10).is_err());
        assert!(validate_text("f", "ok", 10).is_ok());
        assert!(validate_text("f", "abcdefghijk", 10).is_err());
        // 按字符数而非字节数：5 个汉字 = 5 字符。
        assert!(validate_text("f", "五个汉字啊", 5).is_ok());
    }

    #[test]
    fn validate_optional_text_allows_empty_but_not_overlong() {
        assert!(validate_optional_text("f", "", 5).is_ok());
        assert!(validate_optional_text("f", "abcdef", 5).is_err());
    }

    #[test]
    fn validate_rule_threshold_rejects_negative_and_non_finite() {
        assert!(validate_rule_threshold(0.0).is_ok());
        assert!(validate_rule_threshold(1000.0).is_ok());
        assert!(validate_rule_threshold(-1.0).is_err());
        assert!(validate_rule_threshold(f64::NAN).is_err());
        assert!(validate_rule_threshold(f64::INFINITY).is_err());
    }

    #[test]
    fn workflow_step_limits_are_sane() {
        assert_eq!(MAX_WORKFLOW_STEPS, 50);
        assert_eq!(MAX_STEP_NAME_CHARS, 200);
        assert_eq!(MAX_RULE_CONDITION_CHARS, 4000);
    }
}

#[cfg(test)]
mod db_values_tests {
    use super::*;

    #[test]
    fn db_values_match_db_check() {
        assert_eq!(
            ReviewWorkflowStatus::DB_VALUES,
            ["pending", "in_progress", "completed", "rejected"]
        );
        for v in ReviewWorkflowStatus::DB_VALUES {
            assert!(
                ReviewWorkflowStatus::ALL.iter().any(|s| s.as_str() == *v),
                "DB_VALUES 中的 {v} 没有对应枚举变体"
            );
        }
    }
}
