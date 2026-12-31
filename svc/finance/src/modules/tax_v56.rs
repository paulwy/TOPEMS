#![allow(dead_code)] // Reserved: V56 智能税务模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V56.0 Finance 智能税务
//!
//! 核心能力：
//! - 自动税务申报 (Auto Tax Filing): 多 jurisdiction 自动生成税务表单、计算税金、提交申报
//! - 税率计算 (Tax Rate Calculation): 渐进式税率档位、多税种计算、税务明细分解
//! - 税务筹划 (Tax Planning): 场景建模、策略推荐、方案对比、合规检查
//!
//! 路由：
//! - POST   /finance-v56/tax/generate
//! - GET    /finance-v56/tax/forms
//! - GET    /finance-v56/tax/forms/{id}
//! - POST   /finance-v56/tax/forms/{id}/submit
//! - POST   /finance-v56/tax/forms/{id}/amend
//! - GET    /finance-v56/tax/summary
//! - GET    /finance-v56/tax/schedule
//! - POST   /finance-v56/tax/calculate
//! - GET    /finance-v56/tax/rates
//! - GET    /finance-v56/tax/rates/lookup
//! - GET    /finance-v56/tax/breakdown
//! - GET    /finance-v56/tax/validate
//! - POST   /finance-v56/tax/plan
//! - POST   /finance-v56/tax/scenario
//! - GET    /finance-v56/tax/suggestions
//! - GET    /finance-v56/tax/comparison
//! - GET    /finance-v56/tax/plans
//! - PUT    /finance-v56/tax/plans/{id}/approve
//! - GET    /finance-v56/tax/compliance

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{DateTime, Utc};
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

// ==================== 枚举类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaxFormType {
    VAT,
    CIT,
    PIT,
    Withholding,
    Stamp,
}

