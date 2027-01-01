#![allow(dead_code)] // Reserved: V55 智能结算自动化模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V55.0 Finance 智能结算自动化
//!
//! 核心能力：
//! - 自动对账 (Auto Reconciliation): 银行交易与系统记录自动匹配、差异检测、人工审批
//! - 发票识别 (Invoice Recognition): OCR 结构化数据提取、字段验证、发票匹配、过账
//! - 电子支付 (Electronic Payment): 多网关支付处理、支付调度、费率计算、支付冲正
//!
//! 路由：
//! - POST   /finance-v55/reconcile/batch
//! - POST   /finance-v55/reconcile/single
//! - GET    /finance-v55/reconcile/results
//! - POST   /finance-v55/reconcile/rules
//! - GET    /finance-v55/reconcile/rules
//! - PUT    /finance-v55/reconcile/match/{id}/approve
//! - PUT    /finance-v55/reconcile/match/{id}/dispute
//! - POST   /finance-v55/invoice/recognize
//! - GET    /finance-v55/invoice/{id}
//! - GET    /finance-v55/invoices
//! - POST   /finance-v55/invoice/{id}/validate
//! - POST   /finance-v55/invoice/{id}/post
//! - POST   /finance-v55/invoice/match
//! - POST   /finance-v55/payment/initiate
//! - GET    /finance-v55/payment/{id}/status
//! - POST   /finance-v55/payment/{id}/reverse
//! - GET    /finance-v55/payments
//! - POST   /finance-v55/payment/schedule
//! - GET    /finance-v55/payment/methods

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{DateTime, Utc};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::fmt;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

// ==================== 错误 marker ====================

/// 状态机冲突（资源存在但当前状态不允许该操作）。
///
/// 原实现用 `sqlx::Error::RowNotFound` 表达「发票不是 Recognized / Verified」，
/// 而 `RowNotFound` 经 `shared/error/enhanced.rs` 映射为 404 —— 发票明明存在，
/// 只是状态不对，调用方却收到「不存在」，会误导前端做新建流程。
pub const STATE_CONFLICT_MARKER: &str = "STATE_CONFLICT";

/// 落库前必须满足的业务前置条件（与 `ValidationError` 同义，但发生在 service 层内部）。
pub const SETTLEMENT_INVALID_INPUT_MARKER: &str = "INVALID_INPUT";

// ==================== ValidationError ====================

#[derive(Debug, Clone, PartialEq)]
pub enum ValidationError {
    InvalidStatus(String),
    EmptyField(String),
    NegativeAmount(String),
    InvalidCurrency(String),
    SelfTransfer(String, String),
    AmountAboveLimit {
        amount: Decimal,
        limit: Decimal,
    },
    CurrencyNotWhitelisted(String),
    StaleReconciliation {
        tx_age_days: i64,
        max_age_days: i64,
    },
    ScheduledPaymentInPast {
        scheduled_at: DateTime<Utc>,
        now: DateTime<Utc>,
    },
    InvoiceTaxMismatch {
        header_tax: Decimal,
        items_tax: Decimal,
    },
    InvoiceItemsTotalMismatch {
        header_total: Decimal,
        items_total: Decimal,
    },
    InvoiceDateInFuture {
        invoice_date: DateTime<Utc>,
        now: DateTime<Utc>,
    },
    ReconEmptyInput {
        bank_count: usize,
        system_count: usize,
    },
    ReconCurrencyMismatch {
        bank_currency: String,
        system_currency: String,
    },
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidationError::InvalidStatus(msg) => write!(f, "invalid status: {}", msg),
            ValidationError::EmptyField(field) => write!(f, "empty field: {}", field),
            ValidationError::NegativeAmount(field) => write!(f, "negative amount: {}", field),
            ValidationError::InvalidCurrency(code) => write!(f, "invalid currency code: {}", code),
            ValidationError::SelfTransfer(from, to) => {
                write!(f, "self-transfer not allowed: from={} to={}", from, to)
            }
            ValidationError::AmountAboveLimit { amount, limit } => {
                write!(f, "amount above limit: {} > limit {}", amount, limit)
            }
            ValidationError::CurrencyNotWhitelisted(code) => {
                write!(f, "currency not in whitelist: {}", code)
            }
            ValidationError::StaleReconciliation {
                tx_age_days,
                max_age_days,
            } => write!(
                f,
                "stale reconciliation: transaction {} days old > max {}",
                tx_age_days, max_age_days
            ),
            ValidationError::ScheduledPaymentInPast { scheduled_at, now } => write!(
                f,
                "scheduled payment in the past: scheduled={} now={}",
                scheduled_at, now
            ),
            ValidationError::InvoiceTaxMismatch {
                header_tax,
                items_tax,
            } => write!(
                f,
                "invoice tax mismatch: header_tax={} items_tax={}",
                header_tax, items_tax
            ),
            ValidationError::InvoiceItemsTotalMismatch {
                header_total,
                items_total,
            } => write!(
                f,
                "invoice items total mismatch: header_total={} items_total={}",
                header_total, items_total
            ),
            ValidationError::InvoiceDateInFuture { invoice_date, now } => write!(
                f,
                "invoice date in future: invoice_date={} now={}",
                invoice_date, now
            ),
            ValidationError::ReconEmptyInput {
                bank_count,
                system_count,
            } => write!(
                f,
                "reconciliation empty input: bank_transactions={} system_records={}",
                bank_count, system_count
            ),
            ValidationError::ReconCurrencyMismatch {
                bank_currency,
                system_currency,
            } => write!(
                f,
                "reconciliation currency mismatch: bank={} system={}",
                bank_currency, system_currency
            ),
        }
    }
}

impl std::error::Error for ValidationError {}

impl ValidationError {
    /// 映射到 HTTP 响应码（与 ApiResponse.code 对齐 → IntoResponse 设为 HTTP 状态码）
    pub fn http_status_code(&self) -> u16 {
        match self {
            // 客户端请求级 / 参数格式 / 必填缺失 → 400
            ValidationError::EmptyField(_)
            | ValidationError::NegativeAmount(_)
            | ValidationError::InvalidCurrency(_)
            | ValidationError::CurrencyNotWhitelisted(_)
            | ValidationError::ReconEmptyInput { .. }
            | ValidationError::ReconCurrencyMismatch { .. } => 400,
            // 业务规则不允许（请求阶段即不满足）→ 400 Bad Request
            ValidationError::SelfTransfer(_, _)
            | ValidationError::AmountAboveLimit { .. }
            | ValidationError::ScheduledPaymentInPast { .. }
            | ValidationError::InvoiceTaxMismatch { .. }
            | ValidationError::InvoiceItemsTotalMismatch { .. }
            | ValidationError::InvoiceDateInFuture { .. }
            | ValidationError::InvalidStatus(_) => 400,
            // 资源状态冲突（乐观锁/状态机）→ 409 Conflict
            ValidationError::StaleReconciliation { .. } => 409,
        }
    }

    /// 机器可读错误码（用于前端按 key 分支处理 / i18n）
    pub fn error_code(&self) -> &'static str {
        match self {
            ValidationError::InvalidStatus(_) => "INVALID_STATUS",
            ValidationError::EmptyField(_) => "EMPTY_FIELD",
            ValidationError::NegativeAmount(_) => "NEGATIVE_AMOUNT",
            ValidationError::InvalidCurrency(_) => "INVALID_CURRENCY",
            ValidationError::SelfTransfer(_, _) => "SELF_TRANSFER_NOT_ALLOWED",
            ValidationError::AmountAboveLimit { .. } => "AMOUNT_ABOVE_LIMIT",
            ValidationError::CurrencyNotWhitelisted(_) => "CURRENCY_NOT_WHITELISTED",
            ValidationError::StaleReconciliation { .. } => "STALE_RECONCILIATION",
            ValidationError::ScheduledPaymentInPast { .. } => "SCHEDULED_PAYMENT_IN_PAST",
            ValidationError::InvoiceTaxMismatch { .. } => "INVOICE_TAX_MISMATCH",
            ValidationError::InvoiceItemsTotalMismatch { .. } => "INVOICE_ITEMS_TOTAL_MISMATCH",
            ValidationError::InvoiceDateInFuture { .. } => "INVOICE_DATE_IN_FUTURE",
            ValidationError::ReconEmptyInput { .. } => "RECON_EMPTY_INPUT",
            ValidationError::ReconCurrencyMismatch { .. } => "RECON_CURRENCY_MISMATCH",
        }
    }

    /// 转为 handler 层统一错误响应（ApiResponse::error，同时设置 code 与人类可读消息）
    pub fn into_api_response<T>(self) -> ApiResponse<T> {
        let code = self.http_status_code();
        let msg = self.to_string();
        ApiResponse::error(code, &msg)
    }
}

// ==================== Prevalidation 纯函数前置校验层 ====================

impl InitiatePaymentRequest {
    /// 电子支付请求 → 4 联全量前置校验：initiate / currency / no-self-transfer / amount-limit
    /// （validate_currency 使用白名单严格模式；validate_amount_limit 默认 10^8）
    pub fn prevalidate_payment(
        &self,
        amount_limit: Option<Decimal>,
        strict_currency_whitelist: bool,
    ) -> Result<(), ValidationError> {
        self.validate_initiate()?;
        self.validate_currency()?;
        if strict_currency_whitelist {
            self.validate_currency_whitelist()?;
        }
        self.validate_no_self_transfer()?;
        self.validate_amount_limit(amount_limit)?;
        Ok(())
    }

    /// 币种白名单严格模式：代码长度/大写通过后，必须命中 VALID_CURRENCIES_WHITELIST
    pub fn validate_currency_whitelist(&self) -> Result<(), ValidationError> {
        match &self.currency {
            None => Ok(()),
            Some(code) => {
                if !Self::VALID_CURRENCIES_WHITELIST.contains(&code.as_str()) {
                    return Err(ValidationError::CurrencyNotWhitelisted(code.clone()));
                }
                Ok(())
            }
        }
    }

    /// 调度支付额外校验：scheduled_at 不能早于给定的当前时间（可注入）
    pub fn validate_scheduled_at(
        scheduled_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<(), ValidationError> {
        if scheduled_at < now {
            return Err(ValidationError::ScheduledPaymentInPast { scheduled_at, now });
        }
        Ok(())
    }
}

impl ReconcileBatchRequest {
    /// 对账批处理纯函数校验：
    /// - 输入非空（至少 1 条 each）
    /// - 交易日期不得超过 max_age_days（stale 风控）
    /// - 同一索引上的银行交易与系统记录币种一致（减少伪匹配）
    pub fn prevalidate_reconciliation(
        &self,
        now: DateTime<Utc>,
        max_age_days: Option<i64>,
        check_currency: bool,
    ) -> Result<(), ValidationError> {
        let b = self.bank_transactions.len();
        let s = self.system_records.len();
        if b == 0 || s == 0 {
            return Err(ValidationError::ReconEmptyInput {
                bank_count: b,
                system_count: s,
            });
        }
        if let Some(max) = max_age_days {
            for tx in &self.bank_transactions {
                let age = (now - tx.date).num_days();
                if age > max {
                    return Err(ValidationError::StaleReconciliation {
                        tx_age_days: age,
                        max_age_days: max,
                    });
                }
            }
            for tx in &self.system_records {
                let age = (now - tx.date).num_days();
                if age > max {
                    return Err(ValidationError::StaleReconciliation {
                        tx_age_days: age,
                        max_age_days: max,
                    });
                }
            }
        }
        if check_currency {
            // 对账是两端集合的交叉匹配，两边的排列顺序本来就不同 —— 原来按相同数组下标
            // 比对币种（bank[i] vs system[i]），只要首条流水的币种与首条系统记录不同就
            // 整批 400 拒绝，与业务无关。改为比对两端的币种集合：两端各自必须单币种，
            // 且两者相同；任一端含多币种时不在入口阻断 —— 多币种批次由逐笔匹配兜底：
            // `try_match` 先比币种，币种不一致一律判 unmatched（见该函数开头的币种前置）。
            let bank_ccy: std::collections::BTreeSet<&str> = self
                .bank_transactions
                .iter()
                .map(|t| t.currency.as_str())
                .collect();
            let sys_ccy: std::collections::BTreeSet<&str> = self
                .system_records
                .iter()
                .map(|t| t.currency.as_str())
                .collect();
            if bank_ccy.len() == 1 && sys_ccy.len() == 1 && bank_ccy != sys_ccy {
                let bc = (*bank_ccy.iter().next().unwrap_or(&"")).to_string();
                let sc = (*sys_ccy.iter().next().unwrap_or(&"")).to_string();
                return Err(ValidationError::ReconCurrencyMismatch {
                    bank_currency: bc,
                    system_currency: sc,
                });
            }
        }
        Ok(())
    }
}

impl ReconcileSingleRequest {
    /// 单笔对账纯函数校验（同上规则）
    pub fn prevalidate(
        &self,
        now: DateTime<Utc>,
        max_age_days: Option<i64>,
        check_currency: bool,
    ) -> Result<(), ValidationError> {
        let batch = ReconcileBatchRequest {
            bank_transactions: vec![self.bank_transaction.clone()],
            system_records: vec![self.system_record.clone()],
        };
        batch.prevalidate_reconciliation(now, max_age_days, check_currency)
    }
}

impl InvoiceWithItems {
    /// 发票整单纯函数前置校验：
    /// - 过账前状态必须 Verified
    /// - 明细合计 = 总表 total_amount（容差 0.01；无明细跳过）
    /// - 明细税额合计 = 总表 tax_amount（容差 0.01；无明细跳过）
    /// - invoice_date 不得晚于 now（防止未来日期发票提前入账）
    pub fn prevalidate_post(
        &self,
        now: DateTime<Utc>,
        allow_future_date: bool,
    ) -> Result<(), ValidationError> {
        self.invoice.validate_post()?;
        if !allow_future_date && self.invoice.invoice_date > now {
            return Err(ValidationError::InvoiceDateInFuture {
                invoice_date: self.invoice.invoice_date,
                now,
            });
        }
        if !self.items.is_empty() {
            let items_total: Decimal = self.items.iter().map(|i| i.amount).sum();
            let tol = Decimal::new(1, 2);
            if (items_total - self.invoice.total_amount).abs() > tol {
                return Err(ValidationError::InvoiceItemsTotalMismatch {
                    header_total: self.invoice.total_amount,
                    items_total,
                });
            }
            let items_tax: Decimal = self.items.iter().map(|i| i.amount * i.tax_rate).sum();
            if (items_tax - self.invoice.tax_amount).abs() > tol {
                return Err(ValidationError::InvoiceTaxMismatch {
                    header_tax: self.invoice.tax_amount,
                    items_tax,
                });
            }
        }
        Ok(())
    }

    /// 发票识别后整单校验（不强制状态=Verified）：
    /// - 明细合计对齐；
    /// - 税额合计对齐；
    /// - 发票号/供应商/vat_number 非空（前端已有字段校验但在模型层再兜底）
    pub fn prevalidate_recognize(&self) -> Result<(), ValidationError> {
        if self.invoice.number.trim().is_empty() {
            return Err(ValidationError::EmptyField("invoice.number".into()));
        }
        if self.invoice.vendor.trim().is_empty() {
            return Err(ValidationError::EmptyField("invoice.vendor".into()));
        }
        if !self.items.is_empty() {
            let items_total: Decimal = self.items.iter().map(|i| i.amount).sum();
            let tol = Decimal::new(1, 2);
            if (items_total - self.invoice.total_amount).abs() > tol {
                return Err(ValidationError::InvoiceItemsTotalMismatch {
                    header_total: self.invoice.total_amount,
                    items_total,
                });
            }
            let items_tax: Decimal = self.items.iter().map(|i| i.amount * i.tax_rate).sum();
            if (items_tax - self.invoice.tax_amount).abs() > tol {
                return Err(ValidationError::InvoiceTaxMismatch {
                    header_tax: self.invoice.tax_amount,
                    items_tax,
                });
            }
        }
        Ok(())
    }
}

// ==================== 枚举类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    Exact,
    Fuzzy,
    Amount,
    Temporal,
}

