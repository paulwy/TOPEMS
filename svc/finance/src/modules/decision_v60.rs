#![allow(dead_code, unused_variables)] // Reserved: V60 智能决策升级模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V60.0 Finance 智能决策升级
//!
//! 核心能力：
//! - 多场景决策引擎 (Multi-Scenario Decision Engine): 场景建模、目标优化、约束管理、敏感性分析
//! - 实时预警 (Real-time Alerting): 预警规则、实时监控、渠道通知、预警管理
//! - 智能调度 (Intelligent Scheduling): 任务调度、依赖管理、执行监控、动态调整
//!
//! 路由：
//! - Decision: POST /finance-v60/decision/scenario, POST /finance-v60/decision/evaluate/{id},
//!   GET /finance-v60/decision/{id}, GET /finance-v60/decision/scenarios,
//!   GET /finance-v60/decision/{id}/alternatives, POST /finance-v60/decision/compare,
//!   GET /finance-v60/decision/history, POST /finance-v60/decision/sensitivity/{id}
//! - Alert: POST /finance-v60/alert/rule, GET /finance-v60/alert/rules,
//!   POST /finance-v60/alert/evaluate, GET /finance-v60/alerts/active,
//!   POST /finance-v60/alert/{id}/acknowledge, POST /finance-v60/alert/{id}/resolve,
//!   GET /finance-v60/alert/history, POST /finance-v60/alert/channel
//! - Scheduling: POST /finance-v60/schedule/task, GET /finance-v60/schedule/tasks,
//!   POST /finance-v60/schedule/{id}/run, GET /finance-v60/schedule/execution/{id},
//!   GET /finance-v60/schedule/executions, PUT /finance-v60/schedule/task/{id},
//!   POST /finance-v60/schedule/{id}/pause, POST /finance-v60/schedule/{id}/resume

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::TopemsError;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

// ==================== 枚举类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DecisionScenarioType {
    Investment,
    Financing,
    Operational,
    Strategic,
}

impl DecisionScenarioType {
    fn as_str(&self) -> &'static str {
        match self {
            DecisionScenarioType::Investment => "investment",
            DecisionScenarioType::Financing => "financing",
            DecisionScenarioType::Operational => "operational",
            DecisionScenarioType::Strategic => "strategic",
        }
    }

    fn try_from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "investment" => Some(DecisionScenarioType::Investment),
            "financing" => Some(DecisionScenarioType::Financing),
            "operational" => Some(DecisionScenarioType::Operational),
            "strategic" => Some(DecisionScenarioType::Strategic),
            _ => None,
        }
    }

    /// 兼容入口：仅用于「调用方已用 [`Self::try_from_str`] 校验过」或「读取 DB 存量值」两种场景。
    ///
    /// 未校验的入参走这里会把未知值静默改写成 `investment`，落库后调用方以为存进去了。
    /// 写路径的校验在外层 handler（`create_scenario_handler`）里做，见那里的 400 分支。
    fn from_str(s: &str) -> Self {
        Self::try_from_str(s).unwrap_or(DecisionScenarioType::Investment)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    Draft,
    Active,
    Evaluated,
    Archived,
}

impl DecisionStatus {
    pub const DB_VALUES: [&'static str; 4] = ["draft", "active", "evaluated", "archived"];
    pub const DEFAULT: Self = Self::Draft;

    fn as_str(&self) -> &'static str {
        match self {
            DecisionStatus::Draft => "draft",
            DecisionStatus::Active => "active",
            DecisionStatus::Evaluated => "evaluated",
            DecisionStatus::Archived => "archived",
        }
    }

    fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "draft" => Some(Self::Draft),
            "active" => Some(Self::Active),
            "evaluated" => Some(Self::Evaluated),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::from_db_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveType {
    Maximize,
    Minimize,
    Satisfy,
}

impl ObjectiveType {
    fn as_str(&self) -> &'static str {
        match self {
            ObjectiveType::Maximize => "maximize",
            ObjectiveType::Minimize => "minimize",
            ObjectiveType::Satisfy => "satisfy",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertCondition {
    Above,
    Below,
    Between,
    Change,
}

impl AlertCondition {
    /// `finance.finance_v60_alert_rules.condition` 的规范取值集合。
    pub const DB_VALUES: [&'static str; 4] = ["above", "below", "between", "change"];

    /// 当前表结构能真正判定的条件。`change`（环比变化）需要上一期基线值，
    /// 而规则表只有单个 `threshold`，没有 baseline 列，任何实现都只能拿当期值与阈值比，
    /// 语义上是错的 —— 因此创建规则时显式拒绝，而不是留一条永不触发的规则。
    pub const SUPPORTED_VALUES: [&'static str; 3] = ["above", "below", "between"];

    fn as_str(&self) -> &'static str {
        match self {
            AlertCondition::Above => "above",
            AlertCondition::Below => "below",
            AlertCondition::Between => "between",
            AlertCondition::Change => "change",
        }
    }

    fn try_from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "above" => Some(AlertCondition::Above),
            "below" => Some(AlertCondition::Below),
            "between" => Some(AlertCondition::Between),
            "change" => Some(AlertCondition::Change),
            _ => None,
        }
    }

    /// 兼容入口：仅用于读取 DB 存量值；写路径必须先校验（见 `create_alert_rule`）。
    fn from_str(s: &str) -> Self {
        match s {
            "below" => AlertCondition::Below,
            "between" => AlertCondition::Between,
            "change" => AlertCondition::Change,
            _ => AlertCondition::Above,
        }
    }

    /// 校验创建规则请求里的 `condition`：缺省归一化为 `above`（与列默认值一致），
    /// 非法值 400，`change` 因缺乏基线值而单独给出 400 及原因。
    pub fn parse_request(raw: Option<&str>) -> Result<Self, TopemsError> {
        let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Self::Above);
        };
        let parsed = Self::try_from_str(raw).ok_or_else(|| {
            TopemsError::ValidationFailed(format!(
                "非法预警条件: {raw}，可选值: {}",
                Self::DB_VALUES.as_slice().join("/")
            ))
        })?;
        if parsed == Self::Change {
            return Err(TopemsError::ValidationFailed(format!(
                "预警条件 change 需要上一期基线值，规则表只有 threshold 单列、无 baseline，暂不支持；当前可用: {}",
                Self::SUPPORTED_VALUES.join("/")
            )));
        }
        Ok(parsed)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Low,
    Medium,
    High,
    Critical,
}

impl AlertSeverity {
    pub const DB_VALUES: [&'static str; 4] = ["low", "medium", "high", "critical"];
    pub const DEFAULT: Self = Self::Medium;

    fn as_str(&self) -> &'static str {
        match self {
            AlertSeverity::Low => "low",
            AlertSeverity::Medium => "medium",
            AlertSeverity::High => "high",
            AlertSeverity::Critical => "critical",
        }
    }

    fn try_from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }

