#![allow(dead_code)] // Reserved: V59 智能风控升级模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V59.0 Finance 智能风控升级
//!
//! 核心能力：
//! - 实时反欺诈 (Real-time Anti-Fraud): 欺诈信号检测、设备指纹、决策引擎、规则管理
//! - 信用评分 (Credit Scoring): 评分模型、信用画像、因素分析、模型对比
//! - 压力测试 (Stress Testing): 场景建模、压力运行、结果分析、参数对比
//!
//! 路由：
//! - Fraud: POST /finance-v59/fraud/analyze, GET /finance-v59/fraud/decision/{id},
//!   GET /finance-v59/fraud/signals, POST /finance-v59/fraud/device,
//!   GET /finance-v59/fraud/device/{id}, GET /finance-v59/fraud/blocked,
//!   POST /finance-v59/fraud/rule, GET /finance-v59/fraud/rules
//! - Credit: POST /finance-v59/credit/score, GET /finance-v59/credit/profile/{id},
//!   GET /finance-v59/credit/models, POST /finance-v59/credit/model,
//!   PUT /finance-v59/credit/model/{id}, GET /finance-v59/credit/factors,
//!   GET /finance-v59/credit/compare, POST /finance-v59/credit/bulk
//! - Stress: POST /finance-v59/stress/scenario, POST /finance-v59/stress/run,
//!   GET /finance-v59/stress/result/{id}, GET /finance-v59/stress/scenarios,
//!   POST /finance-v59/stress/compare, GET /finance-v59/stress/params,
//!   GET /finance-v59/stress/summary

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use topems_shared_boundary::only_own_schema_query;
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
pub enum FraudSignalType {
    Velocity,
    Geolocation,
    Device,
    Behavior,
    Pattern,
}

impl FraudSignalType {
    fn as_str(&self) -> &'static str {
        match self {
            FraudSignalType::Velocity => "velocity",
            FraudSignalType::Geolocation => "geolocation",
            FraudSignalType::Device => "device",
            FraudSignalType::Behavior => "behavior",
            FraudSignalType::Pattern => "pattern",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "geolocation" => FraudSignalType::Geolocation,
            "device" => FraudSignalType::Device,
            "behavior" => FraudSignalType::Behavior,
            "pattern" => FraudSignalType::Pattern,
            _ => FraudSignalType::Velocity,
        }
    }
}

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
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FraudAction {
    Approve,
    Review,
    Block,
}

impl FraudAction {
    fn as_str(&self) -> &'static str {
        match self {
            FraudAction::Approve => "approve",
            FraudAction::Review => "review",
            FraudAction::Block => "block",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum CreditGrade {
    AAA,
    AA,
    A,
    B,
    C,
    D,
}

impl CreditGrade {
    fn as_str(&self) -> &'static str {
        match self {
            CreditGrade::AAA => "AAA",
            CreditGrade::AA => "AA",
            CreditGrade::A => "A",
            CreditGrade::B => "B",
            CreditGrade::C => "C",
            CreditGrade::D => "D",
        }
    }

    fn from_score(score: i32) -> Self {
        if score >= 750 {
            CreditGrade::AAA
        } else if score >= 700 {
            CreditGrade::AA
        } else if score >= 650 {
            CreditGrade::A
        } else if score >= 550 {
            CreditGrade::B
        } else if score >= 400 {
            CreditGrade::C
        } else {
            CreditGrade::D
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StressScenarioType {
    Market,
    Credit,
    Liquidity,
    Operational,
}

impl StressScenarioType {
    fn as_str(&self) -> &'static str {
        match self {
            StressScenarioType::Market => "market",
            StressScenarioType::Credit => "credit",
            StressScenarioType::Liquidity => "liquidity",
            StressScenarioType::Operational => "operational",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "credit" => StressScenarioType::Credit,
            "liquidity" => StressScenarioType::Liquidity,
            "operational" => StressScenarioType::Operational,
            _ => StressScenarioType::Market,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShockType {
    Parallel,
    Sequential,
    Reverse,
}

impl ShockType {
    fn as_str(&self) -> &'static str {
        match self {
            ShockType::Parallel => "parallel",
            ShockType::Sequential => "sequential",
            ShockType::Reverse => "reverse",
        }
    }
}

// ==================== 入参校验 ====================

/// 批量与对比的规模上限：bulk_score 每条实体一次 DB 往返，不设上限等于允许一次请求打满连接池。
const MAX_BULK_SIZE: usize = 500;
const MAX_COMPARE_SIZE: usize = 20;

fn validate_text(field: &str, value: &str, max_len: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{field} 不能为空"));
    }
    let len = value.chars().count();
    if len > max_len {
        return Err(format!("{field} 超长：{len} 个字符，上限 {max_len}"));
    }
    Ok(())
}

/// `trust_score` / `threshold` / `accuracy` 都是 [0, 1] 的比率，
/// 不校验会让 -5 或 999 直接落库（`list_blocked_devices` 按 `trust_score < 0.5` 取黑名单）。
fn validate_unit(field: &str, value: f64) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(format!("{field} 必须在 [0, 1] 区间内，收到 {value}"));
    }
    Ok(())
}

fn validate_enum_value(field: &str, value: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&value) {
        return Ok(());
    }
    Err(format!("{field} 取值非法：{value}，允许值 {allowed:?}"))
}

/// 解析「JSON 数组字符串 / 逗号分隔」两种前端传参形态。
///
/// 前端 `packages/api-client` 的 `serializeParams` 对数组统一做 `JSON.stringify`，
/// 所以 axios 侧实际发出的是 `model_ids=["a","b"]`；而 `Query<Vec<Uuid>>` 走
/// serde_urlencoded，既解不了这个 JSON，也接不住重复键 —— 原实现下该端点必 400。
fn parse_uuid_list(raw: &str, field: &str, max_len: usize) -> Result<Vec<Uuid>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{field} 不能为空"));
    }
    let items: Vec<String> = if trimmed.starts_with('[') {
        serde_json::from_str::<Vec<String>>(trimmed)
            .map_err(|e| format!("{field} 不是合法的 UUID 数组：{e}"))?
    } else {
        trimmed.split(',').map(|s| s.trim().to_string()).collect()
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let id = Uuid::parse_str(item.trim())
            .map_err(|_| format!("{field} 含非法 UUID：{}", item.trim()))?;
        out.push(id);
    }
    if out.is_empty() {
        return Err(format!("{field} 不能为空"));
    }
    if out.len() > max_len {
        return Err(format!("{field} 最多 {max_len} 项，收到 {} 项", out.len()));
    }
    Ok(out)
}

// ==================== 数据模型 ====================

