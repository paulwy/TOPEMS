#![allow(dead_code)] // Reserved: V58 智能司库模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V58.0 Finance 智能司库
//!
//! 核心能力：
//! - 现金池管理 (Cash Pool Management): 资金池创建/分配/调拨/归集、余额查询、历史追踪
//! - 资金预测 (Cash Flow Forecasting): 多场景现金流预测、假设更新、场景对比、汇总分析
//! - 流动性优化 (Liquidity Optimization): 流动性快照、优化建议、投资/借贷/调拨/对冲操作、目标管理
//!
//! 路由：
//! - Cash Pool: POST /finance-v58/pool, GET /finance-v58/pools, GET /finance-v58/pool/{id},
//!   POST /finance-v58/pool/allocate, POST /finance-v58/pool/transfer,
//!   GET /finance-v58/pool/{id}/balance, GET /finance-v58/pool/{id}/history,
//!   POST /finance-v58/pool/consolidate
//! - Forecasting: POST /finance-v58/forecast/scenario, POST /finance-v58/forecast/run,
//!   GET /finance-v58/forecast/{id}, GET /finance-v58/forecast/scenarios,
//!   POST /finance-v58/forecast/compare, GET /finance-v58/forecast/summary,
//!   PUT /finance-v58/forecast/{id}/assumptions
//! - Liquidity: GET /finance-v58/liquidity/snapshot, POST /finance-v58/liquidity/optimize,
//!   GET /finance-v58/liquidity/recommendations, POST /finance-v58/liquidity/action,
//!   GET /finance-v58/liquidity/targets, PUT /finance-v58/liquidity/target/{id},
//!   GET /finance-v58/liquidity/history