    /// 解析创建预警规则请求中的 severity，是 HTTP 入口与引擎共用的唯一校验/归一化口径。
    ///
    /// - `None`、空串或纯空白：归一化为 [`Self::DEFAULT`]（medium，与列默认值一致）；
    /// - 合法值（trim 后精确匹配 [`Self::DB_VALUES`]）：返回对应枚举；
    /// - 其它取值（如前端旧词表 `info`/`warning`、大小写不符或未知值）：返回
    ///   [`TopemsError::ValidationFailed`]，错误文案携带完整可选值清单，避免前端默认路径被 400 拒绝，
    ///   也避免引擎侧再用 `unwrap_or(DEFAULT)` 静默改级造成「调用方以为存进去了」。
    pub fn parse_request(raw: Option<&str>) -> Result<Self, TopemsError> {
        let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Self::DEFAULT);
        };
        Self::try_from_str(raw).ok_or_else(|| {
            TopemsError::ValidationFailed(format!(
                "非法预警级别: {raw}，可选值: {}",
                Self::DB_VALUES.as_slice().join("/")
            ))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertStatus {
    Active,
    Acknowledged,
    Resolved,
    Suppressed,
}

impl AlertStatus {
    /// `finance.finance_v60_alerts` 的 `ck_finance_v60_alerts_status_standard` 允许集合
    /// （见 `20261120170000_finance_schema_canonical.sql:1703`）。注意其中**不含 `suppressed`**。
    pub const DB_ALLOWED: [&'static str; 7] = [
        "active",
        "inactive",
        "archived",
        "draft",
        "pending",
        "acknowledged",
        "resolved",
    ];

    fn as_str(&self) -> &'static str {
        match self {
            AlertStatus::Active => "active",
            AlertStatus::Acknowledged => "acknowledged",
            AlertStatus::Resolved => "resolved",
            AlertStatus::Suppressed => "suppressed",
        }
    }

    fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Some(Self::Active),
            "acknowledged" => Some(Self::Acknowledged),
            "resolved" => Some(Self::Resolved),
            "suppressed" => Some(Self::Suppressed),
            _ => None,
        }
    }

    /// active → acknowledged → resolved；active 可直接 resolved；
    /// resolved / suppressed 为终态。
    ///
    /// **`suppressed` 只作为读侧兼容保留**：DB 的 CHECK 未收录该值
    /// （`ck_finance_v60_alerts_status_standard`），任何写 `suppressed` 的语句都会在库端报错，
    /// 所以状态机不再把它作为可转换目标，也不提供写入路径。
    fn can_transition_to(&self, target: &Self) -> Result<(), String> {
        if self == target {
            return Ok(());
        }
        if *target == Self::Suppressed {
            return Err(
                "预警状态 suppressed 未被 DB CHECK 收录（ck_finance_v60_alerts_status_standard），不支持流转"
                    .to_string(),
            );
        }
        let allowed = match self {
            Self::Active => matches!(target, Self::Acknowledged | Self::Resolved),
            Self::Acknowledged => matches!(target, Self::Resolved),
            Self::Resolved | Self::Suppressed => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(format!(
                "预警状态不允许从 {} 流转到 {}",
                self.as_str(),
                target.as_str()
            ))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertChannelType {
    Email,
    Slack,
    Webhook,
    Dashboard,
}

impl AlertChannelType {
    /// `finance.finance_v60_alert_channels.channel_type` 的规范取值集合。
    pub const DB_VALUES: [&'static str; 4] = ["email", "slack", "webhook", "dashboard"];

    fn as_str(&self) -> &'static str {
        match self {
            AlertChannelType::Email => "email",
            AlertChannelType::Slack => "slack",
            AlertChannelType::Webhook => "webhook",
            AlertChannelType::Dashboard => "dashboard",
        }
    }

    fn try_from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "email" => Some(AlertChannelType::Email),
            "slack" => Some(AlertChannelType::Slack),
            "webhook" => Some(AlertChannelType::Webhook),
            "dashboard" => Some(AlertChannelType::Dashboard),
            _ => None,
        }
    }

    /// 兼容入口：仅用于读取 DB 存量值；写路径必须先校验（见 `configure_channel`）。
    fn from_str(s: &str) -> Self {
        match s {
            "slack" => AlertChannelType::Slack,
            "webhook" => AlertChannelType::Webhook,
            "dashboard" => AlertChannelType::Dashboard,
            _ => AlertChannelType::Email,
        }
    }

    /// 校验渠道类型：缺省归一化为 `email`（与列默认值一致），非法值 400。
    pub fn parse_request(raw: Option<&str>) -> Result<Self, TopemsError> {
        let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(Self::Email);
        };
        Self::try_from_str(raw).ok_or_else(|| {
            TopemsError::ValidationFailed(format!(
                "非法预警渠道类型: {raw}，可选值: {}",
                Self::DB_VALUES.as_slice().join("/")
            ))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleTaskType {
    Recurring,
    OneTime,
    EventDriven,
}

impl ScheduleTaskType {
    fn as_str(&self) -> &'static str {
        match self {
            ScheduleTaskType::Recurring => "recurring",
            ScheduleTaskType::OneTime => "one_time",
            ScheduleTaskType::EventDriven => "event_driven",
        }
    }

    fn try_from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "recurring" => Some(ScheduleTaskType::Recurring),
            "one_time" => Some(ScheduleTaskType::OneTime),
            "event_driven" => Some(ScheduleTaskType::EventDriven),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Self {
        Self::try_from_str(s).unwrap_or(ScheduleTaskType::Recurring)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleTaskStatus {
    Pending,
    Running,
    Paused,
    Completed,
    Failed,
}

impl ScheduleTaskStatus {
    pub const DB_VALUES: [&'static str; 5] =
        ["pending", "running", "paused", "completed", "failed"];
    pub const DEFAULT: Self = Self::Pending;
    const ALL: [Self; 5] = [
        Self::Pending,
        Self::Running,
        Self::Paused,
        Self::Completed,
        Self::Failed,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            ScheduleTaskStatus::Pending => "pending",
            ScheduleTaskStatus::Running => "running",
            ScheduleTaskStatus::Paused => "paused",
            ScheduleTaskStatus::Completed => "completed",
            ScheduleTaskStatus::Failed => "failed",
        }
    }

    fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "pending" => Some(Self::Pending),
            "running" => Some(Self::Running),
            "paused" => Some(Self::Paused),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::from_db_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleExecutionStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl ScheduleExecutionStatus {
    /// `finance.finance_v60_schedule_executions.status` 允许集合
    pub const DB_VALUES: &'static [&'static str] =
        &["pending", "running", "completed", "failed", "cancelled"];

    fn as_str(&self) -> &'static str {
        match self {
            ScheduleExecutionStatus::Pending => "pending",
            ScheduleExecutionStatus::Running => "running",
            ScheduleExecutionStatus::Completed => "completed",
            ScheduleExecutionStatus::Failed => "failed",
            ScheduleExecutionStatus::Cancelled => "cancelled",
        }
    }
}

// ==================== 数据库初始化 ====================

// 系统通道：无请求上下文（启动/后台），登记 §2.1
// ==================== 1. 多场景决策引擎 ====================

// --- 数据模型 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DecisionScenario {
    pub id: Uuid,
    pub name: String,
    pub scenario_type: String,
    pub parameters: Option<serde_json::Value>,
    pub objectives: Option<serde_json::Value>,
    pub constraints: Option<serde_json::Value>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DecisionResult {
    pub id: Uuid,
    pub scenario_id: Uuid,
    pub recommended_action: String,
    pub alternatives: Option<serde_json::Value>,
    pub expected_impact: Option<serde_json::Value>,
    pub risk_level: String,
    pub confidence: f64,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Objective {
    pub id: String,
    pub name: String,
    pub weight: f64,
    pub objective_type: String,
    pub target_value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionAlternative {
    pub action: String,
    pub score: f64,
    pub reasoning: String,
}

pub struct DecisionEngine;

// --- 请求/响应结构 ---

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CreateScenarioRequestDecisionV60)]
pub struct CreateScenarioRequest {
    pub name: String,
    pub scenario_type: Option<String>,
    pub parameters: Option<serde_json::Value>,
    pub objectives: Option<serde_json::Value>,
    pub constraints: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EvaluateScenarioRequest {
    pub parameters: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CompareScenariosRequestDecisionV60)]
pub struct CompareScenariosRequest {
    pub scenario_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SensitivityAnalysisRequest {
    pub parameter_name: Option<String>,
    pub variation: Option<f64>,
}

impl DecisionEngine {
    pub async fn create_scenario(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateScenarioRequest,
    ) -> Result<DecisionScenario, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let id = Uuid::new_v4();
        let scenario_type = req
            .scenario_type
            .as_deref()
            .map(DecisionScenarioType::from_str)
            .unwrap_or(DecisionScenarioType::Investment);
        let now = Utc::now();

        let result = sqlx::query_as::<_, DecisionScenario>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v60_decision_scenarios
                (id, tenant_id, name, scenario_type, parameters, objectives, constraints, status, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            RETURNING id, name, scenario_type, parameters, objectives, constraints, status, created_at, updated_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(scenario_type.as_str())
        .bind(&req.parameters)
        .bind(&req.objectives)
        .bind(&req.constraints)
        .bind(DecisionStatus::Draft.as_str())
        .bind(now)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    pub async fn evaluate_scenario(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        scenario_id: Uuid,
        req: Option<EvaluateScenarioRequest>,
    ) -> Result<DecisionResult, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let scenario = sqlx::query_as::<_, DecisionScenario>(
            only_own_schema_query!("finance", "SELECT id, name, scenario_type, parameters, objectives, constraints, status, created_at, updated_at FROM finance.finance_v60_decision_scenarios WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(scenario_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::DatabaseRecordNotFound("决策场景不存在或已删除".to_string())
        })?;

        // 原实现：已评估/已归档场景一律 `Err(RowNotFound)`，被 From<sqlx::Error> 翻成
        // 「记录不存在」的 404 —— 场景明明在库里，前端只能看到「不存在」。改为显式说明原因。
        match DecisionStatus::from_str(&scenario.status) {
            Some(DecisionStatus::Draft | DecisionStatus::Active) => {}
            Some(DecisionStatus::Evaluated) => {
                return Err(TopemsError::BusinessLogic(
                    "场景已评估完成，不允许重复评估；如需按新参数重算请新建场景".to_string(),
                ));
            }
            Some(DecisionStatus::Archived) => {
                return Err(TopemsError::BusinessLogic(
                    "场景已归档，不允许再评估".to_string(),
                ));
            }
            None => {
                return Err(TopemsError::ValidationFailed(format!(
                    "非法决策场景状态: {}",
                    scenario.status
                )));
            }
        }

        let objectives = scenario
            .objectives
            .clone()
            .unwrap_or_else(|| serde_json::json!([]));
        let constraints = scenario
            .constraints
            .clone()
            .unwrap_or_else(|| serde_json::json!([]));
        // 请求里的 parameters 若给出则覆盖场景中保存的那份参与打分；原实现把 `req` 整个
        // 声明成 `_req` 丢弃，前端「带新参数重算」的调用完全无效。这里不回写场景，
        // 避免「评估一次就悄悄改动配置」的副作用。
        let (parameters, parameters_source) = match req.as_ref().and_then(|r| r.parameters.clone())
        {
            Some(p) => (p, "request"),
            None => (
                scenario
                    .parameters
                    .clone()
                    .unwrap_or_else(|| serde_json::json!({})),
                "stored",
            ),
        };

        let obj_count = objectives.as_array().map(|arr| arr.len()).unwrap_or(0);
        let con_count = constraints.as_array().map(|arr| arr.len()).unwrap_or(0);

        let base_score = 0.5f64;
        let objective_factor = if obj_count > 0 {
            (obj_count as f64 * 0.05).min(0.3)
        } else {
            0.0
        };
        let constraint_penalty = if con_count > 3 { 0.1 } else { 0.0 };
        let confidence = (base_score + objective_factor - constraint_penalty).clamp(0.0, 1.0);

        let risk_level = if confidence >= 0.7 {
            "low"
        } else if confidence >= 0.5 {
            "medium"
        } else if confidence >= 0.3 {
            "high"
        } else {
            "critical"
        };

        let recommended_action = Self::generate_recommendation(&scenario, &parameters, confidence);

        let alternatives = Self::generate_alternatives(&scenario, confidence);

        let expected_impact = serde_json::json!({
            "confidence": confidence,
            "risk_level": risk_level,
            "objective_count": obj_count,
            "constraint_count": con_count,
            "parameters_used": parameters.as_object().map(|m| m.len()).unwrap_or(0),
            "parameters_source": parameters_source,
            // 口径声明：这个分数不是任何统计模型或优化器的输出，只是
            // 「0.5 基数 + 目标数×0.05（上限 0.3）− 约束超 3 条罚 0.1」的规则打分，
            // 用途是给规则建议排序。调用方不得把它当概率、预测精度或评估结论引用。
            "scoring_basis": "objective_and_constraint_count_heuristic",
            "confidence_is_model_output": false,
        });

        let now = Utc::now();
        let result_id = Uuid::new_v4();

        let result = sqlx::query_as::<_, DecisionResult>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v60_decision_results
                (id, tenant_id, scenario_id, recommended_action, alternatives, expected_impact, risk_level, confidence, decided_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, scenario_id, recommended_action, alternatives, expected_impact, risk_level, confidence, decided_at"#),
        )
        .bind(result_id)
        .bind(tenant_id)
        .bind(scenario_id)
        .bind(&recommended_action)
        .bind(alternatives)
        .bind(expected_impact)
        .bind(risk_level)
        .bind(confidence)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;

        sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.finance_v60_decision_scenarios SET status = $4, updated_at = $1 WHERE id = $2 AND tenant_id = $3 AND status IN ($5, $6) AND deleted_at IS NULL"),
        )
        .bind(now)
        .bind(scenario_id)
        .bind(tenant_id)
        .bind(DecisionStatus::Evaluated.as_str())
        .bind(DecisionStatus::Draft.as_str())
        .bind(DecisionStatus::Active.as_str())
        .execute(&mut scope)
        .await?;

        scope.commit().await?;
        Ok(result)
    }

    fn generate_recommendation(
        scenario: &DecisionScenario,
        parameters: &serde_json::Value,
        confidence: f64,
    ) -> String {
        let scenario_type = DecisionScenarioType::from_str(&scenario.scenario_type);
        match scenario_type {
            DecisionScenarioType::Investment => {
                let budget = parameters
                    .get("budget")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                if budget > 1000000.0 && confidence > 0.6 {
                    "建议进行大额投资：分散投资组合，配置高收益资产，并设定风险对冲策略".to_string()
                } else if budget > 100000.0 {
                    "建议进行中等规模投资：优化资产配置，关注流动性和回报率".to_string()
                } else {
                    "建议保守投资：优先考虑低风险、流动性强的投资品种".to_string()
                }
            }
            DecisionScenarioType::Financing => {
                let amount = parameters
                    .get("amount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                if amount > 5000000.0 {
                    "建议大规模融资：组合使用银行贷款、债券发行和股权融资".to_string()
                } else if amount > 500000.0 {
                    "建议中等规模融资：优先考虑银行信贷和商业票据".to_string()
                } else {
                    "建议小规模融资：使用内部资金或短期信贷解决资金需求".to_string()
                }
            }
            DecisionScenarioType::Operational => {
                "建议优化运营流程：通过自动化和流程再造提升效率，降低运营成本".to_string()
            }
            DecisionScenarioType::Strategic => {
                "建议战略布局：关注长期价值创造，平衡短期利益与长期发展".to_string()
            }
        }
    }

    fn generate_alternatives(scenario: &DecisionScenario, confidence: f64) -> serde_json::Value {
        let base_score = confidence;
        // 原实现写作 `(base_score * 0.9).round() as i32 as f64 / 10.0`：先乘 0.9 再取整
        // 再除以 10，任何 0..1 的输入都会被压成 0.0 或 0.1，方案 A 的分数与 confidence
        // 几乎脱钩（0.9 的稳健折让丢了）。这里直接取 0.9 倍并夹到 [0,1]。
        serde_json::json!([
            {
                "action": "方案A - 稳健策略",
                "score": (base_score * 0.9).clamp(0.0, 1.0),
                "reasoning": "风险可控，收益稳定，适合保守型决策者"
            },
            {
                "action": "方案B - 平衡策略",
                "score": base_score,
                "reasoning": "在风险和收益之间取得平衡，适合大多数场景"
            },
            {
                "action": "方案C - 激进策略",
                "score": (base_score * 1.15).clamp(0.0, 1.0),
                "reasoning": "追求更高收益，同时承担更高风险"
            },
        ])
    }

    pub async fn get_decision(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        scenario_id: Uuid,
    ) -> Result<DecisionResult, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // tenant_id 原本声明了却一次没读：普通租户靠 RLS 兜底，超管通道（app.rls_system=on）
        // 放宽 RLS 后就能读到别的租户。落成显式谓词，与 period_net_total 的修法一致。
        let row = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, scenario_id, recommended_action, alternatives, expected_impact, risk_level, confidence, decided_at FROM finance.finance_v60_decision_results WHERE scenario_id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL ORDER BY decided_at DESC LIMIT 1"),
        )
        .bind(scenario_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;
        scope.commit().await?;
        row
    }

    pub async fn list_scenarios(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<DecisionScenario>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, scenario_type, parameters, objectives, constraints, status, created_at, updated_at FROM finance.finance_v60_decision_scenarios WHERE ($1::uuid IS NULL OR tenant_id = $1) AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 200"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn get_alternatives(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        scenario_id: Uuid,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as::<_, DecisionResult>(
            only_own_schema_query!("finance", "SELECT id, scenario_id, recommended_action, alternatives, expected_impact, risk_level, confidence, decided_at FROM finance.finance_v60_decision_results WHERE scenario_id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL ORDER BY decided_at DESC LIMIT 1"),
        )
        .bind(scenario_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;

        scope.commit().await?;
        if let Some(r) = result {
            Ok(r.alternatives.unwrap_or_else(|| serde_json::json!([])))
        } else {
            Ok(serde_json::json!([]))
        }
    }

    pub async fn compare_scenarios(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        scenario_ids: Vec<Uuid>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let mut comparisons = Vec::new();
        let mut missing_ids = Vec::new();

        for sid in &scenario_ids {
            // 原实现写 `if let Ok(Some(s))`：查询真出错也会被静默跳过，响应里既没有该场景
            // 也没有任何错误提示；`comparison_count` 还取的是请求长度，传 3 个只有 1 个
            // 有效时照样回 3。这里把错误传出去，并如实区分「实际比较」与「查不到的 ID」。
            let scenario = sqlx::query_as::<_, DecisionScenario>(
                only_own_schema_query!("finance", "SELECT id, name, scenario_type, parameters, objectives, constraints, status, created_at, updated_at FROM finance.finance_v60_decision_scenarios WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
            )
            .bind(sid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await?;

            let Some(s) = scenario else {
                missing_ids.push(*sid);
                continue;
            };

            let result: Option<DecisionResult> = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, scenario_id, recommended_action, alternatives, expected_impact, risk_level, confidence, decided_at FROM finance.finance_v60_decision_results WHERE scenario_id = $1 AND tenant_id = $2 AND deleted_at IS NULL ORDER BY decided_at DESC LIMIT 1"),
            )
            .bind(sid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await?;

            comparisons.push(serde_json::json!({
                "scenario_id": s.id,
                "name": s.name,
                "type": s.scenario_type,
                "status": s.status,
                // 未评估的场景没有结果行，此前把 confidence 填 0.0、risk_level 填 "N/A"，
                // 让它看起来像「评估过且分数为 0」。改为 null + 显式标记。
                "evaluated": result.is_some(),
                "confidence": result.as_ref().map(|r| r.confidence),
                "risk_level": result.as_ref().map(|r| r.risk_level.as_str()),
                "recommended_action": result.as_ref().map(|r| r.recommended_action.as_str()),
            }));
        }

        scope.commit().await?;
        Ok(serde_json::json!({
            "scenarios": comparisons,
            "comparison_count": comparisons.len(),
            "requested_count": scenario_ids.len(),
            "missing_ids": missing_ids,
        }))
    }

    pub async fn get_decision_history(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<DecisionResult>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, scenario_id, recommended_action, alternatives, expected_impact, risk_level, confidence, decided_at FROM finance.finance_v60_decision_results WHERE ($1::uuid IS NULL OR tenant_id = $1) AND deleted_at IS NULL ORDER BY decided_at DESC LIMIT 500"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn sensitivity_analysis(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        scenario_id: Uuid,
        req: SensitivityAnalysisRequest,
    ) -> Result<serde_json::Value, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let scenario = sqlx::query_as::<_, DecisionScenario>(
            only_own_schema_query!("finance", "SELECT id, name, scenario_type, parameters, objectives, constraints, status, created_at, updated_at FROM finance.finance_v60_decision_scenarios WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(scenario_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::DatabaseRecordNotFound("决策场景不存在或已删除".to_string())
        })?;

        let base_result = sqlx::query_as::<_, DecisionResult>(
            only_own_schema_query!("finance", "SELECT id, scenario_id, recommended_action, alternatives, expected_impact, risk_level, confidence, decided_at FROM finance.finance_v60_decision_results WHERE scenario_id = $1 AND tenant_id = $2 AND deleted_at IS NULL ORDER BY decided_at DESC LIMIT 1"),
        )
        .bind(scenario_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;

        scope.commit().await?;
        // 没有评估结果时原实现用 0.5 兜底：等于凭空造一个基线再算偏移量，
        // 前端看到的 delta 全是从假基线推出来的。
        let base_confidence = base_result.as_ref().map(|r| r.confidence).ok_or_else(|| {
            TopemsError::ValidationFailed(
                "场景尚未评估，没有可偏移的基线分数；请先调用 POST /decision/evaluate/{id}"
                    .to_string(),
            )
        })?;

        let variation = req.variation.unwrap_or(0.1);
        if !(variation.is_finite() && variation > 0.0 && variation <= 1.0) {
            return Err(TopemsError::ValidationFailed(format!(
                "variation 必须在 (0, 1] 区间内，收到 {variation}"
            )));
        }

        // parameter_name 原本只用来回显：传一个根本不存在的字段也会返回一份「分析结果」。
        let param_name = match req
            .parameter_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(name) => {
                let exists = scenario
                    .parameters
                    .as_ref()
                    .and_then(|p| p.get(name))
                    .is_some();
                if !exists {
                    return Err(TopemsError::ValidationFailed(format!(
                        "场景 parameters 中不存在字段 {name}，无法对其做敏感性分析"
                    )));
                }
                name.to_string()
            }
            None => "confidence".to_string(),
        };

        let mut variations = Vec::new();
        for factor in &[
            -variation,
            -variation / 2.0,
            0.0,
            variation / 2.0,
            variation,
        ] {
            let new_confidence = (base_confidence * (1.0 + factor)).clamp(0.0, 1.0);
            variations.push(serde_json::json!({
                "factor": factor,
                "confidence": new_confidence,
                "delta": new_confidence - base_confidence,
            }));
        }

        Ok(serde_json::json!({
            "scenario_id": scenario.id,
            "parameter": param_name,
            "base_confidence": base_confidence,
            "variations": variations,
            "analysis_timestamp": Utc::now().to_rfc3339(),
            // 口径声明：当前启发式评分只读 objectives / constraints 的数量，
            // 不读 parameters 的数值，所以参数数值扰动不会改变分数；
            // variations 是「基线按比例偏移」的示意，不是模型重算结果。
            "scoring_basis": "baseline_percentage_shift_not_model_rerun",
            "model_reads_parameter_values": false,
        }))
    }
}

// ==================== 2. 实时预警 ====================

// --- 数据模型 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AlertRule {
    pub id: Uuid,
    pub name: String,
    pub metric_name: String,
    pub condition: String,
    pub threshold: f64,
    pub severity: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AlertV60 {
    pub id: Uuid,
    pub rule_id: Uuid,
    pub metric_name: String,
    pub current_value: Decimal,
    pub threshold: f64,
    pub severity: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AlertChannel {
    pub id: Uuid,
    pub name: String,
    pub channel_type: String,
    pub config: Option<serde_json::Value>,
    pub enabled: bool,
}

pub struct AlertEngine;

// --- 请求结构 ---

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CreateAlertRuleRequestDecisionV60)]
pub struct CreateAlertRuleRequest {
    pub name: String,
    pub metric_name: String,
    pub condition: Option<String>,
    pub threshold: Option<f64>,
    pub severity: Option<String>,
    pub enabled: Option<bool>,
}

impl CreateAlertRuleRequest {
    /// 校验并归一化请求里的 severity：缺省/空白归一化为 medium，非法值返回 400 校验错误。
    ///
    /// 所有创建预警规则的入口都应通过本方法取得落库级别，避免在 handler 与引擎里
    /// 各写一套「拒绝 / 静默回落」策略。
    pub fn normalized_severity(&self) -> Result<AlertSeverity, TopemsError> {
        AlertSeverity::parse_request(self.severity.as_deref())
    }

    /// 校验并归一化请求里的 condition：缺省/空白归一化为 above，非法值与
    /// `change`（缺基线列，无法判定）返回 400。
    pub fn normalized_condition(&self) -> Result<AlertCondition, TopemsError> {
        AlertCondition::parse_request(self.condition.as_deref())
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EvaluateAlertsRequest {
    pub alerts: Vec<AlertEvaluationItem>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AlertEvaluationItem {
    pub metric_name: String,
    pub current_value: f64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ConfigureChannelRequest {
    pub name: String,
    pub channel_type: Option<String>,
    pub config: Option<serde_json::Value>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct AlertQueryParams {
    pub status: Option<String>,
    pub severity: Option<String>,
    pub metric_name: Option<String>,
}

impl AlertEngine {
    pub async fn create_alert_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateAlertRuleRequest,
        // 已由 `CreateAlertRuleRequest::normalized_severity` 校验并归一化；
        // 引擎不再对非法/缺失值做静默回落，避免与 handler 的 400 校验形成两套策略。
        severity: AlertSeverity,
        // 同上，来自 `normalized_condition`。原实现在引擎里用
        // `AlertCondition::from_str` 兜底，传 `condition: "gt"` 会被静默存成 `above`。
        condition: AlertCondition,
    ) -> Result<AlertRule, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let id = Uuid::new_v4();
        let threshold = req.threshold.unwrap_or(0.0);
        let enabled = req.enabled.unwrap_or(true);

        let result = sqlx::query_as::<_, AlertRule>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v60_alert_rules
                (id, tenant_id, name, metric_name, condition, threshold, severity, enabled)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING id, name, metric_name, condition, threshold, severity, enabled"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&req.metric_name)
        .bind(condition.as_str())
        .bind(threshold)
        .bind(severity.as_str())
        .bind(enabled)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn get_alert_rules(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<AlertRule>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, metric_name, condition, threshold, severity, enabled FROM finance.finance_v60_alert_rules WHERE ($1::uuid IS NULL OR tenant_id = $1) AND deleted_at IS NULL ORDER BY metric_name, name"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn evaluate_alerts(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: EvaluateAlertsRequest,
    ) -> Result<Vec<AlertV60>, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let now = Utc::now();
        let mut triggered = Vec::new();

        // current_value 列是 numeric(18,4)（见 20261221205000 迁移），NaN / ±∞ 无法落库。
        // 原实现用 `Decimal::from_f64_retain(..).unwrap_or(Decimal::ZERO)` 把它们悄悄写成 0，
        // 等于把「非法输入」记成「指标值为 0 且触发了预警」，这里先拒绝。
        let mut items = Vec::with_capacity(req.alerts.len());
        for item in &req.alerts {
            let value = Decimal::from_f64_retain(item.current_value).ok_or_else(|| {
                TopemsError::ValidationFailed(format!(
                    "指标 {} 的 current_value 不是有限数值: {}",
                    item.metric_name, item.current_value
                ))
            })?;
            items.push((item.metric_name.as_str(), item.current_value, value));
        }

        let rules: Vec<AlertRule> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, metric_name, condition, threshold, severity, enabled FROM finance.finance_v60_alert_rules WHERE tenant_id = $1 AND enabled = true AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;

        for rule in &rules {
            let condition = AlertCondition::try_from_str(&rule.condition).ok_or_else(|| {
                TopemsError::ValidationFailed(format!(
                    "预警规则 {} 的条件 {} 不在规范集合内，拒绝评估",
                    rule.id, rule.condition
                ))
            })?;
            if condition == AlertCondition::Change {
                // change 需要上一期基线值，规则表只有 threshold 单列。原实现把它按
                // 「与阈值偏离 10%」判定，语义完全不是环比变化；这里如实跳过，
                // 不制造「检查过、没触发」的假象。
                continue;
            }

            for (metric_name, raw_value, value) in &items {
                if rule.metric_name != *metric_name {
                    continue;
                }
                if !Self::check_condition(&rule.condition, *raw_value, rule.threshold) {
                    continue;
                }

                // 同一规则已有 active 预警时不再重复插入：原实现每次 evaluate 都无条件
                // 新插一条，同一指标连续评估会把预警面板刷满同一条规则的副本。
                let existing: Option<(Uuid,)> = sqlx::query_as(
                    only_own_schema_query!("finance", "SELECT id FROM finance.finance_v60_alerts WHERE rule_id = $1 AND status = 'active' AND deleted_at IS NULL LIMIT 1"),
                )
                .bind(rule.id)
                .fetch_optional(&mut scope)
                .await?;
                if existing.is_some() {
                    continue;
                }

                let alert_id = Uuid::new_v4();
                let alert = sqlx::query_as::<_, AlertV60>(
                    only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v60_alerts
                        (id, tenant_id, rule_id, metric_name, current_value, threshold, severity, status, created_at)
                    VALUES ($1, $2, $3, $4, $5, $6, $7, 'active', $8)
                    RETURNING id, rule_id, metric_name, current_value, threshold, severity, status, created_at"#),
                )
                .bind(alert_id)
                .bind(tenant_id)
                .bind(rule.id)
                .bind(&rule.metric_name)
                .bind(*value)
                .bind(rule.threshold)
                .bind(&rule.severity)
                .bind(now)
                .fetch_one(&mut scope)
                .await?;
                triggered.push(alert);
            }
        }

        scope.commit().await?;
        Ok(triggered)
    }

    /// 判定单条规则是否触发。
    ///
    /// `between` **不是**「threshold 落在某区间」的区间条件 —— 规则表只有一个 threshold
    /// 列，没有上下界，这里的语义是「当前值与 threshold 相差不到 10%」的带宽判断，
    /// 因此创建规则时的 400 文案与前端提示都应沿用这一口径。
    fn check_condition(condition: &str, current: f64, threshold: f64) -> bool {
        match condition {
            "above" => current > threshold,
            "below" => current < threshold,
            "between" => (current - threshold).abs() <= threshold.abs() * 0.1,
            "change" => (current - threshold).abs() / threshold.max(0.001) > 0.1,
            _ => false,
        }
    }

    pub async fn get_active_alerts(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        params: AlertQueryParams,
    ) -> Result<Vec<AlertV60>, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        // status 参数原本声明了、前端也在传（`getActiveAlerts({ status })`），但 SQL 里
        // 硬编码 `status = 'active'`，传 acknowledged 完全没效果。这里让显式值生效，
        // 缺省仍是 active（端点语义就是「活跃预警」）。
        let status = match params
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => AlertStatus::from_db_str(raw)
                .ok_or_else(|| {
                    TopemsError::ValidationFailed(format!(
                        "非法预警状态: {raw}，可选值: active/acknowledged/resolved"
                    ))
                })?
                .as_str(),
            None => AlertStatus::Active.as_str(),
        };
        let severity = params
            .severity
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let metric_name = params
            .metric_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let result = sqlx::query_as::<_, AlertV60>(only_own_schema_query!(
            "finance",
            "SELECT id, rule_id, metric_name, current_value, threshold, severity, status, created_at FROM finance.finance_v60_alerts WHERE status = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND ($3::text IS NULL OR severity = $3) AND ($4::text IS NULL OR metric_name = $4) AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 200"
        ))
        .bind(status)
        .bind(tenant_id)
        .bind(severity)
        .bind(metric_name)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        Ok(result?)
    }

    pub async fn acknowledge_alert(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        alert_id: Uuid,
    ) -> Result<AlertV60, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let current: AlertV60 = sqlx::query_as(
            only_own_schema_query!("finance", r#"SELECT id, rule_id, metric_name, current_value, threshold, severity, status, created_at
            FROM finance.finance_v60_alerts
            WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#),
        )
        .bind(alert_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::DatabaseRecordNotFound("预警不存在".to_string()))?;

        let current_status = AlertStatus::from_db_str(&current.status)
            .ok_or_else(|| TopemsError::ValidationFailed("预警状态不在规范集合内".to_string()))?;
        if current_status == AlertStatus::Acknowledged {
            return Ok(current);
        }
        if let Err(message) = current_status.can_transition_to(&AlertStatus::Acknowledged) {
            return Err(TopemsError::ValidationFailed(message));
        }

        let now = Utc::now();
        let result = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v60_alerts
            SET status = 'acknowledged', acknowledged_at = $1
            WHERE id = $2 AND tenant_id = $3 AND status = 'active' AND deleted_at IS NULL
            RETURNING id, rule_id, metric_name, current_value, threshold, severity, status, created_at"#),
        )
        .bind(now)
        .bind(alert_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("预警状态已被并发修改，确认失败".to_string())
        })?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn resolve_alert(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        alert_id: Uuid,
    ) -> Result<AlertV60, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let current: AlertV60 = sqlx::query_as(
            only_own_schema_query!("finance", r#"SELECT id, rule_id, metric_name, current_value, threshold, severity, status, created_at
            FROM finance.finance_v60_alerts
            WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#),
        )
        .bind(alert_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::DatabaseRecordNotFound("预警不存在".to_string()))?;

        let current_status = AlertStatus::from_db_str(&current.status)
            .ok_or_else(|| TopemsError::ValidationFailed("预警状态不在规范集合内".to_string()))?;
        if current_status == AlertStatus::Resolved {
            return Ok(current);
        }
        if let Err(message) = current_status.can_transition_to(&AlertStatus::Resolved) {
            return Err(TopemsError::ValidationFailed(message));
        }

        let now = Utc::now();
        let result = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v60_alerts
            SET status = 'resolved', resolved_at = $1
            WHERE id = $2 AND tenant_id = $3 AND status IN ('active', 'acknowledged') AND deleted_at IS NULL
            RETURNING id, rule_id, metric_name, current_value, threshold, severity, status, created_at"#),
        )
        .bind(now)
        .bind(alert_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("预警状态已被并发修改，解决失败".to_string())
        })?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn get_alert_history(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        params: AlertQueryParams,
    ) -> Result<Vec<AlertV60>, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        // 前端 `getAlertHistory({ status, severity, metric_name })` 一直在传这三个过滤条件，
        // 但 handler 既没接 `Query`、SQL 也没这三个谓词 —— 传什么都返回全量最近 500 条。
        let status = match params
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => Some(
                AlertStatus::from_db_str(raw)
                    .ok_or_else(|| {
                        TopemsError::ValidationFailed(format!(
                            "非法预警状态: {raw}，可选值: active/acknowledged/resolved"
                        ))
                    })?
                    .as_str(),
            ),
            None => None,
        };
        let severity = params
            .severity
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let metric_name = params
            .metric_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, rule_id, metric_name, current_value, threshold, severity, status, created_at FROM finance.finance_v60_alerts WHERE ($1::uuid IS NULL OR tenant_id = $1) AND ($2::text IS NULL OR status = $2) AND ($3::text IS NULL OR severity = $3) AND ($4::text IS NULL OR metric_name = $4) AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 500"),
        )
        .bind(tenant_id)
        .bind(status)
        .bind(severity)
        .bind(metric_name)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        Ok(rows?)
    }

    pub async fn configure_channel(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: ConfigureChannelRequest,
        // 已由 `AlertChannelType::parse_request` 校验并归一化。原实现在引擎里
        // `wrap_or(Email)` 兜底，传 `channel_type: "sms"` 会静默存成 email。
        channel_type: AlertChannelType,
    ) -> Result<AlertChannel, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let id = Uuid::new_v4();
        let enabled = req.enabled.unwrap_or(true);

        let result = sqlx::query_as::<_, AlertChannel>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v60_alert_channels
                (id, tenant_id, name, channel_type, config, enabled)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, name, channel_type, config, enabled"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(channel_type.as_str())
        .bind(&req.config)
        .bind(enabled)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }
}