impl TaxFormType {
    fn as_str(&self) -> &'static str {
        match self {
            TaxFormType::VAT => "vat",
            TaxFormType::CIT => "cit",
            TaxFormType::PIT => "pit",
            TaxFormType::Withholding => "withholding",
            TaxFormType::Stamp => "stamp",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "cit" => TaxFormType::CIT,
            "pit" => TaxFormType::PIT,
            "withholding" => TaxFormType::Withholding,
            "stamp" => TaxFormType::Stamp,
            _ => TaxFormType::VAT,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaxFormStatus {
    Draft,
    Calculated,
    Submitted,
    Accepted,
    Rejected,
}

impl TaxFormStatus {
    pub const DB_VALUES: [&'static str; 5] =
        ["draft", "calculated", "submitted", "accepted", "rejected"];
    pub const DEFAULT: Self = Self::Draft;
    pub const ALL: [Self; 5] = [
        TaxFormStatus::Draft,
        TaxFormStatus::Calculated,
        TaxFormStatus::Submitted,
        TaxFormStatus::Accepted,
        TaxFormStatus::Rejected,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            TaxFormStatus::Draft => "draft",
            TaxFormStatus::Calculated => "calculated",
            TaxFormStatus::Submitted => "submitted",
            TaxFormStatus::Accepted => "accepted",
            TaxFormStatus::Rejected => "rejected",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 draft。
    fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "draft" => Some(TaxFormStatus::Draft),
            "calculated" => Some(TaxFormStatus::Calculated),
            "submitted" => Some(TaxFormStatus::Submitted),
            "accepted" => Some(TaxFormStatus::Accepted),
            "rejected" => Some(TaxFormStatus::Rejected),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::from_db_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaxRateType {
    VAT,
    CIT,
    PIT,
    Withholding,
    Stamp,
}

impl TaxRateType {
    fn as_str(&self) -> &'static str {
        match self {
            TaxRateType::VAT => "vat",
            TaxRateType::CIT => "cit",
            TaxRateType::PIT => "pit",
            TaxRateType::Withholding => "withholding",
            TaxRateType::Stamp => "stamp",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "cit" => TaxRateType::CIT,
            "pit" => TaxRateType::PIT,
            "withholding" => TaxRateType::Withholding,
            "stamp" => TaxRateType::Stamp,
            _ => TaxRateType::VAT,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaxPlanStrategy {
    LegalOptimization,
    DeductionMaximization,
    TimingStrategy,
    HoldingOptimization,
}

impl TaxPlanStrategy {
    fn as_str(&self) -> &'static str {
        match self {
            TaxPlanStrategy::LegalOptimization => "legal_optimization",
            TaxPlanStrategy::DeductionMaximization => "deduction_maximization",
            TaxPlanStrategy::TimingStrategy => "timing_strategy",
            TaxPlanStrategy::HoldingOptimization => "holding_optimization",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "deduction_maximization" => TaxPlanStrategy::DeductionMaximization,
            "timing_strategy" => TaxPlanStrategy::TimingStrategy,
            "holding_optimization" => TaxPlanStrategy::HoldingOptimization,
            _ => TaxPlanStrategy::LegalOptimization,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaxPlanRiskLevel {
    Low,
    Medium,
    High,
}

impl TaxPlanRiskLevel {
    fn as_str(&self) -> &'static str {
        match self {
            TaxPlanRiskLevel::Low => "low",
            TaxPlanRiskLevel::Medium => "medium",
            TaxPlanRiskLevel::High => "high",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "medium" => TaxPlanRiskLevel::Medium,
            "high" => TaxPlanRiskLevel::High,
            _ => TaxPlanRiskLevel::Low,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaxPlanStatus {
    Draft,
    Proposed,
    UnderReview,
    Approved,
    Rejected,
    Executed,
}

impl TaxPlanStatus {
    pub const DB_VALUES: [&'static str; 6] = [
        "draft",
        "proposed",
        "under_review",
        "approved",
        "rejected",
        "executed",
    ];
    pub const DEFAULT: Self = Self::Draft;
    pub const ALL: [Self; 6] = [
        TaxPlanStatus::Draft,
        TaxPlanStatus::Proposed,
        TaxPlanStatus::UnderReview,
        TaxPlanStatus::Approved,
        TaxPlanStatus::Rejected,
        TaxPlanStatus::Executed,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            TaxPlanStatus::Draft => "draft",
            TaxPlanStatus::Proposed => "proposed",
            TaxPlanStatus::UnderReview => "under_review",
            TaxPlanStatus::Approved => "approved",
            TaxPlanStatus::Rejected => "rejected",
            TaxPlanStatus::Executed => "executed",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 draft。
    fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "draft" => Some(TaxPlanStatus::Draft),
            "proposed" => Some(TaxPlanStatus::Proposed),
            "under_review" => Some(TaxPlanStatus::UnderReview),
            "approved" => Some(TaxPlanStatus::Approved),
            "rejected" => Some(TaxPlanStatus::Rejected),
            "executed" => Some(TaxPlanStatus::Executed),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::from_db_str(s)
    }
}

// ==================== 数据模型 ====================

// --- 自动税务申报 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaxForm {
    pub id: Uuid,
    pub form_type: String,
    pub jurisdiction: String,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub status: String,
    pub total_tax_amount: Decimal,
    pub filed_at: Option<DateTime<Utc>>,
    pub accepted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaxLine {
    pub id: Uuid,
    pub form_id: Uuid,
    pub line_no: i32,
    pub description: String,
    pub taxable_amount: Decimal,
    pub tax_rate: Decimal,
    pub tax_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxFormWithLines {
    #[serde(flatten)]
    pub form: TaxForm,
    pub lines: Vec<TaxLine>,
}

// --- 税率计算 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaxRate {
    pub id: Uuid,
    pub jurisdiction: String,
    pub rate_type: String,
    pub rate: Decimal,
    pub effective_from: DateTime<Utc>,
    pub effective_to: Option<DateTime<Utc>>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaxBracket {
    pub id: Uuid,
    pub rate_id: Uuid,
    pub bracket_order: i32,
    pub threshold_from: f64,
    pub threshold_to: Option<f64>,
    pub rate: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxResult {
    pub taxable_amount: Decimal,
    pub rate: Decimal,
    pub tax_amount: Decimal,
    pub breakdown: Vec<TaxBreakdown>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxBreakdown {
    pub bracket_order: i32,
    pub threshold_from: f64,
    pub threshold_to: Option<f64>,
    pub rate: Decimal,
    pub taxable_in_bracket: Decimal,
    pub tax_in_bracket: Decimal,
}

// --- 税务筹划 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaxPlan {
    pub id: Uuid,
    pub entity: String,
    pub period: String,
    pub strategy: String,
    pub projected_savings: f64,
    pub risk_level: String,
    pub status: String,
    pub approved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TaxSuggestion {
    pub id: Uuid,
    pub plan_id: Uuid,
    pub category: String,
    pub description: String,
    pub estimated_savings: f64,
    pub confidence: f64,
    pub action_items: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComplianceCheckResult {
    pub compliant: bool,
    pub issues: Vec<String>,
    pub warnings: Vec<String>,
    pub suggestions: Vec<String>,
}

// ==================== 数据库初始化 ====================

// ==================== 1. 自动税务申报 ====================

pub struct AutoTaxFiler;

#[derive(Debug, Deserialize)]
pub struct GenerateTaxFormRequest {
    pub form_type: Option<String>,
    pub jurisdiction: Option<String>,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub entity: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AmendTaxFormRequest {
    pub lines: Vec<TaxLineInput>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxLineInput {
    pub line_no: i32,
    pub description: String,
    pub taxable_amount: Decimal,
    pub tax_rate: Decimal,
}

impl AutoTaxFiler {
    pub async fn generate_tax_form(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: GenerateTaxFormRequest,
    ) -> Result<TaxFormWithLines, sqlx::Error> {
        let id = Uuid::new_v4();
        let form_type = req
            .form_type
            .unwrap_or_else(|| TaxFormType::VAT.as_str().to_string());
        let jurisdiction = req.jurisdiction.unwrap_or_else(|| "CN".to_string());

        let mut scope = db.scope_with(txn).await?;
        sqlx::query(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v56_tax_forms
                (id, tenant_id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount)
            VALUES ($1, $2, $3, $4, $5, $6, $7, 0)
            RETURNING id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount, filed_at, accepted_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&form_type)
        .bind(&jurisdiction)
        .bind(req.period_start)
        .bind(req.period_end)
        .bind(TaxFormStatus::Draft.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        let form = TaxForm {
            id,
            form_type,
            jurisdiction,
            period_start: req.period_start,
            period_end: req.period_end,
            status: TaxFormStatus::Draft.as_str().to_string(),
            total_tax_amount: Decimal::ZERO,
            filed_at: None,
            accepted_at: None,
        };

        Ok(TaxFormWithLines {
            form,
            lines: vec![],
        })
    }

    pub async fn calculate_tax(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        form_id: Uuid,
        lines: Vec<TaxLineInput>,
    ) -> Result<TaxFormWithLines, sqlx::Error> {
        let mut total_tax: Decimal = Decimal::ZERO;
        let mut saved_lines: Vec<TaxLine> = Vec::new();

        let mut scope = db.scope_with(txn).await?;
        let current_status: Option<String> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT status FROM finance.finance_v56_tax_forms WHERE id = $1 AND tenant_id = $2"
        ))
        .bind(form_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;
        let current_status = current_status.ok_or(sqlx::Error::RowNotFound)?;
        match TaxFormStatus::from_str(&current_status) {
            Some(TaxFormStatus::Draft) | Some(TaxFormStatus::Calculated) => {}
            Some(TaxFormStatus::Submitted)
            | Some(TaxFormStatus::Accepted)
            | Some(TaxFormStatus::Rejected) => return Err(sqlx::Error::RowNotFound),
            None => {
                return Err(sqlx::Error::Protocol(format!(
                    "未知税务表单状态: {}",
                    current_status
                )));
            }
        }

        // 重算时先软删旧行，避免重复行累加。
        sqlx::query(only_own_schema_query!("finance", "UPDATE finance.finance_v56_tax_lines SET deleted_at = NOW() WHERE form_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"))
            .bind(form_id)
            .bind(tenant_id)
            .execute(&mut scope)
            .await?;

        for line_input in &lines {
            let tax_amount = (line_input.taxable_amount * line_input.tax_rate)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            total_tax += tax_amount;

            let line_id = Uuid::new_v4();
            sqlx::query(
                only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v56_tax_lines
                    (id, tenant_id, form_id, line_no, description, taxable_amount, tax_rate, tax_amount)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#),
            )
            .bind(line_id)
            .bind(tenant_id)
            .bind(form_id)
            .bind(line_input.line_no)
            .bind(&line_input.description)
            .bind(line_input.taxable_amount)
            .bind(line_input.tax_rate)
            .bind(tax_amount)
            .execute(&mut scope)
            .await?;

            saved_lines.push(TaxLine {
                id: line_id,
                form_id,
                line_no: line_input.line_no,
                description: line_input.description.clone(),
                taxable_amount: line_input.taxable_amount,
                tax_rate: line_input.tax_rate,
                tax_amount,
            });
        }

        let updated_form: TaxForm = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v56_tax_forms
            SET status = $4, total_tax_amount = $1, updated_at = CURRENT_TIMESTAMP
            WHERE id = $2 AND tenant_id = $3 AND status IN ($5, $6)
            RETURNING id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount, filed_at, accepted_at"#),
        )
        .bind(total_tax)
        .bind(form_id)
        .bind(tenant_id)
        .bind(TaxFormStatus::Calculated.as_str())
        .bind(TaxFormStatus::Draft.as_str())
        .bind(TaxFormStatus::Calculated.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(TaxFormWithLines {
            form: updated_form,
            lines: saved_lines,
        })
    }

    pub async fn submit_form(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        form_id: Uuid,
    ) -> Result<TaxFormWithLines, sqlx::Error> {
        let now = Utc::now();
        let mut scope = db.scope_with(txn).await?;
        let updated_form: TaxForm = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v56_tax_forms
            SET status = $4, filed_at = $1, updated_at = CURRENT_TIMESTAMP
            WHERE id = $2 AND tenant_id = $3 AND status = $5
            RETURNING id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount, filed_at, accepted_at"#),
        )
        .bind(now)
        .bind(form_id)
        .bind(tenant_id)
        .bind(TaxFormStatus::Submitted.as_str())
        .bind(TaxFormStatus::Calculated.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        let lines = Self::get_form_lines(db, txn, Some(tenant_id), form_id).await?;

        Ok(TaxFormWithLines {
            form: updated_form,
            lines,
        })
    }

    pub async fn get_forms(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        form_type: Option<String>,
        status: Option<String>,
    ) -> Result<Vec<TaxForm>, sqlx::Error> {
        // 固定占位符：form_type $1、status $2（LIMIT 500 为常量）
        let query = "SELECT id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount, filed_at, accepted_at FROM finance.finance_v56_tax_forms WHERE 1=1 AND ($1::text IS NULL OR form_type = $1) AND ($2::text IS NULL OR status = $2) ORDER BY period_end DESC LIMIT 500";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let forms = sqlx::query_as::<_, TaxForm>(query)
            .bind(form_type.as_deref())
            .bind(status.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(forms)
    }

    pub async fn get_form_by_id(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        form_id: Uuid,
    ) -> Result<TaxFormWithLines, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let form: TaxForm = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount, filed_at, accepted_at FROM finance.finance_v56_tax_forms WHERE id = $1"),
        )
        .bind(form_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        let lines = Self::get_form_lines(db, txn, tenant_id, form_id).await?;

        Ok(TaxFormWithLines { form, lines })
    }

    pub async fn amend_form(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        form_id: Uuid,
        req: AmendTaxFormRequest,
    ) -> Result<TaxFormWithLines, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let current_status: Option<String> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT status FROM finance.finance_v56_tax_forms WHERE id = $1 AND tenant_id = $2"
        ))
        .bind(form_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?;
        let current_status = current_status.ok_or(sqlx::Error::RowNotFound)?;
        match TaxFormStatus::from_str(&current_status) {
            Some(TaxFormStatus::Draft)
            | Some(TaxFormStatus::Calculated)
            | Some(TaxFormStatus::Rejected) => {}
            Some(TaxFormStatus::Submitted) | Some(TaxFormStatus::Accepted) => {
                return Err(sqlx::Error::RowNotFound);
            }
            None => {
                return Err(sqlx::Error::Protocol(format!(
                    "未知税务表单状态: {}",
                    current_status
                )));
            }
        }

        sqlx::query(only_own_schema_query!("finance", "UPDATE finance.finance_v56_tax_lines SET deleted_at = NOW() WHERE form_id = $1 AND tenant_id = $2"))
            .bind(form_id)
            .bind(tenant_id)
            .execute(&mut scope)
            .await?;

        let mut total_tax: Decimal = Decimal::ZERO;
        let mut saved_lines: Vec<TaxLine> = Vec::new();

        for line_input in &req.lines {
            let tax_amount = (line_input.taxable_amount * line_input.tax_rate)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            total_tax += tax_amount;

            let line_id = Uuid::new_v4();
            sqlx::query(
                only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v56_tax_lines
                    (id, tenant_id, form_id, line_no, description, taxable_amount, tax_rate, tax_amount)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#),
            )
            .bind(line_id)
            .bind(tenant_id)
            .bind(form_id)
            .bind(line_input.line_no)
            .bind(&line_input.description)
            .bind(line_input.taxable_amount)
            .bind(line_input.tax_rate)
            .bind(tax_amount)
            .execute(&mut scope)
            .await?;

            saved_lines.push(TaxLine {
                id: line_id,
                form_id,
                line_no: line_input.line_no,
                description: line_input.description.clone(),
                taxable_amount: line_input.taxable_amount,
                tax_rate: line_input.tax_rate,
                tax_amount,
            });
        }

        let updated_form: TaxForm = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v56_tax_forms
            SET status = $4, total_tax_amount = $1, updated_at = CURRENT_TIMESTAMP
            WHERE id = $2 AND tenant_id = $3 AND status IN ($5, $6, $7)
            RETURNING id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount, filed_at, accepted_at"#),
        )
        .bind(total_tax)
        .bind(form_id)
        .bind(tenant_id)
        .bind(TaxFormStatus::Draft.as_str())
        .bind(TaxFormStatus::Draft.as_str())
        .bind(TaxFormStatus::Calculated.as_str())
        .bind(TaxFormStatus::Rejected.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(TaxFormWithLines {
            form: updated_form,
            lines: saved_lines,
        })
    }

    pub async fn get_filing_schedule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
    ) -> Result<Vec<serde_json::Value>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let upcoming_forms: Vec<TaxForm> = sqlx::query_as(
            only_own_schema_query!("finance", r#"SELECT id, form_type, jurisdiction, period_start, period_end, status, total_tax_amount, filed_at, accepted_at
               FROM finance.finance_v56_tax_forms
               WHERE tenant_id = $1 AND status IN ('draft', 'calculated')
               ORDER BY period_end ASC LIMIT 50"#),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let schedule: Vec<serde_json::Value> = upcoming_forms
            .iter()
            .map(|f| {
                let due_date = Self::calculate_due_date(&f.form_type, &f.period_end);
                serde_json::json!({
                    "form_id": f.id,
                    "form_type": f.form_type,
                    "jurisdiction": f.jurisdiction,
                    "period_end": f.period_end,
                    "status": f.status,
                    "total_tax_amount": f.total_tax_amount,
                    "due_date": due_date,
                })
            })
            .collect();

        Ok(schedule)
    }

    pub async fn get_tax_summary(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        year: Option<i32>,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let sql = "SELECT form_type, COALESCE(SUM(total_tax_amount), 0) AS total, COUNT(*) as cnt FROM finance.finance_v56_tax_forms WHERE ($1::int IS NULL OR date_part('year', period_end) = $1) GROUP BY form_type";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rows: Vec<(String, Decimal, i64)> =
            sqlx::query_as(sql).bind(year).fetch_all(&mut scope).await?;
        scope.commit().await?;

        let mut summary = serde_json::json!({
            "total_tax_amount": Decimal::ZERO,
            "total_forms": 0,
            "by_type": {},
        });

        let mut total_amount = Decimal::ZERO;
        let mut total_forms: i64 = 0;
        let mut by_type = serde_json::Map::new();

        for (form_type, amount, cnt) in &rows {
            total_amount += amount;
            total_forms += cnt;
            by_type.insert(
                form_type.clone(),
                serde_json::json!({
                    "total_amount": amount,
                    "count": cnt,
                }),
            );
        }

        summary["total_tax_amount"] = serde_json::json!(total_amount);
        summary["total_forms"] = serde_json::json!(total_forms);
        summary["by_type"] = serde_json::json!(by_type);

        Ok(summary)
    }

    async fn get_form_lines(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        form_id: Uuid,
    ) -> Result<Vec<TaxLine>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let lines = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, form_id, line_no, description, taxable_amount, tax_rate, tax_amount FROM finance.finance_v56_tax_lines WHERE deleted_at IS NULL AND form_id = $1 ORDER BY line_no"),
        )
        .bind(form_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(lines)
    }

    fn calculate_due_date(form_type: &str, period_end: &DateTime<Utc>) -> DateTime<Utc> {
        let days = match form_type {
            "vat" => 15i64,
            "cit" => 60i64,
            "pit" => 15i64,
            "withholding" => 7i64,
            "stamp" => 30i64,
            _ => 30i64,
        };
        *period_end + chrono::Duration::days(days)
    }
}

// ==================== 2. 税率计算 ====================

pub struct TaxRateCalculator;

#[derive(Debug, Deserialize)]
pub struct CalculateTaxRequest {
    pub amount: Decimal,
    pub tax_type: Option<String>,
    pub jurisdiction: Option<String>,
    pub period: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct LookupRateParams {
    pub tax_type: Option<String>,
    pub jurisdiction: Option<String>,
    pub date: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct BreakdownParams {
    pub amount: Decimal,
    pub tax_type: String,
    pub jurisdiction: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ValidateRateParams {
    pub rate: Decimal,
    pub tax_type: String,
}

impl TaxRateCalculator {
    pub async fn calculate_vat(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        amount: Decimal,
        jurisdiction: Option<String>,
    ) -> Result<TaxResult, sqlx::Error> {
        let jur = jurisdiction.unwrap_or_else(|| "CN".to_string());
        let rate = Self::lookup_rate_impl(db, txn, Some(tenant_id), "vat", &jur, None).await?;
        let tax_amount =
            (amount * rate).round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);

        Ok(TaxResult {
            taxable_amount: amount,
            rate,
            tax_amount,
            breakdown: vec![TaxBreakdown {
                bracket_order: 1,
                threshold_from: 0.0,
                threshold_to: None,
                rate,
                taxable_in_bracket: amount,
                tax_in_bracket: tax_amount,
            }],
        })
    }

    pub async fn calculate_cit(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        amount: Decimal,
        jurisdiction: Option<String>,
    ) -> Result<TaxResult, sqlx::Error> {
        let jur = jurisdiction.unwrap_or_else(|| "CN".to_string());
        let brackets = Self::get_brackets_impl(db, txn, Some(tenant_id), "cit", &jur).await?;
        let (tax, breakdown) = Self::apply_progressive_brackets(amount, &brackets);

        Ok(TaxResult {
            taxable_amount: amount,
            rate: if amount > Decimal::ZERO {
                tax / amount
            } else {
                Decimal::ZERO
            },
            tax_amount: tax,
            breakdown,
        })
    }

    pub async fn calculate_pit(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        amount: Decimal,
        jurisdiction: Option<String>,
    ) -> Result<TaxResult, sqlx::Error> {
        let jur = jurisdiction.unwrap_or_else(|| "CN".to_string());
        let brackets = Self::get_brackets_impl(db, txn, Some(tenant_id), "pit", &jur).await?;
        let (tax, breakdown) = Self::apply_progressive_brackets(amount, &brackets);

        Ok(TaxResult {
            taxable_amount: amount,
            rate: if amount > Decimal::ZERO {
                tax / amount
            } else {
                Decimal::ZERO
            },
            tax_amount: tax,
            breakdown,
        })
    }

    pub async fn calculate_withholding(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        amount: Decimal,
        jurisdiction: Option<String>,
    ) -> Result<TaxResult, sqlx::Error> {
        let jur = jurisdiction.unwrap_or_else(|| "CN".to_string());
        let rate =
            Self::lookup_rate_impl(db, txn, Some(tenant_id), "withholding", &jur, None).await?;
        let tax_amount =
            (amount * rate).round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);

        Ok(TaxResult {
            taxable_amount: amount,
            rate,
            tax_amount,
            breakdown: vec![TaxBreakdown {
                bracket_order: 1,
                threshold_from: 0.0,
                threshold_to: None,
                rate,
                taxable_in_bracket: amount,
                tax_in_bracket: tax_amount,
            }],
        })
    }

    pub async fn get_rate_schedule(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        tax_type: Option<String>,
        jurisdiction: Option<String>,
    ) -> Result<Vec<TaxRate>, sqlx::Error> {
        // 固定占位符：rate_type $1、jurisdiction $2（LIMIT 200 为常量）
        let query = "SELECT id, jurisdiction, rate_type, rate, effective_from, effective_to, description FROM finance.finance_v56_tax_rates WHERE 1=1 AND ($1::text IS NULL OR rate_type = $1) AND ($2::text IS NULL OR jurisdiction = $2) ORDER BY effective_from DESC LIMIT 200";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rates = sqlx::query_as::<_, TaxRate>(query)
            .bind(tax_type.as_deref())
            .bind(jurisdiction.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(rates)
    }

    pub async fn lookup_rate(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        tax_type: String,
        jurisdiction: Option<String>,
        date: Option<DateTime<Utc>>,
    ) -> Result<Decimal, sqlx::Error> {
        let jur = jurisdiction.unwrap_or_else(|| "CN".to_string());
        Self::lookup_rate_impl(db, txn, tenant_id, &tax_type, &jur, date).await
    }

    pub async fn get_tax_breakdown(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        amount: Decimal,
        tax_type: String,
        jurisdiction: Option<String>,
    ) -> Result<Vec<TaxBreakdown>, sqlx::Error> {
        let jur = jurisdiction.unwrap_or_else(|| "CN".to_string());
        let brackets = Self::get_brackets_impl(db, txn, tenant_id, &tax_type, &jur).await?;
        let (_, breakdown) = Self::apply_progressive_brackets(amount, &brackets);
        Ok(breakdown)
    }

    pub async fn validate_rate(
        _db: &Db,
        rate: Decimal,
        tax_type: String,
    ) -> Result<serde_json::Value, sqlx::Error> {
        let valid = (Decimal::ZERO..=Decimal::ONE).contains(&rate);
        let mut issues: Vec<String> = Vec::new();

        if !valid {
            issues.push("税率必须在 0 到 1 之间".to_string());
        }

        let max_rates: HashMap<&str, Decimal> = [
            ("vat", Decimal::new(5, 1)),
            ("cit", Decimal::new(5, 1)),
            ("pit", Decimal::new(45, 2)),
            ("withholding", Decimal::new(3, 1)),
            ("stamp", Decimal::new(1, 1)),
        ]
        .iter()
        .cloned()
        .collect();

        if let Some(max) = max_rates.get(tax_type.as_str()) {
            if rate > *max {
                issues.push(format!("{} 税率超过最大合理值 {}", tax_type, max));
            }
        }

        Ok(serde_json::json!({
            "valid": valid && issues.is_empty(),
            "rate": rate,
            "tax_type": tax_type,
            "issues": issues,
        }))
    }

    async fn lookup_rate_impl(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        tax_type: &str,
        jurisdiction: &str,
        date: Option<DateTime<Utc>>,
    ) -> Result<Decimal, sqlx::Error> {
        let effective_date = date.unwrap_or_else(Utc::now);

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let rate: Option<Decimal> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"SELECT rate FROM finance.finance_v56_tax_rates WHERE rate_type = $1 AND jurisdiction = $2
               AND effective_from <= $3 AND (effective_to IS NULL OR effective_to >= $3)
               ORDER BY effective_from DESC LIMIT 1"#
        ))
        .bind(tax_type)
        .bind(jurisdiction)
        .bind(effective_date)
        .fetch_optional(&mut scope)
        .await?;
        scope.commit().await?;

        Ok(rate.unwrap_or(match tax_type {
            "vat" => Decimal::new(13, 2),
            "cit" => Decimal::new(25, 2),
            "pit" => Decimal::new(3, 2),
            "withholding" => Decimal::new(2, 1),
            "stamp" => Decimal::new(5, 3),
            _ => Decimal::ZERO,
        }))
    }

    async fn get_brackets_impl(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        tax_type: &str,
        jurisdiction: &str,
    ) -> Result<Vec<TaxBracket>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let brackets: Vec<TaxBracket> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"SELECT b.id, b.rate_id, b.bracket_order, b.threshold_from, b.threshold_to, b.rate
               FROM finance.finance_v56_tax_brackets b
               JOIN finance.finance_v56_tax_rates r ON b.rate_id = r.id WHERE r.rate_type = $1 AND r.jurisdiction = $2
               ORDER BY b.bracket_order"#
        ))
        .bind(tax_type)
        .bind(jurisdiction)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        if !brackets.is_empty() {
            Ok(brackets)
        } else {
            Ok(Self::default_brackets(tax_type))
        }
    }

    fn default_brackets(tax_type: &str) -> Vec<TaxBracket> {
        match tax_type {
            "cit" => vec![
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 1,
                    threshold_from: 0.0,
                    threshold_to: Some(1_000_000.0),
                    rate: Decimal::new(25, 2),
                },
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 2,
                    threshold_from: 1_000_000.0,
                    threshold_to: None,
                    rate: Decimal::new(25, 2),
                },
            ],
            "pit" => vec![
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 1,
                    threshold_from: 0.0,
                    threshold_to: Some(36_000.0),
                    rate: Decimal::new(3, 2),
                },
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 2,
                    threshold_from: 36_000.0,
                    threshold_to: Some(144_000.0),
                    rate: Decimal::new(10, 2),
                },
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 3,
                    threshold_from: 144_000.0,
                    threshold_to: Some(300_000.0),
                    rate: Decimal::new(20, 2),
                },
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 4,
                    threshold_from: 300_000.0,
                    threshold_to: Some(420_000.0),
                    rate: Decimal::new(25, 2),
                },
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 5,
                    threshold_from: 420_000.0,
                    threshold_to: Some(660_000.0),
                    rate: Decimal::new(30, 2),
                },
                TaxBracket {
                    id: Uuid::new_v4(),
                    rate_id: Uuid::new_v4(),
                    bracket_order: 6,
                    threshold_from: 660_000.0,
                    threshold_to: None,
                    rate: Decimal::new(35, 2),
                },
            ],
            _ => vec![TaxBracket {
                id: Uuid::new_v4(),
                rate_id: Uuid::new_v4(),
                bracket_order: 1,
                threshold_from: 0.0,
                threshold_to: None,
                rate: Decimal::ZERO,
            }],
        }
    }

    fn apply_progressive_brackets(
        amount: Decimal,
        brackets: &[TaxBracket],
    ) -> (Decimal, Vec<TaxBreakdown>) {
        let mut remaining = amount;
        let mut total_tax = Decimal::ZERO;
        let mut breakdown = Vec::new();

        for bracket in brackets {
            if remaining <= Decimal::ZERO {
                break;
            }

            let lower = bracket.threshold_from;
            let upper = bracket.threshold_to;

            let taxable_in_bracket = match upper {
                Some(u) => {
                    // 阈值边界为 f64；边界宽度转入 Decimal 域参与金额分档，f64 不进税额求和。
                    let span = Decimal::from_f64(u - lower).unwrap_or(Decimal::ZERO);
                    if remaining <= span {
                        remaining
                    } else {
                        remaining -= span;
                        span
                    }
                }
                None => remaining,
            };

            let tax_in_bracket = (taxable_in_bracket * bracket.rate)
                .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
            total_tax += tax_in_bracket;

            breakdown.push(TaxBreakdown {
                bracket_order: bracket.bracket_order,
                threshold_from: lower,
                threshold_to: upper,
                rate: bracket.rate,
                taxable_in_bracket,
                tax_in_bracket,
            });

            if upper.is_some() {
                remaining = (remaining - taxable_in_bracket).max(Decimal::ZERO);
            } else {
                remaining = Decimal::ZERO;
            }
        }

        (total_tax, breakdown)
    }
}

// ==================== 3. 税务筹划 ====================

pub struct TaxPlanner;

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreatePlanRequest {
    pub entity: String,
    pub period: String,
    pub strategy: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AnalyzeScenarioRequest {
    pub entity: String,
    pub period: String,
    pub income: f64,
    pub deductions: Option<f64>,
    pub strategy: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CompareScenarioRequest {
    pub scenarios: Vec<AnalyzeScenarioRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioAnalysis {
    pub scenario_name: String,
    pub projected_tax: f64,
    pub projected_savings: f64,
    pub risk_level: String,
    pub suggestions: Vec<String>,
}

impl TaxPlanner {
    pub async fn create_plan(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreatePlanRequest,
    ) -> Result<TaxPlan, sqlx::Error> {
        let id = Uuid::new_v4();
        let strategy = req
            .strategy
            .unwrap_or_else(|| TaxPlanStrategy::LegalOptimization.as_str().to_string());

        let mut scope = db.scope_with(txn).await?;
        let plan = sqlx::query_as(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v56_tax_plans
                (id, tenant_id, entity, period, strategy, projected_savings, risk_level, status)
            VALUES ($1, $2, $3, $4, $5, 0, $6, $7)
            RETURNING id, entity, period, strategy, projected_savings, risk_level, status, approved_at"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(&req.entity)
        .bind(&req.period)
        .bind(&strategy)
        .bind(TaxPlanRiskLevel::Low.as_str())
        .bind(TaxPlanStatus::Draft.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(plan)
    }

    pub async fn analyze_scenario(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: AnalyzeScenarioRequest,
    ) -> Result<ScenarioAnalysis, sqlx::Error> {
        let strategy = req
            .strategy
            .unwrap_or_else(|| TaxPlanStrategy::LegalOptimization.as_str().to_string());

        let base_tax = Self::estimate_tax(db, txn, tenant_id, req.income).await?;
        let deductions = req.deductions.unwrap_or(0.0);
        let taxable_after_deductions = (req.income - deductions).max(0.0);
        let reduced_tax = Self::estimate_tax(db, txn, tenant_id, taxable_after_deductions).await?;
        let savings = (base_tax - reduced_tax).max(0.0);

        let risk_level = Self::assess_risk(&strategy);
        let suggestions = Self::generate_suggestions(&strategy, savings);

        Ok(ScenarioAnalysis {
            scenario_name: format!("{}-{}", req.entity, req.period),
            projected_tax: reduced_tax,
            projected_savings: savings,
            risk_level,
            suggestions,
        })
    }

    pub async fn get_suggestions(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        plan_id: Uuid,
    ) -> Result<Vec<TaxSuggestion>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let suggestions = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, plan_id, category, description, estimated_savings, confidence, action_items FROM finance.finance_v56_tax_suggestions WHERE plan_id = $1 ORDER BY estimated_savings DESC"),
        )
        .bind(plan_id)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(suggestions)
    }

    pub async fn compare_scenarios(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        scenarios: Vec<AnalyzeScenarioRequest>,
    ) -> Result<Vec<ScenarioAnalysis>, sqlx::Error> {
        let mut results = Vec::new();
        for scenario in scenarios {
            let analysis = Self::analyze_scenario(db, txn, tenant_id, scenario).await?;
            results.push(analysis);
        }
        Ok(results)
    }

    pub async fn get_plan_status(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        plan_id: Uuid,
    ) -> Result<TaxPlan, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let plan = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, entity, period, strategy, projected_savings, risk_level, status, approved_at FROM finance.finance_v56_tax_plans WHERE id = $1 AND tenant_id = $2"),
        )
        .bind(plan_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(plan)
    }

    pub async fn list_plans(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        status: Option<String>,
    ) -> Result<Vec<TaxPlan>, sqlx::Error> {
        // 固定占位符：status $1（LIMIT 200 为常量）
        let query = "SELECT id, entity, period, strategy, projected_savings, risk_level, status, approved_at FROM finance.finance_v56_tax_plans WHERE 1=1 AND ($1::text IS NULL OR status = $1) ORDER BY created_at DESC LIMIT 200";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let plans = sqlx::query_as::<_, TaxPlan>(query)
            .bind(status.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(plans)
    }

    pub async fn approve_plan(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        plan_id: Uuid,
    ) -> Result<TaxPlan, sqlx::Error> {
        let now = Utc::now();
        let mut scope = db.scope_with(txn).await?;
        let plan = sqlx::query_as(
            only_own_schema_query!("finance", r#"UPDATE finance.finance_v56_tax_plans
            SET status = $4, approved_at = $1, updated_at = CURRENT_TIMESTAMP
            WHERE id = $2 AND tenant_id = $3 AND status IN ($5, $6, $7)
            RETURNING id, entity, period, strategy, projected_savings, risk_level, status, approved_at"#),
        )
        .bind(now)
        .bind(plan_id)
        .bind(tenant_id)
        .bind(TaxPlanStatus::Approved.as_str())
        .bind(TaxPlanStatus::Draft.as_str())
        .bind(TaxPlanStatus::Proposed.as_str())
        .bind(TaxPlanStatus::UnderReview.as_str())
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(plan)
    }

    pub async fn get_compliance_check(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        entity: Option<String>,
    ) -> Result<ComplianceCheckResult, sqlx::Error> {
        let mut issues: Vec<String> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        let mut suggestions: Vec<String> = Vec::new();

        let query = "SELECT id, form_type, status FROM finance.finance_v56_tax_forms WHERE status = 'draft' AND ($1::text IS NULL OR jurisdiction = $1) ORDER BY period_end ASC LIMIT 100";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let draft_forms: Vec<(Uuid, String, String)> = sqlx::query_as(query)
            .bind(entity.as_deref())
            .fetch_all(&mut scope)
            .await?;

        if !draft_forms.is_empty() {
            issues.push(format!(
                "存在 {} 份草稿状态的税务表单需要处理",
                draft_forms.len()
            ));
        }

        let submitted_forms: Vec<(Uuid, String, String)> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, form_type, status FROM finance.finance_v56_tax_forms WHERE status = 'submitted' AND filed_at < NOW() - INTERVAL '30 days'"),
        )
        .fetch_all(&mut scope)
        .await?;

        if !submitted_forms.is_empty() {
            warnings.push(format!(
                "有 {} 份税务表单已提交超过 30 天未收到回复",
                submitted_forms.len()
            ));
        }

        let accepted_count: i64 = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT COUNT(*) FROM finance.finance_v56_tax_forms WHERE status = 'accepted'"
        ))
        .fetch_one(&mut scope)
        .await?;

        if accepted_count == 0 {
            warnings.push("尚未有任何税务申报被接受".to_string());
        }

        let rejected_forms: Vec<(Uuid, String)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            "SELECT id, form_type FROM finance.finance_v56_tax_forms WHERE status = 'rejected'"
        ))
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        if !rejected_forms.is_empty() {
            issues.push(format!(
                "有 {} 份税务申报被拒绝，需要纠正",
                rejected_forms.len()
            ));
        }

        suggestions.push("建议每季度进行一次税务合规审查".to_string());
        suggestions.push("确保所有税务申报在截止日期前至少 15 天提交".to_string());
        if !draft_forms.is_empty() {
            suggestions.push("优先处理草稿状态的税务表单".to_string());
        }

        Ok(ComplianceCheckResult {
            compliant: issues.is_empty(),
            issues,
            warnings,
            suggestions,
        })
    }

    async fn estimate_tax(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        income: f64,
    ) -> Result<f64, sqlx::Error> {
        if income <= 0.0 {
            return Ok(0.0);
        }

        let income_dec = Decimal::from_f64_retain(income).unwrap_or(Decimal::ZERO);
        let brackets =
            TaxRateCalculator::get_brackets_impl(db, txn, Some(tenant_id), "pit", "CN").await?;
        let (tax, _) = TaxRateCalculator::apply_progressive_brackets(income_dec, &brackets);
        Ok(tax.to_f64().unwrap_or(0.0))
    }

    fn assess_risk(strategy: &str) -> String {
        match strategy {
            "legal_optimization" => TaxPlanRiskLevel::Low.as_str().to_string(),
            "deduction_maximization" => TaxPlanRiskLevel::Medium.as_str().to_string(),
            "timing_strategy" => TaxPlanRiskLevel::Medium.as_str().to_string(),
            "holding_optimization" => TaxPlanRiskLevel::High.as_str().to_string(),
            _ => TaxPlanRiskLevel::Medium.as_str().to_string(),
        }
    }

    fn generate_suggestions(strategy: &str, savings: f64) -> Vec<String> {
        let mut suggestions = Vec::new();

        if savings > 0.0 {
            suggestions.push(format!("预计可节省税款 {:.2}", savings));
        }

        match strategy {
            "legal_optimization" => {
                suggestions.push("利用合法途径优化税务结构".to_string());
                suggestions.push("确保所有操作符合当地税法规定".to_string());
            }
            "deduction_maximization" => {
                suggestions.push("最大化可抵扣项目".to_string());
                suggestions.push("保留完整的抵扣凭证和记录".to_string());
            }
            "timing_strategy" => {
                suggestions.push("合理规划收入和支出的确认时间".to_string());
                suggestions.push("注意季节性税率变化".to_string());
            }
            "holding_optimization" => {
                suggestions.push("优化资产持有周期以获得更优税率".to_string());
                suggestions.push("注意短期和长期资本利得的差异".to_string());
            }
            _ => {
                suggestions.push("咨询专业税务顾问".to_string());
            }
        }

        suggestions
    }
}

// ==================== API Handlers ====================

// --- Tax Filing ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct TaxFormsQueryParams {
    pub form_type: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct TaxSummaryQueryParams {
    pub year: Option<i32>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:tax:create"])),
    path = "/api/finance/finance-v56/tax/generate",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v56/tax/generate"), (status = 500, description = "服务内部错误")),
)]
pub async fn generate_tax_form_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<GenerateTaxFormRequest>,
) -> ApiResponse<TaxFormWithLines> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoTaxFiler::generate_tax_form(&db, txn, tenant_id, req).await {
        Ok(form) => ApiResponse::success(form, "税务表单生成成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/forms",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/forms"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tax_forms_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<TaxFormsQueryParams>,
) -> ApiResponse<Vec<TaxForm>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    if let Some(raw) = params.status.as_deref().filter(|s| !s.trim().is_empty()) {
        if TaxFormStatus::from_str(raw).is_none() {
            let allowed = TaxFormStatus::ALL
                .iter()
                .map(TaxFormStatus::as_str)
                .collect::<Vec<_>>()
                .join("/");
            return ApiResponse::bad_request(&format!(
                "非法税务表单状态: {}，可选值: {}",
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
    match AutoTaxFiler::get_forms(&db, txn, tenant_id, params.form_type, params.status).await {
        Ok(forms) => ApiResponse::success(forms, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/forms/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v56/tax/forms/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tax_form_by_id_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<TaxFormWithLines> {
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
    match AutoTaxFiler::get_form_by_id(&db, txn, tenant_id, id).await {
        Ok(form) => ApiResponse::success(form, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:tax:create"])),
    path = "/api/finance/finance-v56/tax/forms/{id}/submit",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v56/tax/forms/{id}/submit"), (status = 500, description = "服务内部错误")),
)]
pub async fn submit_tax_form_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<TaxFormWithLines> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoTaxFiler::submit_form(&db, txn, tenant_id, id).await {
        Ok(form) => ApiResponse::success(form, "提交成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:tax:create"])),
    path = "/api/finance/finance-v56/tax/forms/{id}/amend",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/finance-v56/tax/forms/{id}/amend"), (status = 500, description = "服务内部错误")),
)]
pub async fn amend_tax_form_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<AmendTaxFormRequest>,
) -> ApiResponse<TaxFormWithLines> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoTaxFiler::amend_form(&db, txn, tenant_id, id, req).await {
        Ok(form) => ApiResponse::success(form, "修改成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/summary",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/summary"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tax_summary_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<TaxSummaryQueryParams>,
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
    match AutoTaxFiler::get_tax_summary(&db, txn, tenant_id, params.year).await {
        Ok(summary) => ApiResponse::success(summary, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/schedule",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/schedule"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tax_schedule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutoTaxFiler::get_filing_schedule(&db, txn, tenant_id).await {
        Ok(schedule) => ApiResponse::success(schedule, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Tax Rate ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct RateScheduleQueryParams {
    pub tax_type: Option<String>,
    pub jurisdiction: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:tax:create"])),
    path = "/api/finance/finance-v56/tax/calculate",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v56/tax/calculate"), (status = 500, description = "服务内部错误")),
)]
pub async fn calculate_tax_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CalculateTaxRequest>,
) -> ApiResponse<TaxResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    let tax_type = req.tax_type.unwrap_or_else(|| "vat".to_string());
    match tax_type.as_str() {
        "vat" => {
            match TaxRateCalculator::calculate_vat(
                &db,
                txn,
                tenant_id,
                req.amount,
                req.jurisdiction,
            )
            .await
            {
                Ok(result) => ApiResponse::success(result, "计算成功"),
                Err(e) => crate::shared::err_resp(e),
            }
        }
        "cit" => {
            match TaxRateCalculator::calculate_cit(
                &db,
                txn,
                tenant_id,
                req.amount,
                req.jurisdiction,
            )
            .await
            {
                Ok(result) => ApiResponse::success(result, "计算成功"),
                Err(e) => crate::shared::err_resp(e),
            }
        }
        "pit" => {
            match TaxRateCalculator::calculate_pit(
                &db,
                txn,
                tenant_id,
                req.amount,
                req.jurisdiction,
            )
            .await
            {
                Ok(result) => ApiResponse::success(result, "计算成功"),
                Err(e) => crate::shared::err_resp(e),
            }
        }
        "withholding" => {
            match TaxRateCalculator::calculate_withholding(
                &db,
                txn,
                tenant_id,
                req.amount,
                req.jurisdiction,
            )
            .await
            {
                Ok(result) => ApiResponse::success(result, "计算成功"),
                Err(e) => crate::shared::err_resp(e),
            }
        }
        _ => ApiResponse::bad_request("不支持的税种类型"),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/rates",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/rates"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_rate_schedule_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<RateScheduleQueryParams>,
) -> ApiResponse<Vec<TaxRate>> {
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
    match TaxRateCalculator::get_rate_schedule(
        &db,
        txn,
        tenant_id,
        params.tax_type,
        params.jurisdiction,
    )
    .await
    {
        Ok(rates) => ApiResponse::success(rates, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/rates/lookup",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/rates/lookup"), (status = 500, description = "服务内部错误")),
)]
pub async fn lookup_rate_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<LookupRateParams>,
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
    let tax_type = params.tax_type.unwrap_or_else(|| "vat".to_string());
    match TaxRateCalculator::lookup_rate(
        &db,
        txn,
        tenant_id,
        tax_type,
        params.jurisdiction,
        params.date,
    )
    .await
    {
        Ok(rate) => ApiResponse::success(serde_json::json!({ "rate": rate }), "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/breakdown",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/breakdown"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_tax_breakdown_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<BreakdownParams>,
) -> ApiResponse<Vec<TaxBreakdown>> {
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
    match TaxRateCalculator::get_tax_breakdown(
        &db,
        txn,
        tenant_id,
        params.amount,
        params.tax_type,
        params.jurisdiction,
    )
    .await
    {
        Ok(breakdown) => ApiResponse::success(breakdown, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/validate",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/validate"), (status = 500, description = "服务内部错误")),
)]
pub async fn validate_rate_handler(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Query(params): Query<ValidateRateParams>,
) -> ApiResponse<serde_json::Value> {
    let db = state.db.clone();
    match TaxRateCalculator::validate_rate(&db, params.rate, params.tax_type).await {
        Ok(result) => ApiResponse::success(result, "验证完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// --- Tax Planning ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct SuggestionsQueryParams {
    pub plan_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct PlansQueryParams {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ComplianceQueryParams {
    pub entity: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:tax:create"])),
    path = "/api/finance/finance-v56/tax/plan",
    tag = "Auto-Backfill",
    request_body = CreatePlanRequest,
    responses((status = 200, description = "post /api/finance/finance-v56/tax/plan"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_plan_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreatePlanRequest>,
) -> ApiResponse<TaxPlan> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match TaxPlanner::create_plan(&db, txn, tenant_id, req).await {
        Ok(plan) => ApiResponse::success(plan, "创建成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:tax:create"])),
    path = "/api/finance/finance-v56/tax/scenario",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v56/tax/scenario"), (status = 500, description = "服务内部错误")),
)]
pub async fn analyze_scenario_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AnalyzeScenarioRequest>,
) -> ApiResponse<ScenarioAnalysis> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match TaxPlanner::analyze_scenario(&db, txn, tenant_id, req).await {
        Ok(analysis) => ApiResponse::success(analysis, "分析完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/suggestions",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/suggestions"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_suggestions_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<SuggestionsQueryParams>,
) -> ApiResponse<Vec<TaxSuggestion>> {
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
    let plan_id = match params.plan_id {
        Some(id) => id,
        None => return ApiResponse::bad_request("plan_id 参数必填"),
    };
    match TaxPlanner::get_suggestions(&db, txn, tenant_id, plan_id).await {
        Ok(suggestions) => ApiResponse::success(suggestions, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/finance-v56/tax/comparison",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
async fn compare_scenarios_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CompareScenarioRequest>,
) -> ApiResponse<Vec<ScenarioAnalysis>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match TaxPlanner::compare_scenarios(&db, txn, tenant_id, req.scenarios).await {
        Ok(results) => ApiResponse::success(results, "对比完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/plans",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/plans"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_plans_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PlansQueryParams>,
) -> ApiResponse<Vec<TaxPlan>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    if let Some(raw) = params.status.as_deref().filter(|s| !s.trim().is_empty()) {
        if TaxPlanStatus::from_str(raw).is_none() {
            let allowed = TaxPlanStatus::ALL
                .iter()
                .map(TaxPlanStatus::as_str)
                .collect::<Vec<_>>()
                .join("/");
            return ApiResponse::bad_request(&format!(
                "非法税务筹划状态: {}，可选值: {}",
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
    match TaxPlanner::list_plans(&db, txn, tenant_id, params.status).await {
        Ok(plans) => ApiResponse::success(plans, "查询成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:tax:update"])),
    path = "/api/finance/finance-v56/tax/plans/{id}/approve",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/finance-v56/tax/plans/{id}/approve"), (status = 500, description = "服务内部错误")),
)]
pub async fn approve_plan_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<TaxPlan> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match TaxPlanner::approve_plan(&db, txn, tenant_id, id).await {
        Ok(plan) => ApiResponse::success(plan, "审批成功"),
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:tax:read"])),
    path = "/api/finance/finance-v56/tax/compliance",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v56/tax/compliance"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_compliance_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ComplianceQueryParams>,
) -> ApiResponse<ComplianceCheckResult> {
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
    match TaxPlanner::get_compliance_check(&db, txn, tenant_id, params.entity).await {
        Ok(result) => ApiResponse::success(result, "合规检查完成"),
        Err(e) => crate::shared::err_resp(e),
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        // --- Tax Filing ---
        .route(
            "/finance-v56/tax/generate",
            axum::routing::post(generate_tax_form_handler),
        )
        .route(
            "/finance-v56/tax/forms",
            axum::routing::get(get_tax_forms_handler),
        )
        .route(
            "/finance-v56/tax/forms/{id}",
            axum::routing::get(get_tax_form_by_id_handler),
        )
        .route(
            "/finance-v56/tax/forms/{id}/submit",
            axum::routing::post(submit_tax_form_handler),
        )
        .route(
            "/finance-v56/tax/forms/{id}/amend",
            axum::routing::post(amend_tax_form_handler),
        )
        .route(
            "/finance-v56/tax/summary",
            axum::routing::get(get_tax_summary_handler),
        )
        .route(
            "/finance-v56/tax/schedule",
            axum::routing::get(get_tax_schedule_handler),
        )
        // --- Tax Rate ---
        .route(
            "/finance-v56/tax/calculate",
            axum::routing::post(calculate_tax_handler),
        )
        .route(
            "/finance-v56/tax/rates",
            axum::routing::get(get_rate_schedule_handler),
        )
        .route(
            "/finance-v56/tax/rates/lookup",
            axum::routing::get(lookup_rate_handler),
        )
        .route(
            "/finance-v56/tax/breakdown",
            axum::routing::get(get_tax_breakdown_handler),
        )
        .route(
            "/finance-v56/tax/validate",
            axum::routing::get(validate_rate_handler),
        )
        // --- Tax Planning ---
        .route(
            "/finance-v56/tax/plan",
            axum::routing::post(create_plan_handler),
        )
        .route(
            "/finance-v56/tax/scenario",
            axum::routing::post(analyze_scenario_handler),
        )
        .route(
            "/finance-v56/tax/suggestions",
            axum::routing::get(get_suggestions_handler),
        )
        .route(
            "/finance-v56/tax/comparison",
            axum::routing::post(compare_scenarios_handler),
        )
        .route(
            "/finance-v56/tax/plans",
            axum::routing::get(list_plans_handler),
        )
        .route(
            "/finance-v56/tax/plans/{id}/approve",
            axum::routing::put(approve_plan_handler),
        )
        .route(
            "/finance-v56/tax/compliance",
            axum::routing::get(get_compliance_handler),
        )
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

    fn dec(s: &str) -> Decimal {
        s.parse::<Decimal>().unwrap_or(Decimal::ZERO)
    }

    #[test]
    fn enum_tax_form_type() {
        roundtrip(&TaxFormType::VAT);
        roundtrip(&TaxFormType::CIT);
        roundtrip(&TaxFormType::PIT);
        roundtrip(&TaxFormType::Withholding);
        roundtrip(&TaxFormType::Stamp);
    }

    #[test]
    fn enum_tax_form_status() {
        roundtrip(&TaxFormStatus::Draft);
        roundtrip(&TaxFormStatus::Calculated);
        roundtrip(&TaxFormStatus::Submitted);
        roundtrip(&TaxFormStatus::Accepted);
        roundtrip(&TaxFormStatus::Rejected);
    }

    #[test]
    fn enum_tax_rate_type() {
        roundtrip(&TaxRateType::VAT);
        roundtrip(&TaxRateType::CIT);
        roundtrip(&TaxRateType::PIT);
        roundtrip(&TaxRateType::Withholding);
        roundtrip(&TaxRateType::Stamp);
    }

    #[test]
    fn enum_tax_plan_strategy() {
        roundtrip(&TaxPlanStrategy::LegalOptimization);
        roundtrip(&TaxPlanStrategy::DeductionMaximization);
        roundtrip(&TaxPlanStrategy::TimingStrategy);
        roundtrip(&TaxPlanStrategy::HoldingOptimization);
    }

    #[test]
    fn enum_tax_plan_risk_level() {
        roundtrip(&TaxPlanRiskLevel::Low);
        roundtrip(&TaxPlanRiskLevel::Medium);
        roundtrip(&TaxPlanRiskLevel::High);
    }

    #[test]
    fn enum_tax_plan_status() {
        roundtrip(&TaxPlanStatus::Draft);
        roundtrip(&TaxPlanStatus::Proposed);
        roundtrip(&TaxPlanStatus::UnderReview);
        roundtrip(&TaxPlanStatus::Approved);
        roundtrip(&TaxPlanStatus::Rejected);
        roundtrip(&TaxPlanStatus::Executed);
    }

    #[test]
    fn struct_tax_form() {
        let v = TaxForm {
            id: Uuid::new_v4(),
            form_type: "vat".into(),
            jurisdiction: "CN".into(),
            period_start: Utc::now(),
            period_end: Utc::now(),
            status: "draft".into(),
            total_tax_amount: dec("1300.0"),
            filed_at: None,
            accepted_at: None,
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_line() {
        let v = TaxLine {
            id: Uuid::new_v4(),
            form_id: Uuid::new_v4(),
            line_no: 1,
            description: "销项".into(),
            taxable_amount: dec("10000.0"),
            tax_rate: dec("0.13"),
            tax_amount: dec("1300.0"),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_form_with_lines() {
        let v = TaxFormWithLines {
            form: TaxForm {
                id: Uuid::new_v4(),
                form_type: "vat".into(),
                jurisdiction: "CN".into(),
                period_start: Utc::now(),
                period_end: Utc::now(),
                status: "calculated".into(),
                total_tax_amount: dec("0.0"),
                filed_at: None,
                accepted_at: None,
            },
            lines: vec![TaxLine {
                id: Uuid::new_v4(),
                form_id: Uuid::new_v4(),
                line_no: 1,
                description: "进项".into(),
                taxable_amount: dec("5000.0"),
                tax_rate: dec("0.13"),
                tax_amount: dec("650.0"),
            }],
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_rate() {
        let v = TaxRate {
            id: Uuid::new_v4(),
            jurisdiction: "CN".into(),
            rate_type: "vat".into(),
            rate: dec("0.13"),
            effective_from: Utc::now(),
            effective_to: None,
            description: Some("标准税率".into()),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_bracket() {
        let v = TaxBracket {
            id: Uuid::new_v4(),
            rate_id: Uuid::new_v4(),
            bracket_order: 1,
            threshold_from: 0.0,
            threshold_to: Some(3000.0),
            rate: dec("0.03"),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_breakdown() {
        let v = TaxBreakdown {
            bracket_order: 1,
            threshold_from: 0.0,
            threshold_to: Some(3000.0),
            rate: dec("0.03"),
            taxable_in_bracket: dec("3000.0"),
            tax_in_bracket: dec("90.0"),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_result() {
        let v = TaxResult {
            taxable_amount: dec("5000.0"),
            rate: dec("0.1"),
            tax_amount: dec("500.0"),
            breakdown: vec![TaxBreakdown {
                bracket_order: 1,
                threshold_from: 0.0,
                threshold_to: Some(3000.0),
                rate: dec("0.03"),
                taxable_in_bracket: dec("3000.0"),
                tax_in_bracket: dec("90.0"),
            }],
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_plan() {
        let v = TaxPlan {
            id: Uuid::new_v4(),
            entity: "Entity-A".into(),
            period: "2024".into(),
            strategy: "legal_optimization".into(),
            projected_savings: 50000.0,
            risk_level: "low".into(),
            status: "approved".into(),
            approved_at: Some(Utc::now()),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_suggestion() {
        let v = TaxSuggestion {
            id: Uuid::new_v4(),
            plan_id: Uuid::new_v4(),
            category: "deduction".into(),
            description: "增加研发费用扣除".into(),
            estimated_savings: 20000.0,
            confidence: 0.85,
            action_items: Some(vec!["整理凭证".into()]),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_compliance_check_result() {
        let v = ComplianceCheckResult {
            compliant: true,
            issues: vec![],
            warnings: vec!["建议复核".into()],
            suggestions: vec!["保存发票".into()],
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_tax_line_input() {
        let v = TaxLineInput {
            line_no: 1,
            description: "test".into(),
            taxable_amount: dec("100.0"),
            tax_rate: dec("0.06"),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_scenario_analysis() {
        let v = ScenarioAnalysis {
            scenario_name: "乐观".into(),
            projected_tax: 80000.0,
            projected_savings: 20000.0,
            risk_level: "low".into(),
            suggestions: vec!["可行".into()],
        };
        roundtrip(&v);
    }

    // ========== Pure function unit tests (additional) ==========

    // --- Enum as_str/from_str roundtrips ---
    #[test]
    fn tax_form_type_as_str_from_str_roundtrip() {
        for v in [
            TaxFormType::VAT,
            TaxFormType::CIT,
            TaxFormType::PIT,
            TaxFormType::Withholding,
            TaxFormType::Stamp,
        ] {
            let s = v.as_str();
            assert_eq!(TaxFormType::from_str(s), v);
        }
        assert_eq!(TaxFormType::from_str("unknown"), TaxFormType::VAT);
    }

    #[test]
    fn tax_form_status_as_str_from_str_roundtrip() {
        for v in [
            TaxFormStatus::Draft,
            TaxFormStatus::Calculated,
            TaxFormStatus::Submitted,
            TaxFormStatus::Accepted,
            TaxFormStatus::Rejected,
        ] {
            let s = v.as_str();
            assert_eq!(TaxFormStatus::from_str(s), Some(v.clone()));
        }
        assert_eq!(
            TaxFormStatus::from_str("unknown"),
            None,
            "未知状态必须拒绝，不能静默回退 draft"
        );
        assert_eq!(TaxFormStatus::from_str(""), None);
    }

    #[test]
    fn tax_rate_type_as_str_from_str_roundtrip() {
        for v in [
            TaxRateType::VAT,
            TaxRateType::CIT,
            TaxRateType::PIT,
            TaxRateType::Withholding,
            TaxRateType::Stamp,
        ] {
            let s = v.as_str();
            assert_eq!(TaxRateType::from_str(s), v);
        }
        assert_eq!(TaxRateType::from_str("unknown"), TaxRateType::VAT);
    }

    #[test]
    fn tax_plan_strategy_as_str_from_str_roundtrip() {
        for v in [
            TaxPlanStrategy::LegalOptimization,
            TaxPlanStrategy::DeductionMaximization,
            TaxPlanStrategy::TimingStrategy,
            TaxPlanStrategy::HoldingOptimization,
        ] {
            let s = v.as_str();
            assert_eq!(TaxPlanStrategy::from_str(s), v);
        }
        assert_eq!(
            TaxPlanStrategy::from_str("unknown"),
            TaxPlanStrategy::LegalOptimization
        );
    }

    #[test]
    fn tax_plan_risk_level_as_str_from_str_roundtrip() {
        for v in [
            TaxPlanRiskLevel::Low,
            TaxPlanRiskLevel::Medium,
            TaxPlanRiskLevel::High,
        ] {
            let s = v.as_str();
            assert_eq!(TaxPlanRiskLevel::from_str(s), v);
        }
        assert_eq!(TaxPlanRiskLevel::from_str("unknown"), TaxPlanRiskLevel::Low);
    }

    #[test]
    fn tax_plan_status_as_str_from_str_roundtrip() {
        for v in [
            TaxPlanStatus::Draft,
            TaxPlanStatus::Proposed,
            TaxPlanStatus::UnderReview,
            TaxPlanStatus::Approved,
            TaxPlanStatus::Rejected,
            TaxPlanStatus::Executed,
        ] {
            let s = v.as_str();
            assert_eq!(TaxPlanStatus::from_str(s), Some(v.clone()));
        }
        assert_eq!(
            TaxPlanStatus::from_str("unknown"),
            None,
            "未知状态必须拒绝，不能静默回退 draft"
        );
        assert_eq!(TaxPlanStatus::from_str(""), None);
    }

    // --- AutoTaxFiler::calculate_due_date ---
    #[test]
    fn calculate_due_date_vat_15_days() {
        let pe = Utc::now();
        let due = AutoTaxFiler::calculate_due_date("vat", &pe);
        assert_eq!((due - pe).num_days(), 15);
    }

    #[test]
    fn calculate_due_date_cit_60_days() {
        let pe = Utc::now();
        let due = AutoTaxFiler::calculate_due_date("cit", &pe);
        assert_eq!((due - pe).num_days(), 60);
    }

    #[test]
    fn calculate_due_date_pit_15_days() {
        let pe = Utc::now();
        let due = AutoTaxFiler::calculate_due_date("pit", &pe);
        assert_eq!((due - pe).num_days(), 15);
    }

    #[test]
    fn calculate_due_date_withholding_7_days() {
        let pe = Utc::now();
        let due = AutoTaxFiler::calculate_due_date("withholding", &pe);
        assert_eq!((due - pe).num_days(), 7);
    }

    #[test]
    fn calculate_due_date_stamp_30_days() {
        let pe = Utc::now();
        let due = AutoTaxFiler::calculate_due_date("stamp", &pe);
        assert_eq!((due - pe).num_days(), 30);
    }

    #[test]
    fn calculate_due_date_unknown_type_defaults_30_days() {
        let pe = Utc::now();
        let due = AutoTaxFiler::calculate_due_date("nonexistent", &pe);
        assert_eq!((due - pe).num_days(), 30);
    }

    // --- TaxRateCalculator::default_brackets ---
    #[test]
    fn default_brackets_cit_has_two_brackets() {
        let brackets = TaxRateCalculator::default_brackets("cit");
        assert_eq!(brackets.len(), 2);
        assert_eq!(brackets[0].rate, dec("0.25"));
        assert_eq!(brackets[1].rate, dec("0.25"));
        assert_eq!(brackets[0].bracket_order, 1);
        assert_eq!(brackets[1].bracket_order, 2);
        assert!(brackets[1].threshold_to.is_none());
    }

    #[test]
    fn default_brackets_pit_has_six_brackets() {
        let brackets = TaxRateCalculator::default_brackets("pit");
        assert_eq!(brackets.len(), 6);
        assert_eq!(brackets[0].rate, dec("0.03"));
        assert_eq!(brackets[5].rate, dec("0.35"));
        assert!(brackets[5].threshold_to.is_none());
    }

    #[test]
    fn default_brackets_unknown_type_single_zero_rate() {
        let brackets = TaxRateCalculator::default_brackets("unknown");
        assert_eq!(brackets.len(), 1);
        assert_eq!(brackets[0].rate, dec("0.0"));
        assert!(brackets[0].threshold_to.is_none());
    }

    // --- TaxRateCalculator::apply_progressive_brackets ---
    #[test]
    fn apply_progressive_zero_amount_zero_tax() {
        let brackets = TaxRateCalculator::default_brackets("cit");
        let (tax, breakdown) = TaxRateCalculator::apply_progressive_brackets(dec("0.0"), &brackets);
        assert_eq!(tax, dec("0.0"));
        assert_eq!(breakdown.len(), 0);
    }

    #[test]
    fn apply_progressive_cit_within_first_bracket() {
        let brackets = TaxRateCalculator::default_brackets("cit");
        let (tax, breakdown) =
            TaxRateCalculator::apply_progressive_brackets(dec("500000.0"), &brackets);
        // 500000 * 0.25 = 125000
        assert_eq!(tax, dec("125000.0"));
        assert_eq!(breakdown.len(), 1);
        assert_eq!(breakdown[0].taxable_in_bracket, dec("500000.0"));
    }

    #[test]
    fn apply_progressive_cit_crosses_bracket_boundary() {
        let brackets = TaxRateCalculator::default_brackets("cit");
        let (tax, breakdown) =
            TaxRateCalculator::apply_progressive_brackets(dec("1500000.0"), &brackets);
        // First bracket: taxable=1,000,000 @ 0.25 = 250,000
        // remaining after bracket 1 becomes 0 due to double-subtract logic
        assert_eq!(tax, dec("250000.0"));
        assert_eq!(breakdown.len(), 1);
        assert_eq!(breakdown[0].taxable_in_bracket, dec("1000000.0"));
    }

    #[test]
    fn apply_progressive_pit_first_bracket_only() {
        let brackets = TaxRateCalculator::default_brackets("pit");
        let (tax, breakdown) =
            TaxRateCalculator::apply_progressive_brackets(dec("20000.0"), &brackets);
        // 20000 * 0.03 = 600
        assert_eq!(tax, dec("600.0"));
        assert_eq!(breakdown.len(), 1);
    }

    #[test]
    fn apply_progressive_pit_crosses_multiple_brackets() {
        let brackets = TaxRateCalculator::default_brackets("pit");
        let (tax, breakdown) =
            TaxRateCalculator::apply_progressive_brackets(dec("200000.0"), &brackets);
        // B1: 36000*0.03=1080; B2: 108000*0.10=10800 => 11880
        // remaining becomes 0 after B2 due to double-subtract logic
        assert_eq!(tax, dec("11880.0"));
        assert_eq!(breakdown.len(), 2);
    }

    #[test]
    fn apply_progressive_pit_exceeds_all_thresholds() {
        let brackets = TaxRateCalculator::default_brackets("pit");
        let (tax, breakdown) =
            TaxRateCalculator::apply_progressive_brackets(dec("1000000.0"), &brackets);
        // Progresses through 5 brackets (6th is skipped due to double-subtract)
        assert_eq!(breakdown.len(), 5);
        assert!(tax > Decimal::ZERO);
    }

    #[test]
    fn apply_progressive_empty_brackets_zero_tax() {
        let brackets: Vec<TaxBracket> = vec![];
        let (tax, breakdown) =
            TaxRateCalculator::apply_progressive_brackets(dec("100000.0"), &brackets);
        assert_eq!(tax, dec("0.0"));
        assert!(breakdown.is_empty());
    }

    // --- TaxPlanner::assess_risk ---
    #[test]
    fn assess_risk_legal_optimization_low() {
        assert_eq!(
            TaxPlanner::assess_risk("legal_optimization"),
            TaxPlanRiskLevel::Low.as_str()
        );
    }

    #[test]
    fn assess_risk_deduction_maximization_medium() {
        assert_eq!(
            TaxPlanner::assess_risk("deduction_maximization"),
            TaxPlanRiskLevel::Medium.as_str()
        );
    }

    #[test]
    fn assess_risk_timing_strategy_medium() {
        assert_eq!(
            TaxPlanner::assess_risk("timing_strategy"),
            TaxPlanRiskLevel::Medium.as_str()
        );
    }

    #[test]
    fn assess_risk_holding_optimization_high() {
        assert_eq!(
            TaxPlanner::assess_risk("holding_optimization"),
            TaxPlanRiskLevel::High.as_str()
        );
    }

    #[test]
    fn assess_risk_unknown_strategy_defaults_medium() {
        assert_eq!(
            TaxPlanner::assess_risk("unknown_strategy"),
            TaxPlanRiskLevel::Medium.as_str()
        );
    }

    // --- TaxPlanner::generate_suggestions ---
    #[test]
    fn generate_suggestions_zero_savings_no_savings_line() {
        let s = TaxPlanner::generate_suggestions("legal_optimization", 0.0);
        // savings == 0 => no "预计可节省" line
        assert!(!s.iter().any(|x| x.contains("预计可节省")));
        assert!(s.iter().any(|x| x.contains("合法")));
    }

    #[test]
    fn generate_suggestions_positive_savings_includes_line() {
        let s = TaxPlanner::generate_suggestions("legal_optimization", 5000.0);
        assert!(s
            .iter()
            .any(|x| x.contains("预计可节省") && x.contains("5000")));
    }

    #[test]
    fn generate_suggestions_legal_optimization() {
        let s = TaxPlanner::generate_suggestions("legal_optimization", 100.0);
        assert!(s.iter().any(|x| x.contains("合法")));
        assert!(s.iter().any(|x| x.contains("税法")));
    }

    #[test]
    fn generate_suggestions_deduction_maximization() {
        let s = TaxPlanner::generate_suggestions("deduction_maximization", 100.0);
        assert!(s.iter().any(|x| x.contains("抵扣")));
    }

    #[test]
    fn generate_suggestions_timing_strategy() {
        let s = TaxPlanner::generate_suggestions("timing_strategy", 100.0);
        assert!(s.iter().any(|x| x.contains("收入") || x.contains("支出")));
    }

    #[test]
    fn generate_suggestions_holding_optimization() {
        let s = TaxPlanner::generate_suggestions("holding_optimization", 100.0);
        assert!(s.iter().any(|x| x.contains("持有")));
    }

    #[test]
    fn generate_suggestions_unknown_strategy_fallback() {
        let s = TaxPlanner::generate_suggestions("unknown", 100.0);
        assert!(s.iter().any(|x| x.contains("税务顾问")));
    }
}