use axum::{
    extract::{Extension, Json, Path, State},
    Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::prelude::ToPrimitive;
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

/// 写入侧拒绝标记：非法枚举值、余额不足、资金操作未实现。
/// handler 用 `map_treasury_error` 把这些 `Protocol` 映射成 4xx/503，
/// 其余错误维持既有映射。
pub const INVALID_ENUM_MARKER: &str = "INVALID_ENUM";
pub const NO_ACTUAL_BALANCE_MARKER: &str = "NO_ACTUAL_BALANCE";
pub const INSUFFICIENT_BALANCE_MARKER: &str = "INSUFFICIENT_BALANCE";
pub const POOL_NOT_FOUND_MARKER: &str = "POOL_NOT_FOUND";
pub const ACTION_NOT_IMPLEMENTED_MARKER: &str = "ACTION_NOT_IMPLEMENTED";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PoolType {
    Physical,
    Virtual,
    Notional,
}

impl PoolType {
    fn as_str(&self) -> &'static str {
        match self {
            PoolType::Physical => "physical",
            PoolType::Virtual => "virtual",
            PoolType::Notional => "notional",
        }
    }

    fn from_str(s: &str) -> Self {
        Self::from_str_opt(s).unwrap_or(PoolType::Physical)
    }

    /// 严格解析：未知值返回 None。
    /// 写入路径用这个版本 —— `from_str` 的静默回退会把 `pool_type="fancy"`
    /// 悄悄存成 physical，库里的枚举值就不再是用户提交的值。
    fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim() {
            "physical" => Some(PoolType::Physical),
            "virtual" => Some(PoolType::Virtual),
            "notional" => Some(PoolType::Notional),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TransferStatus {
    Pending,
    Completed,
    Failed,
}

impl TransferStatus {
    /// `finance.finance_v58_transfers.status` 允许集合
    pub const DB_VALUES: &'static [&'static str] = &["pending", "completed", "failed"];

    pub const ALL: [Self; 3] = [
        TransferStatus::Pending,
        TransferStatus::Completed,
        TransferStatus::Failed,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            TransferStatus::Pending => "pending",
            TransferStatus::Completed => "completed",
            TransferStatus::Failed => "failed",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 pending。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "pending" => Some(TransferStatus::Pending),
            "completed" => Some(TransferStatus::Completed),
            "failed" => Some(TransferStatus::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ForecastType {
    ShortTerm,
    MediumTerm,
    LongTerm,
}

impl ForecastType {
    fn as_str(&self) -> &'static str {
        match self {
            ForecastType::ShortTerm => "short_term",
            ForecastType::MediumTerm => "medium_term",
            ForecastType::LongTerm => "long_term",
        }
    }

    fn from_str(s: &str) -> Self {
        Self::from_str_opt(s).unwrap_or(ForecastType::MediumTerm)
    }

    /// 严格解析：未知值返回 None（写入路径用）。
    fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim() {
            "short_term" => Some(ForecastType::ShortTerm),
            "medium_term" => Some(ForecastType::MediumTerm),
            "long_term" => Some(ForecastType::LongTerm),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CashFlowItemType {
    Inflow,
    Outflow,
}

impl CashFlowItemType {
    fn as_str(&self) -> &'static str {
        match self {
            CashFlowItemType::Inflow => "inflow",
            CashFlowItemType::Outflow => "outflow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionType {
    Invest,
    Borrow,
    Transfer,
    Hedge,
}

impl ActionType {
    fn as_str(&self) -> &'static str {
        match self {
            ActionType::Invest => "invest",
            ActionType::Borrow => "borrow",
            ActionType::Transfer => "transfer",
            ActionType::Hedge => "hedge",
        }
    }

    fn from_str(s: &str) -> Self {
        Self::from_str_opt(s).unwrap_or(ActionType::Invest)
    }

    /// 严格解析：未知值返回 None。
    /// `execute_action` 原来用静默版，`action_type="fx_swap"` 会被当成 invest 执行。
    fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim() {
            "invest" => Some(ActionType::Invest),
            "borrow" => Some(ActionType::Borrow),
            "transfer" => Some(ActionType::Transfer),
            "hedge" => Some(ActionType::Hedge),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

impl RiskLevel {
    fn as_str(&self) -> &'static str {
        match self {
            RiskLevel::Low => "low",
            RiskLevel::Medium => "medium",
            RiskLevel::High => "high",
        }
    }
}

// ==================== 数据模型 ====================

// --- 现金池管理 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CashPool {
    pub id: Uuid,
    pub name: String,
    pub pool_type: String,
    pub currency: String,
    pub balance: Decimal,
    pub entities: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PoolAllocation {
    pub id: Uuid,
    pub pool_id: Uuid,
    pub entity_id: String,
    pub amount: Decimal,
    pub percentage: f64,
    pub allocated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PoolTransfer {
    pub id: Uuid,
    pub from_pool: Uuid,
    pub to_pool: Uuid,
    pub amount: Decimal,
    pub currency: String,
    pub reference: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

// --- 资金预测 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ForecastScenario {
    pub id: Uuid,
    pub name: String,
    pub scenario_type: String,
    pub horizon_days: i32,
    pub assumptions: Option<serde_json::Value>,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ForecastResult {
    pub id: Uuid,
    pub scenario_id: Uuid,
    pub date: NaiveDate,
    pub inflow: f64,
    pub outflow: f64,
    pub net: f64,
    pub closing_balance: Decimal,
    pub confidence_interval: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct CashFlowItem {
    pub id: Uuid,
    pub scenario_id: Uuid,
    pub item_date: NaiveDate,
    pub item_type: String,
    pub category: String,
    pub amount: f64,
    pub counterparty: Option<String>,
    pub probability: f64,
}

// --- 流动性优化 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LiquidityTarget {
    pub id: Uuid,
    pub entity_id: String,
    pub min_balance: Decimal,
    pub max_balance: Decimal,
    pub target_balance: Decimal,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct OptimizationResult {
    pub id: Uuid,
    pub entity_id: String,
    pub recommended_actions: Option<serde_json::Value>,
    pub projected_savings: f64,
    pub risk_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    pub action_type: String,
    pub amount: f64,
    pub reason: String,
    pub expected_return: f64,
    pub risk: String,
}

// ==================== 数据库初始化 ====================

// 系统通道：无请求上下文（启动/后台），登记 §2.1
// ==================== 1. 现金池管理 ====================

pub struct CashPoolManager;

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreatePoolRequest {
    pub name: String,
    pub pool_type: Option<String>,
    pub currency: Option<String>,
    pub entities: Option<Vec<String>>,
    /// 建池时的期初余额。原来 create_pool 固定写 balance = 0，而全仓没有别的入金路径，
    /// 导致池余额恒为 0：调拨必报 INSUFFICIENT、预测必报 NO_ACTUAL_BALANCE，
    /// 真余额口径在现网不可达。补这个入口让「建池 → 调拨 → 预测」能端到端跑通。
    pub initial_balance: Option<Decimal>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AllocateFundsRequest {
    pub pool_id: Uuid,
    pub allocations: Vec<AllocationItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AllocationItem {
    pub entity_id: String,
    pub amount: Decimal,
    pub percentage: Option<f64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TransferRequest {
    pub from_pool: Uuid,
    pub to_pool: Uuid,
    pub amount: Decimal,
    pub currency: Option<String>,
    pub reference: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ConsolidateRequest {
    pub pool_id: Uuid,
    pub entity_ids: Option<Vec<String>>,
}

impl CashPoolManager {
    pub async fn create_pool(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreatePoolRequest,
    ) -> Result<CashPool, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let id = Uuid::new_v4();
        // 写入侧严格解析：非法 pool_type 不再静默存成 physical。
        let pool_type = match req.pool_type.as_deref() {
            None => PoolType::Physical,
            Some(raw) => PoolType::from_str_opt(raw).ok_or_else(|| {
                sqlx::Error::Protocol(format!(
                    "{INVALID_ENUM_MARKER}: pool_type 必须是 physical / virtual / notional，收到 {raw:?}"
                ))
            })?,
        };
        let currency = req.currency.unwrap_or_else(|| "CNY".to_string());
        let entities = req.entities.unwrap_or_default();
        let entities_array: Vec<String> = entities;

        // 期初余额：缺省 0（兼容旧调用），负数不接受。
        let initial_balance = req.initial_balance.unwrap_or(Decimal::ZERO);
        if initial_balance < Decimal::ZERO {
            return Err(sqlx::Error::Protocol(format!(
                "{INVALID_ENUM_MARKER}: 期初余额不能为负，收到 {initial_balance}"
            )));
        }

        let result = sqlx::query_as::<_, CashPool>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v58_cash_pools
                (id, tenant_id, name, pool_type, currency, balance, entities)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, name, pool_type, currency, balance, entities, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(pool_type.as_str())
        .bind(&currency)
        .bind(initial_balance)
        .bind(&entities_array)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn get_pool(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        pool_id: Uuid,
    ) -> Result<CashPool, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let row = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, pool_type, currency, balance, entities, created_at FROM finance.finance_v58_cash_pools WHERE id = $1 AND deleted_at IS NULL"),
        )
        .bind(pool_id)
        .fetch_one(&mut scope)
        .await;
        scope.commit().await?;
        row
    }

    pub async fn list_pools(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<CashPool>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, pool_type, currency, balance, entities, created_at FROM finance.finance_v58_cash_pools WHERE deleted_at IS NULL ORDER BY created_at DESC LIMIT 500"),
        )
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn allocate_funds(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: AllocateFundsRequest,
    ) -> Result<Vec<PoolAllocation>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let now = Utc::now();

        let mut allocations = Vec::new();
        let batch_total: Decimal = req.allocations.iter().map(|i| i.amount).sum();

        // 分配额必须有上界：原来 allocate_funds 既不校验池存在，也不校验「本池已分配 + 本批
        // ≤ 池余额」，而 run_forecast 的 entity 模式期初余额正是 SUM(pool_allocations.amount)，
        // 于是「编造余额」只是从池余额搬到了分配额，且两边永远对不上账。
        let pool_balance: Option<Decimal> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT balance FROM finance.finance_v58_cash_pools WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(req.pool_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;
        let pool_balance = match pool_balance {
            Some(balance) => balance,
            None => {
                return Err(sqlx::Error::Protocol(format!(
                    "{POOL_NOT_FOUND_MARKER}: 资金池 {} 不存在或已删除",
                    req.pool_id
                )))
            }
        };
        let allocated_total: Decimal = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(SUM(amount), 0) FROM finance.finance_v58_pool_allocations WHERE pool_id = $1 AND tenant_id = $2"
        ))
        .bind(req.pool_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        if allocated_total + batch_total > pool_balance {
            return Err(sqlx::Error::Protocol(format!(
                "{INSUFFICIENT_BALANCE_MARKER}: 资金池 {} 余额 {} 不足以覆盖已分配 {} + 本批 {}",
                req.pool_id, pool_balance, allocated_total, batch_total
            )));
        }

        for item in &req.allocations {
            let allocation_id = Uuid::new_v4();
            // 未传 percentage 时按本批次内金额占比给出。
            // 原实现 `if item.amount > 0 { 0.0 } else { 0.0 }` 两个分支完全相同，
            // 等于无论金额多少都写 0。
            let percentage = item.percentage.unwrap_or_else(|| {
                if batch_total > Decimal::ZERO {
                    (item.amount / batch_total).to_f64().unwrap_or(0.0) * 100.0
                } else {
                    0.0
                }
            });

            let allocation = sqlx::query_as::<_, PoolAllocation>(only_own_schema_query!(
                "finance",
                r#"INSERT INTO finance.finance_v58_pool_allocations
                    (id, tenant_id, pool_id, entity_id, amount, percentage, allocated_at)
                VALUES ($1, $2, $3, $4, $5, $6, $7)
                RETURNING id, pool_id, entity_id, amount, percentage, allocated_at"#
            ))
            .bind(allocation_id)
            .bind(tenant_id)
            .bind(req.pool_id)
            .bind(&item.entity_id)
            .bind(item.amount)
            .bind(percentage)
            .bind(now)
            .fetch_one(&mut scope)
            .await?;

            allocations.push(allocation);
        }

        scope.commit().await?;
        Ok(allocations)
    }

    pub async fn transfer_between_pools(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: TransferRequest,
    ) -> Result<PoolTransfer, sqlx::Error> {
        let id = Uuid::new_v4();
        let currency = req.currency.unwrap_or_else(|| "CNY".to_string());
        let now = Utc::now();

        if req.amount <= Decimal::ZERO {
            return Err(sqlx::Error::Protocol(format!(
                "{INVALID_ENUM_MARKER}: 调拨金额必须大于 0，收到 {}",
                req.amount
            )));
        }
        if req.from_pool == req.to_pool {
            return Err(sqlx::Error::Protocol(format!(
                "{INVALID_ENUM_MARKER}: 调出池与调入池不能相同（{}）",
                req.from_pool
            )));
        }

        let mut scope = db.scope_with(txn).await?;

        // 余额划转必须真的落库：原实现只校验 `from_pool.balance < amount` 就插一条
        // completed 的调拨记录，两个池的 balance 一个都不改 —— 同一笔钱可以在池之间
        // 无限次「调拨」而总额不变。而且 create_pool 把 balance 初始化为 0、之后再无
        // 任何地方更新它，于是 `0 < amount` 恒真，任何正金额调拨都直接失败。
        let debited: Option<Decimal> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v58_cash_pools
            SET balance = balance - $1
            WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL AND balance >= $1
            RETURNING balance"#
        ))
        .bind(req.amount)
        .bind(req.from_pool)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;

        if debited.is_none() {
            // 区分「池不存在」与「余额不足」：前者 404，后者 409。
            let exists: Option<Uuid> = sqlx::query_scalar(only_own_schema_query!(
                "finance",
                "SELECT id FROM finance.finance_v58_cash_pools WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
            ))
            .bind(req.from_pool)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await?;

            return Err(sqlx::Error::Protocol(match exists {
                Some(_) => format!(
                    "{INSUFFICIENT_BALANCE_MARKER}: 调出池 {} 余额不足，无法调拨 {}",
                    req.from_pool, req.amount
                ),
                None => format!("{POOL_NOT_FOUND_MARKER}: 调出池 {} 不存在", req.from_pool),
            }));
        }

        let credited: Option<Decimal> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v58_cash_pools
            SET balance = balance + $1
            WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL
            RETURNING balance"#
        ))
        .bind(req.amount)
        .bind(req.to_pool)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;

        if credited.is_none() {
            // 调入池不存在：整个事务由中间件回滚，借记不会留下。
            return Err(sqlx::Error::Protocol(format!(
                "{POOL_NOT_FOUND_MARKER}: 调入池 {} 不存在",
                req.to_pool
            )));
        }

        let transfer = sqlx::query_as::<_, PoolTransfer>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v58_pool_transfers
                (id, tenant_id, from_pool, to_pool, amount, currency, reference, status, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, from_pool, to_pool, amount, currency, reference, status, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(req.from_pool)
        .bind(req.to_pool)
        .bind(req.amount)
        .bind(&currency)
        .bind(&req.reference)
        .bind(TransferStatus::Completed.as_str())
        .bind(now)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;
        Ok(transfer)
    }

    pub async fn get_pool_balance(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        pool_id: Uuid,
    ) -> Result<CashPool, sqlx::Error> {
        Self::get_pool(db, txn, tenant_id, pool_id).await
    }

    pub async fn get_pool_history(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        pool_id: Uuid,
    ) -> Result<Vec<PoolTransfer>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, from_pool, to_pool, amount, currency, reference, status, created_at FROM finance.finance_v58_pool_transfers WHERE (from_pool = $1 OR to_pool = $1) AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 200"),
        )
        .bind(pool_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn consolidate_cash(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: ConsolidateRequest,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let pool_info = Self::get_pool(db, txn, Some(tenant_id), req.pool_id).await?;

        let entities = req.entity_ids.unwrap_or_else(|| pool_info.entities.clone());

        let mut scope = db.scope_with(txn).await?;

        let mut total_consolidated = Decimal::ZERO;
        let mut entity_details = Vec::new();

        for entity_id in &entities {
            let allocations: Vec<PoolAllocation> = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, pool_id, entity_id, amount, percentage, allocated_at FROM finance.finance_v58_pool_allocations WHERE pool_id = $1 AND entity_id = $2 AND tenant_id = $3 AND deleted_at IS NULL"),
            )
            .bind(req.pool_id)
            .bind(entity_id)
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await?;

            let entity_total: Decimal = allocations.iter().map(|a| a.amount).sum();
            total_consolidated += entity_total;

            entity_details.push(serde_json::json!({
                "entity_id": entity_id,
                "allocated_amount": entity_total,
                "allocations_count": allocations.len(),
            }));
        }

        scope.commit().await?;
        Ok(serde_json::json!({
            "pool_id": req.pool_id,
            "pool_name": pool_info.name,
            "pool_type": pool_info.pool_type,
            "currency": pool_info.currency,
            "total_consolidated": total_consolidated,
            "entity_count": entities.len(),
            "entities": entity_details,
        }))
    }
}

// ==================== 2. 资金预测 ====================

pub struct CashFlowPredictor;

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CreateScenarioRequestTreasuryV58)]
pub struct CreateScenarioRequest {
    pub name: String,
    pub scenario_type: Option<String>,
    pub horizon_days: Option<i32>,
    pub assumptions: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RunForecastRequest {
    pub scenario_id: Uuid,
    pub entity_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = CompareScenariosRequestTreasuryV58)]
pub struct CompareScenariosRequest {
    pub scenario_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateAssumptionsRequest {
    pub assumptions: serde_json::Value,
}

impl CashFlowPredictor {
    pub async fn create_scenario(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateScenarioRequest,
    ) -> Result<ForecastScenario, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let id = Uuid::new_v4();
        // 写入侧严格解析：非法 scenario_type 不再静默存成 medium_term。
        let scenario_type = match req.scenario_type.as_deref() {
            None => ForecastType::MediumTerm,
            Some(raw) => ForecastType::from_str_opt(raw).ok_or_else(|| {
                sqlx::Error::Protocol(format!(
                    "{INVALID_ENUM_MARKER}: scenario_type 必须是 short_term / medium_term / long_term，收到 {raw:?}"
                ))
            })?,
        };
        let horizon = req.horizon_days.unwrap_or(90);
        if horizon <= 0 {
            return Err(sqlx::Error::Protocol(format!(
                "{INVALID_ENUM_MARKER}: horizon_days 必须为正，收到 {horizon}"
            )));
        }

        // confidence 从 assumptions 读；未标定时写 0（不可用），
        // 原实现硬编码 0.5 会把「未标定」伪装成「置信度 50%」。
        let confidence = req
            .assumptions
            .as_ref()
            .and_then(|a| a.get("confidence"))
            .and_then(|v| v.as_f64())
            .filter(|c| (0.0..=1.0).contains(c))
            .unwrap_or(0.0);

        let result = sqlx::query_as::<_, ForecastScenario>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v58_forecast_scenarios
                (id, tenant_id, name, scenario_type, horizon_days, assumptions, confidence)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, name, scenario_type, horizon_days, assumptions, confidence"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(scenario_type.as_str())
        .bind(horizon)
        .bind(&req.assumptions)
        .bind(confidence)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    #[allow(clippy::as_conversions)]
    pub async fn run_forecast(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: RunForecastRequest,
    ) -> Result<Vec<ForecastResult>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let scenario = sqlx::query_as::<_, ForecastScenario>(
            only_own_schema_query!("finance", "SELECT id, name, scenario_type, horizon_days, assumptions, confidence FROM finance.finance_v58_forecast_scenarios WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(req.scenario_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        let horizon = scenario.horizon_days;
        if horizon <= 0 {
            return Err(sqlx::Error::Protocol(format!(
                "{INVALID_ENUM_MARKER}: 预测天数必须为正，当前 {horizon}"
            )));
        }
        let assumptions = scenario
            .assumptions
            .clone()
            .unwrap_or_else(|| serde_json::json!({}));

        let growth_rate = assumptions
            .get("growth_rate")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.05);
        let inflation_rate = assumptions
            .get("inflation_rate")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.02);

        // 期初余额必须取真实现金池余额（可按 entity_ids 限定）。
        // 原实现从 0 起累加，且日基数硬编码 100_000 / 80_000，产出的
        // finance_v58_forecast_results 与真实资金状况无关。
        let opening_balance =
            Self::load_opening_balance(&mut scope, tenant_id, req.entity_ids.as_deref()).await?;
        if opening_balance <= 0.0 {
            return Err(sqlx::Error::Protocol(format!(
                "{NO_ACTUAL_BALANCE_MARKER}: 无真实现金池余额（entity_ids={:?}），无法生成现金流预测",
                req.entity_ids
            )));
        }

        // 日流入/流出基数由期初余额与假设的周转率推导，不再用硬编码常量。
        let inflow_ratio = assumptions
            .get("daily_inflow_ratio")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.15);
        let outflow_ratio = assumptions
            .get("daily_outflow_ratio")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.12);
        let base_inflow = opening_balance * inflow_ratio;
        let base_outflow = opening_balance * outflow_ratio;

        let mut results = Vec::new();
        let start_date = Utc::now().date_naive();
        let mut closing_balance = opening_balance;

        for day_offset in 0..horizon {
            let date = start_date + chrono::Duration::days(day_offset as i64);

            let (inflow, outflow) = Self::compute_daily_cash_flow(
                day_offset,
                growth_rate,
                inflation_rate,
                &scenario.scenario_type,
                base_inflow,
                base_outflow,
            );

            let net = inflow - outflow;
            closing_balance += net;

            let ci = Self::compute_confidence_interval(inflow, outflow, scenario.confidence);

            let result_id = Uuid::new_v4();
            let result = sqlx::query_as::<_, ForecastResult>(
                only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v58_forecast_results
                    (id, tenant_id, scenario_id, date, inflow, outflow, net, closing_balance, confidence_interval)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                RETURNING id, scenario_id, date, inflow, outflow, net, closing_balance, confidence_interval"#),
            )
            .bind(result_id)
            .bind(tenant_id)
            .bind(req.scenario_id)
            .bind(date)
            .bind(inflow)
            .bind(outflow)
            .bind(net)
            // f64 → String → Decimal 的往返会丢精度，且 unwrap_or(ZERO) 会静默吞掉解析失败。
            .bind(Decimal::try_from(closing_balance).unwrap_or(Decimal::ZERO))
            .bind(Some(ci))
            .fetch_one(&mut scope)
            .await?;

            results.push(result);
        }

        scope.commit().await?;
        Ok(results)
    }

    /// 汇总真实现金池余额：给了 `entity_ids` 时按其分配额合计，否则取全租户池余额合计。
    async fn load_opening_balance(
        scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
        tenant_id: Uuid,
        entity_ids: Option<&[String]>,
    ) -> Result<f64, sqlx::Error> {
        match entity_ids {
            Some(ids) if !ids.is_empty() => {
                let total: Option<f64> = sqlx::query_scalar(only_own_schema_query!(
                    "finance",
                    r#"SELECT COALESCE(SUM(amount), 0)::float8
                    FROM finance.finance_v58_pool_allocations
                    WHERE tenant_id = $1 AND deleted_at IS NULL AND entity_id = ANY($2)"#
                ))
                .bind(tenant_id)
                .bind(ids)
                .fetch_one(&mut *scope)
                .await?;
                Ok(total.unwrap_or(0.0))
            }
            _ => {
                let total: Option<f64> = sqlx::query_scalar(only_own_schema_query!(
                    "finance",
                    r#"SELECT COALESCE(SUM(balance), 0)::float8
                    FROM finance.finance_v58_cash_pools
                    WHERE tenant_id = $1 AND deleted_at IS NULL"#
                ))
                .bind(tenant_id)
                .fetch_one(&mut *scope)
                .await?;
                Ok(total.unwrap_or(0.0))
            }
        }
    }

    #[allow(clippy::as_conversions)]
    fn compute_daily_cash_flow(
        day_offset: i32,
        growth_rate: f64,
        inflation_rate: f64,
        scenario_type: &str,
        base_inflow: f64,
        base_outflow: f64,
    ) -> (f64, f64) {
        let growth_factor = (1.0 + growth_rate).powi(day_offset);
        let inflation_factor = 1.0 + inflation_rate * day_offset as f64 / 365.0;

        let (inflow_mult, outflow_mult) = match scenario_type {
            "short_term" => (1.05, 0.98),
            "long_term" => (1.10, 1.05),
            _ => (1.0, 1.0),
        };

        let season = ((day_offset as f64 * std::f64::consts::PI) / 180.0).sin() * 10_000.0;

        let inflow = base_inflow * growth_factor * inflation_factor * inflow_mult + season;
        let outflow = base_outflow * growth_factor * inflation_factor * outflow_mult + season * 0.5;

        (inflow, outflow)
    }

    fn compute_confidence_interval(
        inflow: f64,
        outflow: f64,
        confidence: f64,
    ) -> serde_json::Value {
        let net = inflow - outflow;
        // 净额为负时 margin 也用绝对值：否则 net=-20000 会得到
        // lower=-18000 > upper=-22000（上下界互换）。
        let margin = net.abs() * (1.0 - confidence.max(0.1).min(0.99));
        serde_json::json!({
            "lower_bound": net - margin,
            "upper_bound": net + margin,
            "confidence_level": confidence,
        })
    }

    pub async fn get_forecast(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        scenario_id: Uuid,
    ) -> Result<Vec<ForecastResult>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, scenario_id, date, inflow, outflow, net, closing_balance, confidence_interval FROM finance.finance_v58_forecast_results WHERE scenario_id = $1 AND deleted_at IS NULL ORDER BY date ASC"),
        )
        .bind(scenario_id)
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn list_scenarios(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<ForecastScenario>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, scenario_type, horizon_days, assumptions, confidence FROM finance.finance_v58_forecast_scenarios WHERE deleted_at IS NULL ORDER BY horizon_days DESC LIMIT 200"),
        )
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn compare_scenarios(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        scenario_ids: Vec<Uuid>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let mut comparison = Vec::new();
        let mut missing = Vec::new();

        for sid in &scenario_ids {
            let mut scope = db.scope_with(txn).await?;
            let scenario = sqlx::query_as::<_, ForecastScenario>(
                only_own_schema_query!("finance", "SELECT id, name, scenario_type, horizon_days, assumptions, confidence FROM finance.finance_v58_forecast_scenarios WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
            )
            .bind(sid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await;
            scope.commit().await?;

            let scenario = match scenario {
                Ok(Some(s)) => s,
                // 查询失败要冒泡；只有「查到了但没有这一行」才算缺失。
                Ok(None) => {
                    // 原实现 `Err(_) => continue` 把缺失场景静默丢掉，
                    // 但 comparison_count 仍报 scenario_ids.len()，调用方会以为全都比到了。
                    missing.push(*sid);
                    continue;
                }
                Err(e) => return Err(e),
            };

            let results = Self::get_forecast(db, txn, Some(tenant_id), scenario.id).await?;

            let total_inflow: f64 = results.iter().map(|r| r.inflow).sum();
            let total_outflow: f64 = results.iter().map(|r| r.outflow).sum();
            let total_net: f64 = results.iter().map(|r| r.net).sum();
            let avg_closing = if !results.is_empty() {
                results.last().unwrap().closing_balance
            } else {
                Decimal::ZERO
            };

            comparison.push(serde_json::json!({
                "scenario_id": scenario.id,
                "name": scenario.name,
                "type": scenario.scenario_type,
                "horizon_days": scenario.horizon_days,
                "total_inflow": total_inflow,
                "total_outflow": total_outflow,
                "total_net": total_net,
                "closing_balance": avg_closing,
                "data_points": results.len(),
            }));
        }

        Ok(serde_json::json!({
            "scenarios": comparison,
            "comparison_count": comparison.len(),
            "requested_count": scenario_ids.len(),
            "missing_scenario_ids": missing,
        }))
    }

    pub async fn get_forecast_summary(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let scenarios = Self::list_scenarios(db, txn, tenant_id).await?;

        let mut summary_data = Vec::new();
        let mut total_inflow_all = 0.0_f64;
        let mut total_outflow_all = 0.0_f64;

        for scenario in &scenarios {
            let results = Self::get_forecast(db, txn, tenant_id, scenario.id).await?;
            let inflow: f64 = results.iter().map(|r| r.inflow).sum();
            let outflow: f64 = results.iter().map(|r| r.outflow).sum();
            let net: f64 = results.iter().map(|r| r.net).sum();

            total_inflow_all += inflow;
            total_outflow_all += outflow;

            summary_data.push(serde_json::json!({
                "scenario_id": scenario.id,
                "name": scenario.name,
                "type": scenario.scenario_type,
                "horizon_days": scenario.horizon_days,
                "total_inflow": inflow,
                "total_outflow": outflow,
                "net": net,
                "confidence": scenario.confidence,
            }));
        }

        Ok(serde_json::json!({
            "total_scenarios": scenarios.len(),
            "total_inflow_all_scenarios": total_inflow_all,
            "total_outflow_all_scenarios": total_outflow_all,
            "net_cash_flow_all": total_inflow_all - total_outflow_all,
            "scenarios": summary_data,
        }))
    }

    pub async fn update_assumptions(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        scenario_id: Uuid,
        req: UpdateAssumptionsRequest,
    ) -> Result<ForecastScenario, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let updated = sqlx::query_as::<_, ForecastScenario>(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v58_forecast_scenarios
            SET assumptions = $1
            WHERE id = $2 AND tenant_id = $3
            RETURNING id, name, scenario_type, horizon_days, assumptions, confidence"#
        ))
        .bind(&req.assumptions)
        .bind(scenario_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;
        Ok(updated)
    }
}

// ==================== 3. 流动性优化 ====================

pub struct LiquidityOptimizer;

#[derive(Debug, Deserialize, ToSchema)]
pub struct OptimizeRequest {
    pub entity_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ExecuteActionRequest {
    pub action_id: Option<Uuid>,
    pub entity_id: String,
    pub action_type: String,
    pub amount: f64,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetTargetRequest {
    pub entity_id: String,
    pub min_balance: Decimal,
    pub max_balance: Decimal,
    pub target_balance: Decimal,
    pub currency: Option<String>,
}

impl LiquidityOptimizer {
    pub async fn get_liquidity_snapshot(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let targets: Vec<LiquidityTarget> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity_id, min_balance, max_balance, target_balance, currency FROM finance.finance_v58_liquidity_targets WHERE deleted_at IS NULL"),
        )
        .fetch_all(&mut scope)
        .await?;

        let balances = Self::load_entity_balances(&mut scope, tenant_id).await?;
        scope.commit().await?;

        let mut entities = Vec::new();
        let mut total_target = Decimal::ZERO;
        let mut total_min = Decimal::ZERO;
        let mut total_max = Decimal::ZERO;

        for target in &targets {
            let current_balance = balances.get(&target.entity_id).copied().unwrap_or(0.0);

            let min_f64 = target.min_balance.to_f64().unwrap_or(0.0);
            let max_f64 = target.max_balance.to_f64().unwrap_or(0.0);
            let position = if current_balance < min_f64 {
                "below_minimum"
            } else if current_balance > max_f64 {
                "above_maximum"
            } else {
                "within_range"
            };

            entities.push(serde_json::json!({
                "entity_id": target.entity_id,
                "currency": target.currency,
                "current_balance": current_balance,
                "min_balance": target.min_balance,
                "max_balance": target.max_balance,
                "target_balance": target.target_balance,
                "position": position,
            }));

            total_target += target.target_balance;
            total_min += target.min_balance;
            total_max += target.max_balance;
        }

        Ok(serde_json::json!({
            "entity_count": targets.len(),
            "total_target_balance": total_target,
            "total_min_balance": total_min,
            "total_max_balance": total_max,
            "entities": entities,
            "generated_at": Utc::now(),
        }))
    }

    /// 按实体汇总其在资金池中的分配额（`finance_v58_pool_allocations.amount`）。
    ///
    /// 旧实现是 `500_000.0 + entity_id.len() * 10_000.0` —— 连 DB 都不查，
    /// 余额完全由实体 ID 的**字符串长度**决定，而这个值又驱动了流动性快照的
    /// `position` 判定与全部优化建议。
    async fn load_entity_balances(
        scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
        tenant_id: Option<Uuid>,
    ) -> Result<std::collections::HashMap<String, f64>, sqlx::Error> {
        let rows: Vec<(String, f64)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT entity_id, COALESCE(SUM(amount), 0)::float8 AS balance
                FROM finance.finance_v58_pool_allocations
                WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR tenant_id = $1)
                GROUP BY entity_id"#
        ))
        .bind(tenant_id)
        .fetch_all(&mut *scope)
        .await?;

        Ok(rows.into_iter().collect())
    }

    pub async fn optimize_liquidity(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: OptimizeRequest,
    ) -> Result<Vec<OptimizationResult>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let targets: Vec<LiquidityTarget> = if let Some(ref entity_ids) = req.entity_ids {
            let mut results = Vec::new();
            for eid in entity_ids {
                let target = sqlx::query_as::<_, LiquidityTarget>(
                    only_own_schema_query!("finance", "SELECT id, entity_id, min_balance, max_balance, target_balance, currency FROM finance.finance_v58_liquidity_targets WHERE entity_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
                )
                .bind(eid)
                .bind(tenant_id)
                .fetch_optional(&mut scope)
                .await?;

                if let Some(t) = target {
                    results.push(t);
                }
            }
            results
        } else {
            sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, entity_id, min_balance, max_balance, target_balance, currency FROM finance.finance_v58_liquidity_targets WHERE tenant_id = $1 AND deleted_at IS NULL"),
            )
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await?
        };

        let balances = Self::load_entity_balances(&mut scope, Some(tenant_id)).await?;
        let mut results = Vec::new();

        for target in &targets {
            let current = balances.get(&target.entity_id).copied().unwrap_or(0.0);
            let actions = Self::generate_actions(current, target);
            let projected_savings = Self::calculate_projected_savings(&actions, current, target);
            let risk_level = Self::assess_risk(&actions);

            let result_id = Uuid::new_v4();
            let actions_json = serde_json::to_value(&actions).unwrap_or_default();

            let result = sqlx::query_as::<_, OptimizationResult>(only_own_schema_query!(
                "finance",
                r#"INSERT INTO finance.finance_v58_optimization_results
                    (id, tenant_id, entity_id, recommended_actions, projected_savings, risk_level)
                VALUES ($1, $2, $3, $4, $5, $6)
                RETURNING id, entity_id, recommended_actions, projected_savings, risk_level"#
            ))
            .bind(result_id)
            .bind(tenant_id)
            .bind(&target.entity_id)
            .bind(actions_json)
            .bind(projected_savings)
            .bind(risk_level.as_str())
            .fetch_one(&mut scope)
            .await?;

            results.push(result);
        }

        scope.commit().await?;
        Ok(results)
    }

    fn generate_actions(current: f64, target: &LiquidityTarget) -> Vec<Action> {
        let mut actions = Vec::new();

        let max_f64 = target.max_balance.to_f64().unwrap_or(0.0);
        let min_f64 = target.min_balance.to_f64().unwrap_or(0.0);
        let target_f64 = target.target_balance.to_f64().unwrap_or(0.0);

        if current > max_f64 {
            let excess = current - target_f64;
            actions.push(Action {
                action_type: ActionType::Invest.as_str().to_string(),
                amount: excess,
                reason: format!("闲置资金 {:.2}，建议投资", excess),
                expected_return: excess * 0.04,
                risk: RiskLevel::Low.as_str().to_string(),
            });
            actions.push(Action {
                action_type: ActionType::Transfer.as_str().to_string(),
                amount: target_f64,
                reason: "调拨至资金池".to_string(),
                expected_return: 0.0,
                risk: RiskLevel::Low.as_str().to_string(),
            });
        } else if current < min_f64 {
            let deficit = min_f64 - current;
            actions.push(Action {
                action_type: ActionType::Borrow.as_str().to_string(),
                amount: deficit,
                reason: format!("资金缺口 {:.2}，建议短期借贷", deficit),
                expected_return: -deficit * 0.05,
                risk: RiskLevel::Medium.as_str().to_string(),
            });
        } else {
            // 余额在 [min, max] 区间内但离目标余额超过 10%：
            // 这是**配置偏离**，处置方式是让余额回归目标（高了投出去、低了借进来），
            // 与汇率敞口无关。原实现把它当作「对冲汇率风险」，本函数拿不到任何
            // 币种敞口信息，那个建议只会在没有外币风险时凭空提示套保。
            let deviation = (current - target_f64).abs();
            if target_f64 > 0.0 && deviation > target_f64 * 0.1 {
                if current > target_f64 {
                    let excess = current - target_f64;
                    actions.push(Action {
                        action_type: ActionType::Invest.as_str().to_string(),
                        amount: excess,
                        reason: format!(
                            "余额 {:.2} 高于目标 {:.2}，建议投资超出部分 {:.2} 以回归目标",
                            current, target_f64, excess
                        ),
                        expected_return: excess * 0.04,
                        risk: RiskLevel::Low.as_str().to_string(),
                    });
                } else {
                    let shortfall = target_f64 - current;
                    actions.push(Action {
                        action_type: ActionType::Borrow.as_str().to_string(),
                        amount: shortfall,
                        reason: format!(
                            "余额 {:.2} 低于目标 {:.2}，建议短期融资补足 {:.2} 以回归目标",
                            current, target_f64, shortfall
                        ),
                        expected_return: -shortfall * 0.05,
                        risk: RiskLevel::Medium.as_str().to_string(),
                    });
                }
            }
        }

        if actions.is_empty() {
            actions.push(Action {
                action_type: ActionType::Invest.as_str().to_string(),
                amount: current * 0.1,
                reason: "适度投资以提升收益".to_string(),
                expected_return: current * 0.004,
                risk: RiskLevel::Low.as_str().to_string(),
            });
        }

        actions
    }

    fn calculate_projected_savings(
        actions: &[Action],
        current: f64,
        target: &LiquidityTarget,
    ) -> f64 {
        let mut total = 0.0;
        for action in actions {
            total += action.expected_return;
        }
        let max_f64 = target.max_balance.to_f64().unwrap_or(0.0);
        if current > max_f64 {
            total += (current - max_f64) * 0.03;
        }
        total
    }

    fn assess_risk(actions: &[Action]) -> RiskLevel {
        let has_borrow = actions.iter().any(|a| a.action_type == "borrow");
        let has_hedge = actions.iter().any(|a| a.action_type == "hedge");
        let high_amount = actions.iter().any(|a| a.amount > 1_000_000.0);

        if has_borrow && high_amount {
            RiskLevel::High
        } else if has_borrow || has_hedge {
            RiskLevel::Medium
        } else {
            RiskLevel::Low
        }
    }

    pub async fn get_recommendations(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<OptimizationResult>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity_id, recommended_actions, projected_savings, risk_level FROM finance.finance_v58_optimization_results WHERE deleted_at IS NULL ORDER BY created_at DESC LIMIT 200"),
        )
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn execute_action(
        _db: &Db,
        _tenant_id: Uuid,
        req: ExecuteActionRequest,
    ) -> Result<serde_json::Value, sqlx::Error> {
        // 原实现不碰任何资金、不写任何表，却直接返回
        // `{"status":"completed","message":"... 操作已执行"}` —— 调用方会以为钱已经动了。
        // 真正的投资/借款/对冲执行涉及资金指令、外部通道与对账，本模块尚未实现，
        // 因此按「未实现」拒绝，而不是伪造成功回执。
        let action_type = ActionType::from_str_opt(&req.action_type).ok_or_else(|| {
            sqlx::Error::Protocol(format!(
                "{INVALID_ENUM_MARKER}: action_type 必须是 invest / borrow / transfer / hedge，收到 {:?}",
                req.action_type
            ))
        })?;

        // 调拨是唯一在本模块内已有落地路径的动作，交给真实划转执行。
        if action_type == ActionType::Transfer {
            return Err(sqlx::Error::Protocol(
                format!("{ACTION_NOT_IMPLEMENTED_MARKER}: 调拨请改用 /finance-v58/pool/transfer 接口（需指定 from_pool 与 to_pool），本接口无法确定调出与调入池"),
            ));
        }

        Err(sqlx::Error::Protocol(format!(
            "{ACTION_NOT_IMPLEMENTED_MARKER}: {} 动作的执行通道尚未接入（需资金指令与外部对账），本次未产生任何资金变动",
            action_type.as_str()
        )))
    }

    pub async fn get_targets(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<LiquidityTarget>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity_id, min_balance, max_balance, target_balance, currency FROM finance.finance_v58_liquidity_targets WHERE deleted_at IS NULL"),
        )
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }

    pub async fn set_target(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        target_id: Uuid,
        req: SetTargetRequest,
    ) -> Result<LiquidityTarget, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let currency = req.currency.unwrap_or_else(|| "CNY".to_string());

        let updated = sqlx::query_as::<_, LiquidityTarget>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v58_liquidity_targets
                (id, tenant_id, entity_id, min_balance, max_balance, target_balance, currency)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (id) DO UPDATE
            SET entity_id = EXCLUDED.entity_id,
                min_balance = EXCLUDED.min_balance,
                max_balance = EXCLUDED.max_balance,
                target_balance = EXCLUDED.target_balance,
                currency = EXCLUDED.currency
            RETURNING id, entity_id, min_balance, max_balance, target_balance, currency"#
        ))
        .bind(target_id)
        .bind(tenant_id)
        .bind(&req.entity_id)
        .bind(req.min_balance)
        .bind(req.max_balance)
        .bind(req.target_balance)
        .bind(&currency)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;
        Ok(updated)
    }

    pub async fn get_optimization_history(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<OptimizationResult>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity_id, recommended_actions, projected_savings, risk_level FROM finance.finance_v58_optimization_results WHERE deleted_at IS NULL ORDER BY created_at DESC LIMIT 500"),
        )
        .fetch_all(&mut scope)
        .await;
        scope.commit().await?;
        rows
    }
}