// ==================== 3. 智能调度 ====================

// --- 数据模型 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ScheduleTask {
    pub id: Uuid,
    pub name: String,
    pub task_type: String,
    pub cron_expression: Option<String>,
    pub action: Option<serde_json::Value>,
    pub priority: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ScheduleExecution {
    pub id: Uuid,
    pub task_id: Uuid,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<f64>,
    pub status: String,
    pub output: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ScheduleDependency {
    pub id: Uuid,
    pub task_id: Uuid,
    pub depends_on: Uuid,
    pub condition: Option<serde_json::Value>,
}

pub struct IntelligentScheduler;

// --- 请求结构 ---

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTaskRequest {
    pub name: String,
    pub task_type: Option<String>,
    pub cron_expression: Option<String>,
    pub action: Option<serde_json::Value>,
    pub priority: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTaskRequest {
    pub name: Option<String>,
    pub cron_expression: Option<String>,
    pub action: Option<serde_json::Value>,
    pub priority: Option<i32>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct TaskQueryParams {
    pub task_type: Option<String>,
    pub status: Option<String>,
}

impl IntelligentScheduler {
    pub async fn create_task(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateTaskRequest,
    ) -> Result<ScheduleTask, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let id = Uuid::new_v4();
        let task_type = req
            .task_type
            .as_deref()
            .map(ScheduleTaskType::from_str)
            .unwrap_or(ScheduleTaskType::Recurring);
        let priority = req.priority.unwrap_or(5);
        let now = Utc::now();

        let result = sqlx::query_as::<_, ScheduleTask>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v60_schedule_tasks
                (id, tenant_id, name, task_type, cron_expression, action, priority, status, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            RETURNING id, name, task_type, cron_expression, action, priority, status, created_at, updated_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(task_type.as_str())
        .bind(&req.cron_expression)
        .bind(&req.action)
        .bind(priority)
        .bind(ScheduleTaskStatus::Pending.as_str())
        .bind(now)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn get_tasks(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        params: TaskQueryParams,
    ) -> Result<Vec<ScheduleTask>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 原实现先拼 "FROM table" 再追加 " AND ..."，带任一过滤条件都会生成非法 SQL。
        let result = sqlx::query_as::<_, ScheduleTask>(only_own_schema_query!(
            "finance",
            "SELECT id, name, task_type, cron_expression, action, priority, status, created_at, updated_at FROM finance.finance_v60_schedule_tasks WHERE ($1::text IS NULL OR task_type = $1) AND ($2::text IS NULL OR status = $2) AND ($3::uuid IS NULL OR tenant_id = $3) AND deleted_at IS NULL ORDER BY priority DESC, created_at DESC LIMIT 200"
        ))
        .bind(params.task_type.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(params.status.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        result
    }

    /// 执行一次调度任务。
    ///
    /// **本模块没有执行器**：`action` 只是一个 jsonb，既没有 action 分发器，也没有 cron
    /// 触发循环，更没有对接事件总线。原实现的做法是直接伪造一条执行记录 ——
    /// `duration_ms` 硬编码 500、`completed_at = now + 500ms`、`output.status = "completed"`、
    /// 文案「任务执行成功」，同时把任务置为 completed。后果：点一次「运行」，库里就多一条
    /// 「已完成、耗时 500ms」的假执行历史，任务也不再是 pending，无法再次执行。
    ///
    /// 现在不落记录、不改状态，直接告知执行器未接入（503），避免假账。
    pub async fn execute_task(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        task_id: Uuid,
    ) -> Result<ScheduleExecution, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        // 先确认任务存在且属于本租户，让 404 与「执行器未接入」区分开。
        let task = sqlx::query_as::<_, ScheduleTask>(
            only_own_schema_query!("finance", "SELECT id, name, task_type, cron_expression, action, priority, status, created_at, updated_at FROM finance.finance_v60_schedule_tasks WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(task_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::DatabaseRecordNotFound("调度任务不存在或已删除".to_string())
        })?;
        scope.commit().await?;

        Err(TopemsError::ServiceUnavailable(format!(
            "调度执行器未接入：任务（{}）的 action 没有对应执行实现，本次未生成执行记录、未改动任务状态，任务仍为 {}",
            task.id, task.status
        )))
    }

    pub async fn get_execution(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        execution_id: Uuid,
    ) -> Result<ScheduleExecution, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let row = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, task_id, scheduled_at, started_at, completed_at, duration_ms, status, output FROM finance.finance_v60_schedule_executions WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL"),
        )
        .bind(execution_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;
        scope.commit().await?;
        row
    }

    pub async fn list_executions(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        task_id: Option<Uuid>,
    ) -> Result<Vec<ScheduleExecution>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 原实现是裸字符串，没走 `only_own_schema_query!` 的 schema 白名单，
        // 也不带 tenant 谓词与软删过滤。
        let result = sqlx::query_as::<_, ScheduleExecution>(only_own_schema_query!(
            "finance",
            "SELECT id, task_id, scheduled_at, started_at, completed_at, duration_ms, status, output FROM finance.finance_v60_schedule_executions WHERE ($1::uuid IS NULL OR task_id = $1::uuid) AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL ORDER BY started_at DESC LIMIT 200"
        ))
        .bind(task_id)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        result
    }

    pub async fn update_schedule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        task_id: Uuid,
        req: UpdateTaskRequest,
    ) -> Result<ScheduleTask, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let current: ScheduleTask = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, task_type, cron_expression, action, priority, status, created_at, updated_at FROM finance.finance_v60_schedule_tasks WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(task_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        let name = req.name.unwrap_or(current.name);
        let cron_expression = req.cron_expression.or(current.cron_expression);
        let action = req.action.or(current.action);
        let priority = req.priority.unwrap_or(current.priority);
        let status = req.status.unwrap_or(current.status);
        let now = Utc::now();

        let result = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v60_schedule_tasks
            SET name = $1, cron_expression = $2, action = $3, priority = $4, status = $5, updated_at = $6
            WHERE id = $7 AND tenant_id = $8 AND deleted_at IS NULL
            RETURNING id, name, task_type, cron_expression, action, priority, status, created_at, updated_at"#),
        )
        .bind(name)
        .bind(cron_expression)
        .bind(action)
        .bind(priority)
        .bind(status)
        .bind(now)
        .bind(task_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn pause_task(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        task_id: Uuid,
    ) -> Result<ScheduleTask, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let now = Utc::now();
        let result = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v60_schedule_tasks
            SET status = $4, updated_at = $1
            WHERE id = $2 AND tenant_id = $3 AND status IN ($5, $6) AND deleted_at IS NULL
            RETURNING id, name, task_type, cron_expression, action, priority, status, created_at, updated_at"#),
        )
        .bind(now)
        .bind(task_id)
        .bind(tenant_id)
        .bind(ScheduleTaskStatus::Paused.as_str())
        .bind(ScheduleTaskStatus::Pending.as_str())
        .bind(ScheduleTaskStatus::Running.as_str())
        .fetch_optional(&mut scope)
        .await?;

        // 原实现用 `fetch_one`：状态不满足时返回 RowNotFound，被翻成 404「记录不存在」，
        // 而任务明明在库里。这里区分「不存在」与「状态不允许」。
        let Some(task) = result else {
            let existing: Option<ScheduleTask> = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, name, task_type, cron_expression, action, priority, status, created_at, updated_at FROM finance.finance_v60_schedule_tasks WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
            )
            .bind(task_id)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await?;
            scope.commit().await?;
            return Err(match existing {
                None => TopemsError::DatabaseRecordNotFound("调度任务不存在或已删除".to_string()),
                Some(t) => TopemsError::BusinessLogic(format!(
                    "任务当前状态为 {}，只有 pending / running 可以暂停",
                    t.status
                )),
            });
        };
        scope.commit().await?;
        Ok(task)
    }

    pub async fn resume_task(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        task_id: Uuid,
    ) -> Result<ScheduleTask, TopemsError> {
        let mut scope = db.scope_with(txn).await?;
        let now = Utc::now();
        let result = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v60_schedule_tasks
            SET status = $4, updated_at = $1
            WHERE id = $2 AND tenant_id = $3 AND status = $5 AND deleted_at IS NULL
            RETURNING id, name, task_type, cron_expression, action, priority, status, created_at, updated_at"#),
        )
        .bind(now)
        .bind(task_id)
        .bind(tenant_id)
        .bind(ScheduleTaskStatus::Pending.as_str())
        .bind(ScheduleTaskStatus::Paused.as_str())
        .fetch_optional(&mut scope)
        .await?;

        let Some(task) = result else {
            let existing: Option<ScheduleTask> = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, name, task_type, cron_expression, action, priority, status, created_at, updated_at FROM finance.finance_v60_schedule_tasks WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
            )
            .bind(task_id)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await?;
            scope.commit().await?;
            return Err(match existing {
                None => TopemsError::DatabaseRecordNotFound("调度任务不存在或已删除".to_string()),
                Some(t) => TopemsError::BusinessLogic(format!(
                    "任务当前状态为 {}，只有 paused 可以恢复",
                    t.status
                )),
            });
        };
        scope.commit().await?;
        Ok(task)
    }
}