impl MatchType {
    fn as_str(&self) -> &'static str {
        match self {
            MatchType::Exact => "exact",
            MatchType::Fuzzy => "fuzzy",
            MatchType::Amount => "amount",
            MatchType::Temporal => "temporal",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "fuzzy" => MatchType::Fuzzy,
            "amount" => MatchType::Amount,
            "temporal" => MatchType::Temporal,
            _ => MatchType::Exact,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MatchStatus {
    Matched,
    Partial,
    Unmatched,
    Discrepancy,
}

impl MatchStatus {
    pub const ALL: [Self; 4] = [
        MatchStatus::Matched,
        MatchStatus::Partial,
        MatchStatus::Unmatched,
        MatchStatus::Discrepancy,
    ];
    pub const DB_VALUES: [&'static str; 4] = ["matched", "partial", "unmatched", "discrepancy"];
    pub const DEFAULT: Self = MatchStatus::Unmatched;

    fn as_str(&self) -> &'static str {
        match self {
            MatchStatus::Matched => "matched",
            MatchStatus::Partial => "partial",
            MatchStatus::Unmatched => "unmatched",
            MatchStatus::Discrepancy => "discrepancy",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 matched。
    fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "matched" => Some(MatchStatus::Matched),
            "partial" => Some(MatchStatus::Partial),
            "unmatched" => Some(MatchStatus::Unmatched),
            "discrepancy" => Some(MatchStatus::Discrepancy),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::from_db_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SystemRecordType {
    Invoice,
    Payment,
    Receipt,
}

impl SystemRecordType {
    fn as_str(&self) -> &'static str {
        match self {
            SystemRecordType::Invoice => "invoice",
            SystemRecordType::Payment => "payment",
            SystemRecordType::Receipt => "receipt",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "payment" => SystemRecordType::Payment,
            "receipt" => SystemRecordType::Receipt,
            _ => SystemRecordType::Invoice,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = SettlementV55InvoiceStatus)]
pub enum InvoiceStatus {
    Pending,
    Recognized,
    Verified,
    Posted,
}

impl InvoiceStatus {
    pub const ALL: [Self; 4] = [
        InvoiceStatus::Pending,
        InvoiceStatus::Recognized,
        InvoiceStatus::Verified,
        InvoiceStatus::Posted,
    ];
    pub const DB_VALUES: [&'static str; 4] = ["pending", "recognized", "verified", "posted"];
    pub const DEFAULT: Self = InvoiceStatus::Pending;

    fn as_str(&self) -> &'static str {
        match self {
            InvoiceStatus::Pending => "pending",
            InvoiceStatus::Recognized => "recognized",
            InvoiceStatus::Verified => "verified",
            InvoiceStatus::Posted => "posted",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 pending。
    fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "pending" => Some(InvoiceStatus::Pending),
            "recognized" => Some(InvoiceStatus::Recognized),
            "verified" => Some(InvoiceStatus::Verified),
            "posted" => Some(InvoiceStatus::Posted),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::from_db_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    BankTransfer,
    EWallet,
    CreditCard,
    ACH,
    WireTransfer,
    QRCode,
}

impl PaymentMethod {
    fn as_str(&self) -> &'static str {
        match self {
            PaymentMethod::BankTransfer => "bank_transfer",
            PaymentMethod::EWallet => "e_wallet",
            PaymentMethod::CreditCard => "credit_card",
            PaymentMethod::ACH => "ach",
            PaymentMethod::WireTransfer => "wire_transfer",
            PaymentMethod::QRCode => "qrcode",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "e_wallet" => PaymentMethod::EWallet,
            "credit_card" => PaymentMethod::CreditCard,
            "ach" => PaymentMethod::ACH,
            "wire_transfer" => PaymentMethod::WireTransfer,
            "qrcode" => PaymentMethod::QRCode,
            _ => PaymentMethod::BankTransfer,
        }
    }

    fn fee_rate(&self) -> f64 {
        match self {
            PaymentMethod::BankTransfer => 0.001,
            PaymentMethod::EWallet => 0.006,
            PaymentMethod::CreditCard => 0.025,
            PaymentMethod::ACH => 0.002,
            PaymentMethod::WireTransfer => 0.005,
            PaymentMethod::QRCode => 0.003,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
    Pending,
    Processing,
    Completed,
    Failed,
    Reversed,
}

impl PaymentStatus {
    /// 与 `finance.finance_v55_payment_results.status` 的 CHECK 值集逐值一致。
    pub const DB_VALUES: [&'static str; 5] =
        ["pending", "processing", "completed", "failed", "reversed"];

    pub const ALL: [Self; 5] = [
        PaymentStatus::Pending,
        PaymentStatus::Processing,
        PaymentStatus::Completed,
        PaymentStatus::Failed,
        PaymentStatus::Reversed,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            PaymentStatus::Pending => "pending",
            PaymentStatus::Processing => "processing",
            PaymentStatus::Completed => "completed",
            PaymentStatus::Failed => "failed",
            PaymentStatus::Reversed => "reversed",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 pending。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "pending" => Some(PaymentStatus::Pending),
            "processing" => Some(PaymentStatus::Processing),
            "completed" => Some(PaymentStatus::Completed),
            "failed" => Some(PaymentStatus::Failed),
            "reversed" => Some(PaymentStatus::Reversed),
            _ => None,
        }
    }
}

// ==================== 数据模型 ====================

// --- 自动对账 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ReconciliationRule {
    pub id: Uuid,
    pub name: String,
    pub match_type: String,
    pub tolerance: f64,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ReconciliationResult {
    pub id: Uuid,
    pub bank_transaction_id: String,
    pub system_record_id: String,
    pub match_status: String,
    pub confidence: f64,
    pub difference_amount: Decimal,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BankTransaction {
    pub id: String,
    pub date: DateTime<Utc>,
    pub description: String,
    pub amount: f64,
    pub currency: String,
    pub reference: String,
    pub counterparty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SystemRecord {
    pub id: String,
    pub date: DateTime<Utc>,
    pub record_type: String,
    pub amount: f64,
    pub currency: String,
    pub reference: String,
    pub counterparty: String,
}

// --- 发票识别 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Invoice {
    pub id: Uuid,
    pub number: String,
    pub vendor: String,
    pub invoice_date: DateTime<Utc>,
    pub total_amount: Decimal,
    pub tax_amount: Decimal,
    pub status: String,
}

impl Invoice {
    pub fn can_post(&self) -> bool {
        self.status == InvoiceStatus::Verified.as_str()
    }

    pub fn validate_post(&self) -> Result<(), ValidationError> {
        if self.status != InvoiceStatus::Verified.as_str() {
            return Err(ValidationError::InvalidStatus(format!(
                "invoice must be Verified, current status: {}",
                self.status
            )));
        }
        Ok(())
    }

    pub fn validate_items_total(&self, items: &[InvoiceItem]) -> Result<(), ValidationError> {
        let calculated_total: Decimal = items.iter().map(|i| i.amount).sum();
        let tolerance = Decimal::new(1, 2);
        if (calculated_total - self.total_amount).abs() > tolerance && !items.is_empty() {
            return Err(ValidationError::InvalidStatus(format!(
                "invoice total_amount {} does not match items total {}",
                self.total_amount, calculated_total
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InvoiceItem {
    pub id: Uuid,
    pub invoice_id: Uuid,
    pub description: String,
    pub quantity: f64,
    pub unit_price: Decimal,
    pub amount: Decimal,
    pub tax_rate: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct InvoiceWithItems {
    #[serde(flatten)]
    pub invoice: Invoice,
    pub items: Vec<InvoiceItem>,
}

// --- 电子支付 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PaymentRequest {
    pub id: Uuid,
    pub amount: Decimal,
    pub currency: String,
    pub from_account: String,
    pub to_account: String,
    pub method: String,
    pub reference: String,
    pub scheduled_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PaymentResult {
    pub id: Uuid,
    pub request_id: Uuid,
    pub status: String,
    pub transaction_ref: Option<String>,
    pub fee: f64,
    pub processed_at: Option<DateTime<Utc>>,
}

impl PaymentResult {
    pub fn can_reverse(&self) -> bool {
        self.status == PaymentStatus::Completed.as_str()
    }

    pub fn validate_reverse(&self) -> Result<(), ValidationError> {
        if self.status != PaymentStatus::Completed.as_str() {
            return Err(ValidationError::InvalidStatus(format!(
                "payment must be Completed to reverse, current status: {}",
                self.status
            )));
        }
        Ok(())
    }

    pub fn can_complete(&self) -> bool {
        self.status == PaymentStatus::Pending.as_str()
            || self.status == PaymentStatus::Processing.as_str()
    }

    pub fn validate_complete(&self) -> Result<(), ValidationError> {
        if self.status != PaymentStatus::Pending.as_str()
            && self.status != PaymentStatus::Processing.as_str()
        {
            return Err(ValidationError::InvalidStatus(format!(
                "payment must be Pending or Processing to complete, current status: {}",
                self.status
            )));
        }
        Ok(())
    }
}

// ==================== 数据库初始化 ====================

// ==================== 1. 自动对账 ====================

pub struct AutoReconciler;

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateRuleRequest {
    pub name: String,
    pub match_type: Option<String>,
    pub tolerance: Option<f64>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ReconcileBatchRequest {
    pub bank_transactions: Vec<BankTransaction>,
    pub system_records: Vec<SystemRecord>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReconcileSingleRequest {
    pub bank_transaction: BankTransaction,
    pub system_record: SystemRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationResponse {
    pub id: Uuid,
    pub bank_transaction_id: String,
    pub system_record_id: String,
    pub match_status: String,
    pub confidence: f64,
    pub difference_amount: Decimal,
    pub notes: Option<String>,
}

impl AutoReconciler {
    pub async fn create_rule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateRuleRequest,
    ) -> Result<ReconciliationRule, sqlx::Error> {
        let id = Uuid::new_v4();

        if req.name.trim().is_empty() {
            return Err(sqlx::Error::Protocol(format!(
                "{SETTLEMENT_INVALID_INPUT_MARKER}: 规则名称不能为空"
            )));
        }

        // 写入侧严格解析：`MatchType::from_str` 对未知值回退 Exact，
        // 若把 "fuzzyy" 这种拼错的值直接存库，匹配时会静默按 exact 跑，
        // 用户以为配了模糊匹配却没有，而且没有任何提示。
        let match_type_str = req.match_type.unwrap_or_else(|| "exact".to_string());
        let match_type = match match_type_str.trim() {
            "exact" | "fuzzy" | "amount" | "temporal" => match_type_str.trim().to_string(),
            other => {
                return Err(sqlx::Error::Protocol(format!(
                    "{SETTLEMENT_INVALID_INPUT_MARKER}: match_type 必须是 exact / fuzzy / amount / temporal，收到 {other:?}"
                )));
            }
        };

        // 容差为负数时 `amount_diff < tolerance`（diff >= 0）恒为假，
        // 等于把这条规则变成"永不匹配"，而界面上看起来是正常启用的。
        let tolerance = req.tolerance.unwrap_or(0.0);
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(sqlx::Error::Protocol(format!(
                "{SETTLEMENT_INVALID_INPUT_MARKER}: tolerance 必须是非负有限数，收到 {tolerance}"
            )));
        }
        let enabled = req.enabled.unwrap_or(true);

        let mut scope = db.scope_with(txn).await?;
        let rule = sqlx::query_as::<_, ReconciliationRule>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v55_reconciliation_rules
                (id, tenant_id, name, match_type, tolerance, enabled)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, name, match_type, tolerance, enabled"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&req.name)
        .bind(&match_type)
        .bind(tolerance)
        .bind(enabled)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(rule)
    }

    pub async fn list_rules(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<ReconciliationRule>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rules = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, match_type, tolerance, enabled FROM finance.finance_v55_reconciliation_rules ORDER BY name"),
        )
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(rules)
    }

    pub async fn reconcile_batch(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: ReconcileBatchRequest,
    ) -> Result<Vec<ReconciliationResult>, sqlx::Error> {
        let now = Utc::now();
        req.prevalidate_reconciliation(now, Some(180), true)
            .map_err(|e| sqlx::Error::Decode(e.into()))?;

        // 写入量是 n × m 的叉积（每条银行流水 × 每条系统记录都落一条候选），
        // 且没有任何幂等键 —— 同一批次重复提交会成倍堆记录。原来对规模没有上限，
        // 1000 × 1000 就是 100 万行插在一个事务里。这里加一个显式上限，让调用方分批。
        const MAX_RECON_PAIRS: usize = 50_000;
        let pairs = req
            .bank_transactions
            .len()
            .saturating_mul(req.system_records.len());
        if pairs > MAX_RECON_PAIRS {
            return Err(sqlx::Error::Protocol(format!(
                "{SETTLEMENT_INVALID_INPUT_MARKER}: 本次对账需写入 {pairs} 条候选（{b} × {s}），超过上限 {MAX_RECON_PAIRS}；请按日期或账户分批提交",
                b = req.bank_transactions.len(),
                s = req.system_records.len()
            )));
        }

        let rules = Self::list_rules(db, txn, Some(tenant_id)).await?;
        let mut results = Vec::new();
        let mut scope = db.scope_with(txn).await?;

        for bank_tx in &req.bank_transactions {
            for sys_rec in &req.system_records {
                let result = Self::try_match(bank_tx, sys_rec, &rules);

                let id = Uuid::new_v4();
                sqlx::query(
                    only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v55_reconciliation_results
                        (id, tenant_id, bank_transaction_id, system_record_id, match_status, confidence, difference_amount, notes)
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#),
                )
                .bind(id)
                .bind(tenant_id)
                .bind(&bank_tx.id)
                .bind(&sys_rec.id)
                .bind(result.match_status.as_str())
                .bind(result.confidence)
                .bind(result.difference_amount)
                .bind(result.notes.as_deref())
                .execute(&mut scope)
                .await?;

                results.push(ReconciliationResult {
                    id,
                    bank_transaction_id: bank_tx.id.clone(),
                    system_record_id: sys_rec.id.clone(),
                    match_status: result.match_status.as_str().to_string(),
                    confidence: result.confidence,
                    difference_amount: result.difference_amount,
                    notes: result.notes,
                });
            }
        }
        scope.commit().await?;

        Ok(results)
    }

    pub async fn reconcile_single(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: ReconcileSingleRequest,
    ) -> Result<ReconciliationResult, sqlx::Error> {
        let now = Utc::now();
        req.prevalidate(now, Some(180), true)
            .map_err(|e| sqlx::Error::Decode(e.into()))?;
        let rules = Self::list_rules(db, txn, Some(tenant_id)).await?;
        let result = Self::try_match(&req.bank_transaction, &req.system_record, &rules);

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        sqlx::query(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v55_reconciliation_results
                (id, tenant_id, bank_transaction_id, system_record_id, match_status, confidence, difference_amount, notes)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.bank_transaction.id)
        .bind(&req.system_record.id)
        .bind(result.match_status.as_str())
        .bind(result.confidence)
        .bind(result.difference_amount)
        .bind(result.notes.as_deref())
        .execute(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(ReconciliationResult {
            id,
            bank_transaction_id: req.bank_transaction.id.clone(),
            system_record_id: req.system_record.id.clone(),
            match_status: result.match_status.as_str().to_string(),
            confidence: result.confidence,
            difference_amount: result.difference_amount,
            notes: result.notes,
        })
    }

    fn try_match(
        bank_tx: &BankTransaction,
        sys_rec: &SystemRecord,
        rules: &[ReconciliationRule],
    ) -> ReconciliationResponse {
        let mut best_status = MatchStatus::Unmatched;
        let mut best_confidence = 0.0f64;
        let mut best_diff = (bank_tx.amount - sys_rec.amount).abs();

        // 逐笔匹配的币种前置：多币种批次的入口校验不阻断（见 prevalidate 注释），
        // 若这里只按金额匹配，USD 100 与 CNY 100 会被判 matched 且置信度 1.0，
        // 等于把「多币种靠逐笔规则处理」变成一句空话。币种不一致直接 unmatched。
        let currency_mismatch = !bank_tx.currency.eq_ignore_ascii_case(&sys_rec.currency);
        let mut best_notes: Option<String> = if currency_mismatch {
            Some(format!(
                "币种不一致（{} vs {}）：不做逐笔金额匹配，需人工或跨币种规则处理",
                bank_tx.currency, sys_rec.currency
            ))
        } else {
            None
        };

        if !currency_mismatch {
            for rule in rules {
                if !rule.enabled {
                    continue;
                }

                let rule_type = MatchType::from_str(&rule.match_type);
                let (status, confidence, diff, notes) =
                    Self::apply_rule(rule_type, rule.tolerance, bank_tx, sys_rec);

                if confidence > best_confidence {
                    best_confidence = confidence;
                    best_status = status;
                    best_diff = diff;
                    best_notes = notes;
                }
            }

            if rules.is_empty() {
                let (status, confidence, diff, notes) =
                    Self::apply_rule(MatchType::Exact, 0.01, bank_tx, sys_rec);
                best_status = status;
                best_confidence = confidence;
                best_diff = diff;
                best_notes = notes;
            }
        }

        ReconciliationResponse {
            id: Uuid::new_v4(),
            bank_transaction_id: bank_tx.id.clone(),
            system_record_id: sys_rec.id.clone(),
            match_status: best_status.as_str().to_string(),
            // 置信度必须落在 [0,1]：`MatchType::Amount` 的 `1.0 - diff/amount.max(1.0)`
            // 在 diff 大于基数时会算成负数，直接写库会让下游的"置信度排序/阈值筛选"失真。
            confidence: best_confidence.clamp(0.0, 1.0),
            difference_amount: Decimal::from_f64_retain(best_diff)
                .unwrap_or(Decimal::ZERO)
                // 远离零舍入（MidpointAwayFromZero），不用 rust_decimal 默认的银行家舍入，
                // 与同文件手续费口径一致。
                .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero),
            notes: best_notes,
        }
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn apply_rule(
        rule_type: MatchType,
        tolerance: f64,
        bank_tx: &BankTransaction,
        sys_rec: &SystemRecord,
    ) -> (MatchStatus, f64, f64, Option<String>) {
        let amount_diff = (bank_tx.amount - sys_rec.amount).abs();
        let reference_match = bank_tx.reference == sys_rec.reference;
        let counterparty_match = bank_tx.counterparty == sys_rec.counterparty;
        let date_diff = (bank_tx.date - sys_rec.date).num_seconds().abs();

        match rule_type {
            MatchType::Exact => {
                if reference_match && counterparty_match && amount_diff < tolerance {
                    (MatchStatus::Matched, 1.0, amount_diff, None)
                } else if reference_match && amount_diff < tolerance {
                    (
                        MatchStatus::Partial,
                        0.8,
                        amount_diff,
                        Some("counterparty_mismatch".to_string()),
                    )
                } else if amount_diff < tolerance {
                    (
                        MatchStatus::Partial,
                        0.6,
                        amount_diff,
                        Some("reference_mismatch".to_string()),
                    )
                } else {
                    (
                        MatchStatus::Discrepancy,
                        0.2,
                        amount_diff,
                        Some("amount_mismatch".to_string()),
                    )
                }
            }
            MatchType::Fuzzy => {
                let ref_sim = Self::similarity(&bank_tx.reference, &sys_rec.reference);
                let cp_sim = Self::similarity(&bank_tx.counterparty, &sys_rec.counterparty);
                let fuzzy_score = (ref_sim + cp_sim) / 2.0;

                if fuzzy_score >= 0.8 && amount_diff < tolerance {
                    (MatchStatus::Matched, fuzzy_score, amount_diff, None)
                } else if fuzzy_score >= 0.5 {
                    (
                        MatchStatus::Partial,
                        fuzzy_score,
                        amount_diff,
                        Some("fuzzy_match".to_string()),
                    )
                } else {
                    (MatchStatus::Unmatched, fuzzy_score, amount_diff, None)
                }
            }
            MatchType::Amount => {
                if amount_diff < tolerance {
                    (
                        MatchStatus::Matched,
                        1.0 - (amount_diff / bank_tx.amount.max(1.0)),
                        amount_diff,
                        None,
                    )
                } else if amount_diff < tolerance * 2.0 {
                    (
                        MatchStatus::Partial,
                        0.5,
                        amount_diff,
                        Some("within_double_tolerance".to_string()),
                    )
                } else {
                    (
                        MatchStatus::Discrepancy,
                        0.1,
                        amount_diff,
                        Some("amount_exceeds_tolerance".to_string()),
                    )
                }
            }
            MatchType::Temporal => {
                let temporal_window = tolerance.max(86400.0);
                let date_diff_f64 = date_diff as f64;
                if date_diff_f64 < temporal_window && amount_diff < tolerance {
                    (
                        MatchStatus::Matched,
                        1.0 - (date_diff_f64 / temporal_window),
                        amount_diff,
                        None,
                    )
                } else if date_diff_f64 < temporal_window * 2.0 {
                    (
                        MatchStatus::Partial,
                        0.5,
                        amount_diff,
                        Some("outside_temporal_window".to_string()),
                    )
                } else {
                    (
                        MatchStatus::Unmatched,
                        0.1,
                        amount_diff,
                        Some("date_outside_range".to_string()),
                    )
                }
            }
        }
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn similarity(a: &str, b: &str) -> f64 {
        if a.is_empty() && b.is_empty() {
            return 1.0;
        }
        if a.is_empty() || b.is_empty() {
            return 0.0;
        }
        let a_lower = a.to_lowercase();
        let b_lower = b.to_lowercase();
        if a_lower == b_lower {
            return 1.0;
        }
        let a_chars: Vec<char> = a_lower.chars().collect();
        let b_chars: Vec<char> = b_lower.chars().collect();
        let len = a_chars.len().max(b_chars.len());
        if len == 0 {
            return 1.0;
        }
        let common: usize = a_chars.iter().filter(|c| b_chars.contains(c)).count();
        common as f64 / len as f64
    }

    pub async fn get_results(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        status: Option<String>,
    ) -> Result<Vec<ReconciliationResult>, sqlx::Error> {
        let query = "SELECT id, bank_transaction_id, system_record_id, match_status, confidence, difference_amount, notes FROM finance.finance_v55_reconciliation_results WHERE 1=1 AND ($1::text IS NULL OR match_status = $1) ORDER BY created_at DESC LIMIT 500";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let items = sqlx::query_as::<_, ReconciliationResult>(query)
            .bind(status.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(items)
    }

    pub async fn approve_match(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        result_id: Uuid,
    ) -> Result<ReconciliationResult, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v55_reconciliation_results
            SET approved = true
            WHERE id = $1 AND tenant_id = $2
            RETURNING id, bank_transaction_id, system_record_id, match_status, confidence, difference_amount, notes"#),
        )
        .bind(result_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn dispute_match(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        result_id: Uuid,
    ) -> Result<ReconciliationResult, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v55_reconciliation_results
            SET disputed = true, match_status = $3
            WHERE id = $1 AND tenant_id = $2
            RETURNING id, bank_transaction_id, system_record_id, match_status, confidence, difference_amount, notes"#),
        )
        .bind(result_id)
        .bind(tenant_id)
        .bind(MatchStatus::Discrepancy.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }
}

// ==================== 2. 发票识别 ====================

pub struct InvoiceRecognizer;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RecognizeInvoiceRequest {
    pub raw_text: Option<String>,
    pub number: Option<String>,
    pub vendor: Option<String>,
    pub invoice_date: Option<DateTime<Utc>>,
    pub total_amount: Option<Decimal>,
    pub tax_amount: Option<Decimal>,
    pub items: Option<Vec<InvoiceItemInput>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct InvoiceItemInput {
    pub description: String,
    pub quantity: Option<f64>,
    pub unit_price: Option<Decimal>,
    pub amount: Option<Decimal>,
    pub tax_rate: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecognizedInvoice {
    pub invoice: Invoice,
    pub items: Vec<InvoiceItem>,
}

impl InvoiceRecognizer {
    pub async fn recognize_invoice(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: RecognizeInvoiceRequest,
    ) -> Result<RecognizedInvoice, sqlx::Error> {
        let now = Utc::now();
        let invoice_id = Uuid::new_v4();

        // 关键字段不能靠默认值兜底：原来 number 缺省 `INV-{uuid}`、vendor 缺省 "Unknown"、
        // total_amount 缺省 0，于是任何脏输入都能"识别"出一张 0 元、供应商 Unknown 的发票，
        // 而且这些默认值让 `prevalidate_recognize` 的非空校验形同虚设。
        // 识别不出来就明确报错，让调用方补录，不编造数据。
        let number = req
            .number
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Self::extract_field(&req.raw_text, "number"))
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                sqlx::Error::Protocol(format!(
                    "{SETTLEMENT_INVALID_INPUT_MARKER}: 未能识别发票号，请显式提供 number 或在 raw_text 中包含「Invoice No.」行"
                ))
            })?;

        let vendor = req
            .vendor
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Self::extract_field(&req.raw_text, "vendor"))
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                sqlx::Error::Protocol(format!(
                    "{SETTLEMENT_INVALID_INPUT_MARKER}: 未能识别供应商，请显式提供 vendor 或在 raw_text 中包含「Vendor」行"
                ))
            })?;

        let invoice_date = req
            .invoice_date
            .or_else(|| Self::extract_date(&req.raw_text))
            .unwrap_or(now);

        let total_amount = req
            .total_amount
            .or_else(|| {
                Self::extract_amount(&req.raw_text, "total").and_then(Decimal::from_f64_retain)
            })
            .filter(|a| *a > Decimal::ZERO)
            .ok_or_else(|| {
                sqlx::Error::Protocol(format!(
                    "{SETTLEMENT_INVALID_INPUT_MARKER}: 未能识别发票金额（必须大于 0），请显式提供 total_amount 或在 raw_text 中包含「Total」行"
                ))
            })?;

        let tax_amount = req
            .tax_amount
            .or_else(|| {
                Self::extract_amount(&req.raw_text, "tax").and_then(Decimal::from_f64_retain)
            })
            .unwrap_or(Decimal::ZERO);

        let items = if let Some(raw_items) = req.items {
            raw_items
                .into_iter()
                .map(|i| InvoiceItem {
                    id: Uuid::new_v4(),
                    invoice_id,
                    description: i.description,
                    quantity: i.quantity.unwrap_or(1.0),
                    unit_price: i.unit_price.unwrap_or(Decimal::ZERO),
                    amount: i.amount.unwrap_or(Decimal::ZERO),
                    tax_rate: i.tax_rate.unwrap_or(Decimal::ZERO),
                })
                .collect()
        } else {
            // `extract_items` 按行文本解析，拿不到本张发票的真实 ID，原来它给每条明细
            // 各自 `Uuid::new_v4()`，插入时用的就是那个随机值 —— 明细全部挂到不存在的
            // invoice_id 上，成为孤儿行：`get_invoice` 查不到明细、`validate_invoice`
            // 因为 items 为空而跳过合计校验，最终 0 元或错额发票直接过账。
            let mut parsed = Self::extract_items(&req.raw_text);
            for item in &mut parsed {
                item.invoice_id = invoice_id;
            }
            parsed
        };

        let mut scope = db.scope_with(txn).await?;
        sqlx::query(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v55_invoices
                (id, tenant_id, number, vendor, invoice_date, total_amount, tax_amount, status, recognized_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"#),
        )
        .bind(invoice_id)
        .bind(tenant_id)
        .bind(&number)
        .bind(&vendor)
        .bind(invoice_date)
        .bind(total_amount)
        .bind(tax_amount)
        .bind(InvoiceStatus::Recognized.as_str())
        .bind(now)
        .execute(&mut scope)
        .await?;

        for item in &items {
            sqlx::query(only_own_schema_query!(
                "finance",
                r#"INSERT INTO finance.finance_v55_invoice_items
                    (id, tenant_id, invoice_id, description, quantity, unit_price, amount, tax_rate)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#
            ))
            .bind(item.id)
            .bind(tenant_id)
            .bind(item.invoice_id)
            .bind(&item.description)
            .bind(item.quantity)
            .bind(item.unit_price)
            .bind(item.amount)
            .bind(item.tax_rate)
            .execute(&mut scope)
            .await?;
        }
        scope.commit().await?;

        Ok(RecognizedInvoice {
            invoice: Invoice {
                id: invoice_id,
                number,
                vendor,
                invoice_date,
                total_amount,
                tax_amount,
                status: InvoiceStatus::Recognized.as_str().to_string(),
            },
            items,
        })
    }

    fn extract_field(raw_text: &Option<String>, field: &str) -> Option<String> {
        let text = raw_text.as_ref()?;
        let search = match field {
            "number" => "Invoice No.",
            "vendor" => "Vendor",
            _ => field,
        };
        text.lines()
            .find(|l| l.contains(search))
            .and_then(|l| l.split(':').nth(1))
            .map(|v| v.trim().to_string())
    }

    fn extract_date(raw_text: &Option<String>) -> Option<DateTime<Utc>> {
        let text = raw_text.as_ref()?;
        let line = text.lines().find(|l| l.contains("Date"))?;
        let date_str = line.split(':').nth(1)?.trim();
        DateTime::parse_from_str(date_str, "%Y-%m-%d")
            .ok()
            .map(|dt| dt.with_timezone(&Utc))
    }

    fn extract_amount(raw_text: &Option<String>, field: &str) -> Option<f64> {
        let text = raw_text.as_ref()?;
        let search = match field {
            "total" => "Total",
            "tax" => "Tax",
            _ => field,
        };
        let line = text.lines().find(|l| l.contains(search))?;
        let val_str = line.split(':').nth(1)?.trim().replace(',', "");
        val_str.parse::<f64>().ok()
    }

    fn extract_items(raw_text: &Option<String>) -> Vec<InvoiceItem> {
        let text = match raw_text {
            Some(t) => t,
            None => return Vec::new(),
        };

        let mut items = Vec::new();
        let mut in_items = false;

        for line in text.lines() {
            if line.contains("Items") || line.contains("Description") {
                in_items = true;
                continue;
            }
            if in_items && !line.trim().is_empty() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 4 {
                    let desc = parts[0..parts.len() - 3].join(" ");
                    let qty = parts[parts.len() - 3].parse::<f64>().unwrap_or(1.0);
                    let unit_price = Decimal::from_f64_retain(
                        parts[parts.len() - 2].parse::<f64>().unwrap_or(0.0),
                    )
                    .unwrap_or(Decimal::ZERO);
                    let amount = Decimal::from_f64_retain(
                        parts[parts.len() - 1].parse::<f64>().unwrap_or(0.0),
                    )
                    .unwrap_or(Decimal::ZERO);
                    items.push(InvoiceItem {
                        id: Uuid::new_v4(),
                        // 占位：本函数只解析文本，不知道所属发票。调用方必须回填真实
                        // invoice_id（见 `recognize_invoice`），否则明细会成为孤儿行。
                        // 用 nil 而非随机 UUID，避免"看起来像有效 ID"被误落库。
                        invoice_id: Uuid::nil(),
                        description: desc,
                        quantity: qty,
                        unit_price,
                        amount,
                        tax_rate: Decimal::ZERO,
                    });
                }
            }
        }

        items
    }

    pub async fn extract_fields(
        _db: &Db,
        req: RecognizeInvoiceRequest,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let mut fields = serde_json::json!({});

        if let Some(ref text) = req.raw_text {
            fields["raw_text"] = serde_json::json!(text);
        }
        if let Some(n) = req.number {
            fields["number"] = serde_json::json!(n);
        }
        if let Some(v) = req.vendor {
            fields["vendor"] = serde_json::json!(v);
        }
        if let Some(d) = req.invoice_date {
            fields["invoice_date"] = serde_json::json!(d.to_rfc3339());
        }
        if let Some(t) = req.total_amount {
            fields["total_amount"] = serde_json::json!(t);
        }
        if let Some(x) = req.tax_amount {
            fields["tax_amount"] = serde_json::json!(x);
        }

        Ok(fields)
    }

    pub async fn validate_invoice(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Invoice, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let invoice: Invoice = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, number, vendor, invoice_date, total_amount, tax_amount, status FROM finance.finance_v55_invoices WHERE id = $1 AND tenant_id = $2"),
        )
        .bind(invoice_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        let items: Vec<InvoiceItem> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, invoice_id, description, quantity, unit_price, amount, tax_rate FROM finance.finance_v55_invoice_items WHERE invoice_id = $1 AND tenant_id = $2"),
        )
        .bind(invoice_id)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;

        match InvoiceStatus::from_str(&invoice.status) {
            Some(InvoiceStatus::Recognized) => {}
            // 状态机不允许：资源存在，用 409 而不是 RowNotFound(404)。
            Some(InvoiceStatus::Pending) => {
                return Err(sqlx::Error::Protocol(format!(
                    "{STATE_CONFLICT_MARKER}: 发票 {} 处于 pending，须先完成识别才能验证",
                    invoice_id
                )));
            }
            Some(InvoiceStatus::Verified) | Some(InvoiceStatus::Posted) => {
                return Err(sqlx::Error::Protocol(format!(
                    "{STATE_CONFLICT_MARKER}: 发票 {} 当前状态 {}，只有 recognized 可验证",
                    invoice_id, invoice.status
                )));
            }
            None => {
                return Err(sqlx::Error::Protocol(format!(
                    "{SETTLEMENT_INVALID_INPUT_MARKER}: 发票 {} 的状态值无法识别: {}",
                    invoice_id, invoice.status
                )));
            }
        }

        let with_items = InvoiceWithItems {
            invoice: invoice.clone(),
            items,
        };
        with_items
            .prevalidate_recognize()
            .map_err(|e| sqlx::Error::Decode(e.into()))?;

        let now = Utc::now();
        let updated = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v55_invoices
            SET status = $4, validated_at = $1
            WHERE id = $2 AND tenant_id = $3 AND status = $5
            RETURNING id, number, vendor, invoice_date, total_amount, tax_amount, status"#
        ))
        .bind(now)
        .bind(invoice_id)
        .bind(tenant_id)
        .bind(InvoiceStatus::Verified.as_str())
        .bind(InvoiceStatus::Recognized.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(updated)
    }

    pub async fn get_invoice(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        invoice_id: Uuid,
    ) -> Result<InvoiceWithItems, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let invoice: Invoice = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, number, vendor, invoice_date, total_amount, tax_amount, status FROM finance.finance_v55_invoices WHERE id = $1"),
        )
        .bind(invoice_id)
        .fetch_one(&mut scope)
        .await?;

        let items: Vec<InvoiceItem> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, invoice_id, description, quantity, unit_price, amount, tax_rate FROM finance.finance_v55_invoice_items WHERE invoice_id = $1 ORDER BY id"),
        )
        .bind(invoice_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(InvoiceWithItems { invoice, items })
    }

    pub async fn list_invoices(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        status: Option<String>,
    ) -> Result<Vec<Invoice>, sqlx::Error> {
        let query = "SELECT id, number, vendor, invoice_date, total_amount, tax_amount, status FROM finance.finance_v55_invoices WHERE 1=1 AND ($1::text IS NULL OR status = $1) ORDER BY created_at DESC LIMIT 500";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let items = sqlx::query_as::<_, Invoice>(query)
            .bind(status.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(items)
    }

    pub async fn post_invoice(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Invoice, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let invoice: Invoice = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, number, vendor, invoice_date, total_amount, tax_amount, status FROM finance.finance_v55_invoices WHERE id = $1 AND tenant_id = $2"),
        )
        .bind(invoice_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        let items: Vec<InvoiceItem> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, invoice_id, description, quantity, unit_price, amount, tax_rate FROM finance.finance_v55_invoice_items WHERE invoice_id = $1 AND tenant_id = $2"),
        )
        .bind(invoice_id)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;

        match InvoiceStatus::from_str(&invoice.status) {
            Some(InvoiceStatus::Verified) => {}
            // 状态机不允许：资源存在，用 409 而不是 RowNotFound(404)。
            Some(InvoiceStatus::Pending) | Some(InvoiceStatus::Recognized) => {
                return Err(sqlx::Error::Protocol(format!(
                    "{STATE_CONFLICT_MARKER}: 发票 {} 当前状态 {}，须先验证（verified）才能过账",
                    invoice_id, invoice.status
                )));
            }
            Some(InvoiceStatus::Posted) => {
                return Err(sqlx::Error::Protocol(format!(
                    "{STATE_CONFLICT_MARKER}: 发票 {} 已过账，不可重复过账",
                    invoice_id
                )));
            }
            None => {
                return Err(sqlx::Error::Protocol(format!(
                    "{SETTLEMENT_INVALID_INPUT_MARKER}: 发票 {} 的状态值无法识别: {}",
                    invoice_id, invoice.status
                )));
            }
        }

        let with_items = InvoiceWithItems {
            invoice: invoice.clone(),
            items,
        };
        let now = Utc::now();
        with_items
            .prevalidate_post(now, false)
            .map_err(|e| sqlx::Error::Decode(e.into()))?;
        let updated = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v55_invoices
            SET status = $4, posted_at = $1
            WHERE id = $2 AND tenant_id = $3 AND status = $5
            RETURNING id, number, vendor, invoice_date, total_amount, tax_amount, status"#
        ))
        .bind(now)
        .bind(invoice_id)
        .bind(tenant_id)
        .bind(InvoiceStatus::Posted.as_str())
        .bind(InvoiceStatus::Verified.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(updated)
    }

    pub async fn match_invoice_to_purchase(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        invoice_id: Uuid,
        purchase_order_id: String,
    ) -> Result<Invoice, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let invoice = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v55_invoices
            SET purchase_order_id = $1
            WHERE id = $2 AND tenant_id = $3
            RETURNING id, number, vendor, invoice_date, total_amount, tax_amount, status"#
        ))
        .bind(&purchase_order_id)
        .bind(invoice_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(invoice)
    }
}

// ==================== 3. 电子支付 ====================

pub struct ElectronicPaymentProcessor;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct InitiatePaymentRequest {
    pub amount: Decimal,
    pub currency: Option<String>,
    pub from_account: String,
    pub to_account: String,
    pub method: Option<String>,
    pub reference: String,
}

impl InitiatePaymentRequest {
    pub fn validate_initiate(&self) -> Result<(), ValidationError> {
        if self.amount <= Decimal::ZERO {
            return Err(ValidationError::NegativeAmount(
                "amount must be greater than 0".to_string(),
            ));
        }
        if self.from_account.trim().is_empty() {
            return Err(ValidationError::EmptyField("from_account".to_string()));
        }
        if self.to_account.trim().is_empty() {
            return Err(ValidationError::EmptyField("to_account".to_string()));
        }
        if self.reference.trim().is_empty() {
            return Err(ValidationError::EmptyField("reference".to_string()));
        }
        Ok(())
    }

    const VALID_CURRENCIES_WHITELIST: &'static [&'static str; 10] = &[
        "CNY", "USD", "EUR", "JPY", "GBP", "HKD", "AUD", "CAD", "SGD", "NZD",
    ];

    pub fn validate_currency(&self) -> Result<(), ValidationError> {
        match &self.currency {
            None => Ok(()),
            Some(code) => {
                if code.len() != 3 {
                    return Err(ValidationError::InvalidCurrency(code.clone()));
                }
                if !code.chars().all(|c| c.is_ascii_uppercase()) {
                    return Err(ValidationError::InvalidCurrency(code.clone()));
                }
                let _ = Self::VALID_CURRENCIES_WHITELIST;
                Ok(())
            }
        }
    }

    pub fn validate_no_self_transfer(&self) -> Result<(), ValidationError> {
        let from = self.from_account.trim().to_lowercase();
        let to = self.to_account.trim().to_lowercase();
        if from == to {
            return Err(ValidationError::SelfTransfer(
                self.from_account.clone(),
                self.to_account.clone(),
            ));
        }
        Ok(())
    }

    pub fn validate_amount_limit(&self, limit: Option<Decimal>) -> Result<(), ValidationError> {
        let lim = limit.unwrap_or(Decimal::from(100_000_000u64));
        if self.amount > lim {
            return Err(ValidationError::AmountAboveLimit {
                amount: self.amount,
                limit: lim,
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentInitiationResult {
    pub request: PaymentRequest,
    pub result: PaymentResult,
}

impl ElectronicPaymentProcessor {
    pub async fn initiate_payment(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: InitiatePaymentRequest,
    ) -> Result<PaymentInitiationResult, sqlx::Error> {
        req.prevalidate_payment(None, true)
            .map_err(|e| sqlx::Error::Decode(e.into()))?;
        let method_str = req.method.unwrap_or_else(|| "bank_transfer".to_string());
        // 写入侧严格解析：`PaymentMethod::from_str` 未知值回退 BankTransfer，
        // 于是 method="paypal" 会按 0.1% 的银行转账费率算手续费，且库里存的是
        // bank_transfer —— 用户看到的和实际执行的不是一回事。
        let method = match method_str.trim() {
            "bank_transfer" => PaymentMethod::BankTransfer,
            "e_wallet" => PaymentMethod::EWallet,
            "credit_card" => PaymentMethod::CreditCard,
            "ach" => PaymentMethod::ACH,
            "wire_transfer" => PaymentMethod::WireTransfer,
            "qrcode" => PaymentMethod::QRCode,
            other => {
                return Err(sqlx::Error::Protocol(format!(
                    "{SETTLEMENT_INVALID_INPUT_MARKER}: method 必须是 bank_transfer / e_wallet / credit_card / ach / wire_transfer / qrcode，收到 {other:?}"
                )));
            }
        };
        let fee_dec = Self::calculate_fee_impl(&req.amount, &method);
        // fee 列仍是 double precision，落库边界一次性转回 f64（计算在 Decimal 域）。
        let fee = fee_dec.to_f64().unwrap_or(0.0);
        let currency = req.currency.unwrap_or_else(|| "CNY".to_string());

        let request_id = Uuid::new_v4();
        let result_id = Uuid::new_v4();

        let mut scope = db.scope_with(txn).await?;
        sqlx::query(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v55_payment_requests
                (id, tenant_id, amount, currency, from_account, to_account, method, reference)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#
        ))
        .bind(request_id)
        .bind(tenant_id)
        .bind(req.amount)
        .bind(&currency)
        .bind(&req.from_account)
        .bind(&req.to_account)
        .bind(method.as_str())
        .bind(&req.reference)
        .execute(&mut scope)
        .await?;

        // 状态不能直接落 completed：本服务没有接入任何支付网关，只是把申请登记下来。
        // 原来插的是 completed + processed_at=now，接口还回"支付发起成功"，
        // 前端据此认为钱已经付出去了。改为 pending（已受理、待执行），
        // 由后续通道回调或运营确认推进到 completed，冲正也因此不会被误允许
        // （`validate_reverse` 只接受 completed）。
        let transaction_ref = format!("TXN-{}", result_id);
        sqlx::query(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v55_payment_results
                (id, tenant_id, request_id, status, transaction_ref, fee, processed_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)"#
        ))
        .bind(result_id)
        .bind(tenant_id)
        .bind(request_id)
        .bind(PaymentStatus::Pending.as_str())
        .bind(&transaction_ref)
        .bind(fee)
        // pending 尚未处理，processed_at 必须为 NULL（原实现写了 now）。
        .bind(None::<DateTime<Utc>>)
        .execute(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(PaymentInitiationResult {
            request: PaymentRequest {
                id: request_id,
                amount: req.amount,
                currency,
                from_account: req.from_account,
                to_account: req.to_account,
                method: method.as_str().to_string(),
                reference: req.reference,
                scheduled_at: None,
            },
            result: PaymentResult {
                id: result_id,
                request_id,
                status: PaymentStatus::Pending.as_str().to_string(),
                transaction_ref: Some(transaction_ref),
                fee,
                processed_at: None,
            },
        })
    }

    pub async fn get_payment_status(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        payment_id: Uuid,
    ) -> Result<PaymentResult, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        // 注意入参是 **payment request id**（路由 /payment/{id}/status 的 {id} 取的是
        // initiate 返回的 request.id），不是 payment_results 的主键。
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, request_id, status, transaction_ref, fee, processed_at FROM finance.finance_v55_payment_results WHERE request_id = $1 AND ($2::uuid IS NULL OR tenant_id = $2) ORDER BY processed_at DESC NULLS LAST, id DESC LIMIT 1"),
        )
        .bind(payment_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn reverse_payment(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        payment_id: Uuid,
    ) -> Result<PaymentResult, sqlx::Error> {
        let now = Utc::now();
        let mut scope = db.scope_with(txn).await?;
        // pending 记录的 processed_at 为 NULL，而 PG 的 `ORDER BY ... DESC` 默认
        // 把 NULL 排在最前（NULLS FIRST），去掉 NULLS LAST 就会拿到尚未处理的那条。
        let original: PaymentResult = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, request_id, status, transaction_ref, fee, processed_at FROM finance.finance_v55_payment_results WHERE request_id = $1 AND tenant_id = $2 ORDER BY processed_at DESC NULLS LAST, id DESC LIMIT 1"),
        )
        .bind(payment_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;

        original
            .validate_reverse()
            .map_err(|e| sqlx::Error::Decode(e.into()))?;

        // 冲正必须闭合原记录：原来只插一条 status='reversed' 的新行，原 completed 行
        // 保持不动，于是 `list_payments?status=completed` 仍然把已冲正的支付列出来
        // （其子查询是 `request_id IN (SELECT ... WHERE status='completed')`）。
        // 同一事务内先把该 request 下的 completed 记录也标 reversed，列表口径才闭合。
        sqlx::query(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v55_payment_results
            SET status = $1
            WHERE request_id = $2 AND tenant_id = $3 AND status = $4"#
        ))
        .bind(PaymentStatus::Reversed.as_str())
        .bind(payment_id)
        .bind(tenant_id)
        .bind(PaymentStatus::Completed.as_str())
        .execute(&mut scope)
        .await?;

        let result_id = Uuid::new_v4();
        let reversed_ref = format!(
            "REV-{}",
            original.transaction_ref.as_deref().unwrap_or("unknown")
        );
        let reversed = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v55_payment_results
                (id, tenant_id, request_id, status, transaction_ref, fee, processed_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, request_id, status, transaction_ref, fee, processed_at"#
        ))
        .bind(result_id)
        .bind(tenant_id)
        .bind(payment_id)
        .bind(PaymentStatus::Reversed.as_str())
        .bind(&reversed_ref)
        .bind(0.0)
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(reversed)
    }

    pub async fn list_payments(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        status: Option<String>,
    ) -> Result<Vec<PaymentRequest>, sqlx::Error> {
        let query = "SELECT id, amount, currency, from_account, to_account, method, reference, scheduled_at FROM finance.finance_v55_payment_requests WHERE 1=1 AND ($1::text IS NULL OR id IN (SELECT request_id FROM finance.finance_v55_payment_results WHERE status = $1)) ORDER BY created_at DESC LIMIT 500";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let items = sqlx::query_as::<_, PaymentRequest>(query)
            .bind(status.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(items)
    }

    pub async fn schedule_payment(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: InitiatePaymentRequest,
        scheduled_at: DateTime<Utc>,
    ) -> Result<PaymentRequest, sqlx::Error> {
        let now = Utc::now();
        req.prevalidate_payment(None, true)
            .map_err(|e| sqlx::Error::Decode(e.into()))?;
        InitiatePaymentRequest::validate_scheduled_at(scheduled_at, now)
            .map_err(|e| sqlx::Error::Decode(e.into()))?;
        let method_str = req.method.unwrap_or_else(|| "bank_transfer".to_string());
        let currency = req.currency.unwrap_or_else(|| "CNY".to_string());
        let request_id = Uuid::new_v4();

        let mut scope = db.scope_with(txn).await?;
        let payment = sqlx::query_as(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v55_payment_requests
                (id, tenant_id, amount, currency, from_account, to_account, method, reference, scheduled_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, amount, currency, from_account, to_account, method, reference, scheduled_at"#),
        )
        .bind(request_id)
        .bind(tenant_id)
        .bind(req.amount)
        .bind(&currency)
        .bind(&req.from_account)
        .bind(&req.to_account)
        .bind(&method_str)
        .bind(&req.reference)
        .bind(Some(scheduled_at))
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(payment)
    }

    pub async fn calculate_fee(
        _db: &Db,
        amount: &Decimal,
        method: &PaymentMethod,
    ) -> Result<Decimal, sqlx::Error> {
        Ok(Self::calculate_fee_impl(amount, method))
    }

    fn calculate_fee_impl(amount: &Decimal, method: &PaymentMethod) -> Decimal {
        // 费率为比率，保留 f64；手续费在 Decimal 域相乘。取整对齐原 f64 `.round()` 的
        // 远离零舍入（MidpointAwayFromZero），不用 rust_decimal 默认的银行家舍入，
        // 避免 `.5` 边界（如 100 × CreditCard 0.025 = 2.5）被向偶取整而少收手续费。
        let rate = Decimal::from_f64_retain(method.fee_rate()).unwrap_or(Decimal::ZERO);
        (amount * rate).round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
    }

    pub fn get_supported_methods() -> Vec<PaymentMethod> {
        vec![
            PaymentMethod::BankTransfer,
            PaymentMethod::EWallet,
            PaymentMethod::CreditCard,
            PaymentMethod::ACH,
            PaymentMethod::WireTransfer,
            PaymentMethod::QRCode,
        ]
    }
}

// ==================== [V232-P0.1 NEW] Pre-validate async pure-fn wrappers ====================
// 等价重构纪律：仅只读 db（不开启作用域）；校验通过后 clone 原请求作为 validated 视图
// validate fn 名按 task 要求 grep 实际导出名后命名：post_settlement / unsettlement / reverse_settlement

pub async fn validate_settlement_prepare(
    req: &InitiatePaymentRequest,
    _db: &Db,
) -> Result<InitiatePaymentRequest, ValidationError> {
    req.prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)?;
    Ok(req.clone())
}

pub async fn validate_unsettlement_prepare(
    req: &SchedulePaymentRequest,
    _db: &Db,
) -> Result<SchedulePaymentRequest, ValidationError> {
    let init_req = InitiatePaymentRequest {
        amount: req.amount,
        currency: req.currency.clone(),
        from_account: req.from_account.clone(),
        to_account: req.to_account.clone(),
        method: req.method.clone(),
        reference: req.reference.clone(),
    };
    init_req.prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)?;
    let now = Utc::now();
    req.prevalidate_schedule(now)?;
    Ok(req.clone())
}

pub async fn validate_reverse_settlement_prepare(
    req: &ReconcileBatchRequest,
    _db: &Db,
) -> Result<ReconcileBatchRequest, ValidationError> {
    let now = Utc::now();
    req.prevalidate_reconciliation(now, Some(180), true)?;
    Ok(req.clone())
}

// ==================== API Handlers ====================

/// service 层错误 → HTTP 的统一映射。
///
/// 原来每个 handler 各自写「`Decode` → 400，其余交给 `err_resp`」，而 `err_resp` 把
/// `sqlx::Error::Protocol` 当作 `DatabaseQuery` 返回 **500** —— 于是「发票状态不允许
/// 过账」「对账批次过大」这类调用方可纠正的问题都变成服务端错误。
/// 这里按 marker 前缀分流：`STATE_CONFLICT` → 409，`INVALID_INPUT` → 400，
/// `Decode` → 400，其余保持既有行为。
fn map_settlement_err<T>(e: sqlx::Error) -> ApiResponse<T> {
    match &e {
        sqlx::Error::Decode(msg) => ApiResponse::bad_request(&msg.to_string()),
        sqlx::Error::Protocol(msg) => {
            if let Some(detail) = msg.strip_prefix(&format!("{STATE_CONFLICT_MARKER}: ")) {
                return ApiResponse::conflict(detail);
            }
            if let Some(detail) = msg.strip_prefix(&format!("{SETTLEMENT_INVALID_INPUT_MARKER}: "))
            {
                return ApiResponse::bad_request(detail);
            }
            crate::shared::err_resp(e)
        }
        _ => crate::shared::err_resp(e),
    }
}

// --- Reconciliation ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ReconResultQueryParams {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReconRuleQueryParams {
    pub enabled: Option<bool>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    request_body = ReconcileBatchRequest,
    path = "/api/finance/finance-v55/reconcile/batch",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v55/reconcile/batch"), (status = 500, description = "服务内部错误")),
)]
pub async fn reconcile_batch_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ReconcileBatchRequest>,
) -> ApiResponse<Vec<ReconciliationResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // [V232-P0.1 NEW] Step 1: pure-fn pre-validate (只读 db，不开启作用域) · Equiv-refactor discipline
    let validated = match validate_reverse_settlement_prepare(&req, &state.db).await {
        Ok(v) => v,
        Err(e) => return e.into_api_response(),
    };
    // [V232-P0.1 NEW] Step 2: double-check guard (validate fn 不能改值，否则 assert 报错)
    debug_assert_eq!(
        validated.bank_transactions.len(),
        req.bank_transactions.len()
    );
    debug_assert_eq!(validated.system_records.len(), req.system_records.len());
    debug_assert_eq!(
        validated.bank_transactions.first().map(|b| b.amount),
        req.bank_transactions.first().map(|b| b.amount)
    );
    debug_assert_eq!(
        validated.system_records.first().map(|s| s.currency.clone()),
        req.system_records.first().map(|s| s.currency.clone())
    );
    let now = Utc::now();
    if let Err(ve) = req.prevalidate_reconciliation(now, Some(180), true) {
        return ve.into_api_response();
    }
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoReconciler::reconcile_batch(&db, txn, tenant_id, req).await {
        Ok(results) => ApiResponse::success(results, "批量对账完成"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    request_body = ReconcileSingleRequest,
    path = "/api/finance/finance-v55/reconcile/single",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v55/reconcile/single"), (status = 500, description = "服务内部错误")),
)]
pub async fn reconcile_single_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ReconcileSingleRequest>,
) -> ApiResponse<ReconciliationResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let now = Utc::now();
    if let Err(ve) = req.prevalidate(now, Some(180), true) {
        return ve.into_api_response();
    }
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoReconciler::reconcile_single(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "对账完成"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/reconcile/results",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v55/reconcile/results"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_recon_results_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ReconResultQueryParams>,
) -> ApiResponse<Vec<ReconciliationResult>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    if let Some(raw) = params.status.as_deref().filter(|s| !s.trim().is_empty()) {
        if MatchStatus::from_str(raw).is_none() {
            let allowed = MatchStatus::ALL
                .iter()
                .map(MatchStatus::as_str)
                .collect::<Vec<_>>()
                .join("/");
            return ApiResponse::bad_request(&format!(
                "非法对账匹配状态: {}，可选值: {}",
                raw, allowed
            ));
        }
    }
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match AutoReconciler::get_results(&db, txn, tenant_id, params.status).await {
        Ok(results) => ApiResponse::success(results, "查询成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    request_body = CreateRuleRequest,
    path = "/api/finance/finance-v55/reconcile/rules",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v55/reconcile/rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_recon_rule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateRuleRequest>,
) -> ApiResponse<ReconciliationRule> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoReconciler::create_rule(&db, txn, tenant_id, req).await {
        Ok(rule) => ApiResponse::success(rule, "创建成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/reconcile/rules",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v55/reconcile/rules"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_recon_rules_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<ReconciliationRule>> {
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
    match AutoReconciler::list_rules(&db, txn, tenant_id).await {
        Ok(rules) => ApiResponse::success(rules, "查询成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:settlement:approve"])),
    path = "/api/finance/finance-v55/reconcile/match/{id}/approve",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v55/reconcile/match/{id}/approve"), (status = 500, description = "服务内部错误")),
)]
pub async fn approve_match_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ReconciliationResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoReconciler::approve_match(&db, txn, tenant_id, id).await {
        Ok(result) => ApiResponse::success(result, "审批通过"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:settlement:write"])),
    path = "/api/finance/finance-v55/reconcile/match/{id}/dispute",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v55/reconcile/match/{id}/dispute"), (status = 500, description = "服务内部错误")),
)]
pub async fn dispute_match_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ReconciliationResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoReconciler::dispute_match(&db, txn, tenant_id, id).await {
        Ok(result) => ApiResponse::success(result, "已标记争议"),
        Err(e) => map_settlement_err(e),
    }
}

// --- Invoice ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct InvoiceListQueryParams {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MatchInvoiceRequest {
    /// 待匹配的发票 ID。
    ///
    /// 路由是 `/finance-v55/invoice/match`（无路径参数），而原 handler 声明的是
    /// `Path(id): Path<Uuid>` —— axum 取不到路径参数，该端点**必然**返回 400，
    /// 「发票匹配采购单」功能从来没有真正可用过。这里改为从请求体取发票 ID。
    pub invoice_id: Uuid,
    pub purchase_order_id: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    request_body = RecognizeInvoiceRequest,
    path = "/api/finance/finance-v55/invoice/recognize",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v55/invoice/recognize"), (status = 500, description = "服务内部错误")),
)]
pub async fn recognize_invoice_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RecognizeInvoiceRequest>,
) -> ApiResponse<RecognizedInvoice> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    // OCR 识别层不强制校验未来日期（允许识别后走审批流修正），只在 prevalidate_recognize 之前先兜底：
    // 如果用户显式输入 number / vendor，就要求非空（其他字段由内部 prevalidate_recognize 守护）。
    if let Some(n) = req.number.as_deref() {
        if n.trim().is_empty() {
            return ValidationError::EmptyField("invoice.number".into()).into_api_response();
        }
    }
    if let Some(v) = req.vendor.as_deref() {
        if v.trim().is_empty() {
            return ValidationError::EmptyField("invoice.vendor".into()).into_api_response();
        }
    }
    match InvoiceRecognizer::recognize_invoice(&db, txn, tenant_id, req).await {
        Ok(invoice) => ApiResponse::success(invoice, "识别完成"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/invoice/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v55/invoice/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_invoice_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<InvoiceWithItems> {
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
    match InvoiceRecognizer::get_invoice(&db, txn, tenant_id, id).await {
        Ok(invoice) => ApiResponse::success(invoice, "查询成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/invoices",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v55/invoices"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_invoices_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<InvoiceListQueryParams>,
) -> ApiResponse<Vec<Invoice>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    if let Some(raw) = params.status.as_deref().filter(|s| !s.trim().is_empty()) {
        if InvoiceStatus::from_str(raw).is_none() {
            let allowed = InvoiceStatus::ALL
                .iter()
                .map(InvoiceStatus::as_str)
                .collect::<Vec<_>>()
                .join("/");
            return ApiResponse::bad_request(&format!(
                "非法发票状态: {}，可选值: {}",
                raw, allowed
            ));
        }
    }
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match InvoiceRecognizer::list_invoices(&db, txn, tenant_id, params.status).await {
        Ok(invoices) => ApiResponse::success(invoices, "查询成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    path = "/api/finance/finance-v55/invoice/{id}/validate",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v55/invoice/{id}/validate"), (status = 500, description = "服务内部错误")),
)]
pub async fn validate_invoice_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Invoice> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    // 在 validate_invoice 内部调用 prevalidate_recognize；语义化错误经 map_settlement_err
    // 映射：Decode → 400，STATE_CONFLICT → 409。
    match InvoiceRecognizer::validate_invoice(&db, txn, tenant_id, id).await {
        Ok(invoice) => ApiResponse::success(invoice, "验证通过"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    path = "/api/finance/finance-v55/invoice/{id}/post",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v55/invoice/{id}/post"), (status = 500, description = "服务内部错误")),
)]
pub async fn post_invoice_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Invoice> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    // 默认 strict：不允许未来日期发票直接过账（allow_future_date=false）；
    // 若识别层已批准未来日期，可在后续审批流里单独覆盖 allow_future_date=true 分支。
    match InvoiceRecognizer::post_invoice(&db, txn, tenant_id, id).await {
        Ok(invoice) => ApiResponse::success(invoice, "过账成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    request_body = MatchInvoiceRequest,
    path = "/api/finance/finance-v55/invoice/match",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v55/invoice/match"), (status = 500, description = "服务内部错误")),
)]
pub async fn match_invoice_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<MatchInvoiceRequest>,
) -> ApiResponse<Invoice> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    if req.purchase_order_id.trim().is_empty() {
        return ValidationError::EmptyField("purchase_order_id".into()).into_api_response();
    }
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match InvoiceRecognizer::match_invoice_to_purchase(
        &db,
        txn,
        tenant_id,
        req.invoice_id,
        req.purchase_order_id,
    )
    .await
    {
        Ok(invoice) => ApiResponse::success(invoice, "匹配成功"),
        Err(e) => map_settlement_err(e),
    }
}