// ==================== API Handlers ====================

/// 把本模块 service 层抛出的业务性拒绝映射成正确的 4xx/5xx。
///
/// 默认的 `err_resp` 会把 `sqlx::Error::Protocol` 当作 `DatabaseQuery` 返回 500，
/// 于是「pool_type 非法」「余额不足」「动作未实现」这些调用方输入问题全变成
/// 服务端错误。这里按 marker 前缀分流，其余错误仍交给 `err_resp`。
fn map_treasury_err<T>(e: sqlx::Error) -> ApiResponse<T> {
    if let sqlx::Error::Protocol(msg) = &e {
        let msg = msg.as_str();
        for (marker, status) in [
            (INVALID_ENUM_MARKER, 400_u16),
            (NO_ACTUAL_BALANCE_MARKER, 400),
            (INSUFFICIENT_BALANCE_MARKER, 409),
            (POOL_NOT_FOUND_MARKER, 404),
            (ACTION_NOT_IMPLEMENTED_MARKER, 501),
        ] {
            let prefix = format!("{marker}: ");
            if let Some(detail) = msg.strip_prefix(&prefix) {
                return ApiResponse::error(status, detail);
            }
        }
    }
    crate::shared::err_resp(e)
}

// --- Cash Pool Handlers ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = CreatePoolRequest,
    path = "/api/finance/finance-v58/pool",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/pool"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_pool_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreatePoolRequest>,
) -> ApiResponse<CashPool> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CashPoolManager::create_pool(&state.db, txn, tenant_id, req).await {
        Ok(p) => ApiResponse::success(p, "现金池创建成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/pool/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v58/pool/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_pool_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<CashPool> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match CashPoolManager::get_pool(&state.db, txn, tenant_id, id).await {
        Ok(p) => ApiResponse::success(p, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/pools",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/pools"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_pools_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<CashPool>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match CashPoolManager::list_pools(&state.db, txn, tenant_id).await {
        Ok(pools) => ApiResponse::success(pools, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = AllocateFundsRequest,
    path = "/api/finance/finance-v58/pool/allocate",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/pool/allocate"), (status = 500, description = "服务内部错误")),
)]
pub async fn allocate_funds_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AllocateFundsRequest>,
) -> ApiResponse<Vec<PoolAllocation>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CashPoolManager::allocate_funds(&state.db, txn, tenant_id, req).await {
        Ok(a) => ApiResponse::success(a, "资金分配成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = TransferRequest,
    path = "/api/finance/finance-v58/pool/transfer",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/pool/transfer"), (status = 500, description = "服务内部错误")),
)]
pub async fn transfer_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<TransferRequest>,
) -> ApiResponse<PoolTransfer> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CashPoolManager::transfer_between_pools(&state.db, txn, tenant_id, req).await {
        Ok(t) => ApiResponse::success(t, "资金调拨成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/pool/{id}/balance",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v58/pool/{id}/balance"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_pool_balance_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<CashPool> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match CashPoolManager::get_pool_balance(&state.db, txn, tenant_id, id).await {
        Ok(b) => ApiResponse::success(b, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/pool/{id}/history",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v58/pool/{id}/history"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_pool_history_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Vec<PoolTransfer>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match CashPoolManager::get_pool_history(&state.db, txn, tenant_id, id).await {
        Ok(h) => ApiResponse::success(h, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = ConsolidateRequest,
    path = "/api/finance/finance-v58/pool/consolidate",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/pool/consolidate"), (status = 500, description = "服务内部错误")),
)]
pub async fn consolidate_cash_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ConsolidateRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CashPoolManager::consolidate_cash(&state.db, txn, tenant_id, req).await {
        Ok(r) => ApiResponse::success(r, "现金归集完成"),
        Err(e) => map_treasury_err(e),
    }
}

// --- Forecasting Handlers ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = CreateScenarioRequest,
    path = "/api/finance/finance-v58/forecast/scenario",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/forecast/scenario"), (status = 500, description = "服务内部错误")),
)]
async fn create_scenario_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateScenarioRequest>,
) -> ApiResponse<ForecastScenario> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CashFlowPredictor::create_scenario(&state.db, txn, tenant_id, req).await {
        Ok(s) => ApiResponse::success(s, "场景创建成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = RunForecastRequest,
    path = "/api/finance/finance-v58/forecast/run",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/forecast/run"), (status = 500, description = "服务内部错误")),
)]
pub async fn run_forecast_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RunForecastRequest>,
) -> ApiResponse<Vec<ForecastResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CashFlowPredictor::run_forecast(&state.db, txn, tenant_id, req).await {
        Ok(r) => ApiResponse::success(r, "预测运行完成"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/forecast/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v58/forecast/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_forecast_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Vec<ForecastResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match CashFlowPredictor::get_forecast(&state.db, txn, tenant_id, id).await {
        Ok(r) => ApiResponse::success(r, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/forecast/scenarios",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/forecast/scenarios"), (status = 500, description = "服务内部错误")),
)]
async fn list_scenarios_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<ForecastScenario>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match CashFlowPredictor::list_scenarios(&state.db, txn, tenant_id).await {
        Ok(s) => ApiResponse::success(s, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:write"])),
    request_body = CompareScenariosRequest,
    path = "/finance/finance-v58/forecast/compare",
    responses(
        (status = 200, description = "成功"),
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误"),
    ),
    tag = "Finance Treasury V58",
    operation_id = "compare_scenarios_handler",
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
    match CashFlowPredictor::compare_scenarios(&state.db, txn, tenant_id, req.scenario_ids).await {
        Ok(r) => ApiResponse::success(r, "对比完成"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/forecast/summary",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/forecast/summary"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_forecast_summary_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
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
    match CashFlowPredictor::get_forecast_summary(&state.db, txn, tenant_id).await {
        Ok(r) => ApiResponse::success(r, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = UpdateAssumptionsRequest,
    path = "/api/finance/finance-v58/forecast/{id}/assumptions",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v58/forecast/{id}/assumptions"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_assumptions_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAssumptionsRequest>,
) -> ApiResponse<ForecastScenario> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match CashFlowPredictor::update_assumptions(&state.db, txn, tenant_id, id, req).await {
        Ok(s) => ApiResponse::success(s, "假设更新成功"),
        Err(e) => map_treasury_err(e),
    }
}

// --- Liquidity Handlers ---

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/liquidity/snapshot",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/liquidity/snapshot"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_liquidity_snapshot_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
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
    match LiquidityOptimizer::get_liquidity_snapshot(&state.db, txn, tenant_id).await {
        Ok(r) => ApiResponse::success(r, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = OptimizeRequest,
    path = "/api/finance/finance-v58/liquidity/optimize",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/liquidity/optimize"), (status = 500, description = "服务内部错误")),
)]
pub async fn optimize_liquidity_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<OptimizeRequest>,
) -> ApiResponse<Vec<OptimizationResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match LiquidityOptimizer::optimize_liquidity(&state.db, txn, tenant_id, req).await {
        Ok(r) => ApiResponse::success(r, "优化完成"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/liquidity/recommendations",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/liquidity/recommendations"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_recommendations_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<OptimizationResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match LiquidityOptimizer::get_recommendations(&state.db, txn, tenant_id).await {
        Ok(r) => ApiResponse::success(r, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = ExecuteActionRequest,
    path = "/api/finance/finance-v58/liquidity/action",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/liquidity/action"), (status = 500, description = "服务内部错误")),
)]
pub async fn execute_action_handler(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ExecuteActionRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    match LiquidityOptimizer::execute_action(&state.db, tenant_id, req).await {
        Ok(r) => ApiResponse::success(r, "操作执行成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/liquidity/targets",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/liquidity/targets"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_targets_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<LiquidityTarget>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match LiquidityOptimizer::get_targets(&state.db, txn, tenant_id).await {
        Ok(t) => ApiResponse::success(t, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:treasury:write"])),
    request_body = SetTargetRequest,
    path = "/api/finance/finance-v58/liquidity/target/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v58/liquidity/target/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn set_target_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<SetTargetRequest>,
) -> ApiResponse<LiquidityTarget> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id = get_tenant_id_from_claims(&claims);
    match LiquidityOptimizer::set_target(&state.db, txn, tenant_id, id, req).await {
        Ok(t) => ApiResponse::success(t, "目标设置成功"),
        Err(e) => map_treasury_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/liquidity/history",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/liquidity/history"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_optimization_history_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<OptimizationResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match LiquidityOptimizer::get_optimization_history(&state.db, txn, tenant_id).await {
        Ok(r) => ApiResponse::success(r, "查询成功"),
        Err(e) => map_treasury_err(e),
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        // --- Cash Pool Management ---
        .route(
            "/finance-v58/pool",
            axum::routing::post(create_pool_handler),
        )
        .route("/finance-v58/pools", axum::routing::get(list_pools_handler))
        .route(
            "/finance-v58/pool/{id}",
            axum::routing::get(get_pool_handler),
        )
        .route(
            "/finance-v58/pool/allocate",
            axum::routing::post(allocate_funds_handler),
        )
        .route(
            "/finance-v58/pool/transfer",
            axum::routing::post(transfer_handler),
        )
        .route(
            "/finance-v58/pool/{id}/balance",
            axum::routing::get(get_pool_balance_handler),
        )
        .route(
            "/finance-v58/pool/{id}/history",
            axum::routing::get(get_pool_history_handler),
        )
        .route(
            "/finance-v58/pool/consolidate",
            axum::routing::post(consolidate_cash_handler),
        )
        // --- Cash Flow Forecasting ---
        .route(
            "/finance-v58/forecast/scenario",
            axum::routing::post(create_scenario_handler),
        )
        .route(
            "/finance-v58/forecast/run",
            axum::routing::post(run_forecast_handler),
        )
        .route(
            "/finance-v58/forecast/{id}",
            axum::routing::get(get_forecast_handler),
        )
        .route(
            "/finance-v58/forecast/scenarios",
            axum::routing::get(list_scenarios_handler),
        )
        .route(
            "/finance-v58/forecast/compare",
            axum::routing::post(compare_scenarios_handler),
        )
        .route(
            "/finance-v58/forecast/summary",
            axum::routing::get(get_forecast_summary_handler),
        )
        .route(
            "/finance-v58/forecast/{id}/assumptions",
            axum::routing::put(update_assumptions_handler),
        )
        // --- Liquidity Optimization ---
        .route(
            "/finance-v58/liquidity/snapshot",
            axum::routing::get(get_liquidity_snapshot_handler),
        )
        .route(
            "/finance-v58/liquidity/optimize",
            axum::routing::post(optimize_liquidity_handler),
        )
        .route(
            "/finance-v58/liquidity/recommendations",
            axum::routing::get(get_recommendations_handler),
        )
        .route(
            "/finance-v58/liquidity/action",
            axum::routing::post(execute_action_handler),
        )
        .route(
            "/finance-v58/liquidity/targets",
            axum::routing::get(get_targets_handler),
        )
        .route(
            "/finance-v58/liquidity/target/{id}",
            axum::routing::put(set_target_handler),
        )
        .route(
            "/finance-v58/liquidity/history",
            axum::routing::get(get_optimization_history_handler),
        )
        // 批 41：资金池/流动性/资金预测路由统一挂 finance:treasury:read 细码（纵深防御；
        // 写端点在网关层 require_finance_write 已要求 finance:admin）
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:treasury:read"),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde_json::Value;

    fn d(v: f64) -> Decimal {
        v.to_string().parse::<Decimal>().unwrap_or(Decimal::ZERO)
    }

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn enum_pool_type() {
        roundtrip(&PoolType::Physical);
        roundtrip(&PoolType::Virtual);
        roundtrip(&PoolType::Notional);
    }

    #[test]
    fn enum_transfer_status() {
        roundtrip(&TransferStatus::Pending);
        roundtrip(&TransferStatus::Completed);
        roundtrip(&TransferStatus::Failed);
    }

    #[test]
    fn enum_forecast_type() {
        roundtrip(&ForecastType::ShortTerm);
        roundtrip(&ForecastType::MediumTerm);
        roundtrip(&ForecastType::LongTerm);
    }

    #[test]
    fn enum_cash_flow_item_type() {
        roundtrip(&CashFlowItemType::Inflow);
        roundtrip(&CashFlowItemType::Outflow);
    }

    #[test]
    fn enum_action_type() {
        roundtrip(&ActionType::Invest);
        roundtrip(&ActionType::Borrow);
        roundtrip(&ActionType::Transfer);
        roundtrip(&ActionType::Hedge);
    }

    #[test]
    fn enum_risk_level() {
        roundtrip(&RiskLevel::Low);
        roundtrip(&RiskLevel::Medium);
        roundtrip(&RiskLevel::High);
    }

    #[test]
    fn struct_cash_pool() {
        let v = CashPool {
            id: Uuid::new_v4(),
            name: "集团现金池".into(),
            pool_type: "physical".into(),
            currency: "CNY".into(),
            balance: d(1000000.0),
            entities: vec!["A".into(), "B".into()],
            created_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_pool_allocation() {
        let v = PoolAllocation {
            id: Uuid::new_v4(),
            pool_id: Uuid::new_v4(),
            entity_id: "Entity-A".into(),
            amount: d(500000.0),
            percentage: 50.0,
            allocated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_pool_transfer() {
        let v = PoolTransfer {
            id: Uuid::new_v4(),
            from_pool: Uuid::new_v4(),
            to_pool: Uuid::new_v4(),
            amount: d(100000.0),
            currency: "CNY".into(),
            reference: "TR-001".into(),
            status: "completed".into(),
            created_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_forecast_scenario() {
        let v = ForecastScenario {
            id: Uuid::new_v4(),
            name: "Q1预测".into(),
            scenario_type: "medium_term".into(),
            horizon_days: 90,
            assumptions: Some(serde_json::json!({"growth":0.1})),
            confidence: 0.85,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_forecast_result() {
        let v = ForecastResult {
            id: Uuid::new_v4(),
            scenario_id: Uuid::new_v4(),
            date: NaiveDate::from_ymd_opt(2024, 1, 15).unwrap(),
            inflow: 100000.0,
            outflow: 80000.0,
            net: 20000.0,
            closing_balance: d(520000.0),
            confidence_interval: Some(serde_json::json!({"lower":18000,"upper":22000})),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_cash_flow_item() {
        let v = CashFlowItem {
            id: Uuid::new_v4(),
            scenario_id: Uuid::new_v4(),
            item_date: NaiveDate::from_ymd_opt(2024, 2, 1).unwrap(),
            item_type: "inflow".into(),
            category: "sales".into(),
            amount: 50000.0,
            counterparty: Some("客户A".into()),
            probability: 0.9,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_liquidity_target() {
        let v = LiquidityTarget {
            id: Uuid::new_v4(),
            entity_id: "Entity-A".into(),
            min_balance: d(100000.0),
            max_balance: d(500000.0),
            target_balance: d(300000.0),
            currency: "CNY".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_optimization_result() {
        let v = OptimizationResult {
            id: Uuid::new_v4(),
            entity_id: "Entity-A".into(),
            recommended_actions: Some(serde_json::json!([{"type":"invest"}])),
            projected_savings: 5000.0,
            risk_level: "low".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_action() {
        let v = Action {
            action_type: "invest".into(),
            amount: 100000.0,
            reason: "闲置资金投资".into(),
            expected_return: 0.03,
            risk: "low".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_allocation_item() {
        let v = AllocationItem {
            entity_id: "Entity-A".into(),
            amount: d(50000.0),
            percentage: Some(50.0),
        };
        roundtrip(&v);
    }

    // ========== Pure function unit tests (additional) ==========

    // --- Enum as_str/from_str roundtrips ---
    #[test]
    fn pool_type_as_str_from_str_roundtrip() {
        for v in [PoolType::Physical, PoolType::Virtual, PoolType::Notional] {
            let s = v.as_str();
            assert_eq!(PoolType::from_str(s), v);
        }
        assert_eq!(PoolType::from_str("unknown"), PoolType::Physical);
    }

    #[test]
    fn transfer_status_as_str_from_str_roundtrip() {
        for v in [
            TransferStatus::Pending,
            TransferStatus::Completed,
            TransferStatus::Failed,
        ] {
            let s = v.as_str();
            assert_eq!(TransferStatus::from_str(s), Some(v.clone()));
        }
        assert_eq!(
            TransferStatus::from_str("unknown"),
            None,
            "未知状态必须拒绝，不能静默回退 pending"
        );
        assert_eq!(TransferStatus::from_str(""), None);
    }

    #[test]
    fn forecast_type_as_str_from_str_roundtrip() {
        for v in [
            ForecastType::ShortTerm,
            ForecastType::MediumTerm,
            ForecastType::LongTerm,
        ] {
            let s = v.as_str();
            assert_eq!(ForecastType::from_str(s), v);
        }
        assert_eq!(ForecastType::from_str("unknown"), ForecastType::MediumTerm);
    }

    #[test]
    fn cash_flow_item_type_as_str() {
        assert_eq!(CashFlowItemType::Inflow.as_str(), "inflow");
        assert_eq!(CashFlowItemType::Outflow.as_str(), "outflow");
    }

    #[test]
    fn action_type_as_str_from_str_roundtrip() {
        for v in [
            ActionType::Invest,
            ActionType::Borrow,
            ActionType::Transfer,
            ActionType::Hedge,
        ] {
            let s = v.as_str();
            assert_eq!(ActionType::from_str(s), v);
        }
        assert_eq!(ActionType::from_str("unknown"), ActionType::Invest);
    }

    #[test]
    fn risk_level_as_str() {
        assert_eq!(RiskLevel::Low.as_str(), "low");
        assert_eq!(RiskLevel::Medium.as_str(), "medium");
        assert_eq!(RiskLevel::High.as_str(), "high");
    }

    // --- CashFlowPredictor::compute_daily_cash_flow ---
    #[test]
    fn compute_daily_cash_flow_day_zero_base_values() {
        let (inflow, outflow) = CashFlowPredictor::compute_daily_cash_flow(
            0,
            0.0,
            0.0,
            "medium_term",
            100_000.0,
            80_000.0,
        );
        // base_inflow=100000 * (1+0)^0=1 * inflow_mult=1.0 + season(0)=100000
        // base_outflow=80000 * 1 * 1 * 1.0 + 0 = 80000
        assert!((inflow - 100_000.0).abs() < 1e-6);
        assert!((outflow - 80_000.0).abs() < 1e-6);
    }

    #[test]
    fn compute_daily_cash_flow_short_term_inflow_multiplier() {
        let (inflow, _) = CashFlowPredictor::compute_daily_cash_flow(
            0,
            0.0,
            0.0,
            "short_term",
            100_000.0,
            80_000.0,
        );
        // 100000 * 1 * 1 * 1.05 + 0 = 105000
        assert!((inflow - 105_000.0).abs() < 1e-6);
    }

    #[test]
    fn compute_daily_cash_flow_long_term_multipliers() {
        let (inflow, outflow) = CashFlowPredictor::compute_daily_cash_flow(
            0,
            0.0,
            0.0,
            "long_term",
            100_000.0,
            80_000.0,
        );
        // inflow: 100000 * 1.10 = 110000
        // outflow: 80000 * 1.05 = 84000
        assert!((inflow - 110_000.0).abs() < 1e-6);
        assert!((outflow - 84_000.0).abs() < 1e-6);
    }

    #[test]
    fn compute_daily_cash_flow_growth_applies() {
        let (inflow_day0, _) = CashFlowPredictor::compute_daily_cash_flow(
            0,
            0.05,
            0.0,
            "medium_term",
            100_000.0,
            80_000.0,
        );
        let (inflow_day1, _) = CashFlowPredictor::compute_daily_cash_flow(
            1,
            0.05,
            0.0,
            "medium_term",
            100_000.0,
            80_000.0,
        );
        // day1 should be higher due to growth
        assert!(inflow_day1 > inflow_day0);
    }

    // --- CashFlowPredictor::compute_confidence_interval ---
    #[test]
    fn compute_confidence_interval_basic() {
        let ci = CashFlowPredictor::compute_confidence_interval(100_000.0, 80_000.0, 0.9);
        let net = 100_000.0 - 80_000.0; // 20000
        let margin = net * (1.0 - 0.9); // 2000
        assert_eq!(ci["lower_bound"], serde_json::json!(net - margin));
        assert_eq!(ci["upper_bound"], serde_json::json!(net + margin));
        assert_eq!(ci["confidence_level"], serde_json::json!(0.9));
    }

    #[test]
    fn compute_confidence_interval_clamps_confidence() {
        // confidence < 0.1 should be clamped to 0.1
        let ci = CashFlowPredictor::compute_confidence_interval(100.0, 0.0, 0.01);
        let net = 100.0;
        let margin = net * (1.0 - 0.1); // 90.0
        assert_eq!(ci["lower_bound"], serde_json::json!(net - margin));
        assert_eq!(ci["upper_bound"], serde_json::json!(net + margin));
    }

    #[test]
    fn compute_confidence_interval_high_confidence_small_margin() {
        let ci_low = CashFlowPredictor::compute_confidence_interval(1000.0, 0.0, 0.5);
        let ci_high = CashFlowPredictor::compute_confidence_interval(1000.0, 0.0, 0.99);
        // higher confidence => smaller margin => narrower interval
        let lo_diff = (ci_low["upper_bound"].as_f64().unwrap()
            - ci_low["lower_bound"].as_f64().unwrap())
        .abs();
        let hi_diff = (ci_high["upper_bound"].as_f64().unwrap()
            - ci_high["lower_bound"].as_f64().unwrap())
        .abs();
        assert!(hi_diff < lo_diff);
    }

    // --- LiquidityOptimizer::generate_actions ---
    fn target(min: f64, max: f64, t: f64) -> LiquidityTarget {
        LiquidityTarget {
            id: Uuid::new_v4(),
            entity_id: "E1".into(),
            min_balance: d(min),
            max_balance: d(max),
            target_balance: d(t),
            currency: "CNY".into(),
        }
    }

    #[test]
    fn generate_actions_excess_invest_and_transfer() {
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        let actions = LiquidityOptimizer::generate_actions(600_000.0, &tgt);
        // current > max => invest + transfer
        assert!(actions.iter().any(|a| a.action_type == "invest"));
        assert!(actions.iter().any(|a| a.action_type == "transfer"));
    }

    #[test]
    fn generate_actions_deficit_borrow() {
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        let actions = LiquidityOptimizer::generate_actions(50_000.0, &tgt);
        // current < min => borrow
        assert!(actions.iter().any(|a| a.action_type == "borrow"));
    }

    #[test]
    fn generate_actions_within_range_near_target_default_invest() {
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        let actions = LiquidityOptimizer::generate_actions(305_000.0, &tgt);
        // within range, close to target => default invest (no borrow since |diff| < 10%)
        assert!(actions.iter().any(|a| a.action_type == "invest"));
        assert!(!actions.iter().any(|a| a.action_type == "borrow"));
    }

    #[test]
    fn generate_actions_within_range_far_above_target_invists_excess() {
        // 余额在 [min,max] 内但高于目标 >10%：此前误判为「对冲汇率风险」，
        // 该分支拿不到任何币种敞口信息，正确处置是把超出目标的钱投出去。
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        // |350000 - 300000| = 50000 > 30000 (10% of 300000)
        let actions = LiquidityOptimizer::generate_actions(350_000.0, &tgt);
        let invest = actions
            .iter()
            .find(|a| a.action_type == "invest")
            .expect("应给出投资超出部分的建议");
        assert!((invest.amount - 50_000.0).abs() < 1e-6);
        assert!(
            !actions.iter().any(|a| a.action_type == "hedge"),
            "无币种敞口信息时不应输出外汇套保建议"
        );
    }

    #[test]
    fn generate_actions_within_range_far_below_target_borrows_shortfall() {
        // 余额在 [min,max] 内但低于目标 >10%：应融资补足，而非对冲。
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        // 200000 低于目标 300000，缺口 100000 > 30000
        let actions = LiquidityOptimizer::generate_actions(200_000.0, &tgt);
        let borrow = actions
            .iter()
            .find(|a| a.action_type == "borrow")
            .expect("应给出融资补足建议");
        assert!((borrow.amount - 100_000.0).abs() < 1e-6);
        assert!(!actions.iter().any(|a| a.action_type == "hedge"));
    }

    #[test]
    fn compute_confidence_interval_negative_net_keeps_bounds_ordered() {
        // 净额为负时 margin 必须取绝对值，否则 lower > upper。
        let ci = CashFlowPredictor::compute_confidence_interval(80_000.0, 100_000.0, 0.9);
        let lower = ci["lower_bound"].as_f64().unwrap();
        let upper = ci["upper_bound"].as_f64().unwrap();
        assert!(lower < upper, "lower={lower} 应小于 upper={upper}");
        assert!((ci["confidence_level"].as_f64().unwrap() - 0.9).abs() < 1e-12);
    }

    // --- LiquidityOptimizer::calculate_projected_savings ---
    #[test]
    fn calculate_projected_savings_sums_expected_returns() {
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        let actions = vec![
            Action {
                action_type: "invest".into(),
                amount: 100.0,
                reason: "".into(),
                expected_return: 500.0,
                risk: "low".into(),
            },
            Action {
                action_type: "transfer".into(),
                amount: 200.0,
                reason: "".into(),
                expected_return: 300.0,
                risk: "low".into(),
            },
        ];
        let savings = LiquidityOptimizer::calculate_projected_savings(&actions, 400_000.0, &tgt);
        // 500 + 300 = 800, current < max so no extra
        assert!((savings - 800.0).abs() < 1e-9);
    }

    #[test]
    fn calculate_projected_savings_excess_bonus() {
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        let actions = vec![Action {
            action_type: "invest".into(),
            amount: 100.0,
            reason: "".into(),
            expected_return: 0.0,
            risk: "low".into(),
        }];
        // current=600000 > max=500000 => extra (600000-500000)*0.03 = 3000
        let savings = LiquidityOptimizer::calculate_projected_savings(&actions, 600_000.0, &tgt);
        assert!((savings - 3_000.0).abs() < 1e-9);
    }

    #[test]
    fn calculate_projected_savings_empty_actions_zero_when_no_excess() {
        let tgt = target(100_000.0, 500_000.0, 300_000.0);
        let savings = LiquidityOptimizer::calculate_projected_savings(&[], 200_000.0, &tgt);
        assert!((savings - 0.0).abs() < 1e-9);
    }

    // --- LiquidityOptimizer::assess_risk ---
    #[test]
    fn assess_risk_no_borrow_no_hedge_low() {
        let actions = vec![
            Action {
                action_type: "invest".into(),
                amount: 500.0,
                reason: "".into(),
                expected_return: 0.0,
                risk: "low".into(),
            },
            Action {
                action_type: "transfer".into(),
                amount: 500.0,
                reason: "".into(),
                expected_return: 0.0,
                risk: "low".into(),
            },
        ];
        assert_eq!(LiquidityOptimizer::assess_risk(&actions), RiskLevel::Low);
    }

    #[test]
    fn assess_risk_has_hedge_medium() {
        let actions = vec![Action {
            action_type: "hedge".into(),
            amount: 500.0,
            reason: "".into(),
            expected_return: 0.0,
            risk: "low".into(),
        }];
        assert_eq!(LiquidityOptimizer::assess_risk(&actions), RiskLevel::Medium);
    }

    #[test]
    fn assess_risk_borrow_small_amount_medium() {
        let actions = vec![Action {
            action_type: "borrow".into(),
            amount: 500.0,
            reason: "".into(),
            expected_return: 0.0,
            risk: "medium".into(),
        }];
        assert_eq!(LiquidityOptimizer::assess_risk(&actions), RiskLevel::Medium);
    }

    #[test]
    fn assess_risk_borrow_high_amount_high() {
        let actions = vec![Action {
            action_type: "borrow".into(),
            amount: 2_000_000.0,
            reason: "".into(),
            expected_return: 0.0,
            risk: "medium".into(),
        }];
        assert_eq!(LiquidityOptimizer::assess_risk(&actions), RiskLevel::High);
    }

    #[test]
    fn assess_risk_empty_actions_low() {
        let actions: Vec<Action> = vec![];
        assert_eq!(LiquidityOptimizer::assess_risk(&actions), RiskLevel::Low);
    }
}

#[cfg(test)]
mod db_values_tests {
    use super::*;

    #[test]
    fn db_values_match_db_check() {
        assert_eq!(
            TransferStatus::DB_VALUES,
            ["pending", "completed", "failed"]
        );
        for v in TransferStatus::DB_VALUES {
            assert!(
                TransferStatus::ALL.iter().any(|s| s.as_str() == *v),
                "DB_VALUES 中的 {v} 没有对应枚举变体"
            );
        }
    }
}