// ==================== API Handlers ====================

// --- Decision Handlers ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    request_body = CreateScenarioRequest,
    path = "/api/finance/finance-v60/decision/scenario",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v60/decision/scenario"), (status = 500, description = "服务内部错误")),
)]
async fn create_scenario_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateScenarioRequest>,
) -> ApiResponse<DecisionScenario> {
    if req.name.trim().is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "决策场景名称不能为空".to_string(),
        ));
    }
    if let Some(raw) = req
        .scenario_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if DecisionScenarioType::try_from_str(raw).is_none() {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "非法决策场景类型: {raw}，可选值: investment/financing/operational/strategic"
            )));
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match DecisionEngine::create_scenario(&state.db, txn, tenant_id, req).await {
        Ok(scenario) => ApiResponse::success(scenario, "场景创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    request_body = Option<EvaluateScenarioRequest>,
    path = "/api/finance/finance-v60/decision/evaluate/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v60/decision/evaluate/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn evaluate_scenario_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<Option<EvaluateScenarioRequest>>,
) -> ApiResponse<DecisionResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match DecisionEngine::evaluate_scenario(&state.db, txn, tenant_id, id, req).await {
        Ok(result) => ApiResponse::success(result, "决策评估完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/decision/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v60/decision/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_decision_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<DecisionResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match DecisionEngine::get_decision(&state.db, txn, tenant_id, id).await {
        Ok(result) => ApiResponse::success(result, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/decision/scenarios",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/decision/scenarios"), (status = 500, description = "服务内部错误")),
)]
async fn list_scenarios_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<DecisionScenario>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match DecisionEngine::list_scenarios(&state.db, txn, tenant_id).await {
        Ok(scenarios) => ApiResponse::success(scenarios, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/decision/{id}/alternatives",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v60/decision/{id}/alternatives"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_alternatives_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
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
    match DecisionEngine::get_alternatives(&state.db, txn, tenant_id, id).await {
        Ok(alts) => ApiResponse::success(alts, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:read"])),
    request_body = CompareScenariosRequest,
    path = "/api/finance/finance-v60/decision/compare",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v60/decision/compare"), (status = 500, description = "服务内部错误")),
)]
async fn compare_scenarios_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CompareScenariosRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match DecisionEngine::compare_scenarios(&state.db, txn, tenant_id, req.scenario_ids).await {
        Ok(result) => ApiResponse::success(result, "对比完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/decision/history",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/decision/history"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_decision_history_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<DecisionResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match DecisionEngine::get_decision_history(&state.db, txn, tenant_id).await {
        Ok(history) => ApiResponse::success(history, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    request_body = SensitivityAnalysisRequest,
    path = "/api/finance/finance-v60/decision/sensitivity/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v60/decision/sensitivity/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn sensitivity_analysis_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<SensitivityAnalysisRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match DecisionEngine::sensitivity_analysis(&state.db, txn, tenant_id, id, req).await {
        Ok(result) => ApiResponse::success(result, "敏感性分析完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Alert Handlers ---
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:invoice:write"])),
    request_body = CreateAlertRuleRequest,
    path = "/finance/finance-v60/alert/rule",
    responses(
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    tag = "Finance Decision V60",
    operation_id = "create_alert_rule_handler",
)]

pub async fn create_alert_rule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateAlertRuleRequest>,
) -> ApiResponse<AlertRule> {
    // 校验/归一化集中在 DTO：非法 severity 在此返回 400（文案含可选值清单），
    // 缺省/空白归一化为 medium；归一化结果随 INSERT ... RETURNING 回写到响应 data。
    let severity = match req.normalized_severity() {
        Ok(severity) => severity,
        Err(e) => return ApiResponse::from(e),
    };
    // condition 同理：原实现完全没有校验，传 "gt" 会被引擎静默存成 above，
    // 传 change 则存进去后在评估时永远按「与阈值偏离 10%」算，语义是错的。
    let condition = match req.normalized_condition() {
        Ok(condition) => condition,
        Err(e) => return ApiResponse::from(e),
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AlertEngine::create_alert_rule(&state.db, txn, tenant_id, req, severity, condition).await
    {
        Ok(rule) => ApiResponse::success(rule, "预警规则创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/alert/rules",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/alert/rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_alert_rules_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<AlertRule>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match AlertEngine::get_alert_rules(&state.db, txn, tenant_id).await {
        Ok(rules) => ApiResponse::success(rules, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    request_body = EvaluateAlertsRequest,
    path = "/api/finance/finance-v60/alert/evaluate",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v60/alert/evaluate"), (status = 500, description = "服务内部错误")),
)]
pub async fn evaluate_alerts_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<EvaluateAlertsRequest>,
) -> ApiResponse<Vec<AlertV60>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AlertEngine::evaluate_alerts(&state.db, txn, tenant_id, req).await {
        Ok(alerts) => ApiResponse::success(alerts, "预警评估完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/alerts/active",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/alerts/active"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_active_alerts_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
) -> ApiResponse<Vec<AlertV60>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match AlertEngine::get_active_alerts(&state.db, txn, tenant_id, params).await {
        Ok(alerts) => ApiResponse::success(alerts, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    path = "/finance/finance-v60/alert/{id}/acknowledge",
    responses(
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    params(
        ("id" = String, Path, description = "资源 ID"),
    ),
    tag = "Finance Decision V60",
    operation_id = "acknowledge_alert_handler",
)]

async fn acknowledge_alert_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<AlertV60> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AlertEngine::acknowledge_alert(&state.db, txn, tenant_id, id).await {
        Ok(alert) => ApiResponse::success(alert, "预警已确认"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    path = "/api/finance/finance-v60/alert/{id}/resolve",
    tag = "Filled",
    responses((status = 200, description = "ok")),
    security(("BearerAuth" = ["finance:dashboard:read"])),
)]
pub async fn resolve_alert_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<AlertV60> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AlertEngine::resolve_alert(&state.db, txn, tenant_id, id).await {
        Ok(alert) => ApiResponse::success(alert, "预警已解决"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/alert/history",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/alert/history"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_alert_history_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AlertQueryParams>,
) -> ApiResponse<Vec<AlertV60>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match AlertEngine::get_alert_history(&state.db, txn, tenant_id, params).await {
        Ok(history) => ApiResponse::success(history, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    request_body = ConfigureChannelRequest,
    path = "/api/finance/finance-v60/alert/channel",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v60/alert/channel"), (status = 500, description = "服务内部错误")),
)]
pub async fn configure_channel_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ConfigureChannelRequest>,
) -> ApiResponse<AlertChannel> {
    // channel_type 原本也没有校验，未知值被引擎静默存成 email。
    let channel_type = match AlertChannelType::parse_request(req.channel_type.as_deref()) {
        Ok(channel_type) => channel_type,
        Err(e) => return ApiResponse::from(e),
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AlertEngine::configure_channel(&state.db, txn, tenant_id, req, channel_type).await {
        Ok(channel) => ApiResponse::success(channel, "渠道配置成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Scheduling Handlers ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    request_body = CreateTaskRequest,
    path = "/api/finance/finance-v60/schedule/task",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v60/schedule/task"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_task_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateTaskRequest>,
) -> ApiResponse<ScheduleTask> {
    if let Some(raw) = req
        .task_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if ScheduleTaskType::try_from_str(raw).is_none() {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "非法调度任务类型: {raw}，可选值: recurring/one_time/event_driven"
            )));
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match IntelligentScheduler::create_task(&state.db, txn, tenant_id, req).await {
        Ok(task) => ApiResponse::success(task, "任务创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/schedule/tasks",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/schedule/tasks"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tasks_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<Vec<ScheduleTask>> {
    if let Some(raw) = params
        .task_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if ScheduleTaskType::try_from_str(raw).is_none() {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "非法调度任务类型: {raw}"
            )));
        }
    }
    if let Some(raw) = params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if ScheduleTaskStatus::from_str(raw).is_none() {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "非法调度任务状态: {raw}，可选值: {}",
                ScheduleTaskStatus::ALL
                    .iter()
                    .map(ScheduleTaskStatus::as_str)
                    .collect::<Vec<_>>()
                    .join("/")
            )));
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
    match IntelligentScheduler::get_tasks(&state.db, txn, tenant_id, params).await {
        Ok(tasks) => ApiResponse::success(tasks, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    path = "/api/finance/finance-v60/schedule/{id}/run",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 503, description = "调度执行器未接入：本端点不再伪造执行记录"), (status = 500, description = "服务内部错误")),
)]
pub async fn execute_task_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ScheduleExecution> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match IntelligentScheduler::execute_task(&state.db, txn, tenant_id, id).await {
        // 调度执行器尚未接入：走到这里说明 execute_task 的契约被改了。
        // 不再对外宣称「任务执行成功」，也绝不写入 finance_v60_schedule_executions 行。
        Ok(_) => ApiResponse::server_error("调度执行器未接入，未生成执行记录"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/schedule/execution/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v60/schedule/execution/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_execution_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ScheduleExecution> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match IntelligentScheduler::get_execution(&state.db, txn, tenant_id, id).await {
        Ok(execution) => ApiResponse::success(execution, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ExecutionQueryParams {
    pub task_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/schedule/executions",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/schedule/executions"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_executions_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ExecutionQueryParams>,
) -> ApiResponse<Vec<ScheduleExecution>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match IntelligentScheduler::list_executions(&state.db, txn, tenant_id, params.task_id).await {
        Ok(executions) => ApiResponse::success(executions, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:decision:update"])),
    request_body = UpdateTaskRequest,
    path = "/api/finance/finance-v60/schedule/task/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v60/schedule/task/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_task_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateTaskRequest>,
) -> ApiResponse<ScheduleTask> {
    if let Some(raw) = req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match ScheduleTaskStatus::from_str(raw) {
            Some(ScheduleTaskStatus::Pending | ScheduleTaskStatus::Paused) => {}
            Some(_) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "更新接口只允许把任务改为 pending 或 paused；running/completed/failed 由执行流程推进"
                        .to_string(),
                ));
            }
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "非法调度任务状态: {raw}"
                )));
            }
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match IntelligentScheduler::update_schedule(&state.db, txn, tenant_id, id, req).await {
        Ok(task) => ApiResponse::success(task, "更新成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    path = "/api/finance/finance-v60/schedule/{id}/pause",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v60/schedule/{id}/pause"), (status = 500, description = "服务内部错误")),
)]
pub async fn pause_task_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ScheduleTask> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match IntelligentScheduler::pause_task(&state.db, txn, tenant_id, id).await {
        Ok(task) => ApiResponse::success(task, "任务已暂停"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    path = "/api/finance/finance-v60/schedule/{id}/resume",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v60/schedule/{id}/resume"), (status = 500, description = "服务内部错误")),
)]
pub async fn resume_task_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ScheduleTask> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match IntelligentScheduler::resume_task(&state.db, txn, tenant_id, id).await {
        Ok(task) => ApiResponse::success(task, "任务已恢复"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        // Decision routes
        .route(
            "/finance-v60/decision/scenario",
            axum::routing::post(create_scenario_handler),
        )
        .route(
            "/finance-v60/decision/evaluate/{id}",
            axum::routing::post(evaluate_scenario_handler),
        )
        .route(
            "/finance-v60/decision/{id}",
            axum::routing::get(get_decision_handler),
        )
        .route(
            "/finance-v60/decision/scenarios",
            axum::routing::get(list_scenarios_handler),
        )
        .route(
            "/finance-v60/decision/{id}/alternatives",
            axum::routing::get(get_alternatives_handler),
        )
        .route(
            "/finance-v60/decision/compare",
            axum::routing::post(compare_scenarios_handler),
        )
        .route(
            "/finance-v60/decision/history",
            axum::routing::get(get_decision_history_handler),
        )
        .route(
            "/finance-v60/decision/sensitivity/{id}",
            axum::routing::post(sensitivity_analysis_handler),
        )
        // Alert routes
        .route(
            "/finance-v60/alert/rule",
            axum::routing::post(create_alert_rule_handler),
        )
        .route(
            "/finance-v60/alert/rules",
            axum::routing::get(get_alert_rules_handler),
        )
        .route(
            "/finance-v60/alert/evaluate",
            axum::routing::post(evaluate_alerts_handler),
        )
        .route(
            "/finance-v60/alerts/active",
            axum::routing::get(get_active_alerts_handler),
        )
        .route(
            "/finance-v60/alert/{id}/acknowledge",
            axum::routing::post(acknowledge_alert_handler),
        )
        .route(
            "/finance-v60/alert/{id}/resolve",
            axum::routing::post(resolve_alert_handler),
        )
        .route(
            "/finance-v60/alert/history",
            axum::routing::get(get_alert_history_handler),
        )
        .route(
            "/finance-v60/alert/channel",
            axum::routing::post(configure_channel_handler),
        )
        // Scheduling routes
        .route(
            "/finance-v60/schedule/task",
            axum::routing::post(create_task_handler),
        )
        .route(
            "/finance-v60/schedule/tasks",
            axum::routing::get(get_tasks_handler),
        )
        .route(
            "/finance-v60/schedule/{id}/run",
            axum::routing::post(execute_task_handler),
        )
        .route(
            "/finance-v60/schedule/execution/{id}",
            axum::routing::get(get_execution_handler),
        )
        .route(
            "/finance-v60/schedule/executions",
            axum::routing::get(list_executions_handler),
        )
        .route(
            "/finance-v60/schedule/task/{id}",
            axum::routing::put(update_task_handler),
        )
        .route(
            "/finance-v60/schedule/{id}/pause",
            axum::routing::post(pause_task_handler),
        )
        .route(
            "/finance-v60/schedule/{id}/resume",
            axum::routing::post(resume_task_handler),
        )
        // 批 41：决策支持/预警/调度路由统一挂 finance:dashboard:read 细码（纵深防御；
        // 写端点在网关层 require_finance_write 已要求 finance:admin）
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:dashboard:read"),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    fn d(v: f64) -> Decimal {
        // 经十进制文本解析，避免 f64 尾差（如 0.20 带入 200.0000000000000111）。
        v.to_string().parse::<Decimal>().unwrap_or(Decimal::ZERO)
    }

    #[test]
    fn rq_decision_scenario_type() {
        roundtrip(&DecisionScenarioType::Investment);
    }
    #[test]
    fn rq_decision_status() {
        roundtrip(&DecisionStatus::Draft);
    }
    #[test]
    fn rq_objective_type() {
        roundtrip(&ObjectiveType::Maximize);
    }
    #[test]
    fn rq_alert_condition() {
        roundtrip(&AlertCondition::Above);
    }
    #[test]
    fn rq_alert_severity() {
        roundtrip(&AlertSeverity::Low);
    }
    #[test]
    fn rq_alert_status() {
        roundtrip(&AlertStatus::Active);
    }
    #[test]
    fn rq_alert_channel_type() {
        roundtrip(&AlertChannelType::Email);
    }
    #[test]
    fn rq_schedule_task_type() {
        roundtrip(&ScheduleTaskType::Recurring);
    }
    #[test]
    fn rq_schedule_task_status() {
        roundtrip(&ScheduleTaskStatus::Pending);
    }
    #[test]
    fn rq_schedule_execution_status() {
        roundtrip(&ScheduleExecutionStatus::Pending);
    }

    #[test]
    fn rq_decision_scenario() {
        roundtrip(&DecisionScenario {
            id: Uuid::new_v4(),
            name: "n".to_string(),
            scenario_type: "investment".to_string(),
            parameters: None,
            objectives: None,
            constraints: None,
            status: "draft".to_string(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        });
    }

    #[test]
    fn rq_decision_result() {
        roundtrip(&DecisionResult {
            id: Uuid::new_v4(),
            scenario_id: Uuid::new_v4(),
            recommended_action: "a".to_string(),
            alternatives: None,
            expected_impact: None,
            risk_level: "low".to_string(),
            confidence: 0.5,
            decided_at: chrono::Utc::now(),
        });
    }

    #[test]
    fn rq_objective_struct() {
        roundtrip(&Objective {
            id: "i".to_string(),
            name: "n".to_string(),
            weight: 1.0,
            objective_type: "maximize".to_string(),
            target_value: None,
        });
    }

    #[test]
    fn rq_decision_alternative() {
        roundtrip(&DecisionAlternative {
            action: "a".to_string(),
            score: 0.5,
            reasoning: "r".to_string(),
        });
    }

    #[test]
    fn rq_alert_rule() {
        roundtrip(&AlertRule {
            id: Uuid::new_v4(),
            name: "n".to_string(),
            metric_name: "m".to_string(),
            condition: "above".to_string(),
            threshold: 0.0,
            severity: "medium".to_string(),
            enabled: true,
        });
    }

    #[test]
    fn rq_alert_v60() {
        roundtrip(&AlertV60 {
            id: Uuid::new_v4(),
            rule_id: Uuid::new_v4(),
            metric_name: "m".to_string(),
            current_value: d(0.0),
            threshold: 0.0,
            severity: "medium".to_string(),
            status: "active".to_string(),
            created_at: chrono::Utc::now(),
        });
    }

    #[test]
    fn rq_alert_channel() {
        roundtrip(&AlertChannel {
            id: Uuid::new_v4(),
            name: "n".to_string(),
            channel_type: "email".to_string(),
            config: None,
            enabled: true,
        });
    }

    #[test]
    fn rq_schedule_task() {
        roundtrip(&ScheduleTask {
            id: Uuid::new_v4(),
            name: "n".to_string(),
            task_type: "recurring".to_string(),
            cron_expression: None,
            action: None,
            priority: 5,
            status: "pending".to_string(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        });
    }

    #[test]
    fn rq_schedule_execution() {
        roundtrip(&ScheduleExecution {
            id: Uuid::new_v4(),
            task_id: Uuid::new_v4(),
            scheduled_at: None,
            started_at: None,
            completed_at: None,
            duration_ms: None,
            status: "pending".to_string(),
            output: None,
        });
    }

    #[test]
    fn rq_schedule_dependency() {
        roundtrip(&ScheduleDependency {
            id: Uuid::new_v4(),
            task_id: Uuid::new_v4(),
            depends_on: Uuid::new_v4(),
            condition: None,
        });
    }

    // ===== enum as_str / from_str pure function tests =====

    #[test]
    fn decision_scenario_type_as_str_all_variants() {
        assert_eq!(DecisionScenarioType::Investment.as_str(), "investment");
        assert_eq!(DecisionScenarioType::Financing.as_str(), "financing");
        assert_eq!(DecisionScenarioType::Operational.as_str(), "operational");
        assert_eq!(DecisionScenarioType::Strategic.as_str(), "strategic");
    }

    #[test]
    fn decision_scenario_type_from_str_all_variants() {
        assert_eq!(
            DecisionScenarioType::from_str("investment"),
            DecisionScenarioType::Investment
        );
        assert_eq!(
            DecisionScenarioType::from_str("financing"),
            DecisionScenarioType::Financing
        );
        assert_eq!(
            DecisionScenarioType::from_str("operational"),
            DecisionScenarioType::Operational
        );
        assert_eq!(
            DecisionScenarioType::from_str("strategic"),
            DecisionScenarioType::Strategic
        );
    }

    #[test]
    fn decision_scenario_type_from_str_unknown_defaults_to_investment() {
        assert_eq!(
            DecisionScenarioType::from_str("unknown"),
            DecisionScenarioType::Investment
        );
        assert_eq!(
            DecisionScenarioType::from_str(""),
            DecisionScenarioType::Investment
        );
    }

    #[test]
    fn decision_status_as_str_all_variants() {
        assert_eq!(DecisionStatus::Draft.as_str(), "draft");
        assert_eq!(DecisionStatus::Active.as_str(), "active");
        assert_eq!(DecisionStatus::Evaluated.as_str(), "evaluated");
        assert_eq!(DecisionStatus::Archived.as_str(), "archived");
    }

    #[test]
    fn objective_type_as_str_all_variants() {
        assert_eq!(ObjectiveType::Maximize.as_str(), "maximize");
        assert_eq!(ObjectiveType::Minimize.as_str(), "minimize");
        assert_eq!(ObjectiveType::Satisfy.as_str(), "satisfy");
    }

    #[test]
    fn alert_condition_as_str_all_variants() {
        assert_eq!(AlertCondition::Above.as_str(), "above");
        assert_eq!(AlertCondition::Below.as_str(), "below");
        assert_eq!(AlertCondition::Between.as_str(), "between");
        assert_eq!(AlertCondition::Change.as_str(), "change");
    }

    #[test]
    fn alert_condition_from_str_all_variants() {
        assert_eq!(AlertCondition::from_str("above"), AlertCondition::Above);
        assert_eq!(AlertCondition::from_str("below"), AlertCondition::Below);
        assert_eq!(AlertCondition::from_str("between"), AlertCondition::Between);
        assert_eq!(AlertCondition::from_str("change"), AlertCondition::Change);
    }

    #[test]
    fn alert_condition_from_str_unknown_defaults_to_above() {
        assert_eq!(AlertCondition::from_str("unknown"), AlertCondition::Above);
        assert_eq!(AlertCondition::from_str(""), AlertCondition::Above);
    }

    #[test]
    fn alert_severity_as_str_all_variants() {
        assert_eq!(AlertSeverity::Low.as_str(), "low");
        assert_eq!(AlertSeverity::Medium.as_str(), "medium");
        assert_eq!(AlertSeverity::High.as_str(), "high");
        assert_eq!(AlertSeverity::Critical.as_str(), "critical");
    }

    #[test]
    fn alert_severity_parses_only_known_values() {
        // 底层解析器只接受契约内的四态（trim 后精确匹配）；warning/info 是前端旧词表，
        // 不是后端 DB 词表，因此在解析层为 None，由 parse_request 统一转成 400 校验错误。
        assert_eq!(AlertSeverity::try_from_str("low"), Some(AlertSeverity::Low));
        assert_eq!(
            AlertSeverity::try_from_str("medium"),
            Some(AlertSeverity::Medium)
        );
        assert_eq!(
            AlertSeverity::try_from_str("high"),
            Some(AlertSeverity::High)
        );
        assert_eq!(
            AlertSeverity::try_from_str("critical"),
            Some(AlertSeverity::Critical)
        );
        assert_eq!(AlertSeverity::try_from_str("warning"), None);
        assert_eq!(AlertSeverity::try_from_str("info"), None);
        assert_eq!(AlertSeverity::try_from_str(""), None);
        assert_eq!(AlertSeverity::DEFAULT, AlertSeverity::Medium);
    }

    #[test]
    fn alert_severity_request_normalization_and_error_list() {
        // 缺省 / 空串 / 纯空白统一归一化为 medium（与列 DEFAULT 'medium' 一致）。
        assert_eq!(
            AlertSeverity::parse_request(None).unwrap(),
            AlertSeverity::Medium
        );
        assert_eq!(
            AlertSeverity::parse_request(Some("")).unwrap(),
            AlertSeverity::Medium
        );
        assert_eq!(
            AlertSeverity::parse_request(Some("   ")).unwrap(),
            AlertSeverity::Medium
        );
        // 合法值允许首尾空白，并映射到对应枚举。
        assert_eq!(
            AlertSeverity::parse_request(Some("low")).unwrap(),
            AlertSeverity::Low
        );
        assert_eq!(
            AlertSeverity::parse_request(Some("medium")).unwrap(),
            AlertSeverity::Medium
        );
        assert_eq!(
            AlertSeverity::parse_request(Some(" high ")).unwrap(),
            AlertSeverity::High
        );
        assert_eq!(
            AlertSeverity::parse_request(Some("critical")).unwrap(),
            AlertSeverity::Critical
        );
        // 非法值（含前端旧词表 warning/info、大小写不符、未知值）返回校验错误，
        // 文案回显原始值并列出全部可选值，供前端直接展示。
        for bad in ["warning", "info", "error", "LOW", "fatal"] {
            let err = AlertSeverity::parse_request(Some(bad)).unwrap_err();
            let msg = err.to_string();
            assert!(msg.contains(bad), "错误文案应回显非法值 {bad}: {msg}");
            for allowed in AlertSeverity::DB_VALUES {
                assert!(
                    msg.contains(allowed),
                    "错误文案应包含可选值 {allowed}: {msg}"
                );
            }
        }
    }

    #[test]
    fn alert_status_as_str_all_variants() {
        assert_eq!(AlertStatus::Active.as_str(), "active");
        assert_eq!(AlertStatus::Acknowledged.as_str(), "acknowledged");
        assert_eq!(AlertStatus::Resolved.as_str(), "resolved");
        assert_eq!(AlertStatus::Suppressed.as_str(), "suppressed");
        assert!(AlertStatus::Active
            .can_transition_to(&AlertStatus::Acknowledged)
            .is_ok());
        assert!(AlertStatus::Active
            .can_transition_to(&AlertStatus::Resolved)
            .is_ok());
        assert!(AlertStatus::Acknowledged
            .can_transition_to(&AlertStatus::Resolved)
            .is_ok());
        assert!(AlertStatus::Resolved
            .can_transition_to(&AlertStatus::Acknowledged)
            .is_err());
        assert!(AlertStatus::Suppressed
            .can_transition_to(&AlertStatus::Active)
            .is_err());
    }

    #[test]
    fn alert_channel_type_as_str_all_variants() {
        assert_eq!(AlertChannelType::Email.as_str(), "email");
        assert_eq!(AlertChannelType::Slack.as_str(), "slack");
        assert_eq!(AlertChannelType::Webhook.as_str(), "webhook");
        assert_eq!(AlertChannelType::Dashboard.as_str(), "dashboard");
    }

    #[test]
    fn alert_channel_type_from_str_all_variants() {
        assert_eq!(AlertChannelType::from_str("email"), AlertChannelType::Email);
        assert_eq!(AlertChannelType::from_str("slack"), AlertChannelType::Slack);
        assert_eq!(
            AlertChannelType::from_str("webhook"),
            AlertChannelType::Webhook
        );
        assert_eq!(
            AlertChannelType::from_str("dashboard"),
            AlertChannelType::Dashboard
        );
    }

    #[test]
    fn alert_channel_type_from_str_unknown_defaults_to_email() {
        assert_eq!(
            AlertChannelType::from_str("unknown"),
            AlertChannelType::Email
        );
        assert_eq!(AlertChannelType::from_str(""), AlertChannelType::Email);
    }

    #[test]
    fn schedule_task_type_as_str_all_variants() {
        assert_eq!(ScheduleTaskType::Recurring.as_str(), "recurring");
        assert_eq!(ScheduleTaskType::OneTime.as_str(), "one_time");
        assert_eq!(ScheduleTaskType::EventDriven.as_str(), "event_driven");
    }

    #[test]
    fn schedule_task_type_from_str_all_variants() {
        assert_eq!(
            ScheduleTaskType::from_str("recurring"),
            ScheduleTaskType::Recurring
        );
        assert_eq!(
            ScheduleTaskType::from_str("one_time"),
            ScheduleTaskType::OneTime
        );
        assert_eq!(
            ScheduleTaskType::from_str("event_driven"),
            ScheduleTaskType::EventDriven
        );
    }

    #[test]
    fn schedule_task_type_from_str_unknown_defaults_to_recurring() {
        assert_eq!(
            ScheduleTaskType::from_str("unknown"),
            ScheduleTaskType::Recurring
        );
        assert_eq!(ScheduleTaskType::from_str(""), ScheduleTaskType::Recurring);
    }

    #[test]
    fn schedule_task_status_as_str_all_variants() {
        assert_eq!(ScheduleTaskStatus::Pending.as_str(), "pending");
        assert_eq!(ScheduleTaskStatus::Running.as_str(), "running");
        assert_eq!(ScheduleTaskStatus::Paused.as_str(), "paused");
        assert_eq!(ScheduleTaskStatus::Completed.as_str(), "completed");
        assert_eq!(ScheduleTaskStatus::Failed.as_str(), "failed");
    }

    #[test]
    fn schedule_execution_status_as_str_all_variants() {
        assert_eq!(ScheduleExecutionStatus::Pending.as_str(), "pending");
        assert_eq!(ScheduleExecutionStatus::Running.as_str(), "running");
        assert_eq!(ScheduleExecutionStatus::Completed.as_str(), "completed");
        assert_eq!(ScheduleExecutionStatus::Failed.as_str(), "failed");
        assert_eq!(ScheduleExecutionStatus::Cancelled.as_str(), "cancelled");
    }

    // ===== business logic pure function tests =====

    fn make_scenario(scenario_type: &str) -> DecisionScenario {
        DecisionScenario {
            id: Uuid::new_v4(),
            name: "test".to_string(),
            scenario_type: scenario_type.to_string(),
            parameters: None,
            objectives: None,
            constraints: None,
            status: "draft".to_string(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn generate_recommendation_investment_large_budget_high_confidence() {
        let scenario = make_scenario("investment");
        let params = serde_json::json!({"budget": 2_000_000.0});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.8);
        assert!(rec.contains("大额投资"));
    }

    #[test]
    fn generate_recommendation_investment_medium_budget() {
        let scenario = make_scenario("investment");
        let params = serde_json::json!({"budget": 200_000.0});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("中等规模"));
    }

    #[test]
    fn generate_recommendation_investment_small_budget() {
        let scenario = make_scenario("investment");
        let params = serde_json::json!({"budget": 50_000.0});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("保守投资"));
    }

    #[test]
    fn generate_recommendation_investment_no_budget() {
        let scenario = make_scenario("investment");
        let params = serde_json::json!({});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("保守投资"));
    }

    #[test]
    fn generate_recommendation_financing_large_amount() {
        let scenario = make_scenario("financing");
        let params = serde_json::json!({"amount": 6_000_000.0});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("大规模融资"));
    }

    #[test]
    fn generate_recommendation_financing_medium_amount() {
        let scenario = make_scenario("financing");
        let params = serde_json::json!({"amount": 600_000.0});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("中等规模融资"));
    }

    #[test]
    fn generate_recommendation_financing_small_amount() {
        let scenario = make_scenario("financing");
        let params = serde_json::json!({"amount": 100_000.0});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("小规模融资"));
    }

    #[test]
    fn generate_recommendation_operational() {
        let scenario = make_scenario("operational");
        let params = serde_json::json!({});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("运营"));
    }

    #[test]
    fn generate_recommendation_strategic() {
        let scenario = make_scenario("strategic");
        let params = serde_json::json!({});
        let rec = DecisionEngine::generate_recommendation(&scenario, &params, 0.5);
        assert!(rec.contains("战略"));
    }

    #[test]
    fn generate_alternatives_returns_three_options() {
        let scenario = make_scenario("investment");
        let alts = DecisionEngine::generate_alternatives(&scenario, 0.8);
        let arr = alts.as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0]["action"], "方案A - 稳健策略");
        assert_eq!(arr[1]["action"], "方案B - 平衡策略");
        assert_eq!(arr[2]["action"], "方案C - 激进策略");
    }

    #[test]
    fn generate_alternatives_scores_in_range() {
        let scenario = make_scenario("investment");
        let alts = DecisionEngine::generate_alternatives(&scenario, 0.5);
        let arr = alts.as_array().unwrap();
        for alt in arr {
            let score = alt["score"].as_f64().unwrap();
            assert!((0.0..=1.0).contains(&score));
        }
    }

    #[test]
    fn check_condition_above_true() {
        assert!(AlertEngine::check_condition("above", 100.0, 50.0));
    }

    #[test]
    fn check_condition_above_false_when_equal() {
        assert!(!AlertEngine::check_condition("above", 50.0, 50.0));
    }

    #[test]
    fn check_condition_below_true() {
        assert!(AlertEngine::check_condition("below", 30.0, 50.0));
    }

    #[test]
    fn check_condition_below_false_when_equal() {
        assert!(!AlertEngine::check_condition("below", 50.0, 50.0));
    }

    #[test]
    fn check_condition_between_true_when_close() {
        assert!(AlertEngine::check_condition("between", 52.0, 50.0));
    }

    #[test]
    fn check_condition_between_false_when_far() {
        assert!(!AlertEngine::check_condition("between", 100.0, 50.0));
    }

    #[test]
    fn check_condition_change_true_when_large_diff() {
        assert!(AlertEngine::check_condition("change", 100.0, 50.0));
    }

    #[test]
    fn check_condition_change_false_when_small_diff() {
        assert!(!AlertEngine::check_condition("change", 51.0, 50.0));
    }

    #[test]
    fn check_condition_unknown_returns_false() {
        assert!(!AlertEngine::check_condition("unknown", 100.0, 50.0));
        assert!(!AlertEngine::check_condition("", 100.0, 50.0));
    }

    #[test]
    fn schedule_task_status_parses_only_known_values() {
        assert_eq!(
            ScheduleTaskStatus::from_str(" pending "),
            Some(ScheduleTaskStatus::Pending)
        );
        assert_eq!(
            ScheduleTaskStatus::from_str("COMPLETED"),
            None,
            "大小写不一致必须拒绝，不能静默归一"
        );
        assert_eq!(
            ScheduleTaskStatus::from_str("running"),
            Some(ScheduleTaskStatus::Running)
        );
        assert_eq!(ScheduleTaskStatus::from_str(""), None);
        assert_eq!(ScheduleTaskStatus::from_str("archived"), None);
    }

    #[test]
    fn schedule_task_type_rejects_unknown_instead_of_defaulting() {
        assert_eq!(
            ScheduleTaskType::try_from_str("one_time"),
            Some(ScheduleTaskType::OneTime)
        );
        assert_eq!(
            ScheduleTaskType::try_from_str("event_driven"),
            Some(ScheduleTaskType::EventDriven)
        );
        assert_eq!(ScheduleTaskType::try_from_str("cron"), None);
        // 兼容入口仍保留历史默认，但新写路径一律走 try_from_str。
        assert_eq!(
            ScheduleTaskType::from_str("cron"),
            ScheduleTaskType::Recurring
        );
    }

    #[test]
    fn decision_scenario_type_rejects_unknown_instead_of_defaulting() {
        assert_eq!(
            DecisionScenarioType::try_from_str("strategic"),
            Some(DecisionScenarioType::Strategic)
        );
        assert_eq!(DecisionScenarioType::try_from_str("marketing"), None);
        assert_eq!(
            DecisionScenarioType::from_str("marketing"),
            DecisionScenarioType::Investment
        );
    }

    // ===== 2026-12-31 巡检补充：请求校验口径 =====

    #[test]
    fn alert_condition_parse_request_normalizes_and_rejects() {
        // 缺省/空白归一化为 above（与列 DEFAULT 'above' 一致）
        assert_eq!(
            AlertCondition::parse_request(None).unwrap(),
            AlertCondition::Above
        );
        assert_eq!(
            AlertCondition::parse_request(Some("  ")).unwrap(),
            AlertCondition::Above
        );
        assert_eq!(
            AlertCondition::parse_request(Some(" below ")).unwrap(),
            AlertCondition::Below
        );
        // 未知值必须 400，而不是被静默改写成 above
        for bad in ["gt", "ABOVE", "", "betweenx"] {
            if bad.is_empty() {
                continue;
            }
            let err = AlertCondition::parse_request(Some(bad)).unwrap_err();
            assert!(
                err.to_string().contains(bad),
                "错误文案应回显非法值 {bad}: {err}"
            );
        }
    }

    #[test]
    fn alert_condition_change_is_rejected_without_baseline_column() {
        // change 需要上一期基线值，规则表只有 threshold 单列 —— 必须 400，不能存进去再按
        // 「与阈值偏离 10%」误判。
        let err = AlertCondition::parse_request(Some("change")).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("baseline"), "文案应说明缺 baseline 列: {msg}");
        for allowed in AlertCondition::SUPPORTED_VALUES {
            assert!(msg.contains(allowed), "文案应列出可用条件 {allowed}: {msg}");
        }
    }

    #[test]
    fn alert_channel_type_parse_request_normalizes_and_rejects() {
        assert_eq!(
            AlertChannelType::parse_request(None).unwrap(),
            AlertChannelType::Email
        );
        assert_eq!(
            AlertChannelType::parse_request(Some(" slack ")).unwrap(),
            AlertChannelType::Slack
        );
        // 未知渠道类型必须 400，而不是静默存成 email
        let err = AlertChannelType::parse_request(Some("sms")).unwrap_err();
        assert!(err.to_string().contains("sms"));
        for allowed in AlertChannelType::DB_VALUES {
            assert!(
                err.to_string().contains(allowed),
                "文案应包含可选值 {allowed}"
            );
        }
    }

    #[test]
    fn alert_status_suppressed_is_not_a_transition_target() {
        // DB CHECK ck_finance_v60_alerts_status_standard 未收录 suppressed，
        // 任何写 suppressed 的语句都会在库端报错，状态机不应放行。
        for from in [
            AlertStatus::Active,
            AlertStatus::Acknowledged,
            AlertStatus::Resolved,
        ] {
            let err = from
                .can_transition_to(&AlertStatus::Suppressed)
                .unwrap_err();
            assert!(err.contains("suppressed"), "文案应点名 suppressed: {err}");
        }
        assert!(AlertStatus::Active
            .can_transition_to(&AlertStatus::Resolved)
            .is_ok());
        assert!(AlertStatus::Acknowledged
            .can_transition_to(&AlertStatus::Resolved)
            .is_ok());
        assert!(AlertStatus::Resolved
            .can_transition_to(&AlertStatus::Active)
            .is_err());
    }

    #[test]
    fn generate_alternatives_scores_track_confidence_not_collapse() {
        // 旧实现 `(base*0.9).round() as i32 as f64 / 10.0` 会把 0.5 压成 0.0、0.8 压成 0.1，
        // 方案 A 的分数与 confidence 脱钩。这里锁定 0.9 倍关系。
        let alts = DecisionEngine::generate_alternatives(&make_scenario("investment"), 0.5);
        let arr = alts.as_array().unwrap();
        let a = arr[0]["score"].as_f64().unwrap();
        assert!((a - 0.45).abs() < 1e-9, "方案A 应为 0.9×0.5=0.45，实得 {a}");
        let b = arr[1]["score"].as_f64().unwrap();
        assert!((b - 0.5).abs() < 1e-9);
        let c = arr[2]["score"].as_f64().unwrap();
        assert!(
            (c - 0.575).abs() < 1e-9,
            "方案C 应为 1.15×0.5=0.575，实得 {c}"
        );

        // 高分场景下 A 也必须高于低分场景，单调性不能被取整破坏
        let alts_hi = DecisionEngine::generate_alternatives(&make_scenario("investment"), 0.9);
        let a_hi = alts_hi.as_array().unwrap()[0]["score"].as_f64().unwrap();
        assert!(
            a_hi > a,
            "confidence 上升时方案A 分数必须上升: {a_hi} vs {a}"
        );
    }

    #[test]
    fn check_condition_between_uses_ten_percent_band_of_abs_threshold() {
        // 带宽口径：|current - threshold| <= 10% × |threshold|
        assert!(AlertEngine::check_condition("between", 52.0, 50.0));
        assert!(AlertEngine::check_condition("between", 48.0, 50.0));
        assert!(!AlertEngine::check_condition("between", 60.0, 50.0));
        // 负阈值不能把带宽算成负数（旧实现用 `threshold * 0.1`）
        assert!(AlertEngine::check_condition("between", -48.0, -50.0));
        assert!(!AlertEngine::check_condition("between", -60.0, -50.0));
    }
}