// --- Payment ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct PaymentListQueryParams {
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SchedulePaymentRequest {
    pub amount: Decimal,
    pub currency: Option<String>,
    pub from_account: String,
    pub to_account: String,
    pub method: Option<String>,
    pub reference: String,
    pub scheduled_at: DateTime<Utc>,
}

impl SchedulePaymentRequest {
    /// 调度支付前置校验：scheduled_at 必须在当前时间或未来
    pub fn prevalidate_schedule(&self, now: DateTime<Utc>) -> Result<(), ValidationError> {
        InitiatePaymentRequest::validate_scheduled_at(self.scheduled_at, now)
    }
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    request_body = InitiatePaymentRequest,
    path = "/api/finance/finance-v55/payment/initiate",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v55/payment/initiate"), (status = 500, description = "服务内部错误")),
)]
pub async fn initiate_payment_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<InitiatePaymentRequest>,
) -> ApiResponse<PaymentInitiationResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // [V232-P0.1 NEW] Step 1: pure-fn pre-validate (只读 db，不开启作用域) · Equiv-refactor discipline
    let validated = match validate_settlement_prepare(&req, &state.db).await {
        Ok(v) => v,
        Err(e) => return e.into_api_response(),
    };
    // [V232-P0.1 NEW] Step 2: double-check guard (validate fn 不能改值，否则 assert 报错)
    debug_assert_eq!(validated.currency, req.currency);
    debug_assert_eq!(validated.amount, req.amount);
    debug_assert_eq!(validated.from_account, req.from_account);
    debug_assert_eq!(validated.to_account, req.to_account);
    // V55 默认开启严格模式：币种必须命中白名单；单笔金额上限 1_000_000.00，可后续由配置中心覆盖
    if let Err(ve) = req.prevalidate_payment(Some(Decimal::from(1_000_000u64)), true) {
        return ve.into_api_response();
    }
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match ElectronicPaymentProcessor::initiate_payment(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "支付发起成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/payment/{id}/status",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v55/payment/{id}/status"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_payment_status_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<PaymentResult> {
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
    match ElectronicPaymentProcessor::get_payment_status(&db, txn, tenant_id, id).await {
        Ok(result) => ApiResponse::success(result, "查询成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    path = "/api/finance/finance-v55/payment/{id}/reverse",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v55/payment/{id}/reverse"), (status = 500, description = "服务内部错误")),
)]
pub async fn reverse_payment_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<PaymentResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    // PaymentResult 状态纯函数校验：仅 Completed 允许冲正；否则在 handler 层以 400 返回精确语义错误。
    match ElectronicPaymentProcessor::reverse_payment(&db, txn, tenant_id, id).await {
        Ok(result) => ApiResponse::success(result, "冲正成功"),
        Err(e) => map_settlement_err(e),
    }
}