// --- 反欺诈 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct FraudSignal {
    pub id: Uuid,
    pub signal_type: String,
    pub score: f64,
    pub confidence: f64,
    pub metadata: Option<serde_json::Value>,
    pub detected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct FraudDecision {
    pub id: Uuid,
    pub transaction_id: String,
    pub risk_level: String,
    pub action: String,
    pub reason: String,
    pub signals: Option<serde_json::Value>,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DeviceProfile {
    pub id: Uuid,
    pub device_id: String,
    pub fingerprint: String,
    pub trust_score: f64,
    pub last_seen: DateTime<Utc>,
    pub ip_history: Option<serde_json::Value>,
}

// --- 信用评分 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CreditProfile {
    pub id: Uuid,
    pub entity_id: String,
    pub score: i32,
    pub grade: String,
    pub factors: Option<serde_json::Value>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ScoringModel {
    pub id: Uuid,
    pub name: String,
    pub version: String,
    pub features: Option<serde_json::Value>,
    pub weights: Option<serde_json::Value>,
    pub accuracy: f64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreFactor {
    pub name: String,
    pub weight: f64,
    pub value: f64,
    pub description: String,
}

// --- 压力测试 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StressScenario {
    pub id: Uuid,
    pub name: String,
    pub scenario_type: String,
    pub severity: String,
    pub assumptions: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StressResult {
    pub id: Uuid,
    pub scenario_id: Uuid,
    pub entity_id: String,
    pub impact_value: Decimal,
    pub capital_adequacy: f64,
    pub liquidity_ratio: f64,
    pub pass_fail: bool,
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ScenarioParameter {
    pub name: String,
    pub base_value: f64,
    pub shocked_value: f64,
    pub shock_type: String,
}

// ==================== 数据库初始化 ====================

// ==================== 1. 实时反欺诈 ====================

pub struct AntiFraudEngine;

#[derive(Debug, Deserialize, ToSchema)]
pub struct AnalyzeTransactionRequest {
    pub transaction_id: String,
    pub amount: Option<f64>,
    pub device_id: Option<String>,
    pub location: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateDeviceRequest {
    pub device_id: String,
    pub fingerprint: String,
    pub trust_score: Option<f64>,
    pub ip_history: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddRuleRequest {
    pub name: String,
    pub signal_type: String,
    pub threshold: Option<f64>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct FraudRule {
    pub id: Uuid,
    pub name: String,
    pub signal_type: String,
    pub threshold: f64,
    pub enabled: bool,
}

impl AntiFraudEngine {
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    pub async fn analyze_transaction(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: AnalyzeTransactionRequest,
    ) -> Result<FraudDecision, sqlx::Error> {
        let now = Utc::now();
        let mut signals: Vec<FraudSignal> = Vec::new();
        let mut total_score = 0.0f64;

        if let Some(ref did) = req.device_id {
            let trust = Self::get_device_trust(db, txn, tenant_id, did).await?;
            if trust < 0.5 {
                let signal = Self::create_signal(
                    db,
                    txn,
                    tenant_id,
                    FraudSignalType::Device,
                    0.8,
                    0.9,
                    serde_json::json!({"device_id": did, "trust_score": trust}),
                    now,
                )
                .await?;
                total_score += 0.8;
                signals.push(signal);
            }
        }

        // 原实现是 `if loc.is_empty()`：只有位置为空时才报 0.5 分的异地信号，
        // 反而「真的给了位置」一律放过，判定方向是反的。这里改成
        // 「提供了位置，且与该主体预期位置（metadata.expected_location）不一致」才报；
        // 没有 expected_location 就不报 —— 没有比对依据时不能凭空造信号。
        if let Some(ref loc) = req.location {
            let normalized = loc.trim();
            let expected = req
                .metadata
                .as_ref()
                .and_then(|m| m.get("expected_location"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let mismatch = match expected {
                Some(exp) => !normalized.eq_ignore_ascii_case(exp),
                None => false,
            };
            if mismatch {
                let signal = Self::create_signal(
                    db,
                    txn,
                    tenant_id,
                    FraudSignalType::Geolocation,
                    0.5,
                    0.7,
                    serde_json::json!({"location": normalized, "expected_location": expected}),
                    now,
                )
                .await?;
                total_score += 0.5;
                signals.push(signal);
            }
        }

        let mut scope = db.scope_with(txn).await?;
        // 原实现是 `transaction_id LIKE $2 || '%'`：transaction_id 在业务上唯一，
        // 前缀匹配几乎永远只命中自己（recent_count ≤ 1），velocity 规则等于从未生效；
        // 而且 `%` / `_` 未转义，交易号里带这两个字符就会放大成全表匹配。
        // 频率信号的正确定义是「同一交易号在窗口内被重复决策」（重放 / 重复提交），这里按等值统计。
        let recent_count: i64 = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT COUNT(*) FROM finance.finance_v59_fraud_decisions WHERE tenant_id = $1 AND transaction_id = $2 AND decided_at > NOW() - INTERVAL '10 minutes' AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .bind(&req.transaction_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        if recent_count > 5 {
            let signal = Self::create_signal(
                db,
                txn,
                tenant_id,
                FraudSignalType::Velocity,
                (recent_count as f64 / 10.0).min(1.0),
                0.95,
                serde_json::json!({"recent_count": recent_count}),
                now,
            )
            .await?;
            total_score += (recent_count as f64 / 10.0).min(1.0);
            signals.push(signal);
        }

        total_score = total_score.min(1.0);

        let risk_level = if total_score >= 0.8 {
            RiskLevel::Critical
        } else if total_score >= 0.6 {
            RiskLevel::High
        } else if total_score >= 0.3 {
            RiskLevel::Medium
        } else {
            RiskLevel::Low
        };

        let action = if total_score >= 0.8 {
            FraudAction::Block
        } else if total_score >= 0.5 {
            FraudAction::Review
        } else {
            FraudAction::Approve
        };

        let reason = if signals.is_empty() {
            "交易正常，无异常信号".to_string()
        } else {
            let signal_names: Vec<&str> = signals.iter().map(|s| s.signal_type.as_str()).collect();
            format!("检测到 {} 类异常信号: {:?}", signals.len(), signal_names)
        };

        let signals_json = serde_json::Value::Array(
            signals
                .iter()
                .map(|s| {
                    serde_json::json!({
                        "id": s.id,
                        "signal_type": s.signal_type,
                        "score": s.score,
                        "confidence": s.confidence,
                    })
                })
                .collect(),
        );

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let decision = sqlx::query_as::<_, FraudDecision>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v59_fraud_decisions
                (id, tenant_id, transaction_id, risk_level, action, reason, signals, decided_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING id, transaction_id, risk_level, action, reason, signals, decided_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.transaction_id)
        .bind(risk_level.as_str())
        .bind(action.as_str())
        .bind(&reason)
        .bind(signals_json)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(decision)
    }

    async fn create_signal(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        signal_type: FraudSignalType,
        score: f64,
        confidence: f64,
        metadata: serde_json::Value,
        detected_at: DateTime<Utc>,
    ) -> Result<FraudSignal, sqlx::Error> {
        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let signal = sqlx::query_as::<_, FraudSignal>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v59_fraud_signals
                (id, tenant_id, signal_type, score, confidence, metadata, detected_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, signal_type, score, confidence, metadata, detected_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(signal_type.as_str())
        .bind(score)
        .bind(confidence)
        .bind(metadata)
        .bind(detected_at)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(signal)
    }

    pub async fn get_fraud_decision(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        decision_id: Uuid,
    ) -> Result<FraudDecision, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let decision = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, transaction_id, risk_level, action, reason, signals, decided_at FROM finance.finance_v59_fraud_decisions WHERE ($1::uuid IS NULL OR tenant_id = $1) AND id = $2 AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .bind(decision_id)
        .fetch_one(&mut scope)
        .await;
        scope.commit().await?;
        decision
    }

    pub async fn get_signals(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        signal_type: Option<String>,
    ) -> Result<Vec<FraudSignal>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 原实现写 `AND signal_type = $2` 却只 bind 一次（$1 缺失），带条件时语句非法
        let query = "SELECT id, signal_type, score, confidence, metadata, detected_at FROM finance.finance_v59_fraud_signals WHERE ($1::uuid IS NULL OR tenant_id = $1) AND ($2::text IS NULL OR signal_type = $2) AND deleted_at IS NULL ORDER BY detected_at DESC LIMIT 500";

        let signals = sqlx::query_as::<_, FraudSignal>(query)
            .bind(tenant_id)
            .bind(signal_type.as_deref())
            .fetch_all(&mut scope)
            .await;
        scope.commit().await?;
        signals
    }

    pub async fn update_device_profile(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateDeviceRequest,
    ) -> Result<DeviceProfile, sqlx::Error> {
        let now = Utc::now();
        let id = Uuid::new_v4();
        let trust_score = req.trust_score.unwrap_or(1.0);

        let mut scope = db.scope_with(txn).await?;
        let profile = sqlx::query_as::<_, DeviceProfile>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v59_device_profiles
                (id, tenant_id, device_id, fingerprint, trust_score, last_seen, ip_history)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (tenant_id, device_id) DO UPDATE
            SET fingerprint = EXCLUDED.fingerprint,
                trust_score = EXCLUDED.trust_score,
                last_seen = EXCLUDED.last_seen,
                ip_history = EXCLUDED.ip_history,
                -- 逻辑删除过的设备再次登记视为复评：不复活的话它永远查不到，
                -- 而 ON CONFLICT 又会命中那条已删除的行，等于写进去就是隐身。
                deleted_at = NULL
            RETURNING id, device_id, fingerprint, trust_score, last_seen, ip_history"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.device_id)
        .bind(&req.fingerprint)
        .bind(trust_score)
        .bind(now)
        .bind(&req.ip_history)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(profile)
    }

    pub async fn get_device_trust(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        device_id: &str,
    ) -> Result<f64, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let result: Option<(f64,)> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT trust_score FROM finance.finance_v59_device_profiles WHERE tenant_id = $1 AND device_id = $2 AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .bind(device_id)
        .fetch_optional(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(result.map(|r| r.0).unwrap_or(1.0))
    }

    pub async fn list_blocked_devices(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<DeviceProfile>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let devices = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, device_id, fingerprint, trust_score, last_seen, ip_history FROM finance.finance_v59_device_profiles WHERE ($1::uuid IS NULL OR tenant_id = $1) AND trust_score < 0.5 AND deleted_at IS NULL ORDER BY trust_score ASC LIMIT 500"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        devices
    }

    pub async fn add_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: AddRuleRequest,
    ) -> Result<FraudRule, sqlx::Error> {
        let id = Uuid::new_v4();
        let threshold = req.threshold.unwrap_or(0.5);
        let enabled = req.enabled.unwrap_or(true);

        let mut scope = db.scope_with(txn).await?;
        let rule = sqlx::query_as::<_, FraudRule>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v59_fraud_rules
                (id, tenant_id, name, signal_type, threshold, enabled)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, name, signal_type, threshold, enabled"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&req.signal_type)
        .bind(threshold)
        .bind(enabled)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(rule)
    }

    pub async fn get_rules(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<FraudRule>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let rules = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, signal_type, threshold, enabled FROM finance.finance_v59_fraud_rules WHERE ($1::uuid IS NULL OR tenant_id = $1) AND deleted_at IS NULL ORDER BY signal_type, name LIMIT 500"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rules
    }
}

// ==================== 2. 信用评分 ====================

/// 评分因子的权重集合。`DEFAULT` 与历史线性式的系数一一对应，
/// 传了 `model_id` 且模型带可用 `weights` 时改用模型自己的权重。
#[derive(Debug, Clone, Copy)]
struct FactorWeights {
    payment_history: f64,
    debt_ratio: f64,
    income_stability: f64,
    history_length: f64,
}

impl FactorWeights {
    const DEFAULT: Self = Self {
        payment_history: 0.30,
        debt_ratio: 0.35,
        income_stability: 0.20,
        history_length: 0.15,
    };

    const KEYS: [&'static str; 4] = [
        "payment_history",
        "debt_ratio",
        "income_stability",
        "history_length",
    ];

    /// 从模型的 `weights`（json 对象）读权重；没有任何已知键或权重全为 0 时返回 `None`，
    /// 调用方据此退回默认线性式（保证结果可解释，而不是拿一堆 0 权重算出 300 分）。
    fn from_json(value: Option<&serde_json::Value>) -> Option<Self> {
        let obj = value?.as_object()?;
        if !Self::KEYS.iter().any(|k| obj.contains_key(*k)) {
            return None;
        }
        let pick = |key: &str, fallback: f64| -> f64 {
            obj.get(key)
                .and_then(serde_json::Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(fallback)
        };
        let weights = Self {
            payment_history: pick("payment_history", Self::DEFAULT.payment_history),
            debt_ratio: pick("debt_ratio", Self::DEFAULT.debt_ratio),
            income_stability: pick("income_stability", Self::DEFAULT.income_stability),
            history_length: pick("history_length", Self::DEFAULT.history_length),
        };
        if weights.sum() <= 0.0 {
            return None;
        }
        Some(weights)
    }

    fn sum(&self) -> f64 {
        self.payment_history + self.debt_ratio + self.income_stability + self.history_length
    }

    /// 归一化加权：负债率越低越好，所以取 `1 - debt_ratio`。
    fn weighted_score(
        &self,
        payment_history: f64,
        debt_ratio: f64,
        income: f64,
        history: f64,
    ) -> f64 {
        let sum = self.sum();
        if sum <= 0.0 {
            return 0.0;
        }
        let raw = (payment_history * self.payment_history
            + (1.0 - debt_ratio) * self.debt_ratio
            + income * self.income_stability
            + history * self.history_length)
            / sum;
        raw.clamp(0.0, 1.0)
    }

    fn as_json(
        &self,
        payment_history: f64,
        debt_ratio: f64,
        income: f64,
        history: f64,
    ) -> serde_json::Value {
        serde_json::json!([
            {"name": "payment_history", "weight": round4(self.payment_history), "value": round4(payment_history), "description": "付款历史记录"},
            {"name": "debt_ratio", "weight": round4(self.debt_ratio), "value": round4(debt_ratio), "description": "负债率"},
            {"name": "income_stability", "weight": round4(self.income_stability), "value": round4(income), "description": "收入稳定性"},
            {"name": "history_length", "weight": round4(self.history_length), "value": round4(history), "description": "信用历史长度"},
        ])
    }
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

pub struct CreditScoringEngine;

#[derive(Debug, Deserialize, ToSchema)]
pub struct CalculateScoreRequest {
    pub entity_id: String,
    pub features: Option<serde_json::Value>,
    pub model_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateModelRequest {
    pub name: String,
    pub version: Option<String>,
    pub features: Option<serde_json::Value>,
    pub weights: Option<serde_json::Value>,
    pub accuracy: Option<f64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateModelRequest {
    pub name: Option<String>,
    pub features: Option<serde_json::Value>,
    pub weights: Option<serde_json::Value>,
    pub accuracy: Option<f64>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct CompareModelsRequest {
    /// 模型 ID 列表。前端 `api-client` 的 `serializeParams` 对数组统一做 `JSON.stringify`，
    /// 所以真实请求是 `model_ids=["id1","id2"]`；这里同时兼容逗号分隔。最多 20 项。
    pub model_ids: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BulkScoreRequest {
    pub entity_ids: Vec<String>,
    pub model_id: Option<Uuid>,
}

impl CreditScoringEngine {
    #[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
    pub async fn calculate_score(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CalculateScoreRequest,
    ) -> Result<CreditProfile, sqlx::Error> {
        let now = Utc::now();

        let features = req
            .features
            .clone()
            .unwrap_or_else(|| serde_json::json!({}));

        let payment_history = features
            .get("payment_history")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.8)
            .clamp(0.0, 1.0);
        let debt_ratio = features
            .get("debt_ratio")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.3)
            .clamp(0.0, 1.0);
        let income_stability = features
            .get("income_stability")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.7)
            .clamp(0.0, 1.0);
        let history_length = features
            .get("history_length")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);

        // 原实现把 `model_id` 整个丢掉：传了模型也一样按写死的线性式算分，
        // 批量评分与「换模型看差异」都成了摆设。这里在传了 model_id 时读该模型的
        // weights 参与计算；没传则完全走历史线性式（老调用结果零变化）。
        let model_weights = match req.model_id {
            Some(model_id) => {
                let mut scope = db.scope_with(txn).await?;
                let model: Option<ScoringModel> = sqlx::query_as(only_own_schema_query!(
                    "finance",
                    "SELECT id, name, version, features, weights, accuracy, status FROM finance.finance_v59_scoring_models WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
                ))
                .bind(model_id)
                .bind(tenant_id)
                .fetch_optional(&mut scope)
                .await?;
                scope.commit().await?;
                match model {
                    Some(m) => m.weights,
                    // 指定了模型却查不到（或已删除）：不能静默退回默认模型，
                    // 否则前端「换模型」永远看不出差异，还以为模型生效了。
                    None => return Err(sqlx::Error::RowNotFound),
                }
            }
            None => None,
        };

        let custom_weights = FactorWeights::from_json(model_weights.as_ref());
        let score_f = match custom_weights {
            Some(w) => {
                300.0
                    + w.weighted_score(
                        payment_history,
                        debt_ratio,
                        income_stability,
                        history_length,
                    ) * 550.0
            }
            None => {
                600.0 + payment_history * 100.0 - debt_ratio * 200.0
                    + income_stability * 80.0
                    + history_length * 50.0
            }
        };
        let score = score_f.clamp(300.0, 850.0) as i32;

        let grade = CreditGrade::from_score(score);

        let used_weights = custom_weights.unwrap_or(FactorWeights::DEFAULT);
        let factors = used_weights.as_json(
            payment_history,
            debt_ratio,
            income_stability,
            history_length,
        );

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let profile = sqlx::query_as::<_, CreditProfile>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v59_credit_profiles
                (id, tenant_id, entity_id, score, grade, factors, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (tenant_id, entity_id) DO UPDATE
            SET score = EXCLUDED.score,
                grade = EXCLUDED.grade,
                factors = EXCLUDED.factors,
                updated_at = EXCLUDED.updated_at
            RETURNING id, entity_id, score, grade, factors, updated_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.entity_id)
        .bind(score)
        .bind(grade.as_str())
        .bind(factors)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(profile)
    }

    pub async fn get_credit_profile(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        entity_id: String,
    ) -> Result<CreditProfile, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let profile = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity_id, score, grade, factors, updated_at FROM finance.finance_v59_credit_profiles WHERE tenant_id = $1 AND entity_id = $2 AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .bind(&entity_id)
        .fetch_one(&mut scope)
        .await;
        scope.commit().await?;
        profile
    }

    pub async fn get_scoring_models(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<ScoringModel>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let models = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, version, features, weights, accuracy, status FROM finance.finance_v59_scoring_models WHERE ($1::uuid IS NULL OR tenant_id = $1) AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 100"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        models
    }

    pub async fn create_model(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateModelRequest,
    ) -> Result<ScoringModel, sqlx::Error> {
        let id = Uuid::new_v4();
        let version = req.version.unwrap_or_else(|| "1.0".to_string());
        let accuracy = req.accuracy.unwrap_or(0.5);

        let mut scope = db.scope_with(txn).await?;
        let model = sqlx::query_as::<_, ScoringModel>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v59_scoring_models
                (id, tenant_id, name, version, features, weights, accuracy, status)
            VALUES ($1, $2, $3, $4, $5, $6, $7, 'active')
            RETURNING id, name, version, features, weights, accuracy, status"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&version)
        .bind(&req.features)
        .bind(&req.weights)
        .bind(accuracy)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(model)
    }

    pub async fn update_model(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        model_id: Uuid,
        req: UpdateModelRequest,
    ) -> Result<ScoringModel, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let current: ScoringModel = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, version, features, weights, accuracy, status FROM finance.finance_v59_scoring_models WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(model_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        let name = req.name.unwrap_or(current.name);
        let features = req.features.or(current.features);
        let weights = req.weights.or(current.weights);
        let accuracy = req.accuracy.unwrap_or(current.accuracy);
        let status = req.status.unwrap_or(current.status);

        let model = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v59_scoring_models
            SET name = $1, features = $2, weights = $3, accuracy = $4, status = $5
            WHERE id = $6 AND tenant_id = $7 AND deleted_at IS NULL
            RETURNING id, name, version, features, weights, accuracy, status"#
        ))
        .bind(name)
        .bind(features)
        .bind(weights)
        .bind(accuracy)
        .bind(status)
        .bind(model_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(model)
    }

    pub async fn get_score_factors(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        entity_id: Option<String>,
    ) -> Result<Vec<ScoreFactor>, sqlx::Error> {
        // 原来这里在没传 entity_id 时返回 4 条写死的默认值（0.8 / 0.3 / 0.7 / 0.5），
        // 前端「因子分析」页把这份常量当真实因子展示 —— 等于伪造风控数据。
        // 没指定主体就没有因子可算，返回空集合。
        let Some(eid) = entity_id else {
            return Ok(Vec::new());
        };

        let profile = Self::get_credit_profile(db, txn, tenant_id, eid).await?;
        let Some(factors_json) = profile.factors else {
            return Ok(Vec::new());
        };
        match serde_json::from_value::<Vec<ScoreFactor>>(factors_json) {
            Ok(factors) => Ok(factors),
            Err(e) => {
                // 原实现 `unwrap_or_default()` 把解析失败悄悄变成空列表，排查时看不出是脏数据还是真没因子。
                tracing::warn!(
                    entity_id = %profile.entity_id,
                    error = %e,
                    "信用画像 factors 反序列化失败（历史脏数据），本次返回空因子"
                );
                Ok(Vec::new())
            }
        }
    }

    pub async fn get_model_comparison(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        model_ids: Vec<Uuid>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let mut models = Vec::new();

        for mid in &model_ids {
            // `fetch_optional` + `?`：原实现写成 `if let Ok(Some(m))`，
            // 查询报错（SQL 错、连接断）被悄悄当成「模型不存在」跳过，前端只看到少了几行。
            let model = sqlx::query_as::<_, ScoringModel>(
                only_own_schema_query!("finance", "SELECT id, name, version, features, weights, accuracy, status FROM finance.finance_v59_scoring_models WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL"),
            )
            .bind(mid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await?;

            if let Some(m) = model {
                models.push(serde_json::json!({
                    "id": m.id,
                    "name": m.name,
                    "version": m.version,
                    "accuracy": m.accuracy,
                    "status": m.status,
                    "feature_count": m.features
                        .and_then(|f| {
                            f.as_array().map(|arr| arr.len())
                        }).unwrap_or(0),
                }));
            }
        }
        scope.commit().await?;

        let matched = models.len();
        Ok(serde_json::json!({
            // 原来回的是 `model_ids.len()`（请求数）：传 5 个只有 1 个存在时，
            // 前端仍显示「已对比 5 个模型」。
            "comparison_count": matched,
            "requested_count": model_ids.len(),
            "missing_count": model_ids.len().saturating_sub(matched),
            "models": models,
        }))
    }

    pub async fn bulk_score(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: BulkScoreRequest,
    ) -> Result<Vec<CreditProfile>, sqlx::Error> {
        let mut profiles = Vec::new();

        for entity_id in &req.entity_ids {
            let score_req = CalculateScoreRequest {
                entity_id: entity_id.clone(),
                features: None,
                model_id: req.model_id,
            };

            match Self::calculate_score(db, txn, tenant_id, score_req).await {
                Ok(profile) => profiles.push(profile),
                // 原实现 `Err(_) => continue` 完全无声：500 条里失败 400 条，
                // 前端也只会看到「批量评分完成」+ 100 条结果。至少要留一条可查的 warn。
                Err(e) => {
                    tracing::warn!(
                        entity_id = %entity_id,
                        error = %e,
                        "批量评分跳过该主体"
                    );
                }
            }
        }

        Ok(profiles)
    }
}

// ==================== 3. 压力测试 ====================

pub struct StressTestEngine;

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CreateScenarioRequestRiskV59)]
pub struct CreateScenarioRequest {
    pub name: String,
    pub scenario_type: Option<String>,
    pub severity: Option<String>,
    pub assumptions: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RunStressTestRequest {
    pub scenario_id: Uuid,
    pub entity_id: String,
    pub parameters: Option<Vec<ScenarioParameter>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CompareScenariosRequestRiskV59)]
pub struct CompareScenariosRequest {
    pub scenario_ids: Vec<Uuid>,
}

impl StressTestEngine {
    pub async fn create_scenario(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateScenarioRequest,
    ) -> Result<StressScenario, sqlx::Error> {
        let id = Uuid::new_v4();
        let scenario_type = req
            .scenario_type
            .as_deref()
            .map(StressScenarioType::from_str)
            .unwrap_or(StressScenarioType::Market);
        let severity = req.severity.unwrap_or_else(|| "medium".to_string());
        let now = Utc::now();

        let mut scope = db.scope_with(txn).await?;
        let scenario = sqlx::query_as::<_, StressScenario>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v59_stress_scenarios
                (id, tenant_id, name, scenario_type, severity, assumptions, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, name, scenario_type, severity, assumptions, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(scenario_type.as_str())
        .bind(&severity)
        .bind(&req.assumptions)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(scenario)
    }

    pub async fn run_stress_test(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: RunStressTestRequest,
    ) -> Result<StressResult, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let scenario = sqlx::query_as::<_, StressScenario>(
            only_own_schema_query!("finance", "SELECT id, name, scenario_type, severity, assumptions, created_at FROM finance.finance_v59_stress_scenarios WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(req.scenario_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        let assumptions = scenario
            .assumptions
            .clone()
            .unwrap_or_else(|| serde_json::json!({}));

        let severity_factor = match scenario.severity.as_str() {
            "critical" => 0.3,
            "high" => 0.5,
            "medium" => 0.7,
            "low" => 0.9,
            _ => 0.7,
        };

        let base_impact = assumptions
            .get("base_impact")
            .and_then(|v| v.as_f64())
            .unwrap_or(1000000.0);

        // base_impact 来自请求里的 assumptions（任意 JSON），可能是 1e308 甚至溢出成 inf；
        // 原实现直接乘完塞进 Decimal，溢出后 `from_f64_retain` 返回 None 被 `unwrap_or(ZERO)` 吃掉，
        // 结果是一条「冲击金额 0」的假结果。这里显式拦成有限值。
        let raw_impact = base_impact * (1.0 - severity_factor);
        let impact_value = if raw_impact.is_finite() {
            raw_impact
        } else {
            tracing::warn!(
                scenario_id = %req.scenario_id,
                base_impact,
                "压力测试冲击金额溢出（非有限值），按 0 落库"
            );
            0.0
        };
        let capital_adequacy = (0.15 * severity_factor).clamp(0.0, 0.3);
        let liquidity_ratio = (0.20 * severity_factor).clamp(0.0, 0.4);
        let pass_fail = capital_adequacy >= 0.08 && liquidity_ratio >= 0.10;

        let details = serde_json::json!({
            "scenario_name": scenario.name,
            "scenario_type": scenario.scenario_type,
            "severity_factor": severity_factor,
            "base_impact": base_impact,
            "shocked_impact": impact_value,
            "parameters": req.parameters,
        });

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        // `finance_v59_stress_results.impact_value` 是 double precision，而 `StressResult.impact_value`
        // 是 Decimal（金额全链 Decimal 的约定）。原来一边 `.bind(Decimal)` 写、一边原样读，
        // 两条路径在真实库上都会失败（写：numeric 赋给 float8；读：float8 解成 Decimal）。
        // 这里写侧按 f64 绑、读侧 `::numeric` 转，表结构不动。
        let result = sqlx::query_as::<_, StressResult>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v59_stress_results
                (id, tenant_id, scenario_id, entity_id, impact_value, capital_adequacy, liquidity_ratio, pass_fail, details)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, scenario_id, entity_id, impact_value::numeric AS impact_value, capital_adequacy, liquidity_ratio, pass_fail, details"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(req.scenario_id)
        .bind(&req.entity_id)
        .bind(impact_value)
        .bind(capital_adequacy)
        .bind(liquidity_ratio)
        .bind(pass_fail)
        .bind(details)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn get_test_result(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        result_id: Uuid,
    ) -> Result<StressResult, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, scenario_id, entity_id, impact_value::numeric AS impact_value, capital_adequacy, liquidity_ratio, pass_fail, details FROM finance.finance_v59_stress_results WHERE ($1::uuid IS NULL OR tenant_id = $1) AND id = $2 AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .bind(result_id)
        .fetch_one(&mut scope)
        .await;
        scope.commit().await?;
        result
    }

    pub async fn list_scenarios(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<Vec<StressScenario>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let scenarios = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, scenario_type, severity, assumptions, created_at FROM finance.finance_v59_stress_scenarios WHERE ($1::uuid IS NULL OR tenant_id = $1) AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 200"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        scenarios
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss
    )]
    pub async fn compare_scenarios(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        scenario_ids: Vec<Uuid>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let mut comparison = Vec::new();

        for sid in &scenario_ids {
            let scenario = sqlx::query_as::<_, StressScenario>(
                only_own_schema_query!("finance", "SELECT id, name, scenario_type, severity, assumptions, created_at FROM finance.finance_v59_stress_scenarios WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
            )
            .bind(sid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await;

            if let Ok(Some(s)) = scenario {
                let results: Vec<StressResult> = sqlx::query_as(
                    only_own_schema_query!("finance", "SELECT id, scenario_id, entity_id, impact_value::numeric AS impact_value, capital_adequacy, liquidity_ratio, pass_fail, details FROM finance.finance_v59_stress_results WHERE scenario_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
                )
                .bind(sid)
                .bind(tenant_id)
                .fetch_all(&mut scope)
                .await?;

                let total_impact: Decimal = results.iter().map(|r| r.impact_value).sum();
                let pass_count = results.iter().filter(|r| r.pass_fail).count() as i64;
                let fail_count = results.len() as i64 - pass_count;
                let avg_capital = if !results.is_empty() {
                    results.iter().map(|r| r.capital_adequacy).sum::<f64>() / results.len() as f64
                } else {
                    0.0
                };

                comparison.push(serde_json::json!({
                    "scenario_id": s.id,
                    "name": s.name,
                    "type": s.scenario_type,
                    "severity": s.severity,
                    "total_impact": total_impact,
                    "pass_count": pass_count,
                    "fail_count": fail_count,
                    "avg_capital_adequacy": avg_capital,
                    "result_count": results.len(),
                }));
            }
        }
        scope.commit().await?;

        let matched = comparison.len();
        Ok(serde_json::json!({
            // 原来回 `scenario_ids.len()`：传 10 个只有 3 个存在时，前端显示「已对比 10 个场景」。
            "comparison_count": matched,
            "requested_count": scenario_ids.len(),
            "missing_count": scenario_ids.len().saturating_sub(matched),
            "scenarios": comparison,
        }))
    }

    pub async fn get_scenario_parameters(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        scenario_id: Option<Uuid>,
    ) -> Result<Vec<ScenarioParameter>, sqlx::Error> {
        if let Some(sid) = scenario_id {
            let mut scope = db.scope_with(txn).await?;
            let scenario = sqlx::query_as::<_, StressScenario>(
                only_own_schema_query!("finance", "SELECT id, name, scenario_type, severity, assumptions, created_at FROM finance.finance_v59_stress_scenarios WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL"),
            )
            .bind(sid)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await?;
            scope.commit().await?;

            let assumptions = scenario
                .assumptions
                .unwrap_or_else(|| serde_json::json!({}));

            let base_rate = assumptions
                .get("base_rate")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.05);
            let shocked_rate = assumptions
                .get("shocked_rate")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.15);

            Ok(vec![
                ScenarioParameter {
                    name: "interest_rate".to_string(),
                    base_value: base_rate,
                    shocked_value: shocked_rate,
                    shock_type: ShockType::Parallel.as_str().to_string(),
                },
                ScenarioParameter {
                    name: "credit_spread".to_string(),
                    base_value: assumptions
                        .get("base_spread")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.02),
                    shocked_value: assumptions
                        .get("shocked_spread")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.06),
                    shock_type: ShockType::Parallel.as_str().to_string(),
                },
                ScenarioParameter {
                    name: "liquidity_ratio".to_string(),
                    base_value: assumptions
                        .get("base_liquidity")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.25),
                    shocked_value: assumptions
                        .get("shocked_liquidity")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.12),
                    shock_type: ShockType::Reverse.as_str().to_string(),
                },
            ])
        } else {
            Ok(vec![
                ScenarioParameter {
                    name: "interest_rate".to_string(),
                    base_value: 0.05,
                    shocked_value: 0.15,
                    shock_type: ShockType::Parallel.as_str().to_string(),
                },
                ScenarioParameter {
                    name: "credit_spread".to_string(),
                    base_value: 0.02,
                    shocked_value: 0.06,
                    shock_type: ShockType::Parallel.as_str().to_string(),
                },
                ScenarioParameter {
                    name: "liquidity_ratio".to_string(),
                    base_value: 0.25,
                    shocked_value: 0.12,
                    shock_type: ShockType::Reverse.as_str().to_string(),
                },
            ])
        }
    }

    pub async fn get_test_summary(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 原实现先 `list_scenarios`（最多 200 条）再对每个场景单独查一次 results：
        // 200 个场景就是 201 次往返，而且那条 results SQL 连租户谓词都没有。
        // 这里改成一条 LEFT JOIN 聚合，同时补齐租户与逻辑删除过滤。
        let rows: Vec<(
            Uuid,
            String,
            String,
            String,
            Option<i64>,
            Option<Decimal>,
            Option<i64>,
        )> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT s.id,
                      s.name,
                      s.scenario_type,
                      s.severity,
                      COUNT(r.id) AS tests_run,
                      COALESCE(SUM(r.impact_value), 0)::numeric AS total_impact,
                      COUNT(r.id) FILTER (WHERE r.pass_fail) AS pass_count
               FROM finance.finance_v59_stress_scenarios s
               LEFT JOIN finance.finance_v59_stress_results r
                      ON r.scenario_id = s.id
                     AND r.deleted_at IS NULL
                     AND ($1::uuid IS NULL OR r.tenant_id = $1)
               WHERE ($1::uuid IS NULL OR s.tenant_id = $1)
                 AND s.deleted_at IS NULL
               GROUP BY s.id, s.name, s.scenario_type, s.severity, s.created_at
               ORDER BY s.created_at DESC
               LIMIT 200"#
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut summary_data = Vec::with_capacity(rows.len());
        let mut total_impact = Decimal::ZERO;
        let mut total_tests = 0i64;
        let mut pass_count = 0i64;

        for (id, name, scenario_type, severity, tests_run, scenario_impact, passed) in rows {
            let tests = tests_run.unwrap_or(0);
            let passed = passed.unwrap_or(0);
            let impact = scenario_impact.unwrap_or(Decimal::ZERO);
            total_impact += impact;
            total_tests += tests;
            pass_count += passed;

            summary_data.push(serde_json::json!({
                "scenario_id": id,
                "name": name,
                "type": scenario_type,
                "severity": severity,
                "tests_run": tests,
                "total_impact": impact,
            }));
        }

        Ok(serde_json::json!({
            "total_scenarios": summary_data.len(),
            "total_tests": total_tests,
            "pass_count": pass_count,
            "fail_count": total_tests - pass_count,
            "total_impact": total_impact,
            "scenarios": summary_data,
        }))
    }
}

// ==================== API Handlers ====================

// --- Anti-Fraud Handlers ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = AnalyzeTransactionRequest,
    path = "/api/finance/finance-v59/fraud/analyze",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/fraud/analyze"), (status = 500, description = "服务内部错误")),
)]
pub async fn analyze_transaction_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AnalyzeTransactionRequest>,
) -> ApiResponse<FraudDecision> {
    if let Err(msg) = validate_text("transaction_id", &req.transaction_id, 100) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(amount) = req.amount {
        if !amount.is_finite() || amount < 0.0 {
            return ApiResponse::bad_request("amount 必须是非负有限数");
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AntiFraudEngine::analyze_transaction(&db, txn, tenant_id, req).await {
        Ok(decision) => ApiResponse::success(decision, "分析完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/fraud/decision/{id}",
    tag = "Finance Risk V59",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v59/fraud/decision/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_fraud_decision_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<FraudDecision> {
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
    match AntiFraudEngine::get_fraud_decision(&db, txn, tenant_id, id).await {
        Ok(decision) => ApiResponse::success(decision, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct SignalQueryParams {
    pub signal_type: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/fraud/signals",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/fraud/signals"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_signals_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<SignalQueryParams>,
) -> ApiResponse<Vec<FraudSignal>> {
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
    match AntiFraudEngine::get_signals(&db, txn, tenant_id, params.signal_type).await {
        Ok(signals) => ApiResponse::success(signals, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = CreateDeviceRequest,
    path = "/api/finance/finance-v59/fraud/device",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/fraud/device"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_device_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateDeviceRequest>,
) -> ApiResponse<DeviceProfile> {
    if let Err(msg) = validate_text("device_id", &req.device_id, 255) {
        return ApiResponse::bad_request(&msg);
    }
    if let Err(msg) = validate_text("fingerprint", &req.fingerprint, 255) {
        return ApiResponse::bad_request(&msg);
    }
    // trust_score 决定设备是否进黑名单（`trust_score < 0.5` 即拉黑），
    // 不收敛的话传 -5 就凭空造出一条「永久黑名单设备」。
    if let Some(trust) = req.trust_score {
        if let Err(msg) = validate_unit("trust_score", trust) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AntiFraudEngine::update_device_profile(&db, txn, tenant_id, req).await {
        Ok(profile) => ApiResponse::success(profile, "设备画像创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/fraud/device/{id}",
    tag = "Finance Risk V59",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v59/fraud/device/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_device_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<DeviceProfile> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    // 原实现把 claims 整个弃用（`Extension(_claims)`），SQL 只有 `WHERE id = $1`：
    // 换一个 id 就能读别的租户的设备指纹与 IP 历史，完全靠 RLS 单点兜底。
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let result: Result<DeviceProfile, sqlx::Error> = sqlx::query_as(
        only_own_schema_query!("finance", "SELECT id, device_id, fingerprint, trust_score, last_seen, ip_history FROM finance.finance_v59_device_profiles WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) AND deleted_at IS NULL"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        tracing::error!("get_device_handler 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    match result {
        Ok(profile) => ApiResponse::success(profile, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/fraud/blocked",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/fraud/blocked"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_blocked_devices_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<DeviceProfile>> {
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
    match AntiFraudEngine::list_blocked_devices(&db, txn, tenant_id).await {
        Ok(devices) => ApiResponse::success(devices, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = AddRuleRequest,
    path = "/api/finance/finance-v59/fraud/rule",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/fraud/rule"), (status = 500, description = "服务内部错误")),
)]
pub async fn add_rule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AddRuleRequest>,
) -> ApiResponse<FraudRule> {
    if let Err(msg) = validate_text("name", &req.name, 255) {
        return ApiResponse::bad_request(&msg);
    }
    // signal_type 原来直接落库：任意字符串都能存，之后 `FraudSignalType::from_str`
    // 一律回退成 velocity，规则名不副实且没有任何提示。
    if let Err(msg) = validate_enum_value(
        "signal_type",
        &req.signal_type,
        &["velocity", "geolocation", "device", "behavior", "pattern"],
    ) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(threshold) = req.threshold {
        if let Err(msg) = validate_unit("threshold", threshold) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AntiFraudEngine::add_rule(&db, txn, tenant_id, req).await {
        Ok(rule) => ApiResponse::success(rule, "规则添加成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/fraud/rules",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/fraud/rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_rules_handler(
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
    match AntiFraudEngine::get_rules(&db, txn, tenant_id).await {
        Ok(rules) => ApiResponse::success(rules, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Credit Scoring Handlers ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = CalculateScoreRequest,
    path = "/api/finance/finance-v59/credit/score",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/credit/score"), (status = 500, description = "服务内部错误")),
)]
pub async fn calculate_score_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CalculateScoreRequest>,
) -> ApiResponse<CreditProfile> {
    if let Err(msg) = validate_text("entity_id", &req.entity_id, 100) {
        return ApiResponse::bad_request(&msg);
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CreditScoringEngine::calculate_score(&db, txn, tenant_id, req).await {
        Ok(profile) => ApiResponse::success(profile, "评分完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/credit/profile/{id}",
    tag = "Finance Risk V59",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v59/credit/profile/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_credit_profile_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<CreditProfile> {
    // 路径参数是 entity_id（不是画像主键），空串会原样带到 SQL 里查出别人的画像。
    if let Err(msg) = validate_text("entity_id", &id, 100) {
        return ApiResponse::bad_request(&msg);
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CreditScoringEngine::get_credit_profile(&db, txn, tenant_id, id).await {
        Ok(profile) => ApiResponse::success(profile, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/credit/models",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/credit/models"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_scoring_models_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<ScoringModel>> {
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
    match CreditScoringEngine::get_scoring_models(&db, txn, tenant_id).await {
        Ok(models) => ApiResponse::success(models, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = CreateModelRequest,
    path = "/api/finance/finance-v59/credit/model",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/credit/model"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_model_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateModelRequest>,
) -> ApiResponse<ScoringModel> {
    if let Err(msg) = validate_text("name", &req.name, 255) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(v) = req.version.as_deref() {
        if let Err(msg) = validate_text("version", v, 50) {
            return ApiResponse::bad_request(&msg);
        }
    }
    // accuracy 是模型准确率，默认 0.5；不校验时前端一个笔误就是 99.0。
    if let Some(acc) = req.accuracy {
        if let Err(msg) = validate_unit("accuracy", acc) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CreditScoringEngine::create_model(&db, txn, tenant_id, req).await {
        Ok(model) => ApiResponse::success(model, "模型创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = UpdateModelRequest,
    path = "/api/finance/finance-v59/credit/model/{id}",
    tag = "Finance Risk V59",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v59/credit/model/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_model_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateModelRequest>,
) -> ApiResponse<ScoringModel> {
    if let Some(v) = req.name.as_deref() {
        if let Err(msg) = validate_text("name", v, 255) {
            return ApiResponse::bad_request(&msg);
        }
    }
    if let Some(acc) = req.accuracy {
        if let Err(msg) = validate_unit("accuracy", acc) {
            return ApiResponse::bad_request(&msg);
        }
    }
    if let Some(status) = req.status.as_deref() {
        if let Err(msg) = validate_enum_value("status", status, &["active", "inactive", "archived"])
        {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CreditScoringEngine::update_model(&db, txn, tenant_id, id, req).await {
        Ok(model) => ApiResponse::success(model, "模型更新成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct FactorQueryParams {
    pub entity_id: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/credit/factors",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/credit/factors"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_score_factors_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<FactorQueryParams>,
) -> ApiResponse<Vec<ScoreFactor>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CreditScoringEngine::get_score_factors(&db, txn, tenant_id, params.entity_id).await {
        Ok(factors) => ApiResponse::success(factors, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/credit/compare",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/credit/compare"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_model_comparison_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<CompareModelsRequest>,
) -> ApiResponse<serde_json::Value> {
    // 原来直接把 `Vec<Uuid>` 交给 serde_urlencoded：前端发的是 JSON 串，
    // 重复键又不被 serde_urlencoded 支持，这个端点从上线起就没成功过。
    let model_ids = match parse_uuid_list(
        params.model_ids.as_deref().unwrap_or(""),
        "model_ids",
        MAX_COMPARE_SIZE,
    ) {
        Ok(ids) => ids,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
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
    match CreditScoringEngine::get_model_comparison(&db, txn, tenant_id, model_ids).await {
        Ok(result) => ApiResponse::success(result, "对比完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = BulkScoreRequest,
    path = "/api/finance/finance-v59/credit/bulk",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/credit/bulk"), (status = 500, description = "服务内部错误")),
)]
pub async fn bulk_score_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<BulkScoreRequest>,
) -> ApiResponse<Vec<CreditProfile>> {
    if req.entity_ids.is_empty() {
        return ApiResponse::bad_request("entity_ids 不能为空");
    }
    // 不设上限等于允许一次请求把连接池打满（每条实体一次 DB 往返）。
    if req.entity_ids.len() > MAX_BULK_SIZE {
        return ApiResponse::bad_request(&format!(
            "entity_ids 最多 {MAX_BULK_SIZE} 项，收到 {} 项",
            req.entity_ids.len()
        ));
    }
    for eid in &req.entity_ids {
        if let Err(msg) = validate_text("entity_ids[]", eid, 100) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CreditScoringEngine::bulk_score(&db, txn, tenant_id, req).await {
        Ok(profiles) => ApiResponse::success(profiles, "批量评分完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Stress Testing Handlers ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = CreateScenarioRequest,
    path = "/api/finance/finance-v59/stress/scenario",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/stress/scenario"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_scenario_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateScenarioRequest>,
) -> ApiResponse<StressScenario> {
    if let Err(msg) = validate_text("name", &req.name, 255) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(v) = req.scenario_type.as_deref() {
        if let Err(msg) = validate_enum_value(
            "scenario_type",
            v,
            &["market", "credit", "liquidity", "operational"],
        ) {
            return ApiResponse::bad_request(&msg);
        }
    }
    // severity 原来只做 `unwrap_or("medium")`：任意字符串入库后
    // `run_stress_test` 的 match 走 `_ => 0.7`，写 "hight" 会静默按 medium 跑。
    if let Some(v) = req.severity.as_deref() {
        if let Err(msg) = validate_enum_value("severity", v, &["low", "medium", "high", "critical"])
        {
            return ApiResponse::bad_request(&msg);
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match StressTestEngine::create_scenario(&db, txn, tenant_id, req).await {
        Ok(scenario) => ApiResponse::success(scenario, "场景创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = RunStressTestRequest,
    path = "/api/finance/finance-v59/stress/run",
    tag = "Finance Risk V59",
    responses((status = 200, description = "post /api/finance/finance-v59/stress/run"), (status = 500, description = "服务内部错误")),
)]
pub async fn run_stress_test_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RunStressTestRequest>,
) -> ApiResponse<StressResult> {
    if let Err(msg) = validate_text("entity_id", &req.entity_id, 100) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(params) = req.parameters.as_ref() {
        if params.len() > 200 {
            return ApiResponse::bad_request("parameters 最多 200 项");
        }
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match StressTestEngine::run_stress_test(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "压力测试完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/stress/result/{id}",
    tag = "Finance Risk V59",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v59/stress/result/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_test_result_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<StressResult> {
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
    match StressTestEngine::get_test_result(&db, txn, tenant_id, id).await {
        Ok(result) => ApiResponse::success(result, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/stress/scenarios",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/stress/scenarios"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_scenarios_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<StressScenario>> {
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
    match StressTestEngine::list_scenarios(&db, txn, tenant_id).await {
        Ok(scenarios) => ApiResponse::success(scenarios, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    request_body = CompareScenariosRequest,
    path = "/api/finance/finance-v59/stress/compare",
    responses(
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    tag = "Finance Risk V59",
    operation_id = "compare_scenarios_handler",
)]

pub async fn compare_scenarios_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CompareScenariosRequest>,
) -> ApiResponse<serde_json::Value> {
    if req.scenario_ids.is_empty() {
        return ApiResponse::bad_request("scenario_ids 不能为空");
    }
    // 每个场景两次查询，不设上限就是可放大的 N+1。
    if req.scenario_ids.len() > MAX_COMPARE_SIZE {
        return ApiResponse::bad_request(&format!(
            "scenario_ids 最多 {MAX_COMPARE_SIZE} 项，收到 {} 项",
            req.scenario_ids.len()
        ));
    }
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match StressTestEngine::compare_scenarios(&db, txn, tenant_id, req.scenario_ids).await {
        Ok(result) => ApiResponse::success(result, "对比完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct GetParamsQueryParams {
    pub scenario_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/stress/params",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/stress/params"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_scenario_parameters_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<GetParamsQueryParams>,
) -> ApiResponse<Vec<ScenarioParameter>> {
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
    match StressTestEngine::get_scenario_parameters(&db, txn, tenant_id, params.scenario_id).await {
        Ok(params) => ApiResponse::success(params, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/stress/summary",
    tag = "Finance Risk V59",
    responses((status = 200, description = "get /api/finance/finance-v59/stress/summary"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_test_summary_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<serde_json::Value> {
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
    match StressTestEngine::get_test_summary(&db, txn, tenant_id).await {
        Ok(summary) => ApiResponse::success(summary, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    // B390：此前整个 Router 只挂 `finance:risk:read`，写端点（跑反欺诈分析、登记设备黑名单、
    // 增改风控规则、建/改信用模型、批量评分、建情景/跑压力测试/情景对比）全被读码覆盖——
    // 只读角色可以直接改风控配置、跑压测。按 B363/B375 口径读写分层：读=`finance:risk:read`，
    // 写=`finance:risk:write`（新细码，随 20261129250000 迁移 seed）。
    let read_routes = Router::new()
        .route(
            "/finance-v59/fraud/decision/{id}",
            axum::routing::get(get_fraud_decision_handler),
        )
        .route(
            "/finance-v59/fraud/signals",
            axum::routing::get(get_signals_handler),
        )
        .route(
            "/finance-v59/fraud/device/{id}",
            axum::routing::get(get_device_handler),
        )
        .route(
            "/finance-v59/fraud/blocked",
            axum::routing::get(list_blocked_devices_handler),
        )
        .route(
            "/finance-v59/fraud/rules",
            axum::routing::get(get_rules_handler),
        )
        .route(
            "/finance-v59/credit/profile/{id}",
            axum::routing::get(get_credit_profile_handler),
        )
        .route(
            "/finance-v59/credit/models",
            axum::routing::get(get_scoring_models_handler),
        )
        .route(
            "/finance-v59/credit/factors",
            axum::routing::get(get_score_factors_handler),
        )
        .route(
            "/finance-v59/credit/compare",
            axum::routing::get(get_model_comparison_handler),
        )
        .route(
            "/finance-v59/stress/result/{id}",
            axum::routing::get(get_test_result_handler),
        )
        .route(
            "/finance-v59/stress/scenarios",
            axum::routing::get(list_scenarios_handler),
        )
        .route(
            "/finance-v59/stress/params",
            axum::routing::get(get_scenario_parameters_handler),
        )
        .route(
            "/finance-v59/stress/summary",
            axum::routing::get(get_test_summary_handler),
        )
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:risk:read"),
        ));

    let write_routes = Router::new()
        .route(
            "/finance-v59/fraud/analyze",
            axum::routing::post(analyze_transaction_handler),
        )
        .route(
            "/finance-v59/fraud/device",
            axum::routing::post(create_device_handler),
        )
        .route(
            "/finance-v59/fraud/rule",
            axum::routing::post(add_rule_handler),
        )
        .route(
            "/finance-v59/credit/score",
            axum::routing::post(calculate_score_handler),
        )
        .route(
            "/finance-v59/credit/model",
            axum::routing::post(create_model_handler),
        )
        .route(
            "/finance-v59/credit/model/{id}",
            axum::routing::put(update_model_handler),
        )
        .route(
            "/finance-v59/credit/bulk",
            axum::routing::post(bulk_score_handler),
        )
        .route(
            "/finance-v59/stress/scenario",
            axum::routing::post(create_scenario_handler),
        )
        .route(
            "/finance-v59/stress/run",
            axum::routing::post(run_stress_test_handler),
        )
        .route(
            "/finance-v59/stress/compare",
            axum::routing::post(compare_scenarios_handler),
        )
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:risk:write"),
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

    fn d(v: f64) -> Decimal {
        // 经十进制文本解析，避免 f64 尾差（如 0.20 带入 200.0000000000000111）。
        v.to_string().parse::<Decimal>().unwrap_or(Decimal::ZERO)
    }

    #[test]
    fn enum_fraud_signal_type() {
        roundtrip(&FraudSignalType::Velocity);
        roundtrip(&FraudSignalType::Geolocation);
        roundtrip(&FraudSignalType::Device);
        roundtrip(&FraudSignalType::Behavior);
        roundtrip(&FraudSignalType::Pattern);
    }

    #[test]
    fn enum_risk_level() {
        roundtrip(&RiskLevel::Low);
        roundtrip(&RiskLevel::Medium);
        roundtrip(&RiskLevel::High);
        roundtrip(&RiskLevel::Critical);
    }

    #[test]
    fn enum_fraud_action() {
        roundtrip(&FraudAction::Approve);
        roundtrip(&FraudAction::Review);
        roundtrip(&FraudAction::Block);
    }

    #[test]
    fn enum_credit_grade() {
        roundtrip(&CreditGrade::AAA);
        roundtrip(&CreditGrade::AA);
        roundtrip(&CreditGrade::A);
        roundtrip(&CreditGrade::B);
        roundtrip(&CreditGrade::C);
        roundtrip(&CreditGrade::D);
    }

    #[test]
    fn enum_stress_scenario_type() {
        roundtrip(&StressScenarioType::Market);
        roundtrip(&StressScenarioType::Credit);
        roundtrip(&StressScenarioType::Liquidity);
        roundtrip(&StressScenarioType::Operational);
    }

    #[test]
    fn enum_shock_type() {
        roundtrip(&ShockType::Parallel);
        roundtrip(&ShockType::Sequential);
        roundtrip(&ShockType::Reverse);
    }

    #[test]
    fn struct_fraud_signal() {
        let v = FraudSignal {
            id: Uuid::new_v4(),
            signal_type: "velocity".into(),
            score: 0.85,
            confidence: 0.9,
            metadata: Some(serde_json::json!({"count":10})),
            detected_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_fraud_decision() {
        let v = FraudDecision {
            id: Uuid::new_v4(),
            transaction_id: "TX-001".into(),
            risk_level: "high".into(),
            action: "review".into(),
            reason: "多信号触发".into(),
            signals: Some(serde_json::json!(["velocity", "device"])),
            decided_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_device_profile() {
        let v = DeviceProfile {
            id: Uuid::new_v4(),
            device_id: "DEV-001".into(),
            fingerprint: "fp-abc123".into(),
            trust_score: 0.7,
            last_seen: Utc::now(),
            ip_history: Some(serde_json::json!(["1.2.3.4"])),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_credit_profile() {
        let v = CreditProfile {
            id: Uuid::new_v4(),
            entity_id: "Entity-A".into(),
            score: 720,
            grade: "AA".into(),
            factors: Some(serde_json::json!({"payment":0.9})),
            updated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_scoring_model() {
        let v = ScoringModel {
            id: Uuid::new_v4(),
            name: "基础评分模型".into(),
            version: "v1.0".into(),
            features: Some(serde_json::json!(["income", "debt"])),
            weights: Some(serde_json::json!({"income":0.3})),
            accuracy: 0.88,
            status: "active".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_score_factor() {
        let v = ScoreFactor {
            name: "payment_history".into(),
            weight: 0.35,
            value: 0.95,
            description: "还款记录".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_stress_scenario() {
        let v = StressScenario {
            id: Uuid::new_v4(),
            name: "利率冲击".into(),
            scenario_type: "market".into(),
            severity: "high".into(),
            assumptions: Some(serde_json::json!({"rate_shock":0.03})),
            created_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_stress_result() {
        let v = StressResult {
            id: Uuid::new_v4(),
            scenario_id: Uuid::new_v4(),
            entity_id: "Bank-A".into(),
            impact_value: d(-5000000.0),
            capital_adequacy: 0.08,
            liquidity_ratio: 1.2,
            pass_fail: true,
            details: Some(serde_json::json!({"note":"ok"})),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_scenario_parameter() {
        let v = ScenarioParameter {
            name: "interest_rate".into(),
            base_value: 0.03,
            shocked_value: 0.06,
            shock_type: "parallel".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_fraud_rule() {
        let v = FraudRule {
            id: Uuid::new_v4(),
            name: "异地登录".into(),
            signal_type: "geolocation".into(),
            threshold: 0.8,
            enabled: true,
        };
        roundtrip(&v);
    }

    // ===== as_str / from_str / from_score pure function tests =====

    #[test]
    fn fraud_signal_type_as_str_all_variants() {
        assert_eq!(FraudSignalType::Velocity.as_str(), "velocity");
        assert_eq!(FraudSignalType::Geolocation.as_str(), "geolocation");
        assert_eq!(FraudSignalType::Device.as_str(), "device");
        assert_eq!(FraudSignalType::Behavior.as_str(), "behavior");
        assert_eq!(FraudSignalType::Pattern.as_str(), "pattern");
    }

    #[test]
    fn fraud_signal_type_from_str_all_variants() {
        assert_eq!(
            FraudSignalType::from_str("velocity"),
            FraudSignalType::Velocity
        );
        assert_eq!(
            FraudSignalType::from_str("geolocation"),
            FraudSignalType::Geolocation
        );
        assert_eq!(FraudSignalType::from_str("device"), FraudSignalType::Device);
        assert_eq!(
            FraudSignalType::from_str("behavior"),
            FraudSignalType::Behavior
        );
        assert_eq!(
            FraudSignalType::from_str("pattern"),
            FraudSignalType::Pattern
        );
    }

    #[test]
    fn fraud_signal_type_from_str_unknown_defaults_to_velocity() {
        assert_eq!(
            FraudSignalType::from_str("unknown"),
            FraudSignalType::Velocity
        );
        assert_eq!(FraudSignalType::from_str(""), FraudSignalType::Velocity);
    }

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
    fn fraud_action_as_str_all_variants() {
        assert_eq!(FraudAction::Approve.as_str(), "approve");
        assert_eq!(FraudAction::Review.as_str(), "review");
        assert_eq!(FraudAction::Block.as_str(), "block");
    }

    #[test]
    fn credit_grade_as_str_all_variants() {
        assert_eq!(CreditGrade::AAA.as_str(), "AAA");
        assert_eq!(CreditGrade::AA.as_str(), "AA");
        assert_eq!(CreditGrade::A.as_str(), "A");
        assert_eq!(CreditGrade::B.as_str(), "B");
        assert_eq!(CreditGrade::C.as_str(), "C");
        assert_eq!(CreditGrade::D.as_str(), "D");
    }

    #[test]
    fn credit_grade_from_score_aaa_boundary() {
        assert_eq!(CreditGrade::from_score(750), CreditGrade::AAA);
        assert_eq!(CreditGrade::from_score(850), CreditGrade::AAA);
        assert_eq!(CreditGrade::from_score(999), CreditGrade::AAA);
    }

    #[test]
    fn credit_grade_from_score_aa_boundary() {
        assert_eq!(CreditGrade::from_score(749), CreditGrade::AA);
        assert_eq!(CreditGrade::from_score(700), CreditGrade::AA);
        assert_eq!(CreditGrade::from_score(730), CreditGrade::AA);
    }

    #[test]
    fn credit_grade_from_score_a_boundary() {
        assert_eq!(CreditGrade::from_score(699), CreditGrade::A);
        assert_eq!(CreditGrade::from_score(650), CreditGrade::A);
        assert_eq!(CreditGrade::from_score(670), CreditGrade::A);
    }

    #[test]
    fn credit_grade_from_score_b_boundary() {
        assert_eq!(CreditGrade::from_score(649), CreditGrade::B);
        assert_eq!(CreditGrade::from_score(550), CreditGrade::B);
        assert_eq!(CreditGrade::from_score(600), CreditGrade::B);
    }

    #[test]
    fn credit_grade_from_score_c_boundary() {
        assert_eq!(CreditGrade::from_score(549), CreditGrade::C);
        assert_eq!(CreditGrade::from_score(400), CreditGrade::C);
        assert_eq!(CreditGrade::from_score(450), CreditGrade::C);
    }

    #[test]
    fn credit_grade_from_score_d_boundary() {
        assert_eq!(CreditGrade::from_score(399), CreditGrade::D);
        assert_eq!(CreditGrade::from_score(0), CreditGrade::D);
        assert_eq!(CreditGrade::from_score(-100), CreditGrade::D);
    }

    #[test]
    fn stress_scenario_type_as_str_all_variants() {
        assert_eq!(StressScenarioType::Market.as_str(), "market");
        assert_eq!(StressScenarioType::Credit.as_str(), "credit");
        assert_eq!(StressScenarioType::Liquidity.as_str(), "liquidity");
        assert_eq!(StressScenarioType::Operational.as_str(), "operational");
    }

    #[test]
    fn stress_scenario_type_from_str_all_variants() {
        assert_eq!(
            StressScenarioType::from_str("market"),
            StressScenarioType::Market
        );
        assert_eq!(
            StressScenarioType::from_str("credit"),
            StressScenarioType::Credit
        );
        assert_eq!(
            StressScenarioType::from_str("liquidity"),
            StressScenarioType::Liquidity
        );
        assert_eq!(
            StressScenarioType::from_str("operational"),
            StressScenarioType::Operational
        );
    }

    #[test]
    fn stress_scenario_type_from_str_unknown_defaults_to_market() {
        assert_eq!(
            StressScenarioType::from_str("unknown"),
            StressScenarioType::Market
        );
        assert_eq!(StressScenarioType::from_str(""), StressScenarioType::Market);
    }

    #[test]
    fn shock_type_as_str_all_variants() {
        assert_eq!(ShockType::Parallel.as_str(), "parallel");
        assert_eq!(ShockType::Sequential.as_str(), "sequential");
        assert_eq!(ShockType::Reverse.as_str(), "reverse");
    }

    // ===== 入参校验 =====

    #[test]
    fn validate_text_rejects_empty_and_overlong() {
        assert!(validate_text("f", "abc", 3).is_ok());
        assert!(validate_text("f", "   ", 3).is_err());
        assert!(validate_text("f", "", 3).is_err());
        // 按字符数而不是字节数计长：4 个汉字 = 4 个字符，不是 12
        assert!(validate_text("f", "中文名称", 4).is_ok());
        assert!(validate_text("f", "中文名称x", 4).is_err());
    }

    #[test]
    fn validate_unit_bounds() {
        assert!(validate_unit("u", 0.0).is_ok());
        assert!(validate_unit("u", 1.0).is_ok());
        assert!(validate_unit("u", 0.5).is_ok());
        assert!(validate_unit("u", -0.0001).is_err());
        assert!(validate_unit("u", 1.0001).is_err());
        assert!(validate_unit("u", f64::NAN).is_err());
        assert!(validate_unit("u", f64::INFINITY).is_err());
    }

    #[test]
    fn validate_enum_value_rejects_unknown() {
        let allowed = ["low", "medium"];
        assert!(validate_enum_value("severity", "low", &allowed).is_ok());
        // 大小写与拼写错误都必须被拒：否则会静默落到 `_ => 0.7` 的默认档
        assert!(validate_enum_value("severity", "LOW", &allowed).is_err());
        assert!(validate_enum_value("severity", "hight", &allowed).is_err());
        assert!(validate_enum_value("severity", "", &allowed).is_err());
    }

    #[test]
    fn parse_uuid_list_accepts_json_array() {
        // 前端 api-client 对数组做 JSON.stringify，真实请求长这样
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let raw = format!("[\"{a}\",\"{b}\"]");
        let parsed = parse_uuid_list(&raw, "model_ids", 20).expect("JSON 数组形态必须能解析");
        assert_eq!(parsed, vec![a, b]);
    }

    #[test]
    fn parse_uuid_list_accepts_comma_separated() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let raw = format!("{a}, {b}");
        let parsed = parse_uuid_list(&raw, "model_ids", 20).expect("逗号分隔形态必须能解析");
        assert_eq!(parsed, vec![a, b]);
    }

    #[test]
    fn parse_uuid_list_rejects_bad_input() {
        assert!(parse_uuid_list("", "ids", 20).is_err());
        assert!(parse_uuid_list("   ", "ids", 20).is_err());
        assert!(parse_uuid_list("not-a-uuid", "ids", 20).is_err());
        assert!(parse_uuid_list("[\"not-a-uuid\"]", "ids", 20).is_err());
        assert!(parse_uuid_list("[\"unclosed", "ids", 20).is_err());
        assert!(parse_uuid_list("[]", "ids", 20).is_err());
    }

    #[test]
    fn parse_uuid_list_enforces_max_len() {
        let ids: Vec<String> = (0..3).map(|_| format!("\"{}\"", Uuid::new_v4())).collect();
        let raw = format!("[{}]", ids.join(","));
        assert!(parse_uuid_list(&raw, "ids", 3).is_ok());
        assert!(parse_uuid_list(&raw, "ids", 2).is_err());
    }

    // ===== 评分权重 =====

    #[test]
    fn factor_weights_from_json_requires_known_key() {
        assert!(FactorWeights::from_json(None).is_none());
        assert!(FactorWeights::from_json(Some(&serde_json::json!([]))).is_none());
        // 有对象但一个已知因子都没有：不能当成「全 0 权重」
        assert!(FactorWeights::from_json(Some(&serde_json::json!({"foo": 0.5}))).is_none());
    }

    #[test]
    fn factor_weights_from_json_fills_missing_with_defaults() {
        let w = FactorWeights::from_json(Some(&serde_json::json!({"payment_history": 0.6})))
            .expect("含已知键即应生效");
        assert!((w.payment_history - 0.6).abs() < 1e-9);
        assert!((w.debt_ratio - FactorWeights::DEFAULT.debt_ratio).abs() < 1e-9);
        assert!((w.income_stability - FactorWeights::DEFAULT.income_stability).abs() < 1e-9);
        assert!((w.history_length - FactorWeights::DEFAULT.history_length).abs() < 1e-9);
    }

    #[test]
    fn factor_weights_from_json_rejects_all_zero_and_negatives() {
        assert!(FactorWeights::from_json(Some(&serde_json::json!({
            "payment_history": 0.0,
            "debt_ratio": 0.0,
            "income_stability": 0.0,
            "history_length": 0.0
        })))
        .is_none());
        // 负权重按非法值丢弃，回落到默认值，不能放大成负分
        let w = FactorWeights::from_json(Some(
            &serde_json::json!({"payment_history": -3.0, "debt_ratio": 0.5}),
        ))
        .expect("仍有正权重即可生效");
        assert!((w.payment_history - FactorWeights::DEFAULT.payment_history).abs() < 1e-9);
        assert!((w.debt_ratio - 0.5).abs() < 1e-9);
    }

    #[test]
    fn factor_weights_weighted_score_inverts_debt_ratio() {
        let w = FactorWeights::DEFAULT;
        // 负债率越低，归一加权分越高
        let low_debt = w.weighted_score(0.8, 0.1, 0.7, 0.5);
        let high_debt = w.weighted_score(0.8, 0.9, 0.7, 0.5);
        assert!(low_debt > high_debt);
        assert!((0.0..=1.0).contains(&low_debt));
        assert!((0.0..=1.0).contains(&high_debt));
        // 全 0 权重不应算出 NaN
        let zero = FactorWeights {
            payment_history: 0.0,
            debt_ratio: 0.0,
            income_stability: 0.0,
            history_length: 0.0,
        };
        assert!((zero.weighted_score(0.8, 0.3, 0.7, 0.5) - 0.0).abs() < 1e-9);
    }
}