#[cfg(test)]
mod db_values_tests {
    use super::*;

    const ALL_EXEC_STATUSES: [ScheduleExecutionStatus; 5] = [
        ScheduleExecutionStatus::Pending,
        ScheduleExecutionStatus::Running,
        ScheduleExecutionStatus::Completed,
        ScheduleExecutionStatus::Failed,
        ScheduleExecutionStatus::Cancelled,
    ];

    #[test]
    fn db_values_match_as_str_for_every_variant() {
        // 原测试拿 `Pending` 反复断言「DB_VALUES 含它自己」，恒真、不校验任何东西。
        // 这里逐个变体核对 as_str 与 DB_VALUES 的对应关系。
        assert_eq!(
            ALL_EXEC_STATUSES.len(),
            ScheduleExecutionStatus::DB_VALUES.len()
        );
        for status in ALL_EXEC_STATUSES {
            let raw = status.as_str();
            assert!(
                ScheduleExecutionStatus::DB_VALUES.contains(&raw),
                "{raw} 必须在 DB_VALUES 里"
            );
        }
    }

    #[test]
    fn alert_status_db_allowed_covers_writable_values_only() {
        // suppressed 未在 DB CHECK 内，其余三态必须被收录。
        for status in [
            AlertStatus::Active,
            AlertStatus::Acknowledged,
            AlertStatus::Resolved,
        ] {
            assert!(
                AlertStatus::DB_ALLOWED.contains(&status.as_str()),
                "{} 必须被 DB CHECK 收录",
                status.as_str()
            );
        }
        assert!(
            !AlertStatus::DB_ALLOWED.contains(&AlertStatus::Suppressed.as_str()),
            "suppressed 未在 DB CHECK 内，不应出现在 DB_ALLOWED"
        );
    }
}