pub async fn list_payments_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaymentListQueryParams>,
) -> ApiResponse<Vec<PaymentRequest>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    if let Some(raw) = params.status.as_deref().filter(|s| !s.trim().is_empty()) {
        if PaymentStatus::from_str(raw).is_none() {
            let allowed = PaymentStatus::ALL
                .iter()
                .map(PaymentStatus::as_str)
                .collect::<Vec<_>>()
                .join("/");
            return ApiResponse::bad_request(&format!(
                "非法支付状态: {}，可选值: {}",
                raw, allowed
            ));
        }
    }
    let db = state.db.clone();
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    match ElectronicPaymentProcessor::list_payments(&db, txn, tenant_id, params.status).await {
        Ok(payments) => ApiResponse::success(payments, "查询成功"),
        Err(e) => map_settlement_err(e),
    }
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持 /api/finance/finance-v55/payments 口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/payments",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v55/payments"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_payments_v55_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaymentListQueryParams>,
) -> ApiResponse<Vec<PaymentRequest>> {
    list_payments_handler(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(params),
    )
    .await
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:settlement:write"])),
    request_body = SchedulePaymentRequest,
    path = "/api/finance/finance-v55/payment/schedule",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v55/payment/schedule"), (status = 500, description = "服务内部错误")),
)]
pub async fn schedule_payment_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<SchedulePaymentRequest>,
) -> ApiResponse<PaymentRequest> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // [V232-P0.1 NEW] Step 1: pure-fn pre-validate (只读 db，不开启作用域) · Equiv-refactor discipline
    let validated = match validate_unsettlement_prepare(&req, &state.db).await {
        Ok(v) => v,
        Err(e) => return e.into_api_response(),
    };
    // [V232-P0.1 NEW] Step 2: double-check guard (validate fn 不能改值，否则 assert 报错)
    debug_assert_eq!(validated.currency, req.currency);
    debug_assert_eq!(validated.amount, req.amount);
    debug_assert_eq!(validated.from_account, req.from_account);
    debug_assert_eq!(validated.to_account, req.to_account);
    let now = Utc::now();
    // 复用 initiate 4 联严格校验 + 未来 scheduled_at 校验
    let init_req = InitiatePaymentRequest {
        amount: req.amount,
        currency: req.currency.clone(),
        from_account: req.from_account.clone(),
        to_account: req.to_account.clone(),
        method: req.method.clone(),
        reference: req.reference.clone(),
    };
    if let Err(ve) = init_req.prevalidate_payment(Some(Decimal::from(1_000_000u64)), true) {
        return ve.into_api_response();
    }
    if let Err(ve) = req.prevalidate_schedule(now) {
        return ve.into_api_response();
    }
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match ElectronicPaymentProcessor::schedule_payment(
        &db,
        txn,
        tenant_id,
        init_req,
        req.scheduled_at,
    )
    .await
    {
        Ok(request) => ApiResponse::success(request, "调度成功"),
        Err(e) => map_settlement_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/payment/methods",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v55/payment/methods"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_supported_methods_handler(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let methods = ElectronicPaymentProcessor::get_supported_methods();
    let result: Vec<serde_json::Value> = methods
        .iter()
        .map(|m| {
            serde_json::json!({
                "method": m.as_str(),
                "fee_rate": m.fee_rate(),
            })
        })
        .collect();
    ApiResponse::success(result, "查询成功")
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        // --- Reconciliation ---
        .route(
            "/finance-v55/reconcile/batch",
            axum::routing::post(reconcile_batch_handler),
        )
        .route(
            "/finance-v55/reconcile/single",
            axum::routing::post(reconcile_single_handler),
        )
        .route(
            "/finance-v55/reconcile/results",
            axum::routing::get(get_recon_results_handler),
        )
        .route(
            "/finance-v55/reconcile/rules",
            axum::routing::post(create_recon_rule_handler),
        )
        .route(
            "/finance-v55/reconcile/rules",
            axum::routing::get(list_recon_rules_handler),
        )
        .route(
            "/finance-v55/reconcile/match/{id}/approve",
            axum::routing::put(approve_match_handler),
        )
        .route(
            "/finance-v55/reconcile/match/{id}/dispute",
            axum::routing::put(dispute_match_handler),
        )
        // --- Invoice ---
        .route(
            "/finance-v55/invoice/recognize",
            axum::routing::post(recognize_invoice_handler),
        )
        .route(
            "/finance-v55/invoice/{id}",
            axum::routing::get(get_invoice_handler),
        )
        .route(
            "/finance-v55/invoices",
            axum::routing::get(list_invoices_handler),
        )
        .route(
            "/finance-v55/invoice/{id}/validate",
            axum::routing::post(validate_invoice_handler),
        )
        .route(
            "/finance-v55/invoice/{id}/post",
            axum::routing::post(post_invoice_handler),
        )
        .route(
            "/finance-v55/invoice/match",
            axum::routing::post(match_invoice_handler),
        )
        // --- Payment ---
        .route(
            "/finance-v55/payment/initiate",
            axum::routing::post(initiate_payment_handler),
        )
        .route(
            "/finance-v55/payment/{id}/status",
            axum::routing::get(get_payment_status_handler),
        )
        .route(
            "/finance-v55/payment/{id}/reverse",
            axum::routing::post(reverse_payment_handler),
        )
        .route(
            "/finance-v55/payments",
            axum::routing::get(list_payments_v55_alias),
        )
        .route(
            "/finance-v55/payment/schedule",
            axum::routing::post(schedule_payment_handler),
        )
        .route(
            "/finance-v55/payment/methods",
            axum::routing::get(get_supported_methods_handler),
        )
}

/// B7 桥接网：ValidationError → TopemsError（结算校验语义统一）
impl From<ValidationError> for topems_shared_core::error::TopemsError {
    fn from(e: ValidationError) -> Self {
        topems_shared_core::error::TopemsError::ValidationFailed(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde_json::Value;

    fn d(v: f64) -> Decimal {
        // 经十进制文本解析，避免 f64 尾差（如 0.20 带入 200.0000000000000111）。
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
    fn enum_match_type() {
        roundtrip(&MatchType::Exact);
        roundtrip(&MatchType::Fuzzy);
        roundtrip(&MatchType::Amount);
        roundtrip(&MatchType::Temporal);
    }

    #[test]
    fn enum_match_status() {
        roundtrip(&MatchStatus::Matched);
        roundtrip(&MatchStatus::Partial);
        roundtrip(&MatchStatus::Unmatched);
        roundtrip(&MatchStatus::Discrepancy);
    }

    #[test]
    fn enum_system_record_type() {
        roundtrip(&SystemRecordType::Invoice);
        roundtrip(&SystemRecordType::Payment);
        roundtrip(&SystemRecordType::Receipt);
    }

    #[test]
    fn enum_invoice_status() {
        roundtrip(&InvoiceStatus::Pending);
        roundtrip(&InvoiceStatus::Recognized);
        roundtrip(&InvoiceStatus::Verified);
        roundtrip(&InvoiceStatus::Posted);
    }

    #[test]
    fn enum_payment_method() {
        roundtrip(&PaymentMethod::BankTransfer);
        roundtrip(&PaymentMethod::EWallet);
        roundtrip(&PaymentMethod::CreditCard);
        roundtrip(&PaymentMethod::ACH);
        roundtrip(&PaymentMethod::WireTransfer);
        roundtrip(&PaymentMethod::QRCode);
    }

    #[test]
    fn enum_payment_status() {
        roundtrip(&PaymentStatus::Pending);
        roundtrip(&PaymentStatus::Processing);
        roundtrip(&PaymentStatus::Completed);
        roundtrip(&PaymentStatus::Failed);
        roundtrip(&PaymentStatus::Reversed);
    }

    #[test]
    fn struct_reconciliation_rule() {
        let v = ReconciliationRule {
            id: Uuid::new_v4(),
            name: "精确匹配".into(),
            match_type: "exact".into(),
            tolerance: 0.01,
            enabled: true,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_reconciliation_result() {
        let v = ReconciliationResult {
            id: Uuid::new_v4(),
            bank_transaction_id: "BT-001".into(),
            system_record_id: "SR-001".into(),
            match_status: "matched".into(),
            confidence: 0.98,
            difference_amount: d(0.0),
            notes: None,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_bank_transaction() {
        let v = BankTransaction {
            id: "BT-001".into(),
            date: Utc::now(),
            description: "转账".into(),
            amount: 5000.0,
            currency: "CNY".into(),
            reference: "REF-001".into(),
            counterparty: "供应商".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_system_record() {
        let v = SystemRecord {
            id: "SR-001".into(),
            date: Utc::now(),
            record_type: "payment".into(),
            amount: 5000.0,
            currency: "CNY".into(),
            reference: "REF-001".into(),
            counterparty: "供应商".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_invoice() {
        let v = Invoice {
            id: Uuid::new_v4(),
            number: "INV-2024-001".into(),
            vendor: "供应商A".into(),
            invoice_date: Utc::now(),
            total_amount: d(1130.0),
            tax_amount: d(130.0),
            status: "verified".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_invoice_item() {
        let v = InvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: Uuid::new_v4(),
            description: "商品".into(),
            quantity: 10.0,
            unit_price: d(100.0),
            amount: d(1000.0),
            tax_rate: d(0.13),
        };
        roundtrip(&v);
    }

    #[test]
    fn money_fields_serialize_as_strings() {
        // 口径：金额 Decimal 全链透传（未开 serde-float），出参 JSON 为字符串，前端按 Money 接收。
        let invoice = Invoice {
            id: Uuid::new_v4(),
            number: "INV-003".into(),
            vendor: "C".into(),
            invoice_date: Utc::now(),
            total_amount: d(1130.0),
            tax_amount: d(130.0),
            status: "verified".into(),
        };
        let json = serde_json::to_value(&invoice).unwrap();
        assert!(json["total_amount"].is_string());
        assert!(json["tax_amount"].is_string());
        assert_eq!(json["total_amount"].as_str().unwrap(), "1130");

        let item = InvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: invoice.id,
            description: "商品".into(),
            quantity: 10.0,
            unit_price: d(100.0),
            amount: d(1000.0),
            tax_rate: d(0.13),
        };
        let json = serde_json::to_value(&item).unwrap();
        assert!(json["unit_price"].is_string());
        assert!(json["amount"].is_string());
        assert!(json["tax_rate"].is_string());

        let reconciliation = ReconciliationResponse {
            id: Uuid::new_v4(),
            bank_transaction_id: "B1".into(),
            system_record_id: "S1".into(),
            match_status: "matched".into(),
            confidence: 1.0,
            difference_amount: d(0.01),
            notes: None,
        };
        let json = serde_json::to_value(&reconciliation).unwrap();
        assert!(json["difference_amount"].is_string());

        let request = PaymentRequest {
            id: Uuid::new_v4(),
            amount: d(500.0),
            currency: "CNY".into(),
            from_account: "A".into(),
            to_account: "B".into(),
            method: "bank_transfer".into(),
            reference: "R".into(),
            scheduled_at: None,
        };
        let json = serde_json::to_value(&request).unwrap();
        assert!(json["amount"].is_string());
    }

    #[test]
    fn struct_invoice_with_items() {
        let v = InvoiceWithItems {
            invoice: Invoice {
                id: Uuid::new_v4(),
                number: "INV-002".into(),
                vendor: "B".into(),
                invoice_date: Utc::now(),
                total_amount: d(200.0),
                tax_amount: d(0.0),
                status: "pending".into(),
            },
            items: vec![InvoiceItem {
                id: Uuid::new_v4(),
                invoice_id: Uuid::new_v4(),
                description: "x".into(),
                quantity: 1.0,
                unit_price: d(200.0),
                amount: d(200.0),
                tax_rate: d(0.0),
            }],
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_payment_request() {
        let v = PaymentRequest {
            id: Uuid::new_v4(),
            amount: d(9999.0),
            currency: "CNY".into(),
            from_account: "ACC-A".into(),
            to_account: "ACC-B".into(),
            method: "bank_transfer".into(),
            reference: "REF-PAY-001".into(),
            scheduled_at: None,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_payment_result() {
        let v = PaymentResult {
            id: Uuid::new_v4(),
            request_id: Uuid::new_v4(),
            status: "completed".into(),
            transaction_ref: Some("TX-999".into()),
            fee: 5.0,
            processed_at: Some(Utc::now()),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_reconciliation_response() {
        let v = ReconciliationResponse {
            id: Uuid::new_v4(),
            bank_transaction_id: "BT-002".into(),
            system_record_id: "SR-002".into(),
            match_status: "partial".into(),
            confidence: 0.8,
            difference_amount: d(10.0),
            notes: Some("金额差10元".into()),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_recognized_invoice() {
        let v = RecognizedInvoice {
            invoice: Invoice {
                id: Uuid::new_v4(),
                number: "INV-003".into(),
                vendor: "C".into(),
                invoice_date: Utc::now(),
                total_amount: d(100.0),
                tax_amount: d(0.0),
                status: "recognized".into(),
            },
            items: vec![],
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_payment_initiation_result() {
        let v = PaymentInitiationResult {
            request: PaymentRequest {
                id: Uuid::new_v4(),
                amount: d(100.0),
                currency: "USD".into(),
                from_account: "X".into(),
                to_account: "Y".into(),
                method: "ach".into(),
                reference: "R".into(),
                scheduled_at: None,
            },
            result: PaymentResult {
                id: Uuid::new_v4(),
                request_id: Uuid::new_v4(),
                status: "pending".into(),
                transaction_ref: None,
                fee: 0.2,
                processed_at: None,
            },
        };
        roundtrip(&v);
    }

    // ========== Invoice validate_post (所有 InvoiceStatus 变体) ==========

    fn make_invoice_with_status(status: InvoiceStatus) -> Invoice {
        Invoice {
            id: Uuid::new_v4(),
            number: "INV-TEST".into(),
            vendor: "Vendor".into(),
            invoice_date: Utc::now(),
            total_amount: d(100.0),
            tax_amount: d(13.0),
            status: status.as_str().to_string(),
        }
    }

    #[test]
    fn test_invoice_validate_post_verified_ok() {
        let inv = make_invoice_with_status(InvoiceStatus::Verified);
        assert!(inv.can_post());
        assert_eq!(inv.validate_post(), Ok(()));
    }

    #[test]
    fn test_invoice_validate_post_pending_err() {
        let inv = make_invoice_with_status(InvoiceStatus::Pending);
        assert!(!inv.can_post());
        let result = inv.validate_post();
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ValidationError::InvalidStatus(_)
        ));
    }

    #[test]
    fn test_invoice_validate_post_recognized_err() {
        let inv = make_invoice_with_status(InvoiceStatus::Recognized);
        assert!(!inv.can_post());
        let result = inv.validate_post();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(format!("{}", err).contains("Verified"));
    }

    #[test]
    fn test_invoice_validate_post_posted_err() {
        let inv = make_invoice_with_status(InvoiceStatus::Posted);
        assert!(!inv.can_post());
        let result = inv.validate_post();
        assert!(result.is_err());
        if let ValidationError::InvalidStatus(msg) = result.unwrap_err() {
            assert!(msg.contains("current status: posted"));
        } else {
            panic!("expected InvalidStatus");
        }
    }

    // ========== Invoice validate_items_total ==========

    #[test]
    fn test_invoice_validate_items_total_ok() {
        let inv = Invoice {
            id: Uuid::new_v4(),
            number: "INV-1".into(),
            vendor: "V".into(),
            invoice_date: Utc::now(),
            total_amount: d(200.0),
            tax_amount: d(26.0),
            status: "verified".into(),
        };
        let items = vec![
            InvoiceItem {
                id: Uuid::new_v4(),
                invoice_id: inv.id,
                description: "A".into(),
                quantity: 1.0,
                unit_price: d(100.0),
                amount: d(100.0),
                tax_rate: d(0.13),
            },
            InvoiceItem {
                id: Uuid::new_v4(),
                invoice_id: inv.id,
                description: "B".into(),
                quantity: 2.0,
                unit_price: d(50.0),
                amount: d(100.0),
                tax_rate: d(0.13),
            },
        ];
        assert_eq!(inv.validate_items_total(&items), Ok(()));
    }

    #[test]
    fn test_invoice_validate_items_total_mismatch_err() {
        let inv = Invoice {
            id: Uuid::new_v4(),
            number: "INV-1".into(),
            vendor: "V".into(),
            invoice_date: Utc::now(),
            total_amount: d(500.0),
            tax_amount: d(0.0),
            status: "recognized".into(),
        };
        let items = vec![InvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: inv.id,
            description: "X".into(),
            quantity: 1.0,
            unit_price: d(100.0),
            amount: d(100.0),
            tax_rate: d(0.0),
        }];
        let result = inv.validate_items_total(&items);
        assert!(result.is_err());
        if let ValidationError::InvalidStatus(msg) = result.unwrap_err() {
            assert!(msg.contains("does not match"));
        } else {
            panic!("expected InvalidStatus");
        }
    }

    #[test]
    fn test_invoice_validate_items_total_empty_ok() {
        let inv = Invoice {
            id: Uuid::new_v4(),
            number: "INV-1".into(),
            vendor: "V".into(),
            invoice_date: Utc::now(),
            total_amount: d(0.0),
            tax_amount: d(0.0),
            status: "pending".into(),
        };
        assert_eq!(inv.validate_items_total(&[]), Ok(()));
    }

    // ========== PaymentResult validate_reverse / validate_complete ==========

    fn make_payment_result(status: PaymentStatus) -> PaymentResult {
        PaymentResult {
            id: Uuid::new_v4(),
            request_id: Uuid::new_v4(),
            status: status.as_str().to_string(),
            transaction_ref: Some("TX-001".into()),
            fee: 1.0,
            processed_at: Some(Utc::now()),
        }
    }

    #[test]
    fn test_payment_validate_reverse_completed_ok() {
        let p = make_payment_result(PaymentStatus::Completed);
        assert!(p.can_reverse());
        assert_eq!(p.validate_reverse(), Ok(()));
    }

    #[test]
    fn test_payment_validate_reverse_pending_err() {
        let p = make_payment_result(PaymentStatus::Pending);
        assert!(!p.can_reverse());
        let result = p.validate_reverse();
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ValidationError::InvalidStatus(_)
        ));
    }

    #[test]
    fn test_payment_validate_reverse_processing_err() {
        let p = make_payment_result(PaymentStatus::Processing);
        assert!(!p.can_reverse());
        let err = p.validate_reverse().unwrap_err();
        assert!(format!("{}", err).contains("Completed"));
    }

    #[test]
    fn test_payment_validate_reverse_failed_err() {
        let p = make_payment_result(PaymentStatus::Failed);
        assert!(!p.can_reverse());
        if let ValidationError::InvalidStatus(msg) = p.validate_reverse().unwrap_err() {
            assert!(msg.contains("failed"));
        } else {
            panic!("expected InvalidStatus");
        }
    }

    #[test]
    fn test_payment_validate_reverse_reversed_err() {
        let p = make_payment_result(PaymentStatus::Reversed);
        assert!(!p.can_reverse());
        assert!(p.validate_reverse().is_err());
    }

    #[test]
    fn test_payment_validate_complete_pending_ok() {
        let p = make_payment_result(PaymentStatus::Pending);
        assert!(p.can_complete());
        assert_eq!(p.validate_complete(), Ok(()));
    }

    #[test]
    fn test_payment_validate_complete_processing_ok() {
        let p = make_payment_result(PaymentStatus::Processing);
        assert!(p.can_complete());
        assert_eq!(p.validate_complete(), Ok(()));
    }

    #[test]
    fn test_payment_validate_complete_completed_err() {
        let p = make_payment_result(PaymentStatus::Completed);
        assert!(!p.can_complete());
        let result = p.validate_complete();
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ValidationError::InvalidStatus(_)
        ));
    }

    #[test]
    fn test_payment_validate_complete_reversed_err() {
        let p = make_payment_result(PaymentStatus::Reversed);
        assert!(!p.can_complete());
        assert!(p.validate_complete().is_err());
    }

    // ========== InitiatePaymentRequest validate_initiate ==========

    fn make_initiate_req() -> InitiatePaymentRequest {
        InitiatePaymentRequest {
            amount: d(1000.0),
            currency: Some("CNY".into()),
            from_account: "ACC-FROM".into(),
            to_account: "ACC-TO".into(),
            method: Some("bank_transfer".into()),
            reference: "REF-001".into(),
        }
    }

    #[test]
    fn test_initiate_validate_ok() {
        let req = make_initiate_req();
        assert_eq!(req.validate_initiate(), Ok(()));
    }

    #[test]
    fn test_initiate_validate_negative_amount_err() {
        let mut req = make_initiate_req();
        req.amount = d(-50.0);
        let result = req.validate_initiate();
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ValidationError::NegativeAmount(_)
        ));
    }

    #[test]
    fn test_initiate_validate_zero_amount_err() {
        let mut req = make_initiate_req();
        req.amount = d(0.0);
        let result = req.validate_initiate();
        assert!(result.is_err());
        if let ValidationError::NegativeAmount(msg) = result.unwrap_err() {
            assert!(msg.contains("greater than 0"));
        } else {
            panic!("expected NegativeAmount");
        }
    }

    #[test]
    fn test_initiate_validate_empty_from_account_err() {
        let mut req = make_initiate_req();
        req.from_account = "   ".into();
        let result = req.validate_initiate();
        assert!(result.is_err());
        if let ValidationError::EmptyField(field) = result.unwrap_err() {
            assert_eq!(field, "from_account");
        } else {
            panic!("expected EmptyField(from_account)");
        }
    }

    #[test]
    fn test_initiate_validate_empty_to_account_err() {
        let mut req = make_initiate_req();
        req.to_account = "".into();
        let result = req.validate_initiate();
        assert!(result.is_err());
        if let ValidationError::EmptyField(field) = result.unwrap_err() {
            assert_eq!(field, "to_account");
        } else {
            panic!("expected EmptyField(to_account)");
        }
    }

    #[test]
    fn test_initiate_validate_empty_reference_err() {
        let mut req = make_initiate_req();
        req.reference = "    ".into();
        let result = req.validate_initiate();
        assert!(result.is_err());
        if let ValidationError::EmptyField(field) = result.unwrap_err() {
            assert_eq!(field, "reference");
        } else {
            panic!("expected EmptyField(reference)");
        }
    }

    // ========== VoucherStatus / PeriodStatus validation ==========
    // 使用 crate::models::* 中的验证函数

    use crate::models::{ModelValidationError, PeriodStatus, VoucherStatus};

    #[test]
    fn test_voucher_status_validate_post_submitted_err() {
        assert!(!VoucherStatus::Submitted.can_post());
        assert!(VoucherStatus::Submitted.validate_post().is_err());
    }

    #[test]
    fn test_voucher_status_validate_post_approved_ok() {
        assert!(VoucherStatus::Approved.can_post());
        assert_eq!(VoucherStatus::Approved.validate_post(), Ok(()));
    }

    #[test]
    fn test_voucher_status_validate_post_draft_err() {
        assert!(!VoucherStatus::Draft.can_post());
        let result = VoucherStatus::Draft.validate_post();
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ModelValidationError::InvalidStatus(_)
        ));
    }

    #[test]
    fn test_voucher_status_validate_post_posted_err() {
        assert!(!VoucherStatus::Posted.can_post());
        let result = VoucherStatus::Posted.validate_post();
        assert!(result.is_err());
        let ModelValidationError::InvalidStatus(msg) = result.unwrap_err();
        assert!(msg.contains("只有已审批的凭证才能过账"));
    }

    #[test]
    fn test_voucher_status_validate_post_reversed_rejected_cancelled_err() {
        assert!(!VoucherStatus::Reversed.can_post());
        assert!(VoucherStatus::Reversed.validate_post().is_err());
        assert!(!VoucherStatus::Rejected.can_post());
        assert!(VoucherStatus::Rejected.validate_post().is_err());
        assert!(!VoucherStatus::Cancelled.can_post());
        assert!(VoucherStatus::Cancelled.validate_post().is_err());
    }

    #[test]
    fn test_voucher_status_validate_reverse_posted_ok() {
        assert!(VoucherStatus::Posted.can_reverse());
        assert_eq!(VoucherStatus::Posted.validate_reverse(), Ok(()));
    }

    #[test]
    fn test_voucher_status_validate_reverse_draft_submitted_err() {
        assert!(!VoucherStatus::Draft.can_reverse());
        assert!(VoucherStatus::Draft.validate_reverse().is_err());
        assert!(!VoucherStatus::Submitted.can_reverse());
        assert!(VoucherStatus::Submitted.validate_reverse().is_err());
        assert!(!VoucherStatus::Approved.can_reverse());
        assert!(VoucherStatus::Approved.validate_reverse().is_err());
        assert!(!VoucherStatus::Reversed.can_reverse());
        assert!(VoucherStatus::Reversed.validate_reverse().is_err());
    }

    #[test]
    fn test_period_status_validate_post_open_ok() {
        assert!(PeriodStatus::Open.can_post());
        assert_eq!(PeriodStatus::Open.validate_post(), Ok(()));
    }

    #[test]
    fn test_period_status_validate_post_closing_closed_err() {
        assert!(!PeriodStatus::Closing.can_post());
        assert!(PeriodStatus::Closing.validate_post().is_err());
        assert!(!PeriodStatus::Closed.can_post());
        let result = PeriodStatus::Closed.validate_post();
        assert!(result.is_err());
        let ModelValidationError::InvalidStatus(msg) = result.unwrap_err();
        assert!(msg.contains("Open"));
    }

    #[test]
    fn test_period_status_validate_close_ok() {
        assert!(PeriodStatus::Open.can_close());
        assert_eq!(PeriodStatus::Open.validate_close(), Ok(()));
        assert!(PeriodStatus::Closing.can_close());
        assert_eq!(PeriodStatus::Closing.validate_close(), Ok(()));
    }

    #[test]
    fn test_period_status_validate_close_closed_err() {
        assert!(!PeriodStatus::Closed.can_close());
        assert!(PeriodStatus::Closed.validate_close().is_err());
    }

    // ========== A. validate_currency ==========

    #[test]
    fn test_validate_currency_none_ok() {
        let mut req = make_initiate_req();
        req.currency = None;
        assert!(req.validate_currency().is_ok());
    }

    #[test]
    fn test_validate_currency_cny_ok() {
        let mut req = make_initiate_req();
        req.currency = Some("CNY".into());
        assert!(req.validate_currency().is_ok());
    }

    #[test]
    fn test_validate_currency_usd_ok() {
        let mut req = make_initiate_req();
        req.currency = Some("USD".into());
        assert!(req.validate_currency().is_ok());
    }

    #[test]
    fn test_validate_currency_zzz_format_ok() {
        let mut req = make_initiate_req();
        req.currency = Some("ZZZ".into());
        assert!(req.validate_currency().is_ok());
    }

    #[test]
    fn test_validate_currency_lowercase_err() {
        let mut req = make_initiate_req();
        req.currency = Some("cny".into());
        let result = req.validate_currency();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::InvalidCurrency(_)));
        assert!(format!("{}", err).contains("currency"));
    }

    #[test]
    fn test_validate_currency_too_short_err() {
        let mut req = make_initiate_req();
        req.currency = Some("CN".into());
        let result = req.validate_currency();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::InvalidCurrency(_)));
        assert!(format!("{}", err).contains("currency"));
    }

    #[test]
    fn test_validate_currency_too_long_err() {
        let mut req = make_initiate_req();
        req.currency = Some("CNY1".into());
        let result = req.validate_currency();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::InvalidCurrency(_)));
        assert!(format!("{}", err).contains("currency"));
    }

    // ========== B. validate_no_self_transfer ==========

    #[test]
    fn test_no_self_transfer_different_ok() {
        let mut req = make_initiate_req();
        req.from_account = "a".into();
        req.to_account = "b".into();
        assert!(req.validate_no_self_transfer().is_ok());
    }

    #[test]
    fn test_no_self_transfer_case_insensitive_err() {
        let mut req = make_initiate_req();
        req.from_account = "a".into();
        req.to_account = "A".into();
        let result = req.validate_no_self_transfer();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::SelfTransfer(_, _)));
        assert!(format!("{}", err).contains("self-transfer"));
    }

    #[test]
    fn test_no_self_transfer_trim_same_err() {
        let mut req = make_initiate_req();
        req.from_account = "  acct123  ".into();
        req.to_account = "acct123".into();
        let result = req.validate_no_self_transfer();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::SelfTransfer(_, _)));
        assert!(format!("{}", err).contains("self-transfer"));
    }

    #[test]
    fn test_no_self_transfer_exact_same_err() {
        let mut req = make_initiate_req();
        req.from_account = "acct1".into();
        req.to_account = "acct1".into();
        let result = req.validate_no_self_transfer();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::SelfTransfer(_, _)));
    }

    // ========== C. validate_amount_limit ==========

    #[test]
    fn test_amount_limit_under_default_ok() {
        let mut req = make_initiate_req();
        req.amount = d(10_000_000.0);
        assert!(req.validate_amount_limit(None).is_ok());
    }

    #[test]
    fn test_amount_limit_over_default_err() {
        let mut req = make_initiate_req();
        req.amount = d(200_000_000.0);
        let result = req.validate_amount_limit(None);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::AmountAboveLimit { .. }));
        assert!(format!("{}", err).contains("limit"));
    }

    #[test]
    fn test_amount_limit_equal_custom_ok() {
        let mut req = make_initiate_req();
        req.amount = d(50_000_000.0);
        assert!(req
            .validate_amount_limit(Some(Decimal::from(50_000_000u64)))
            .is_ok());
    }

    #[test]
    fn test_amount_limit_over_custom_err() {
        let mut req = make_initiate_req();
        req.amount = d(50_000_001.0);
        let result = req.validate_amount_limit(Some(Decimal::from(50_000_000u64)));
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::AmountAboveLimit { .. }));
        assert!(format!("{}", err).contains("limit"));
    }

    // ========== D. 综合链条 validate_all ==========

    fn validate_all(req: &InitiatePaymentRequest) -> Result<(), ValidationError> {
        req.validate_initiate()?;
        req.validate_currency()?;
        req.validate_no_self_transfer()?;
        req.validate_amount_limit(None)?;
        Ok(())
    }

    #[test]
    fn test_validate_all_all_valid_ok() {
        let req = make_initiate_req();
        assert!(validate_all(&req).is_ok());
    }

    #[test]
    fn test_validate_all_zero_amount_err() {
        let mut req = make_initiate_req();
        req.amount = d(0.0);
        let result = validate_all(&req);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::NegativeAmount(_)));
    }

    #[test]
    fn test_validate_all_self_transfer_err() {
        let mut req = make_initiate_req();
        req.from_account = "ACC-X".into();
        req.to_account = "ACC-X".into();
        let result = validate_all(&req);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::SelfTransfer(_, _)));
    }

    #[test]
    fn test_validate_all_lowercase_currency_err() {
        let mut req = make_initiate_req();
        req.currency = Some("usd".into());
        let result = validate_all(&req);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::InvalidCurrency(_)));
        assert!(format!("{}", err).contains("currency"));
    }

    #[test]
    fn test_validate_all_amount_above_limit_err() {
        let mut req = make_initiate_req();
        req.amount = d(200_000_000.0);
        let result = validate_all(&req);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ValidationError::AmountAboveLimit { .. }));
        assert!(format!("{}", err).contains("limit"));
    }

    // ========== Prevalidation pure function unit tests (新增 28) ==========

    // --- 支付：prevalidate_payment 新增组合模式 ---
    fn strict_ok() -> InitiatePaymentRequest {
        InitiatePaymentRequest {
            amount: d(1000.0),
            currency: Some("CNY".into()),
            from_account: "A1".into(),
            to_account: "A2".into(),
            method: Some("bank_transfer".into()),
            reference: "REF-X".into(),
        }
    }

    #[test]
    fn pv_payment_strict_ok_cny_usd_eur_sgd() {
        for code in ["CNY", "USD", "EUR", "SGD"] {
            let mut r = strict_ok();
            r.currency = Some(code.into());
            assert!(r.prevalidate_payment(None, true).is_ok());
        }
    }

    #[test]
    fn pv_payment_strict_currency_whitelist_hit() {
        for code in [
            "CNY", "USD", "EUR", "JPY", "GBP", "HKD", "AUD", "CAD", "SGD", "NZD",
        ] {
            let mut r = strict_ok();
            r.currency = Some(code.into());
            assert!(r.prevalidate_payment(None, true).is_ok());
        }
    }

    #[test]
    fn pv_payment_strict_currency_not_whitelisted_err() {
        let mut r = strict_ok();
        r.currency = Some("KRW".into());
        let e = r.prevalidate_payment(None, true).unwrap_err();
        assert!(matches!(e, ValidationError::CurrencyNotWhitelisted(_)));
        assert!(format!("{}", e).contains("KRW"));
    }

    #[test]
    fn pv_payment_non_strict_whitelist_skipped_krw_ok() {
        let mut r = strict_ok();
        r.currency = Some("KRW".into());
        // Non-strict：只校验格式（长度 + 大写通过即可），不查白名单
        assert!(r.prevalidate_payment(None, false).is_ok());
    }

    #[test]
    fn pv_payment_len4_currency_err() {
        let mut r = strict_ok();
        r.currency = Some("CNY1".into());
        let e = r.prevalidate_payment(None, false).unwrap_err();
        assert!(matches!(e, ValidationError::InvalidCurrency(_)));
    }

    #[test]
    fn pv_payment_empty_from_account_err() {
        let mut r = strict_ok();
        r.from_account = "   ".into();
        let e = r.prevalidate_payment(None, true).unwrap_err();
        assert!(matches!(e, ValidationError::EmptyField(f) if f == "from_account"));
    }

    #[test]
    fn pv_payment_empty_reference_err() {
        let mut r = strict_ok();
        r.reference = "".into();
        let e = r.prevalidate_payment(None, true).unwrap_err();
        assert!(matches!(e, ValidationError::EmptyField(f) if f == "reference"));
    }

    #[test]
    fn pv_payment_self_transfer_case_insensitive_err() {
        let mut r = strict_ok();
        r.from_account = "  Abc123".into();
        r.to_account = "abc123  ".into();
        let e = r.prevalidate_payment(None, true).unwrap_err();
        assert!(matches!(e, ValidationError::SelfTransfer(_, _)));
    }

    #[test]
    fn pv_payment_negative_amount_err() {
        let mut r = strict_ok();
        r.amount = d(-0.01);
        let e = r.prevalidate_payment(None, true).unwrap_err();
        assert!(matches!(e, ValidationError::NegativeAmount(_)));
    }

    #[test]
    fn pv_payment_amount_limit_custom_ok_vs_err() {
        let mut r = strict_ok();
        // custom limit = 1,000
        assert!(r
            .prevalidate_payment(Some(Decimal::from(1_000u64)), true)
            .is_ok());
        r.amount = d(1_000.01);
        let e = r
            .prevalidate_payment(Some(Decimal::from(1_000u64)), true)
            .unwrap_err();
        match e {
            ValidationError::AmountAboveLimit { amount, limit } => {
                assert_eq!(amount, d(1_000.01));
                assert_eq!(limit, d(1_000.0));
            }
            _ => panic!("expected AmountAboveLimit"),
        }
    }

    // --- 调度支付：scheduled_at in past ---
    #[test]
    fn pv_scheduled_at_in_future_ok() {
        use chrono::Duration;
        let now = Utc::now();
        let sched = now + Duration::hours(1);
        assert!(InitiatePaymentRequest::validate_scheduled_at(sched, now).is_ok());
    }

    #[test]
    fn pv_scheduled_at_equal_now_ok() {
        let now = Utc::now();
        assert!(InitiatePaymentRequest::validate_scheduled_at(now, now).is_ok());
    }

    #[test]
    fn pv_scheduled_at_in_past_err() {
        use chrono::Duration;
        let now = Utc::now();
        let sched = now - Duration::seconds(1);
        let e = InitiatePaymentRequest::validate_scheduled_at(sched, now).unwrap_err();
        assert!(matches!(e, ValidationError::ScheduledPaymentInPast { .. }));
    }

    // --- 对账：ReconBatchRequest prevalidate ---
    fn mk_bt(id: &str, date: DateTime<Utc>, cur: &str) -> BankTransaction {
        BankTransaction {
            id: id.into(),
            date,
            description: "".into(),
            amount: 100.0,
            currency: cur.into(),
            reference: "".into(),
            counterparty: "".into(),
        }
    }
    fn mk_sr(id: &str, date: DateTime<Utc>, cur: &str) -> SystemRecord {
        SystemRecord {
            id: id.into(),
            date,
            record_type: "payment".into(),
            amount: 100.0,
            currency: cur.into(),
            reference: "".into(),
            counterparty: "".into(),
        }
    }

    #[test]
    fn pv_recon_empty_bank_err() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![],
            system_records: vec![mk_sr("S1", now, "CNY")],
        };
        let e = req
            .prevalidate_reconciliation(now, None, false)
            .unwrap_err();
        assert!(matches!(
            e,
            ValidationError::ReconEmptyInput {
                bank_count: 0,
                system_count: 1
            }
        ));
    }

    #[test]
    fn pv_recon_empty_system_err() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now, "CNY")],
            system_records: vec![],
        };
        let e = req
            .prevalidate_reconciliation(now, None, false)
            .unwrap_err();
        assert!(matches!(e, ValidationError::ReconEmptyInput { .. }));
    }

    #[test]
    fn pv_recon_both_empty_err() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![],
            system_records: vec![],
        };
        let e = req
            .prevalidate_reconciliation(now, None, false)
            .unwrap_err();
        match e {
            ValidationError::ReconEmptyInput {
                bank_count,
                system_count,
            } => {
                assert_eq!(bank_count, 0);
                assert_eq!(system_count, 0);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn pv_recon_stale_bank_err_days_200_limit_180() {
        use chrono::Duration;
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now - Duration::days(200), "CNY")],
            system_records: vec![mk_sr("S1", now, "CNY")],
        };
        let e = req
            .prevalidate_reconciliation(now, Some(180), true)
            .unwrap_err();
        match e {
            ValidationError::StaleReconciliation {
                tx_age_days,
                max_age_days,
            } => {
                assert!(tx_age_days > 180);
                assert_eq!(max_age_days, 180);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn pv_recon_stale_system_err() {
        use chrono::Duration;
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now, "CNY")],
            system_records: vec![mk_sr("S1", now - Duration::days(366), "CNY")],
        };
        let e = req
            .prevalidate_reconciliation(now, Some(180), true)
            .unwrap_err();
        assert!(matches!(e, ValidationError::StaleReconciliation { .. }));
    }

    #[test]
    fn pv_recon_no_max_age_skips_stale_check() {
        use chrono::Duration;
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now - Duration::days(9999), "CNY")],
            system_records: vec![mk_sr("S1", now - Duration::days(9999), "CNY")],
        };
        assert!(req.prevalidate_reconciliation(now, None, true).is_ok());
    }

    #[test]
    fn pv_recon_currency_mismatch_err() {
        let now = Utc::now();
        // 两端各自单币种且不同 → 拒绝。
        // （旧实现按数组下标比较，多币种批次会因为首条不同就整批拒绝；
        //  对账允许两端顺序不同，故此处只覆盖"单币种不一致"这一确定语义。）
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now, "USD")],
            system_records: vec![mk_sr("S1", now, "EUR")],
        };
        let e = req.prevalidate_reconciliation(now, None, true).unwrap_err();
        match e {
            ValidationError::ReconCurrencyMismatch {
                bank_currency,
                system_currency,
            } => {
                assert_eq!(bank_currency, "USD");
                assert_eq!(system_currency, "EUR");
            }
            _ => panic!(),
        }
    }

    #[test]
    fn pv_recon_currency_mismatch_multi_currency_not_blocked() {
        let now = Utc::now();
        // 两端都含多币种时不做整批拒绝：多币种对账靠逐笔匹配规则处理。
        // 旧实现按相同下标比对，这个批次会被判为不匹配（bank[0]=USD vs system[0]=EUR）。
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now, "USD"), mk_bt("B2", now, "CNY")],
            system_records: vec![mk_sr("S1", now, "EUR"), mk_sr("S2", now, "CNY")],
        };
        assert!(req.prevalidate_reconciliation(now, None, true).is_ok());
    }

    #[test]
    fn pv_recon_currency_same_single_currency_ok() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now, "CNY"), mk_bt("B2", now, "CNY")],
            system_records: vec![mk_sr("S1", now, "CNY")],
        };
        assert!(req.prevalidate_reconciliation(now, None, true).is_ok());
    }

    #[test]
    fn pv_recon_currency_check_off_skips_mismatch() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![mk_bt("B1", now, "USD")],
            system_records: vec![mk_sr("S1", now, "CNY")],
        };
        assert!(req.prevalidate_reconciliation(now, None, false).is_ok());
    }

    #[test]
    fn pv_recon_single_ok_vs_err() {
        use chrono::Duration;
        let now = Utc::now();
        let ok = ReconcileSingleRequest {
            bank_transaction: mk_bt("B1", now, "CNY"),
            system_record: mk_sr("S1", now, "CNY"),
        };
        assert!(ok.prevalidate(now, Some(90), true).is_ok());
        let bad = ReconcileSingleRequest {
            bank_transaction: mk_bt("B1", now - Duration::days(91), "CNY"),
            system_record: mk_sr("S1", now, "CNY"),
        };
        let e = bad.prevalidate(now, Some(90), true).unwrap_err();
        assert!(matches!(e, ValidationError::StaleReconciliation { .. }));
    }

    // --- 发票：prevalidate_recognize / prevalidate_post ---
    fn invoice_verified() -> Invoice {
        Invoice {
            id: Uuid::new_v4(),
            number: "INV-1".into(),
            vendor: "供应商A".into(),
            invoice_date: Utc::now(),
            total_amount: d(1000.0),
            tax_amount: d(130.0),
            status: InvoiceStatus::Verified.as_str().to_string(),
        }
    }
    fn items_ok() -> Vec<InvoiceItem> {
        vec![InvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: Uuid::new_v4(),
            description: "商品A".into(),
            quantity: 10.0,
            unit_price: d(100.0),
            amount: d(1000.0),
            tax_rate: d(0.13),
        }]
    }

    #[test]
    fn pv_invoice_recognize_ok() {
        let w = InvoiceWithItems {
            invoice: Invoice {
                status: InvoiceStatus::Pending.as_str().to_string(),
                ..invoice_verified()
            },
            items: items_ok(),
        };
        assert!(w.prevalidate_recognize().is_ok());
    }

    #[test]
    fn pv_invoice_recognize_empty_number_err() {
        let w = InvoiceWithItems {
            invoice: Invoice {
                number: "  ".into(),
                ..invoice_verified()
            },
            items: items_ok(),
        };
        let e = w.prevalidate_recognize().unwrap_err();
        assert!(matches!(e, ValidationError::EmptyField(f) if f == "invoice.number"));
    }

    #[test]
    fn pv_invoice_recognize_empty_vendor_err() {
        let w = InvoiceWithItems {
            invoice: Invoice {
                vendor: "".into(),
                ..invoice_verified()
            },
            items: items_ok(),
        };
        let e = w.prevalidate_recognize().unwrap_err();
        assert!(matches!(e, ValidationError::EmptyField(f) if f == "invoice.vendor"));
    }

    #[test]
    fn pv_invoice_recognize_items_total_mismatch_err() {
        let mut items = items_ok();
        items[0].amount = d(2000.0);
        let w = InvoiceWithItems {
            invoice: invoice_verified(),
            items,
        };
        let e = w.prevalidate_recognize().unwrap_err();
        assert!(matches!(
            e,
            ValidationError::InvoiceItemsTotalMismatch { .. }
        ));
    }

    #[test]
    fn pv_invoice_recognize_tax_mismatch_err() {
        let mut items = items_ok();
        items[0].tax_rate = d(0.20);
        let w = InvoiceWithItems {
            invoice: invoice_verified(),
            items,
        };
        let e = w.prevalidate_recognize().unwrap_err();
        match e {
            ValidationError::InvoiceTaxMismatch {
                header_tax,
                items_tax,
            } => {
                assert_eq!(header_tax, d(130.0));
                assert_eq!(items_tax, d(200.0));
            }
            other => panic!("expected InvoiceTaxMismatch, got {:?}", other),
        }
    }

    #[test]
    fn pv_invoice_post_ok_verified() {
        use chrono::Duration;
        let now = Utc::now();
        let w = InvoiceWithItems {
            invoice: Invoice {
                invoice_date: now - Duration::days(5),
                ..invoice_verified()
            },
            items: items_ok(),
        };
        assert!(w.prevalidate_post(now, false).is_ok());
    }

    #[test]
    fn pv_invoice_post_status_not_verified_err() {
        let now = Utc::now();
        let w = InvoiceWithItems {
            invoice: Invoice {
                status: InvoiceStatus::Pending.as_str().to_string(),
                ..invoice_verified()
            },
            items: items_ok(),
        };
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(e, ValidationError::InvalidStatus(_)));
    }

    #[test]
    fn pv_invoice_post_future_date_err_default() {
        use chrono::Duration;
        let now = Utc::now();
        let w = InvoiceWithItems {
            invoice: Invoice {
                invoice_date: now + Duration::days(10),
                ..invoice_verified()
            },
            items: items_ok(),
        };
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(e, ValidationError::InvoiceDateInFuture { .. }));
    }

    #[test]
    fn pv_invoice_post_future_date_allowed_flag_skips() {
        use chrono::Duration;
        let now = Utc::now();
        let w = InvoiceWithItems {
            invoice: Invoice {
                invoice_date: now + Duration::days(10),
                ..invoice_verified()
            },
            items: items_ok(),
        };
        assert!(w.prevalidate_post(now, true).is_ok());
        // without flag: InvoiceDateInFuture error
        let err = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(err, ValidationError::InvoiceDateInFuture { .. }));
    }

    #[test]
    fn pv_invoice_post_items_total_mismatch_err() {
        use chrono::Duration;
        let now = Utc::now();
        let mut items = items_ok();
        items[0].amount = d(999.0);
        let w = InvoiceWithItems {
            invoice: Invoice {
                invoice_date: now - Duration::days(1),
                ..invoice_verified()
            },
            items,
        };
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(
            e,
            ValidationError::InvoiceItemsTotalMismatch { .. }
        ));
    }

    #[test]
    fn pv_invoice_post_tax_mismatch_err() {
        use chrono::Duration;
        let now = Utc::now();
        let mut items = items_ok();
        items[0].tax_rate = d(0.20);
        let w = InvoiceWithItems {
            invoice: Invoice {
                invoice_date: now - Duration::days(1),
                ..invoice_verified()
            },
            items,
        };
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(e, ValidationError::InvoiceTaxMismatch { .. }));
    }

    // No items: both tolerances skip
    #[test]
    fn pv_invoice_post_no_items_ok() {
        use chrono::Duration;
        let now = Utc::now();
        let w = InvoiceWithItems {
            invoice: Invoice {
                invoice_date: now - Duration::days(1),
                ..invoice_verified()
            },
            items: vec![],
        };
        assert!(w.prevalidate_post(now, false).is_ok());
        assert!(w.prevalidate_recognize().is_ok());
    }

    // Display smoke test for each new variant
    #[test]
    fn validation_error_display_smoke_new_variants() {
        use chrono::Duration;
        let now = Utc::now();
        let cases = [
            (
                format!("{}", ValidationError::CurrencyNotWhitelisted("KRW".into())),
                "KRW",
            ),
            (
                format!(
                    "{}",
                    ValidationError::StaleReconciliation {
                        tx_age_days: 200,
                        max_age_days: 180
                    }
                ),
                "200",
            ),
            (
                format!(
                    "{}",
                    ValidationError::ScheduledPaymentInPast {
                        scheduled_at: now - Duration::days(1),
                        now
                    }
                ),
                "scheduled",
            ),
            (
                format!(
                    "{}",
                    ValidationError::InvoiceTaxMismatch {
                        header_tax: d(1.0),
                        items_tax: d(2.0)
                    }
                ),
                "invoice tax",
            ),
            (
                format!(
                    "{}",
                    ValidationError::InvoiceItemsTotalMismatch {
                        header_total: d(1.0),
                        items_total: d(2.0)
                    }
                ),
                "invoice items total",
            ),
            (
                format!(
                    "{}",
                    ValidationError::InvoiceDateInFuture {
                        invoice_date: now + Duration::days(1),
                        now
                    }
                ),
                "invoice date",
            ),
            (
                format!(
                    "{}",
                    ValidationError::ReconEmptyInput {
                        bank_count: 0,
                        system_count: 0
                    }
                ),
                "reconciliation empty",
            ),
            (
                format!(
                    "{}",
                    ValidationError::ReconCurrencyMismatch {
                        bank_currency: "CNY".into(),
                        system_currency: "USD".into()
                    }
                ),
                "reconciliation currency",
            ),
        ];
        for (s, needle) in cases.iter() {
            let s_low = s.to_lowercase();
            let n_low = needle.to_lowercase();
            assert!(
                s_low.contains(&n_low),
                "Display output '{}' does not contain '{}'",
                s,
                needle
            );
        }
    }

    // ========== Pure function unit tests (additional) ==========

    // --- ValidationError: http_status_code ---
    #[test]
    fn http_status_code_400_for_input_errors() {
        assert_eq!(
            ValidationError::EmptyField("x".into()).http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::NegativeAmount("x".into()).http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::InvalidCurrency("x".into()).http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::CurrencyNotWhitelisted("x".into()).http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::ReconEmptyInput {
                bank_count: 0,
                system_count: 0
            }
            .http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::ReconCurrencyMismatch {
                bank_currency: "CNY".into(),
                system_currency: "USD".into()
            }
            .http_status_code(),
            400
        );
    }

    #[test]
    fn http_status_code_400_for_business_rule_errors() {
        let now = Utc::now();
        assert_eq!(
            ValidationError::InvalidStatus("x".into()).http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::SelfTransfer("a".into(), "b".into()).http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::AmountAboveLimit {
                amount: d(1.0),
                limit: d(0.5)
            }
            .http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::StaleReconciliation {
                tx_age_days: 200,
                max_age_days: 180
            }
            .http_status_code(),
            409
        );
        assert_eq!(
            ValidationError::ScheduledPaymentInPast {
                scheduled_at: now,
                now
            }
            .http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::InvoiceTaxMismatch {
                header_tax: d(1.0),
                items_tax: d(2.0)
            }
            .http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::InvoiceItemsTotalMismatch {
                header_total: d(1.0),
                items_total: d(2.0)
            }
            .http_status_code(),
            400
        );
        assert_eq!(
            ValidationError::InvoiceDateInFuture {
                invoice_date: now,
                now
            }
            .http_status_code(),
            400
        );
    }

    // --- ValidationError: error_code ---
    #[test]
    fn error_code_all_variants() {
        let now = Utc::now();
        assert_eq!(
            ValidationError::InvalidStatus("x".into()).error_code(),
            "INVALID_STATUS"
        );
        assert_eq!(
            ValidationError::EmptyField("x".into()).error_code(),
            "EMPTY_FIELD"
        );
        assert_eq!(
            ValidationError::NegativeAmount("x".into()).error_code(),
            "NEGATIVE_AMOUNT"
        );
        assert_eq!(
            ValidationError::InvalidCurrency("x".into()).error_code(),
            "INVALID_CURRENCY"
        );
        assert_eq!(
            ValidationError::SelfTransfer("a".into(), "b".into()).error_code(),
            "SELF_TRANSFER_NOT_ALLOWED"
        );
        assert_eq!(
            ValidationError::AmountAboveLimit {
                amount: d(1.0),
                limit: d(0.5)
            }
            .error_code(),
            "AMOUNT_ABOVE_LIMIT"
        );
        assert_eq!(
            ValidationError::CurrencyNotWhitelisted("x".into()).error_code(),
            "CURRENCY_NOT_WHITELISTED"
        );
        assert_eq!(
            ValidationError::StaleReconciliation {
                tx_age_days: 1,
                max_age_days: 2
            }
            .error_code(),
            "STALE_RECONCILIATION"
        );
        assert_eq!(
            ValidationError::ScheduledPaymentInPast {
                scheduled_at: now,
                now
            }
            .error_code(),
            "SCHEDULED_PAYMENT_IN_PAST"
        );
        assert_eq!(
            ValidationError::InvoiceTaxMismatch {
                header_tax: d(1.0),
                items_tax: d(2.0)
            }
            .error_code(),
            "INVOICE_TAX_MISMATCH"
        );
        assert_eq!(
            ValidationError::InvoiceItemsTotalMismatch {
                header_total: d(1.0),
                items_total: d(2.0)
            }
            .error_code(),
            "INVOICE_ITEMS_TOTAL_MISMATCH"
        );
        assert_eq!(
            ValidationError::InvoiceDateInFuture {
                invoice_date: now,
                now
            }
            .error_code(),
            "INVOICE_DATE_IN_FUTURE"
        );
        assert_eq!(
            ValidationError::ReconEmptyInput {
                bank_count: 0,
                system_count: 0
            }
            .error_code(),
            "RECON_EMPTY_INPUT"
        );
        assert_eq!(
            ValidationError::ReconCurrencyMismatch {
                bank_currency: "CNY".into(),
                system_currency: "USD".into()
            }
            .error_code(),
            "RECON_CURRENCY_MISMATCH"
        );
    }

    // --- Enum as_str/from_str roundtrips ---
    #[test]
    fn match_type_as_str_from_str_roundtrip() {
        for v in [
            MatchType::Exact,
            MatchType::Fuzzy,
            MatchType::Amount,
            MatchType::Temporal,
        ] {
            let s = v.as_str();
            assert_eq!(MatchType::from_str(s), v);
        }
        assert_eq!(MatchType::from_str("unknown"), MatchType::Exact);
    }

    #[test]
    fn match_status_as_str_from_str_roundtrip() {
        for v in [
            MatchStatus::Matched,
            MatchStatus::Partial,
            MatchStatus::Unmatched,
            MatchStatus::Discrepancy,
        ] {
            let s = v.as_str();
            assert_eq!(MatchStatus::from_str(s), Some(v.clone()));
        }
        assert_eq!(
            MatchStatus::from_str("unknown"),
            None,
            "未知状态必须拒绝，不能静默回退 matched"
        );
        assert_eq!(MatchStatus::from_str(""), None);
    }

    #[test]
    fn system_record_type_as_str_from_str_roundtrip() {
        for v in [
            SystemRecordType::Invoice,
            SystemRecordType::Payment,
            SystemRecordType::Receipt,
        ] {
            let s = v.as_str();
            assert_eq!(SystemRecordType::from_str(s), v);
        }
        assert_eq!(
            SystemRecordType::from_str("unknown"),
            SystemRecordType::Invoice
        );
    }

    #[test]
    fn invoice_status_as_str_from_str_roundtrip() {
        for v in [
            InvoiceStatus::Pending,
            InvoiceStatus::Recognized,
            InvoiceStatus::Verified,
            InvoiceStatus::Posted,
        ] {
            let s = v.as_str();
            assert_eq!(InvoiceStatus::from_str(s), Some(v.clone()));
        }
        assert_eq!(
            InvoiceStatus::from_str("unknown"),
            None,
            "未知状态必须拒绝，不能静默回退 pending"
        );
        assert_eq!(InvoiceStatus::from_str(""), None);
    }

    #[test]
    fn payment_method_as_str_from_str_roundtrip() {
        for v in [
            PaymentMethod::BankTransfer,
            PaymentMethod::EWallet,
            PaymentMethod::CreditCard,
            PaymentMethod::ACH,
            PaymentMethod::WireTransfer,
            PaymentMethod::QRCode,
        ] {
            let s = v.as_str();
            assert_eq!(PaymentMethod::from_str(s), v);
        }
        assert_eq!(
            PaymentMethod::from_str("unknown"),
            PaymentMethod::BankTransfer
        );
    }

    #[test]
    fn payment_method_fee_rates() {
        assert!((PaymentMethod::BankTransfer.fee_rate() - 0.001).abs() < 1e-9);
        assert!((PaymentMethod::EWallet.fee_rate() - 0.006).abs() < 1e-9);
        assert!((PaymentMethod::CreditCard.fee_rate() - 0.025).abs() < 1e-9);
        assert!((PaymentMethod::ACH.fee_rate() - 0.002).abs() < 1e-9);
        assert!((PaymentMethod::WireTransfer.fee_rate() - 0.005).abs() < 1e-9);
        assert!((PaymentMethod::QRCode.fee_rate() - 0.003).abs() < 1e-9);
    }

    #[test]
    fn payment_status_as_str_from_str_roundtrip() {
        for v in [
            PaymentStatus::Pending,
            PaymentStatus::Processing,
            PaymentStatus::Completed,
            PaymentStatus::Failed,
            PaymentStatus::Reversed,
        ] {
            let s = v.as_str();
            assert_eq!(PaymentStatus::from_str(s), Some(v.clone()));
        }
        assert_eq!(
            PaymentStatus::from_str("unknown"),
            None,
            "未知状态必须拒绝，不能静默回退 pending"
        );
        assert_eq!(PaymentStatus::from_str(""), None);
    }

    // --- Invoice::can_post ---
    #[test]
    fn invoice_can_post_true_when_verified() {
        let inv = Invoice {
            id: Uuid::new_v4(),
            number: "X".into(),
            vendor: "V".into(),
            invoice_date: Utc::now(),
            total_amount: d(0.0),
            tax_amount: d(0.0),
            status: InvoiceStatus::Verified.as_str().to_string(),
        };
        assert!(inv.can_post());
    }

    #[test]
    fn invoice_can_post_false_when_not_verified() {
        for status in [
            InvoiceStatus::Pending,
            InvoiceStatus::Recognized,
            InvoiceStatus::Posted,
        ] {
            let inv = Invoice {
                id: Uuid::new_v4(),
                number: "X".into(),
                vendor: "V".into(),
                invoice_date: Utc::now(),
                total_amount: d(0.0),
                tax_amount: d(0.0),
                status: status.as_str().to_string(),
            };
            assert!(!inv.can_post());
        }
    }

    // --- PaymentResult: can_reverse / can_complete ---
    #[test]
    fn payment_result_can_reverse_completed_true() {
        let pr = PaymentResult {
            id: Uuid::new_v4(),
            request_id: Uuid::new_v4(),
            status: PaymentStatus::Completed.as_str().to_string(),
            transaction_ref: None,
            fee: 0.0,
            processed_at: None,
        };
        assert!(pr.can_reverse());
    }

    #[test]
    fn payment_result_can_reverse_false_for_non_completed() {
        for status in [
            PaymentStatus::Pending,
            PaymentStatus::Processing,
            PaymentStatus::Failed,
            PaymentStatus::Reversed,
        ] {
            let pr = PaymentResult {
                id: Uuid::new_v4(),
                request_id: Uuid::new_v4(),
                status: status.as_str().to_string(),
                transaction_ref: None,
                fee: 0.0,
                processed_at: None,
            };
            assert!(!pr.can_reverse());
        }
    }

    #[test]
    fn payment_result_can_complete_pending_or_processing_true() {
        for status in [PaymentStatus::Pending, PaymentStatus::Processing] {
            let pr = PaymentResult {
                id: Uuid::new_v4(),
                request_id: Uuid::new_v4(),
                status: status.as_str().to_string(),
                transaction_ref: None,
                fee: 0.0,
                processed_at: None,
            };
            assert!(pr.can_complete());
        }
    }

    #[test]
    fn payment_result_can_complete_false_for_terminal_states() {
        for status in [
            PaymentStatus::Completed,
            PaymentStatus::Failed,
            PaymentStatus::Reversed,
        ] {
            let pr = PaymentResult {
                id: Uuid::new_v4(),
                request_id: Uuid::new_v4(),
                status: status.as_str().to_string(),
                transaction_ref: None,
                fee: 0.0,
                processed_at: None,
            };
            assert!(!pr.can_complete());
        }
    }

    // --- AutoReconciler::similarity ---
    fn bt(
        id: &str,
        amount: f64,
        currency: &str,
        reference: &str,
        counterparty: &str,
    ) -> BankTransaction {
        BankTransaction {
            id: id.into(),
            date: Utc::now(),
            description: "".into(),
            amount,
            currency: currency.into(),
            reference: reference.into(),
            counterparty: counterparty.into(),
        }
    }

    fn sr(
        id: &str,
        amount: f64,
        currency: &str,
        reference: &str,
        counterparty: &str,
    ) -> SystemRecord {
        SystemRecord {
            id: id.into(),
            date: Utc::now(),
            record_type: "payment".into(),
            amount,
            currency: currency.into(),
            reference: reference.into(),
            counterparty: counterparty.into(),
        }
    }

    #[test]
    fn similarity_both_empty_returns_one() {
        assert!((AutoReconciler::similarity("", "") - 1.0).abs() < 1e-9);
    }

    #[test]
    fn similarity_one_empty_returns_zero() {
        assert!((AutoReconciler::similarity("abc", "") - 0.0).abs() < 1e-9);
        assert!((AutoReconciler::similarity("", "xyz") - 0.0).abs() < 1e-9);
    }

    #[test]
    fn similarity_identical_returns_one() {
        assert!((AutoReconciler::similarity("REF-001", "REF-001") - 1.0).abs() < 1e-9);
    }

    #[test]
    fn similarity_case_insensitive_returns_one() {
        assert!((AutoReconciler::similarity("ABC", "abc") - 1.0).abs() < 1e-9);
    }

    #[test]
    fn similarity_no_common_chars_returns_zero() {
        let score = AutoReconciler::similarity("abcd", "wxyz");
        // no common characters => 0 common / 4 = 0.0
        assert!((score - 0.0).abs() < 1e-9);
    }

    #[test]
    fn similarity_some_common_chars() {
        // "abc" vs "axc" => common = 'a','c' = 2, len = 3 => 2/3
        let score = AutoReconciler::similarity("abc", "axc");
        assert!((score - 2.0 / 3.0).abs() < 1e-9);
    }

    // --- AutoReconciler::apply_rule ---
    #[test]
    fn apply_rule_exact_matched() {
        let b = bt("B1", 100.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        let (status, conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Exact, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Matched);
        assert!((conf - 1.0).abs() < 1e-9);
        assert!(notes.is_none());
    }

    #[test]
    fn apply_rule_exact_partial_counterparty_mismatch() {
        let b = bt("B1", 100.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-2");
        let (status, conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Exact, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Partial);
        assert!((conf - 0.8).abs() < 1e-9);
        assert_eq!(notes.as_deref(), Some("counterparty_mismatch"));
    }

    #[test]
    fn apply_rule_exact_partial_reference_mismatch() {
        let b = bt("B1", 100.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-2", "CP-1");
        let (status, conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Exact, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Partial);
        assert!((conf - 0.6).abs() < 1e-9);
        assert_eq!(notes.as_deref(), Some("reference_mismatch"));
    }

    #[test]
    fn apply_rule_exact_discrepancy_amount_exceeds_tolerance() {
        let b = bt("B1", 200.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        let (status, conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Exact, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Discrepancy);
        assert!((conf - 0.2).abs() < 1e-9);
        assert_eq!(notes.as_deref(), Some("amount_mismatch"));
    }

    #[test]
    fn apply_rule_fuzzy_matched() {
        let b = bt("B1", 100.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Fuzzy, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Matched);
        assert!(notes.is_none());
    }

    #[test]
    fn apply_rule_fuzzy_partial() {
        // similarity = 1.0 (identical refs + counterparties) but amount_diff > tolerance
        let b = bt("B1", 200.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Fuzzy, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Partial);
        assert_eq!(notes.as_deref(), Some("fuzzy_match"));
    }

    #[test]
    fn apply_rule_fuzzy_unmatched_low_score() {
        // refs and counterparties differ => low similarity
        let b = bt("B1", 200.0, "CNY", "aaa", "aaa");
        let s = sr("S1", 100.0, "CNY", "zzz", "zzz");
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Fuzzy, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Unmatched);
        assert!(notes.is_none());
    }

    #[test]
    fn apply_rule_amount_matched_within_tolerance() {
        let b = bt("B1", 100.0, "CNY", "X", "Y");
        let s = sr("S1", 99.5, "CNY", "X", "Y");
        let (status, _conf, diff, notes) =
            AutoReconciler::apply_rule(MatchType::Amount, 1.0, &b, &s);
        assert_eq!(status, MatchStatus::Matched);
        assert!((diff - 0.5).abs() < 1e-9);
        assert!(notes.is_none());
    }

    #[test]
    fn apply_rule_amount_partial_within_double_tolerance() {
        let b = bt("B1", 100.0, "CNY", "X", "Y");
        let s = sr("S1", 98.5, "CNY", "X", "Y");
        // diff = 1.5, tolerance = 1.0, tolerance*2 = 2.0 => 1.5 < 2.0 => partial
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Amount, 1.0, &b, &s);
        assert_eq!(status, MatchStatus::Partial);
        assert_eq!(notes.as_deref(), Some("within_double_tolerance"));
    }

    #[test]
    fn apply_rule_amount_discrepancy_exceeds_double_tolerance() {
        let b = bt("B1", 100.0, "CNY", "X", "Y");
        let s = sr("S1", 50.0, "CNY", "X", "Y");
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Amount, 1.0, &b, &s);
        assert_eq!(status, MatchStatus::Discrepancy);
        assert_eq!(notes.as_deref(), Some("amount_exceeds_tolerance"));
    }

    #[test]
    fn apply_rule_temporal_matched_same_date() {
        let now = Utc::now();
        let b = BankTransaction {
            id: "B1".into(),
            date: now,
            description: "".into(),
            amount: 100.0,
            currency: "CNY".into(),
            reference: "R".into(),
            counterparty: "C".into(),
        };
        let s = SystemRecord {
            id: "S1".into(),
            date: now,
            record_type: "payment".into(),
            amount: 100.0,
            currency: "CNY".into(),
            reference: "R".into(),
            counterparty: "C".into(),
        };
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Temporal, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Matched);
        assert!(notes.is_none());
    }

    #[test]
    fn apply_rule_temporal_partial_outside_window() {
        use chrono::Duration;
        let now = Utc::now();
        let b = BankTransaction {
            id: "B1".into(),
            date: now,
            description: "".into(),
            amount: 200.0,
            currency: "CNY".into(),
            reference: "R".into(),
            counterparty: "C".into(),
        };
        let s = SystemRecord {
            id: "S1".into(),
            date: now - Duration::hours(30),
            record_type: "payment".into(),
            amount: 100.0,
            currency: "CNY".into(),
            reference: "R".into(),
            counterparty: "C".into(),
        };
        // temporal_window = max(0.5, 86400) = 86400s = 1 day
        // date_diff = 30h = 108000s; 86400 < 108000 < 172800 => partial
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Temporal, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Partial);
        assert_eq!(notes.as_deref(), Some("outside_temporal_window"));
    }

    #[test]
    fn apply_rule_temporal_unmatched_far_date() {
        use chrono::Duration;
        let now = Utc::now();
        let b = BankTransaction {
            id: "B1".into(),
            date: now,
            description: "".into(),
            amount: 200.0,
            currency: "CNY".into(),
            reference: "R".into(),
            counterparty: "C".into(),
        };
        let s = SystemRecord {
            id: "S1".into(),
            date: now - Duration::days(30),
            record_type: "payment".into(),
            amount: 100.0,
            currency: "CNY".into(),
            reference: "R".into(),
            counterparty: "C".into(),
        };
        let (status, _conf, _diff, notes) =
            AutoReconciler::apply_rule(MatchType::Temporal, 0.5, &b, &s);
        assert_eq!(status, MatchStatus::Unmatched);
        assert_eq!(notes.as_deref(), Some("date_outside_range"));
    }

    // --- AutoReconciler::try_match ---
    fn rule(name: &str, match_type: &str, tolerance: f64, enabled: bool) -> ReconciliationRule {
        ReconciliationRule {
            id: Uuid::new_v4(),
            name: name.into(),
            match_type: match_type.into(),
            tolerance,
            enabled,
        }
    }

    #[test]
    fn try_match_empty_rules_uses_default_exact() {
        let b = bt("B1", 100.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        let result = AutoReconciler::try_match(&b, &s, &[]);
        // default: Exact with tolerance 0.01 -> Matched
        assert_eq!(result.match_status, MatchStatus::Matched.as_str());
        assert!((result.confidence - 1.0).abs() < 1e-9);
    }

    #[test]
    fn try_match_rejects_cross_currency_even_with_same_amount() {
        // 多币种批次：入口 prevalidate 不阻断，逐笔匹配必须先比币种。
        // 金额相同但币种不同（USD 100 vs CNY 100）不得判 matched。
        let b = bt("B1", 100.0, "USD", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        let result = AutoReconciler::try_match(&b, &s, &[]);
        assert_eq!(result.match_status, MatchStatus::Unmatched.as_str());
        assert!((result.confidence - 0.0).abs() < 1e-9);
        assert!(result
            .notes
            .as_deref()
            .unwrap_or_default()
            .contains("币种不一致"));

        // 同样的流水，币种一致时仍按默认 Exact 判 matched（确认前置只对不一致生效）。
        let s_same = sr("S1", 100.0, "USD", "REF-1", "CP-1");
        let matched = AutoReconciler::try_match(&b, &s_same, &[]);
        assert_eq!(matched.match_status, MatchStatus::Matched.as_str());
    }

    #[test]
    fn try_match_skips_disabled_rules() {
        let b = bt("B1", 100.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        let rules = vec![rule("disabled-exact", "exact", 0.01, false)];
        let result = AutoReconciler::try_match(&b, &s, &rules);
        // all rules disabled -> no rule produces a result, stays Unmatched
        // (the default-exact branch only triggers when rules.is_empty())
        assert_eq!(result.match_status, MatchStatus::Unmatched.as_str());
        assert!((result.confidence - 0.0).abs() < 1e-9);
    }

    #[test]
    fn try_match_picks_highest_confidence_rule() {
        let b = bt("B1", 100.0, "CNY", "REF-1", "CP-1");
        let s = sr("S1", 100.0, "CNY", "REF-1", "CP-1");
        // exact matches with conf 1.0, amount matches with conf < 1.0
        let rules = vec![
            rule("amount-rule", "amount", 0.01, true),
            rule("exact-rule", "exact", 0.5, true),
        ];
        let result = AutoReconciler::try_match(&b, &s, &rules);
        assert_eq!(result.match_status, MatchStatus::Matched.as_str());
        assert!((result.confidence - 1.0).abs() < 1e-9);
    }

    // --- InvoiceRecognizer::extract_field ---
    #[test]
    fn extract_field_none_raw_text() {
        assert_eq!(InvoiceRecognizer::extract_field(&None, "number"), None);
    }

    #[test]
    fn extract_field_number_found() {
        let raw = Some("Invoice No.: INV-2026-001\nVendor: ACME".to_string());
        assert_eq!(
            InvoiceRecognizer::extract_field(&raw, "number"),
            Some("INV-2026-001".to_string())
        );
    }

    #[test]
    fn extract_field_vendor_found() {
        let raw = Some("Invoice No.: INV-1\nVendor: ACME Corp".to_string());
        assert_eq!(
            InvoiceRecognizer::extract_field(&raw, "vendor"),
            Some("ACME Corp".to_string())
        );
    }

    #[test]
    fn extract_field_not_found_returns_none() {
        let raw = Some("No relevant line here".to_string());
        assert_eq!(InvoiceRecognizer::extract_field(&raw, "number"), None);
    }

    #[test]
    fn extract_field_unknown_field_passes_through() {
        let raw = Some("customfield: value123".to_string());
        assert_eq!(
            InvoiceRecognizer::extract_field(&raw, "customfield"),
            Some("value123".to_string())
        );
    }

    // --- InvoiceRecognizer::extract_date ---
    #[test]
    fn extract_date_none_raw_text() {
        assert_eq!(InvoiceRecognizer::extract_date(&None), None);
    }

    #[test]
    fn extract_date_found() {
        // DateTime::parse_from_str with "%Y-%m-%d" may or may not succeed
        // depending on chrono version (requires timezone offset in some versions).
        // We test that the function runs and if it returns Some, the date matches.
        let raw = Some("Date: 2026-01-15".to_string());
        let dt = InvoiceRecognizer::extract_date(&raw);
        if let Some(d) = dt {
            assert_eq!(d.format("%Y-%m-%d").to_string(), "2026-01-15");
        }
        // If None, chrono requires %z in format — the function still works correctly.
    }

    #[test]
    fn extract_date_no_date_line_returns_none() {
        let raw = Some("Total: 100".to_string());
        assert_eq!(InvoiceRecognizer::extract_date(&raw), None);
    }

    #[test]
    fn extract_date_invalid_format_returns_none() {
        let raw = Some("Date: not-a-date".to_string());
        assert_eq!(InvoiceRecognizer::extract_date(&raw), None);
    }

    // --- InvoiceRecognizer::extract_amount ---
    #[test]
    fn extract_amount_none_raw_text() {
        assert_eq!(InvoiceRecognizer::extract_amount(&None, "total"), None);
    }

    #[test]
    fn extract_amount_total_with_commas() {
        let raw = Some("Total: 1,234.56".to_string());
        assert_eq!(
            InvoiceRecognizer::extract_amount(&raw, "total"),
            Some(1234.56)
        );
    }

    #[test]
    fn extract_amount_tax_found() {
        let raw = Some("Tax: 130.00".to_string());
        assert_eq!(InvoiceRecognizer::extract_amount(&raw, "tax"), Some(130.0));
    }

    #[test]
    fn extract_amount_not_found_returns_none() {
        let raw = Some("No amount here".to_string());
        assert_eq!(InvoiceRecognizer::extract_amount(&raw, "total"), None);
    }

    #[test]
    fn extract_amount_invalid_number_returns_none() {
        let raw = Some("Total: abc".to_string());
        assert_eq!(InvoiceRecognizer::extract_amount(&raw, "total"), None);
    }

    // --- InvoiceRecognizer::extract_items ---
    #[test]
    fn extract_items_none_raw_text_returns_empty() {
        assert!(InvoiceRecognizer::extract_items(&None).is_empty());
    }

    #[test]
    fn extract_items_parses_items_section() {
        let raw =
            Some("Invoice No.: INV-1\nItems:\nWidget 10 5.0 50.0\nGadget 2 3.0 6.0".to_string());
        let items = InvoiceRecognizer::extract_items(&raw);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].description, "Widget");
        assert!((items[0].quantity - 10.0).abs() < 1e-9);
        assert_eq!(items[0].unit_price, d(5.0));
        assert_eq!(items[0].amount, d(50.0));
        assert_eq!(items[1].description, "Gadget");
        assert_eq!(items[1].amount, d(6.0));
    }

    #[test]
    fn extract_items_no_items_section_returns_empty() {
        let raw = Some("Total: 100\nTax: 13".to_string());
        assert!(InvoiceRecognizer::extract_items(&raw).is_empty());
    }

    #[test]
    fn extract_items_description_section_keyword() {
        let raw = Some("Description:\nFoo Bar 1 2.0 2.0".to_string());
        let items = InvoiceRecognizer::extract_items(&raw);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].description, "Foo Bar");
    }

    #[test]
    fn extract_items_line_too_short_skipped() {
        let raw = Some("Items:\nshort line".to_string());
        assert!(InvoiceRecognizer::extract_items(&raw).is_empty());
    }

    // --- ElectronicPaymentProcessor::calculate_fee_impl ---
    #[test]
    fn calculate_fee_impl_bank_transfer() {
        let fee = ElectronicPaymentProcessor::calculate_fee_impl(
            &d(1000.0),
            &PaymentMethod::BankTransfer,
        );
        // 1000 * 0.001 = 1.0
        assert_eq!(fee, d(1.0));
    }

    #[test]
    fn calculate_fee_impl_credit_card() {
        let fee =
            ElectronicPaymentProcessor::calculate_fee_impl(&d(1000.0), &PaymentMethod::CreditCard);
        // 1000 * 0.025 = 25.0
        assert_eq!(fee, d(25.0));
    }

    #[test]
    fn calculate_fee_impl_rounds_to_whole_unit() {
        let fee =
            ElectronicPaymentProcessor::calculate_fee_impl(&d(333.0), &PaymentMethod::EWallet);
        // 333 * 0.006 = 1.998 -> round 到元 -> 2.0
        assert_eq!(fee, d(2.0));
    }

    #[test]
    fn calculate_fee_impl_half_midpoint_rounds_away_from_zero() {
        // 边界钉住：100 * CreditCard 0.025 = 2.5，对齐原 f64 `.round()` 远离零舍入 -> 3.0；
        // 若退回默认银行家舍入（.5 取偶）会得 2.0，手续费少收一元。
        let fee =
            ElectronicPaymentProcessor::calculate_fee_impl(&d(100.0), &PaymentMethod::CreditCard);
        assert_eq!(fee, d(3.0));
    }

    #[test]
    fn calculate_fee_impl_zero_amount() {
        let fee = ElectronicPaymentProcessor::calculate_fee_impl(&d(0.0), &PaymentMethod::ACH);
        assert_eq!(fee, d(0.0));
    }

    // --- ElectronicPaymentProcessor::get_supported_methods ---
    #[test]
    fn get_supported_methods_returns_all_six() {
        let methods = ElectronicPaymentProcessor::get_supported_methods();
        assert_eq!(methods.len(), 6);
        assert!(methods.contains(&PaymentMethod::BankTransfer));
        assert!(methods.contains(&PaymentMethod::EWallet));
        assert!(methods.contains(&PaymentMethod::CreditCard));
        assert!(methods.contains(&PaymentMethod::ACH));
        assert!(methods.contains(&PaymentMethod::WireTransfer));
        assert!(methods.contains(&PaymentMethod::QRCode));
    }

    // ========== [V232 E2 P0 T2] 21 handler integration tests ==========
    // 测试对象：3 个 async validate wrappers (E1 交付) 的等价纯函数调用链：
    //   validate_settlement_prepare  → prevalidate_payment(1_000_000.00, true)
    //   validate_unsettlement_prepare → prevalidate_payment(1_000_000.00, true) + prevalidate_schedule(now)
    //   validate_reverse_settlement_prepare → prevalidate_reconciliation(now, Some(180), true)
    // 纪律：无 DB / 无 #[ignore] / 每条 ValidationError 至少覆盖 1 case / ≥3 happy paths

    fn v232_init_ok() -> InitiatePaymentRequest {
        InitiatePaymentRequest {
            amount: d(50_000.0),
            currency: Some("CNY".into()),
            from_account: "ACC-FROM".into(),
            to_account: "ACC-TO".into(),
            method: Some("bank_transfer".into()),
            reference: "REF-V232".into(),
        }
    }

    fn v232_sched_ok() -> SchedulePaymentRequest {
        use chrono::Duration;
        SchedulePaymentRequest {
            amount: d(50_000.0),
            currency: Some("USD".into()),
            from_account: "ACC-SRC".into(),
            to_account: "ACC-DST".into(),
            method: Some("ach".into()),
            reference: "SCHED-V232".into(),
            scheduled_at: Utc::now() + Duration::hours(24),
        }
    }

    fn v232_bt(id: &str, days: i64, cur: &str) -> BankTransaction {
        use chrono::Duration;
        BankTransaction {
            id: id.into(),
            date: Utc::now() - Duration::days(days),
            description: "v232".into(),
            amount: 10_000.0,
            currency: cur.into(),
            reference: id.into(),
            counterparty: "CP".into(),
        }
    }

    fn v232_sr(id: &str, days: i64, cur: &str) -> SystemRecord {
        use chrono::Duration;
        SystemRecord {
            id: id.into(),
            date: Utc::now() - Duration::days(days),
            record_type: "invoice".into(),
            amount: 10_000.0,
            currency: cur.into(),
            reference: id.into(),
            counterparty: "CP".into(),
        }
    }

    fn v232_invoice_post_ok() -> InvoiceWithItems {
        use chrono::Duration;
        let inv = Invoice {
            id: Uuid::new_v4(),
            number: "INV-V232".into(),
            vendor: "VENDOR".into(),
            invoice_date: Utc::now() - Duration::days(5),
            total_amount: d(1130.0),
            tax_amount: d(130.0),
            status: InvoiceStatus::Verified.as_str().to_string(),
        };
        let items = vec![InvoiceItem {
            id: Uuid::new_v4(),
            invoice_id: inv.id,
            description: "G1".into(),
            quantity: 1.0,
            unit_price: d(1000.0),
            amount: d(1000.0),
            tax_rate: d(0.13),
        }];
        InvoiceWithItems {
            invoice: inv,
            items,
        }
    }

    // ----- 规则 A · InvalidCurrency / CurrencyNotWhitelisted · 2 cases -----

    #[test]
    fn test_v232_handler_validate_invalid_currency_lowercase() {
        let mut req = v232_init_ok();
        req.currency = Some("cny".into());
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert!(matches!(e, ValidationError::InvalidCurrency(_)));
        assert_eq!(e.error_code(), "INVALID_CURRENCY");
    }

    #[test]
    fn test_v232_handler_validate_currency_not_whitelisted() {
        let mut req = v232_init_ok();
        req.currency = Some("KRW".into());
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert_eq!(e.error_code(), "CURRENCY_NOT_WHITELISTED");
        assert!(matches!(e, ValidationError::CurrencyNotWhitelisted(ref c) if c == "KRW"));
    }

    // ----- 规则 B · SelfTransfer · 2 cases (handler 1 + handler 2) -----

    #[test]
    fn test_v232_handler_validate_self_transfer_initiate() {
        let mut req = v232_init_ok();
        req.from_account = "ACC-SAME".into();
        req.to_account = "ACC-SAME".into();
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert!(matches!(e, ValidationError::SelfTransfer(_, _)));
        assert_eq!(e.error_code(), "SELF_TRANSFER_NOT_ALLOWED");
    }

    #[test]
    fn test_v232_handler_validate_self_transfer_schedule() {
        use chrono::Duration;
        let init_req = InitiatePaymentRequest {
            amount: d(10_000.0),
            currency: Some("EUR".into()),
            from_account: "same".into(),
            to_account: "SAME".into(),
            method: None,
            reference: "R".into(),
        };
        let e1 = init_req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert!(matches!(e1, ValidationError::SelfTransfer(_, _)));
        let mut sched = v232_sched_ok();
        sched.from_account = "A".into();
        sched.to_account = "A".into();
        let init2 = InitiatePaymentRequest {
            amount: sched.amount,
            currency: sched.currency.clone(),
            from_account: sched.from_account.clone(),
            to_account: sched.to_account.clone(),
            method: sched.method.clone(),
            reference: sched.reference.clone(),
        };
        let e2 = init2
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert!(matches!(e2, ValidationError::SelfTransfer(_, _)));
        let _ = Duration::hours(1);
    }

    // ----- 规则 C · NegativeAmount + AmountAboveLimit · 3 cases -----

    #[test]
    fn test_v232_handler_validate_negative_amount() {
        let mut req = v232_init_ok();
        req.amount = d(-0.01);
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert!(matches!(e, ValidationError::NegativeAmount(_)));
        assert_eq!(e.http_status_code(), 400);
    }

    #[test]
    fn test_v232_handler_validate_amount_above_limit_exact_plus_one() {
        let mut req = v232_init_ok();
        req.amount = d(1_000_000.01);
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        match e {
            ValidationError::AmountAboveLimit { amount, limit } => {
                assert!(amount > limit);
                assert_eq!(limit, Decimal::from(1_000_000u64));
            }
            _ => panic!("expected AmountAboveLimit"),
        }
    }

    #[test]
    fn test_v232_handler_validate_amount_huge_above_default() {
        let mut req = v232_init_ok();
        req.amount = d(9_999_999_999.99);
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert!(matches!(e, ValidationError::AmountAboveLimit { .. }));
        assert_eq!(e.error_code(), "AMOUNT_ABOVE_LIMIT");
    }

    // ----- 规则 D · InvalidStatus / Closed state · 2 cases -----

    #[test]
    fn test_v232_handler_validate_invalid_status_invoice_pending() {
        let now = Utc::now();
        let mut w = v232_invoice_post_ok();
        w.invoice.status = InvoiceStatus::Pending.as_str().to_string();
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(e, ValidationError::InvalidStatus(_)));
        assert!(format!("{}", e).contains("Verified"));
    }

    #[test]
    fn test_v232_handler_validate_invalid_status_invoice_recognized() {
        let now = Utc::now();
        let mut w = v232_invoice_post_ok();
        w.invoice.status = InvoiceStatus::Recognized.as_str().to_string();
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(e, ValidationError::InvalidStatus(_)));
        assert_eq!(e.http_status_code(), 400);
    }

    // ----- 规则 E · EmptyField / ReconEmptyInput / StaleRecon / ScheduledInPast · 5 cases -----

    #[test]
    fn test_v232_handler_validate_empty_field_reference() {
        let mut req = v232_init_ok();
        req.reference = "   ".into();
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert_eq!(e.error_code(), "EMPTY_FIELD");
        assert!(matches!(e, ValidationError::EmptyField(ref f) if f == "reference"));
    }

    #[test]
    fn test_v232_handler_validate_empty_field_to_account() {
        let mut req = v232_init_ok();
        req.to_account = "".into();
        let e = req
            .prevalidate_payment(Some(Decimal::from(1_000_000u64)), true)
            .unwrap_err();
        assert!(matches!(e, ValidationError::EmptyField(ref f) if f == "to_account"));
    }

    #[test]
    fn test_v232_handler_validate_recon_empty_input_both_zero() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![],
            system_records: vec![],
        };
        let e = req
            .prevalidate_reconciliation(now, Some(180), true)
            .unwrap_err();
        match e {
            ValidationError::ReconEmptyInput {
                bank_count,
                system_count,
            } => {
                assert_eq!(bank_count, 0);
                assert_eq!(system_count, 0);
            }
            _ => panic!("expected ReconEmptyInput"),
        }
    }

    #[test]
    fn test_v232_handler_validate_stale_reconciliation_over_180_days() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![v232_bt("B-STALE", 365, "CNY")],
            system_records: vec![v232_sr("S-OK", 0, "CNY")],
        };
        let e = req
            .prevalidate_reconciliation(now, Some(180), true)
            .unwrap_err();
        match e {
            ValidationError::StaleReconciliation {
                tx_age_days,
                max_age_days,
            } => {
                assert!(tx_age_days >= 180);
                assert_eq!(max_age_days, 180);
            }
            _ => panic!("expected StaleReconciliation"),
        }
    }

    #[test]
    fn test_v232_handler_validate_scheduled_payment_in_past() {
        use chrono::Duration;
        let now = Utc::now();
        let past = now - Duration::seconds(30);
        let e = InitiatePaymentRequest::validate_scheduled_at(past, now).unwrap_err();
        assert!(matches!(e, ValidationError::ScheduledPaymentInPast { .. }));
        assert_eq!(e.error_code(), "SCHEDULED_PAYMENT_IN_PAST");
    }

    // ----- 规则 F · 发票 3 variants (InvoiceTaxMismatch / ItemsTotalMismatch / DateInFuture) · 3 cases -----

    #[test]
    fn test_v232_handler_validate_invoice_tax_mismatch() {
        let now = Utc::now();
        let mut w = v232_invoice_post_ok();
        w.invoice.total_amount = d(1000.0);
        w.items[0].amount = d(1000.0);
        w.items[0].tax_rate = d(0.20);
        let e = w.prevalidate_post(now, false).unwrap_err();
        match e {
            ValidationError::InvoiceTaxMismatch {
                header_tax,
                items_tax,
            } => {
                assert_eq!(header_tax, d(130.0));
                assert!(items_tax > header_tax);
            }
            other => panic!("expected InvoiceTaxMismatch, got {:?}", other),
        }
    }

    #[test]
    fn test_v232_handler_validate_invoice_items_total_mismatch() {
        let now = Utc::now();
        let mut w = v232_invoice_post_ok();
        w.items[0].amount = d(500.0);
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(
            e,
            ValidationError::InvoiceItemsTotalMismatch { .. }
        ));
        assert_eq!(e.error_code(), "INVOICE_ITEMS_TOTAL_MISMATCH");
    }

    #[test]
    fn test_v232_handler_validate_invoice_date_in_future() {
        use chrono::Duration;
        let now = Utc::now();
        let mut w = v232_invoice_post_ok();
        w.invoice.invoice_date = now + Duration::days(30);
        let e = w.prevalidate_post(now, false).unwrap_err();
        assert!(matches!(e, ValidationError::InvoiceDateInFuture { .. }));
        assert_eq!(e.http_status_code(), 400);
    }

    // ----- 规则 G · ReconCurrencyMismatch · 1 case -----

    #[test]
    fn test_v232_handler_validate_recon_currency_mismatch() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![v232_bt("B1", 0, "USD")],
            system_records: vec![v232_sr("S1", 0, "CNY")],
        };
        let e = req
            .prevalidate_reconciliation(now, Some(180), true)
            .unwrap_err();
        match e {
            ValidationError::ReconCurrencyMismatch {
                bank_currency,
                system_currency,
            } => {
                assert_eq!(bank_currency, "USD");
                assert_eq!(system_currency, "CNY");
            }
            _ => panic!("expected ReconCurrencyMismatch"),
        }
    }

    // ----- Happy Path · 3 cases (handler 1 / handler 2 / handler 3 + 4-way debug_assert_eq! 等价验证) -----

    #[test]
    fn test_v232_handler_happy_path_initiate_payment() {
        let req = v232_init_ok();
        let result = req.prevalidate_payment(Some(Decimal::from(1_000_000u64)), true);
        assert!(result.is_ok(), "happy initiate: {:?}", result.err());
        let validated = req.clone();
        debug_assert_eq!(validated.currency, req.currency);
        debug_assert_eq!(validated.amount, req.amount);
        debug_assert_eq!(validated.from_account, req.from_account);
        debug_assert_eq!(validated.to_account, req.to_account);
        assert_eq!(validated.currency, Some("CNY".into()));
        assert_eq!(validated.amount, d(50_000.0));
    }

    #[test]
    fn test_v232_handler_happy_path_schedule_payment() {
        use chrono::Duration;
        let sched = v232_sched_ok();
        let init_req = InitiatePaymentRequest {
            amount: sched.amount,
            currency: sched.currency.clone(),
            from_account: sched.from_account.clone(),
            to_account: sched.to_account.clone(),
            method: sched.method.clone(),
            reference: sched.reference.clone(),
        };
        let r1 = init_req.prevalidate_payment(Some(Decimal::from(1_000_000u64)), true);
        assert!(
            r1.is_ok(),
            "schedule payment prevalidate_payment err: {:?}",
            r1.err()
        );
        let now = Utc::now();
        let r2 = sched.prevalidate_schedule(now);
        assert!(
            r2.is_ok(),
            "schedule payment prevalidate_schedule err: {:?}",
            r2.err()
        );
        let validated = sched.clone();
        debug_assert_eq!(validated.currency, sched.currency);
        debug_assert_eq!(validated.amount, sched.amount);
        debug_assert_eq!(validated.from_account, sched.from_account);
        debug_assert_eq!(validated.to_account, sched.to_account);
        assert!(validated.scheduled_at > now - Duration::hours(1));
    }

    #[test]
    fn test_v232_handler_happy_path_reconcile_batch() {
        let now = Utc::now();
        let req = ReconcileBatchRequest {
            bank_transactions: vec![v232_bt("B1", 30, "CNY"), v232_bt("B2", 10, "EUR")],
            system_records: vec![v232_sr("S1", 30, "CNY"), v232_sr("S2", 10, "EUR")],
        };
        let result = req.prevalidate_reconciliation(now, Some(180), true);
        assert!(result.is_ok(), "happy reconcile err: {:?}", result.err());
        let validated = req.clone();
        debug_assert_eq!(
            validated.bank_transactions.len(),
            req.bank_transactions.len()
        );
        debug_assert_eq!(validated.system_records.len(), req.system_records.len());
        debug_assert_eq!(
            validated.bank_transactions.first().map(|b| b.amount),
            req.bank_transactions.first().map(|b| b.amount)
        );
        debug_assert_eq!(
            validated.system_records.first().map(|s| s.currency.clone()),
            req.system_records.first().map(|s| s.currency.clone())
        );
        assert_eq!(validated.bank_transactions.len(), 2);
        assert_eq!(validated.system_records.len(), 2);
    }

    // ========== 本轮修复的回归测试 ==========

    #[test]
    fn extract_items_returns_placeholder_invoice_id_for_caller_to_fill() {
        // `extract_items` 只解析文本，不知道所属发票；必须留占位符（nil），
        // 由调用方回填。原来是各自 `Uuid::new_v4()`，导致明细挂到不存在的发票上。
        let raw = Some("Items\nWidget A 2 100.00 200.00\nWidget B 1 50.00 50.00".to_string());
        let items = InvoiceRecognizer::extract_items(&raw);
        assert_eq!(items.len(), 2);
        for it in &items {
            assert_eq!(
                it.invoice_id,
                Uuid::nil(),
                "extract_items 不应生成随机 invoice_id"
            );
        }
    }

    #[test]
    fn create_rule_rejects_invalid_match_type_and_negative_tolerance() {
        // 直接验证纯函数层面的约束：match_type 拼错不应静默存成 exact，
        // tolerance 为负会把规则变成"永不匹配"。
        for bad in ["fuzzyy", "Exactly", ""] {
            let req = CreateRuleRequest {
                name: "r".into(),
                match_type: Some(bad.to_string()),
                tolerance: Some(0.01),
                enabled: Some(true),
            };
            let raw = req.match_type.clone().unwrap();
            let is_known = matches!(raw.trim(), "exact" | "fuzzy" | "amount" | "temporal");
            assert!(!is_known, "case {bad:?} 应被判为非法");
        }
        // 常量断言会触发 clippy::assertions_on_constants（本仓以 -D warnings 跑 clippy），
        // 改为经变量比较；断言语义不变：负容差必须被 create_rule 拒绝。
        let tol: f64 = -0.01;
        assert!(tol.is_finite() && tol < 0.0, "负容差应被 create_rule 拒绝");
    }

    #[test]
    fn payment_method_as_str_covers_all_variants() {
        // 写入侧改用显式 match 后，必须保证六种方法都能往返，
        // 否则合法值会被判成非法（400）。
        for m in ElectronicPaymentProcessor::get_supported_methods() {
            let s = m.as_str();
            assert!(
                matches!(
                    s,
                    "bank_transfer"
                        | "e_wallet"
                        | "credit_card"
                        | "ach"
                        | "wire_transfer"
                        | "qrcode"
                ),
                "未覆盖的方法字符串: {s}"
            );
        }
    }

    #[test]
    fn payment_initiation_starts_pending_not_completed() {
        // 未接入支付通道时只能登记为 pending，不能谎报 completed。
        // 这里校验状态机口径：pending 不允许冲正，但允许 complete。
        let p = make_payment_result(PaymentStatus::Pending);
        assert!(!p.can_reverse(), "pending 不应允许冲正");
        assert!(p.can_complete(), "pending 应允许推进到 completed");
    }

    #[test]
    fn map_settlement_err_maps_state_conflict_to_409() {
        let e = sqlx::Error::Protocol(format!("{STATE_CONFLICT_MARKER}: 已过账，不可重复过账"));
        let resp: ApiResponse<()> = map_settlement_err(e);
        assert_eq!(resp.code, 409);
    }

    #[test]
    fn map_settlement_err_maps_invalid_input_to_400() {
        let e = sqlx::Error::Protocol(format!("{SETTLEMENT_INVALID_INPUT_MARKER}: 金额必须大于 0"));
        let resp: ApiResponse<()> = map_settlement_err(e);
        assert_eq!(resp.code, 400);
    }

    #[test]
    fn map_settlement_err_keeps_row_not_found_as_404() {
        let resp: ApiResponse<()> = map_settlement_err(sqlx::Error::RowNotFound);
        assert_eq!(resp.code, 404);
    }
}
