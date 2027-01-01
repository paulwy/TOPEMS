#![allow(dead_code)] // Reserved: V57 智能报表模块，待业务接入后启用

//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V57.0 Finance 智能报表
//!
//! 核心能力：
//! - 自动化报表生成 (Automated Report Generation): 模板管理、报表生成、调度、下载
//! - 多维分析 (Multi-dimensional Analysis): OLAP 操作（pivot/drill-down/roll-up/slice/dice）
//! - 预测洞察 (Predictive Insights): 时间序列预测、异常检测、趋势分析
//!
//! 路由：
//! - Reports: POST /finance-v57/report/generate, GET /finance-v57/reports, GET /finance-v57/report/{id}, GET /finance-v57/report/{id}/download, DELETE /finance-v57/report/{id}, POST /finance-v57/report/template, GET /finance-v57/report/templates, POST /finance-v57/report/schedule
//! - Analysis: POST /finance-v57/analysis, POST /finance-v57/analysis/pivot, POST /finance-v57/analysis/drill-down, POST /finance-v57/analysis/roll-up, POST /finance-v57/analysis/slice, POST /finance-v57/analysis/dice, GET /finance-v57/analysis/history
//! - Insights: POST /finance-v57/forecast, POST /finance-v57/anomaly/detect, GET /finance-v57/insights, POST /finance-v57/model/train, GET /finance-v57/models, GET /finance-v57/trend

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::services::FinanceService;
use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

// ==================== 业务错误标记 ====================
//
// 引擎层签名统一返回 `Result<_, sqlx::Error>`（与本文件既有 handler 一致），而
// `sqlx::Error::Protocol` 会被 `TopemsError::from` 映射成 500。业务性拒绝
// （非法入参 / 能力未实现 / 数据不足）必须能在 handler 层区分出来，因此统一带
// marker 前缀，并由 `map_reports_err` 分流成 400 / 501。

const REPORTS_INVALID_INPUT_MARKER: &str = "REPORTS_V57_INVALID_INPUT";
const REPORTS_NOT_IMPLEMENTED_MARKER: &str = "REPORTS_V57_NOT_IMPLEMENTED";
const REPORTS_INSUFFICIENT_DATA_MARKER: &str = "REPORTS_V57_INSUFFICIENT_DATA";

fn reports_invalid_input(msg: impl Into<String>) -> sqlx::Error {
    sqlx::Error::Protocol(format!("{REPORTS_INVALID_INPUT_MARKER}: {}", msg.into()))
}

fn reports_not_implemented(msg: impl Into<String>) -> sqlx::Error {
    sqlx::Error::Protocol(format!("{REPORTS_NOT_IMPLEMENTED_MARKER}: {}", msg.into()))
}

fn reports_insufficient_data(msg: impl Into<String>) -> sqlx::Error {
    sqlx::Error::Protocol(format!(
        "{REPORTS_INSUFFICIENT_DATA_MARKER}: {}",
        msg.into()
    ))
}

/// 把引擎层的 marker 错误分流成 400 / 501，其余沿用通用映射。
fn map_reports_err<T>(e: sqlx::Error) -> ApiResponse<T> {
    if let sqlx::Error::Protocol(ref msg) = e {
        if let Some(rest) = msg.strip_prefix(&format!("{REPORTS_NOT_IMPLEMENTED_MARKER}: ")) {
            return ApiResponse::not_implemented(rest);
        }
        if let Some(rest) = msg.strip_prefix(&format!("{REPORTS_INVALID_INPUT_MARKER}: ")) {
            return ApiResponse::bad_request(rest);
        }
        if let Some(rest) = msg.strip_prefix(&format!("{REPORTS_INSUFFICIENT_DATA_MARKER}: ")) {
            return ApiResponse::bad_request(rest);
        }
    }
    if let sqlx::Error::Decode(ref msg) = e {
        let text = msg.to_string();
        if let Some(rest) = text.strip_prefix(&format!("{REPORTS_INVALID_INPUT_MARKER}: ")) {
            return ApiResponse::bad_request(rest);
        }
    }
    crate::shared::err_resp(e)
}

/// 校验枚举型入参；空串视为「未提供」，由调用方决定默认值。
fn validate_enum_arg(
    field: &str,
    raw: Option<&str>,
    allowed: &[&'static str],
) -> Result<Option<String>, sqlx::Error> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if allowed.contains(&raw) {
        return Ok(Some(raw.to_string()));
    }
    Err(reports_invalid_input(format!(
        "非法 {field}: {raw}，可选值: {}",
        allowed.join("/")
    )))
}

/// 统一保留 4 位小数，避免浮点尾差进 JSON / 落库。
fn round4(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value * 10000.0).round() / 10000.0
}

/// JSON 值与字符串期望值的宽松比较：字符串精确比，数字/布尔按文本比。
///
/// 上一版 `apply_dice` 用 `val.as_str().unwrap_or("")`：过滤条件给数字时 `as_str`
/// 恒为 `None` → 拿 `""` 去比 → 永远不命中，dice 返回空结果。
fn value_matches(value: &serde_json::Value, expect: &str) -> bool {
    match value {
        serde_json::Value::String(s) => s == expect,
        serde_json::Value::Number(n) => n.to_string() == expect,
        serde_json::Value::Bool(b) => b.to_string() == expect,
        serde_json::Value::Null | serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
            false
        }
    }
}

/// 把过滤条件里的值规整成字符串，供 `value_matches` 使用。
fn filter_value_to_str(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

// ==================== 枚举类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReportType {
    BalanceSheet,
    IncomeStatement,
    CashFlow,
    AR,
    AP,
    Tax,
}

impl ReportType {
    pub const DB_VALUES: [&str; 6] = [
        "balance_sheet",
        "income_statement",
        "cash_flow",
        "ar",
        "ap",
        "tax",
    ];

    fn as_str(&self) -> &'static str {
        match self {
            ReportType::BalanceSheet => "balance_sheet",
            ReportType::IncomeStatement => "income_statement",
            ReportType::CashFlow => "cash_flow",
            ReportType::AR => "ar",
            ReportType::AP => "ap",
            ReportType::Tax => "tax",
        }
    }

    /// 严格解析：未知值返回 `None`，不再静默回退 `Tax`。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "balance_sheet" => Some(ReportType::BalanceSheet),
            "income_statement" => Some(ReportType::IncomeStatement),
            "cash_flow" => Some(ReportType::CashFlow),
            "ar" => Some(ReportType::AR),
            "ap" => Some(ReportType::AP),
            "tax" => Some(ReportType::Tax),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReportLayout {
    JSON,
    CSV,
    PDF,
    Excel,
}

impl ReportLayout {
    pub const DB_VALUES: [&str; 4] = ["json", "csv", "pdf", "excel"];

    fn as_str(&self) -> &'static str {
        match self {
            ReportLayout::JSON => "json",
            ReportLayout::CSV => "csv",
            ReportLayout::PDF => "pdf",
            ReportLayout::Excel => "excel",
        }
    }

    /// 严格解析：未知值返回 `None`，不再静默回退 `JSON`。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "json" => Some(ReportLayout::JSON),
            "csv" => Some(ReportLayout::CSV),
            "pdf" => Some(ReportLayout::PDF),
            "excel" => Some(ReportLayout::Excel),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReportSchedule {
    Daily,
    Weekly,
    Monthly,
    Quarterly,
    Yearly,
}

impl ReportSchedule {
    pub const DB_VALUES: [&str; 5] = ["daily", "weekly", "monthly", "quarterly", "yearly"];

    fn as_str(&self) -> &'static str {
        match self {
            ReportSchedule::Daily => "daily",
            ReportSchedule::Weekly => "weekly",
            ReportSchedule::Monthly => "monthly",
            ReportSchedule::Quarterly => "quarterly",
            ReportSchedule::Yearly => "yearly",
        }
    }

    /// 严格解析：未知值返回 `None`，不再静默回退 `Yearly`。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "daily" => Some(ReportSchedule::Daily),
            "weekly" => Some(ReportSchedule::Weekly),
            "monthly" => Some(ReportSchedule::Monthly),
            "quarterly" => Some(ReportSchedule::Quarterly),
            "yearly" => Some(ReportSchedule::Yearly),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    Pending,
    Generating,
    Completed,
    Failed,
}

impl ReportStatus {
    pub const DB_VALUES: [&str; 4] = ["pending", "generating", "completed", "failed"];
    pub const DEFAULT: Self = Self::Pending;
    pub const ALL: [Self; 4] = [
        ReportStatus::Pending,
        ReportStatus::Generating,
        ReportStatus::Completed,
        ReportStatus::Failed,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            ReportStatus::Pending => "pending",
            ReportStatus::Generating => "generating",
            ReportStatus::Completed => "completed",
            ReportStatus::Failed => "failed",
        }
    }

    /// 严格解析：未知值返回 None，不再静默回退 pending。
    fn from_db_str(s: &str) -> Option<Self> {
        match s.trim() {
            "pending" => Some(ReportStatus::Pending),
            "generating" => Some(ReportStatus::Generating),
            "completed" => Some(ReportStatus::Completed),
            "failed" => Some(ReportStatus::Failed),
            _ => None,
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        Self::from_db_str(s)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisDimensionName {
    Time,
    Department,
    Project,
    CostCenter,
    Region,
    Product,
}

impl AnalysisDimensionName {
    pub const DB_VALUES: [&str; 6] = [
        "time",
        "department",
        "project",
        "cost_center",
        "region",
        "product",
    ];

    /// 有真实账务列可支撑的维度。其余维度在 `finance.core_finance_ledger` /
    /// `core_finance_accounts` 中没有任何列（无 department / project / cost_center /
    /// region / product），按它们做 OLAP 只能编造数据，因此显式拒绝。
    /// `account_type` 是 `core_finance_accounts.account_type` 的直接映射，同样可真实取数。
    pub const LEDGER_SUPPORTED: [&str; 2] = ["time", "account_type"];

    fn as_str(&self) -> &'static str {
        match self {
            AnalysisDimensionName::Time => "time",
            AnalysisDimensionName::Department => "department",
            AnalysisDimensionName::Project => "project",
            AnalysisDimensionName::CostCenter => "cost_center",
            AnalysisDimensionName::Region => "region",
            AnalysisDimensionName::Product => "product",
        }
    }

    /// 严格解析：未知值返回 `None`，不再静默回退 `Product`。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "time" => Some(AnalysisDimensionName::Time),
            "department" => Some(AnalysisDimensionName::Department),
            "project" => Some(AnalysisDimensionName::Project),
            "cost_center" => Some(AnalysisDimensionName::CostCenter),
            "region" => Some(AnalysisDimensionName::Region),
            "product" => Some(AnalysisDimensionName::Product),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ForecastModelType {
    LinearRegression,
    ExponentialSmoothing,
    ARIMA,
    Prophet,
}

impl ForecastModelType {
    pub const DB_VALUES: [&str; 4] = [
        "linear_regression",
        "exponential_smoothing",
        "arima",
        "prophet",
    ];

    /// 本仓未引入 ARIMA / Prophet 依赖，这两个模型无法真正拟合；
    /// `train_model` / `generate_forecast` 对它们显式返回 501，而不是给一个编造的 accuracy。
    fn is_implemented(&self) -> bool {
        matches!(
            self,
            ForecastModelType::LinearRegression | ForecastModelType::ExponentialSmoothing
        )
    }

    fn as_str(&self) -> &'static str {
        match self {
            ForecastModelType::LinearRegression => "linear_regression",
            ForecastModelType::ExponentialSmoothing => "exponential_smoothing",
            ForecastModelType::ARIMA => "arima",
            ForecastModelType::Prophet => "prophet",
        }
    }

    /// 严格解析：未知值返回 `None`，不再静默回退 `Prophet`。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "linear_regression" => Some(ForecastModelType::LinearRegression),
            "exponential_smoothing" => Some(ForecastModelType::ExponentialSmoothing),
            "arima" => Some(ForecastModelType::ARIMA),
            "prophet" => Some(ForecastModelType::Prophet),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InsightType {
    Trend,
    Anomaly,
    Forecast,
    Recommendation,
}

impl InsightType {
    pub const DB_VALUES: [&str; 4] = ["trend", "anomaly", "forecast", "recommendation"];

    fn as_str(&self) -> &'static str {
        match self {
            InsightType::Trend => "trend",
            InsightType::Anomaly => "anomaly",
            InsightType::Forecast => "forecast",
            InsightType::Recommendation => "recommendation",
        }
    }

    /// 严格解析：未知值返回 `None`，不再静默回退 `Recommendation`。
    fn from_str(s: &str) -> Option<Self> {
        match s.trim() {
            "trend" => Some(InsightType::Trend),
            "anomaly" => Some(InsightType::Anomaly),
            "forecast" => Some(InsightType::Forecast),
            "recommendation" => Some(InsightType::Recommendation),
            _ => None,
        }
    }
}

// ==================== 数据模型 ====================

// --- 自动化报表生成 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ReportTemplate {
    pub id: Uuid,
    pub name: String,
    pub report_type: String,
    pub layout: String,
    pub parameters: Option<serde_json::Value>,
    pub schedule: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct GeneratedReport {
    pub id: Uuid,
    pub template_id: Option<Uuid>,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub data: Option<serde_json::Value>,
    pub generated_at: DateTime<Utc>,
    pub status: String,
    pub format: String,
}

// --- 多维分析 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AnalysisDimension {
    pub id: Uuid,
    pub name: String,
    pub hierarchy: Option<Vec<String>>,
    pub filters: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AnalysisResult {
    pub id: Uuid,
    pub dimensions: Vec<String>,
    pub measures: Vec<String>,
    pub data: Option<serde_json::Value>,
    pub aggregations: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

// --- 预测洞察 ---

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ForecastModel {
    pub id: Uuid,
    pub model_type: String,
    pub target_metric: String,
    pub features: Option<Vec<String>>,
    pub accuracy: Option<f64>,
    pub trained_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Insight {
    pub id: Uuid,
    pub insight_type: String,
    pub description: String,
    pub confidence: Option<f64>,
    pub data: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

// ==================== 数据库初始化 ====================

// ==================== 1. 自动化报表生成 ====================

pub struct AutomatedReportEngine;

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTemplateRequest {
    pub name: String,
    pub report_type: Option<String>,
    pub layout: Option<String>,
    pub parameters: Option<serde_json::Value>,
    pub schedule: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateReportRequest {
    pub template_id: Option<Uuid>,
    pub report_type: Option<String>,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub format: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ScheduleReportRequest {
    pub template_id: Uuid,
    pub schedule: String,
}

impl AutomatedReportEngine {
    /// 有真实账务数据源、可诚实编制的报表类型。
    fn is_supported_report_type(report_type: &str) -> bool {
        matches!(report_type, "balance_sheet" | "income_statement")
    }

    /// 账务期间口径：`finance.core_finance_ledger.period` 为 `YYYY-MM` 文本，取期间结束月。
    fn report_period(period_end: DateTime<Utc>) -> String {
        period_end.format("%Y-%m").to_string()
    }

    pub async fn create_template(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: CreateTemplateRequest,
    ) -> Result<ReportTemplate, sqlx::Error> {
        let id = Uuid::new_v4();
        // 模板名是调度与人工识别的唯一线索，空白名会存成一条无法选中的模板。
        let name = req.name.trim().to_string();
        if name.is_empty() {
            return Err(reports_invalid_input("模板名称不能为空"));
        }
        // 此前 report_type / layout / schedule 均 `unwrap_or(默认值)` 后直接落库：
        // 传 `report_type: "income_statemnt"`（拼错）会被静默存成 balance_sheet，
        // 之后按模板生成报表时拿到的是另一张表。三个枚举字段都改为严格校验。
        let report_type = validate_enum_arg(
            "report_type",
            req.report_type.as_deref(),
            &ReportType::DB_VALUES,
        )?
        .unwrap_or_else(|| ReportType::BalanceSheet.as_str().to_string());
        let layout = validate_enum_arg("layout", req.layout.as_deref(), &ReportLayout::DB_VALUES)?
            .unwrap_or_else(|| ReportLayout::JSON.as_str().to_string());
        let schedule = validate_enum_arg(
            "schedule",
            req.schedule.as_deref(),
            &ReportSchedule::DB_VALUES,
        )?;

        let mut scope = db.scope_with(txn).await?;
        let template = sqlx::query_as::<_, ReportTemplate>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_report_templates
                (id, tenant_id, name, report_type, layout, parameters, schedule)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, name, report_type, layout, parameters, schedule, created_at, updated_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&name)
        .bind(&report_type)
        .bind(&layout)
        .bind(&req.parameters)
        .bind(&schedule)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(template)
    }

    pub async fn get_templates(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<ReportTemplate>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let templates = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, name, report_type, layout, parameters, schedule, created_at, updated_at FROM finance.finance_v57_report_templates WHERE deleted_at IS NULL ORDER BY created_at DESC LIMIT 200"),
        )
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(templates)
    }

    pub async fn generate_report(
        service: &FinanceService,
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: GenerateReportRequest,
    ) -> Result<GeneratedReport, TopemsError> {
        let id = Uuid::new_v4();
        // 落库的 `format` 决定后续下载/导出按哪种序列化处理，非法值直接拒绝，
        // 不再静默当成 json（曾出现 `format: "xlsx"` 入库后下载端按 json 解析）。
        let format = validate_enum_arg("format", req.format.as_deref(), &ReportLayout::DB_VALUES)?
            .unwrap_or_else(|| ReportLayout::JSON.as_str().to_string());
        let now = Utc::now();

        let data = Self::build_report_data(
            service,
            tenant_id,
            &req.report_type,
            req.period_start,
            req.period_end,
            txn,
        )
        .await?;

        let mut scope = db.scope_with(txn).await?;
        let report = sqlx::query_as::<_, GeneratedReport>(
            only_own_schema_query!("finance", r#"INSERT INTO finance.finance_v57_generated_reports
                (id, tenant_id, template_id, period_start, period_end, data, generated_at, status, format)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, template_id, period_start, period_end, data, generated_at, status, format"#),
        )
        .bind(id)
        .bind(tenant_id)
        .bind(req.template_id)
        .bind(req.period_start)
        .bind(req.period_end)
        .bind(&data)
        .bind(now)
        .bind(ReportStatus::Completed.as_str())
        .bind(&format)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(report)
    }

    pub async fn list_reports(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        status: Option<String>,
    ) -> Result<Vec<GeneratedReport>, sqlx::Error> {
        let query = "SELECT id, template_id, period_start, period_end, data, generated_at, status, format FROM finance.finance_v57_generated_reports WHERE deleted_at IS NULL AND ($1::text IS NULL OR status = $1) ORDER BY generated_at DESC LIMIT 500";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let reports = sqlx::query_as::<_, GeneratedReport>(query)
            .bind(status.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(reports)
    }

    pub async fn get_report(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        report_id: Uuid,
    ) -> Result<GeneratedReport, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let report = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, template_id, period_start, period_end, data, generated_at, status, format FROM finance.finance_v57_generated_reports WHERE deleted_at IS NULL AND id = $1"),
        )
        .bind(report_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(report)
    }

    pub async fn download_report(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Option<Uuid>,
        report_id: Uuid,
    ) -> Result<GeneratedReport, sqlx::Error> {
        Self::get_report(db, txn, tenant_id, report_id).await
    }

    pub async fn delete_report(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        report_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        // 两处修正：
        // 1) 原 SQL 不看影响行数 → 删除不存在/已删除/他人租户的 id 也返回「删除成功」；
        // 2) 原 SQL 缺 `deleted_at IS NULL` → 重复删除会把删除时间戳改写成当前时间。
        let affected = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.finance_v57_generated_reports SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(report_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await?
        .rows_affected();
        if affected == 0 {
            // 走 `RowNotFound` 让上层映射成 404，与 get_report 缺失行为一致。
            return Err(sqlx::Error::RowNotFound);
        }
        scope.commit().await?;
        Ok(())
    }

    pub async fn schedule_report(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: ScheduleReportRequest,
    ) -> Result<ReportTemplate, sqlx::Error> {
        // 调度周期驱动后续定时生成，非法值（如 `"weeklyy"`）会让调度器永远不触发，
        // 却仍返回「调度设置成功」。
        let schedule =
            validate_enum_arg("schedule", Some(&req.schedule), &ReportSchedule::DB_VALUES)?
                .ok_or_else(|| reports_invalid_input("调度周期不能为空"))?;

        let mut scope = db.scope_with(txn).await?;
        let template = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"UPDATE finance.finance_v57_report_templates
            SET schedule = $1, updated_at = CURRENT_TIMESTAMP
            WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL
            RETURNING id, name, report_type, layout, parameters, schedule, created_at, updated_at"#
        ))
        .bind(&schedule)
        .bind(req.template_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(template)
    }

    async fn build_report_data(
        service: &FinanceService,
        tenant_id: Uuid,
        report_type: &Option<String>,
        period_start: DateTime<Utc>,
        period_end: DateTime<Utc>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<serde_json::Value, TopemsError> {
        // 报表内容必须来自真实账务聚合（`finance.core_finance_accounts` LEFT JOIN
        // `finance.core_finance_ledger`，按租户 + 期间过滤）。此前这里返回 `"data": []`
        // 并把 `status='completed'` 写库，等于「生成成功但内容为空」的假报表。
        let rt = report_type.as_deref().unwrap_or("balance_sheet");
        let period = Self::report_period(period_end);
        let statement = match rt {
            "balance_sheet" => {
                serde_json::to_value(service.get_balance_sheet(tenant_id, &period, txn).await?)
                    .map_err(|e| {
                        TopemsError::internal("finance.reports_v57.balance_sheet.serialize", e)
                    })?
            }
            "income_statement" => serde_json::to_value(
                service
                    .get_income_statement(tenant_id, &period, txn)
                    .await?,
            )
            .map_err(|e| {
                TopemsError::internal("finance.reports_v57.income_statement.serialize", e)
            })?,
            other => {
                return Err(TopemsError::ValidationFailed(format!(
                    "报表类型 {other} 尚未接入真实账务聚合，未生成报表"
                )))
            }
        };
        Ok(serde_json::json!({
            "report_type": rt,
            "period": period,
            "period_start": period_start,
            "period_end": period_end,
            "generated_at": Utc::now(),
            "data": statement,
        }))
    }
}

// ==================== 2. 多维分析 ====================

pub struct MultiDimensionalAnalyzer;

/// 多维分析可用的度量。全部是 `finance.core_finance_ledger` 的真实列。
const PIVOT_MEASURES: [&str; 4] = ["debit", "credit", "net", "balance"];

/// 账务按「期间 × 科目类别」聚合后的一个桶。
///
/// `finance.core_finance_ledger` 只有 `period` / `account_code` / `account_name` /
/// `debit` / `credit` / `balance` 这些列，没有 department / project / cost_center /
/// region / product 任何维度列，因此这里只暴露能真实落地的维度与度量。
#[derive(Debug, Clone)]
pub(crate) struct LedgerBucket {
    pub period: String,
    pub account_type: String,
    pub debit: f64,
    pub credit: f64,
    pub balance: f64,
    pub net: f64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AnalyzeRequest {
    pub dimensions: Vec<String>,
    pub measures: Vec<String>,
    pub filters: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PivotRequest {
    pub result_id: Option<Uuid>,
    pub row_dimension: String,
    pub col_dimension: String,
    pub measure: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DrillDownRequest {
    pub result_id: Uuid,
    pub dimension: String,
    pub value: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RollUpRequest {
    pub result_id: Uuid,
    pub dimension: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SliceRequest {
    pub result_id: Uuid,
    pub dimension: String,
    pub value: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DiceRequest {
    pub result_id: Uuid,
    pub filters: serde_json::Value,
}

impl MultiDimensionalAnalyzer {
    pub async fn analyze(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: AnalyzeRequest,
    ) -> Result<AnalysisResult, sqlx::Error> {
        let id = Uuid::new_v4();
        let _now = Utc::now();

        let dimensions = Self::validate_dimensions(&req.dimensions)?;
        let measures = Self::validate_measures(&req.measures)?;
        let (period_from, period_to, row_filters) = Self::split_period_filter(req.filters.as_ref());
        let buckets = Self::load_ledger_buckets(
            db,
            txn,
            tenant_id,
            period_from.as_deref(),
            period_to.as_deref(),
        )
        .await?;
        let projected = Self::project_buckets(&buckets, &dimensions, &measures);
        let data = match row_filters {
            Some(filters) => Self::apply_dice(&projected, &filters),
            None => projected,
        };
        let aggregations = Self::compute_aggregations(&data, &measures);

        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as::<_, AnalysisResult>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_analysis_results
                (id, tenant_id, dimensions, measures, data, aggregations)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, dimensions, measures, data, aggregations, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&dimensions)
        .bind(&measures)
        .bind(&data)
        .bind(&aggregations)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn pivot(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: PivotRequest,
    ) -> Result<AnalysisResult, sqlx::Error> {
        let dimensions =
            Self::validate_dimensions(&[req.row_dimension.clone(), req.col_dimension.clone()])?;
        if dimensions.len() < 2 {
            return Err(reports_invalid_input(
                "Pivot 需要两个不同的维度（row_dimension / col_dimension）",
            ));
        }
        let measures = Self::validate_measures(&[req.measure.clone()])?;
        let buckets = Self::load_ledger_buckets(db, txn, tenant_id, None, None).await?;
        let data = Self::project_buckets(&buckets, &dimensions, &measures);
        let aggregations = Self::compute_aggregations(&data, &measures);

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as::<_, AnalysisResult>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_analysis_results
                (id, tenant_id, dimensions, measures, data, aggregations)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, dimensions, measures, data, aggregations, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&dimensions)
        .bind(&measures)
        .bind(&data)
        .bind(&aggregations)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn drill_down(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: DrillDownRequest,
    ) -> Result<AnalysisResult, sqlx::Error> {
        let parent = Self::get_result(db, txn, tenant_id, req.result_id).await?;
        Self::ensure_dimension_in_result(&parent.dimensions, &req.dimension)?;
        let new_data = Self::apply_drill_down(
            parent.data.as_ref().unwrap_or(&serde_json::Value::Null),
            &req.dimension,
            &req.value,
        );
        let aggregations = Self::compute_aggregations(&new_data, &parent.measures);

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as::<_, AnalysisResult>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_analysis_results
                (id, tenant_id, dimensions, measures, data, aggregations)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, dimensions, measures, data, aggregations, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&parent.dimensions)
        .bind(&parent.measures)
        .bind(&new_data)
        .bind(&aggregations)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn roll_up(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: RollUpRequest,
    ) -> Result<AnalysisResult, sqlx::Error> {
        let parent = Self::get_result(db, txn, tenant_id, req.result_id).await?;
        Self::ensure_dimension_in_result(&parent.dimensions, &req.dimension)?;
        let new_data = Self::apply_roll_up(
            parent.data.as_ref().unwrap_or(&serde_json::Value::Null),
            &req.dimension,
        );
        let aggregations = Self::compute_aggregations(&new_data, &parent.measures);

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as::<_, AnalysisResult>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_analysis_results
                (id, tenant_id, dimensions, measures, data, aggregations)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, dimensions, measures, data, aggregations, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&parent.dimensions)
        .bind(&parent.measures)
        .bind(&new_data)
        .bind(&aggregations)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn slice(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: SliceRequest,
    ) -> Result<AnalysisResult, sqlx::Error> {
        let parent = Self::get_result(db, txn, tenant_id, req.result_id).await?;
        Self::ensure_dimension_in_result(&parent.dimensions, &req.dimension)?;
        let new_data = Self::apply_slice(
            parent.data.as_ref().unwrap_or(&serde_json::Value::Null),
            &req.dimension,
            &req.value,
        );
        let aggregations = Self::compute_aggregations(&new_data, &parent.measures);

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as::<_, AnalysisResult>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_analysis_results
                (id, tenant_id, dimensions, measures, data, aggregations)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, dimensions, measures, data, aggregations, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&parent.dimensions)
        .bind(&parent.measures)
        .bind(&new_data)
        .bind(&aggregations)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn dice(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: DiceRequest,
    ) -> Result<AnalysisResult, sqlx::Error> {
        let parent = Self::get_result(db, txn, tenant_id, req.result_id).await?;
        Self::validate_dice_filters(&req.filters, &parent.dimensions)?;
        let new_data = Self::apply_dice(
            parent.data.as_ref().unwrap_or(&serde_json::Value::Null),
            &req.filters,
        );
        let aggregations = Self::compute_aggregations(&new_data, &parent.measures);

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as::<_, AnalysisResult>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_analysis_results
                (id, tenant_id, dimensions, measures, data, aggregations)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, dimensions, measures, data, aggregations, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(&parent.dimensions)
        .bind(&parent.measures)
        .bind(&new_data)
        .bind(&aggregations)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    pub async fn get_analysis_history(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<AnalysisResult>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let results = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, dimensions, measures, data, aggregations, created_at FROM finance.finance_v57_analysis_results WHERE deleted_at IS NULL ORDER BY created_at DESC LIMIT 200"),
        )
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(results)
    }

    pub async fn save_analysis(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        result: &AnalysisResult,
    ) -> Result<(), sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        sqlx::query(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_analysis_results
                (id, tenant_id, dimensions, measures, data, aggregations)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (id) DO NOTHING"#
        ))
        .bind(result.id)
        .bind(tenant_id)
        .bind(&result.dimensions)
        .bind(&result.measures)
        .bind(&result.data)
        .bind(&result.aggregations)
        .execute(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(())
    }

    async fn get_result(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        result_id: Uuid,
    ) -> Result<AnalysisResult, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let result = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, dimensions, measures, data, aggregations, created_at FROM finance.finance_v57_analysis_results WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(result_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result)
    }

    /// 下钻 / 上卷 / 切片 / 切块这类「在已有结果集上再操作」的接口，必须把请求里的维度
    /// 绑在结果集自身的维度上。原来这些接口完全不校验：传一个账务表里没有的维度（比如
    /// department），`apply_*` 只会按这个 key 去过滤行、过滤不到就返回空，看上去像
    /// 「这个维度没有数据」，等于用一个不存在的维度编出了一张空报表。
    fn ensure_dimension_in_result(
        result_dimensions: &[String],
        dimension: &str,
    ) -> Result<(), sqlx::Error> {
        let name = dimension.trim();
        if name.is_empty() {
            return Err(reports_invalid_input("维度不能为空字符串"));
        }
        if result_dimensions.iter().any(|d| d == name) {
            return Ok(());
        }
        Err(reports_not_implemented(format!(
            "维度 {name} 不在该分析结果集的维度 {:?} 中，无法在其上继续钻取/上卷/切片；\
             账务表（finance.core_finance_ledger）只支持 {} 这两个真实维度",
            result_dimensions,
            AnalysisDimensionName::LEDGER_SUPPORTED.join("/")
        )))
    }

    /// 切块（dice）的过滤条件同样必须落在结果集维度上，否则就是在过滤一个不存在的列。
    fn validate_dice_filters(
        filters: &serde_json::Value,
        result_dimensions: &[String],
    ) -> Result<(), sqlx::Error> {
        let object = filters
            .as_object()
            .ok_or_else(|| reports_invalid_input("filters 必须是 {维度: 取值} 形式的对象"))?;
        for key in object.keys() {
            Self::ensure_dimension_in_result(result_dimensions, key)?;
        }
        Ok(())
    }

    /// 校验并规范化维度：只接受有真实账务列支撑的维度。
    fn validate_dimensions(dimensions: &[String]) -> Result<Vec<String>, sqlx::Error> {
        let mut normalized: Vec<String> = Vec::new();
        for raw in dimensions {
            let name = raw.trim();
            if name.is_empty() {
                return Err(reports_invalid_input("分析维度不能为空字符串"));
            }
            if !AnalysisDimensionName::LEDGER_SUPPORTED.contains(&name) {
                return Err(reports_not_implemented(format!(
                    "维度 {name} 在账务表（finance.core_finance_ledger / core_finance_accounts）中\
                     没有对应的列，无法按该维度做真实聚合；当前可用维度: {}",
                    AnalysisDimensionName::LEDGER_SUPPORTED.join("/")
                )));
            }
            if normalized.iter().any(|d| d == name) {
                return Err(reports_invalid_input(format!("分析维度重复: {name}")));
            }
            normalized.push(name.to_string());
        }
        if normalized.len() > AnalysisDimensionName::LEDGER_SUPPORTED.len() {
            return Err(reports_invalid_input(format!(
                "分析维度过多（{} 个），最多 {} 个",
                normalized.len(),
                AnalysisDimensionName::LEDGER_SUPPORTED.len()
            )));
        }
        Ok(normalized)
    }

    /// 校验并规范化度量：只接受账务表的真实列聚合。
    fn validate_measures(measures: &[String]) -> Result<Vec<String>, sqlx::Error> {
        if measures.is_empty() {
            return Err(reports_invalid_input("至少需要一个度量（measures）"));
        }
        let mut normalized: Vec<String> = Vec::new();
        for raw in measures {
            let name = raw.trim();
            if !PIVOT_MEASURES.contains(&name) {
                return Err(reports_invalid_input(format!(
                    "非法度量: {name}，可选值: {}",
                    PIVOT_MEASURES.join("/")
                )));
            }
            if normalized.iter().any(|m| m == name) {
                return Err(reports_invalid_input(format!("度量重复: {name}")));
            }
            normalized.push(name.to_string());
        }
        Ok(normalized)
    }

    /// 从 `filters` 里取出期间区间，其余键留给行级过滤。
    fn split_period_filter(
        filters: Option<&serde_json::Value>,
    ) -> (Option<String>, Option<String>, Option<serde_json::Value>) {
        let Some(obj) = filters.and_then(|f| f.as_object()) else {
            return (None, None, None);
        };
        let take = |key: &str| -> Option<String> {
            obj.get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        };
        let period_from = take("period_from");
        let period_to = take("period_to");
        let mut rest = obj.clone();
        rest.remove("period_from");
        rest.remove("period_to");
        let row_filters = if rest.is_empty() {
            None
        } else {
            Some(serde_json::Value::Object(rest))
        };
        (period_from, period_to, row_filters)
    }

    /// 账务真实聚合：按「期间 × 科目类别」取借贷与余额合计。
    pub(crate) async fn load_ledger_buckets(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        period_from: Option<&str>,
        period_to: Option<&str>,
    ) -> Result<Vec<LedgerBucket>, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let rows: Vec<(String, String, f64, f64, f64, f64)> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT l.period, COALESCE(a.account_type::text, 'unknown') AS account_type, COALESCE(SUM(l.debit), 0)::float8 AS debit, COALESCE(SUM(l.credit), 0)::float8 AS credit, COALESCE(SUM(l.balance), 0)::float8 AS balance, COALESCE(SUM(l.debit - l.credit), 0)::float8 AS net FROM finance.core_finance_ledger l LEFT JOIN finance.core_finance_accounts a ON a.id = l.account_id AND a.tenant_id = l.tenant_id WHERE l.tenant_id = $1::uuid AND ($2::text IS NULL OR l.period >= $2::text) AND ($3::text IS NULL OR l.period <= $3::text) GROUP BY l.period, a.account_type ORDER BY l.period, a.account_type"),
        )
        .bind(tenant_id)
        .bind(period_from)
        .bind(period_to)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(rows
            .into_iter()
            .map(
                |(period, account_type, debit, credit, balance, net)| LedgerBucket {
                    period,
                    account_type,
                    debit,
                    credit,
                    balance,
                    net,
                },
            )
            .collect())
    }

    /// 把桶按维度投影成 OLAP 行。
    ///
    /// 此前这里完全忽略数据源，恒生成 3 行 `{"{dim}_{i}": (i+1)*1000}` 的假数据并写进
    /// `finance_v57_analysis_results`，`analyze` / `pivot` 返回的「分析结果」是编造的。
    fn project_buckets(
        buckets: &[LedgerBucket],
        dimensions: &[String],
        measures: &[String],
    ) -> serde_json::Value {
        let measure_of = |bucket: &LedgerBucket, measure: &str| -> f64 {
            match measure {
                "debit" => bucket.debit,
                "credit" => bucket.credit,
                "balance" => bucket.balance,
                _ => bucket.net,
            }
        };

        // key 用维度成员值的有序向量，保持输出顺序稳定（期间升序、类型字典序）。
        let mut grouped: BTreeMap<Vec<String>, BTreeMap<String, f64>> = BTreeMap::new();
        for bucket in buckets {
            let key: Vec<String> = dimensions
                .iter()
                .map(|dim| match dim.as_str() {
                    "time" => bucket.period.clone(),
                    _ => bucket.account_type.clone(),
                })
                .collect();
            let entry = grouped.entry(key).or_default();
            for measure in measures {
                *entry.entry(measure.clone()).or_insert(0.0) += measure_of(bucket, measure);
            }
        }

        let rows: Vec<serde_json::Value> = grouped
            .into_iter()
            .map(|(key, sums)| {
                let mut row = serde_json::Map::new();
                for (dim, member) in dimensions.iter().zip(key.iter()) {
                    row.insert(dim.clone(), serde_json::json!(member));
                }
                for measure in measures {
                    let value = sums.get(measure).copied().unwrap_or(0.0);
                    row.insert(measure.clone(), serde_json::json!(round4(value)));
                }
                serde_json::Value::Object(row)
            })
            .collect();

        serde_json::json!({ "rows": rows })
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn compute_aggregations(data: &serde_json::Value, measures: &[String]) -> serde_json::Value {
        let rows = data
            .get("rows")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        let mut agg = serde_json::Map::new();

        for measure in measures {
            let mut sum = 0.0_f64;
            let mut count = 0i64;
            let mut min = f64::MAX;
            let mut max = f64::MIN;

            for row in &rows {
                if let Some(v) = row.get(measure).and_then(|v| v.as_f64()) {
                    sum += v;
                    count += 1;
                    min = min.min(v);
                    max = max.max(v);
                }
            }

            let avg = if count > 0 { sum / count as f64 } else { 0.0 };
            agg.insert(
                measure.clone(),
                serde_json::json!({
                    "sum": sum,
                    "count": count,
                    "avg": avg,
                    "min": if count > 0 { min } else { 0.0 },
                    "max": if count > 0 { max } else { 0.0 },
                }),
            );
        }

        serde_json::Value::Object(agg)
    }

    fn apply_drill_down(
        data: &serde_json::Value,
        dimension: &str,
        value: &str,
    ) -> serde_json::Value {
        let rows = data
            .get("rows")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        // 原实现用 `s.contains(value)`：下钻到 `east` 会同时命中 `northeast`、`southeast`，
        // 与 `apply_slice` 的精确匹配语义不一致。下钻是「锁定某个维度成员」，必须精确比。
        let filtered: Vec<serde_json::Value> = rows
            .into_iter()
            .filter(|r| {
                r.get(dimension)
                    .map(|v| value_matches(v, value))
                    .unwrap_or(false)
            })
            .collect();
        serde_json::json!({ "rows": filtered })
    }

    /// 上卷：合并掉 `dimension` 这一层，对其余维度重新聚合各度量。
    ///
    /// 原实现按 `row["id"]` 分组，但行里从来没有 `id` 字段（`project_buckets` 只产出
    /// 维度 + 度量）→ 所有行的 key 都落到 `"all"`，上卷实际把整张表塌成一行并原样
    /// 返回第一行。另外它只对 `count` 字段 +1，各度量根本没有聚合。
    fn apply_roll_up(data: &serde_json::Value, dimension: &str) -> serde_json::Value {
        let rows = data
            .get("rows")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        let Some(first) = rows.first().and_then(|r| r.as_object()) else {
            return serde_json::json!({ "rows": [] });
        };
        // 数值键视为度量，其余视为维度；被上卷的维度从分组键里去掉。
        let measure_keys: Vec<String> = first
            .iter()
            .filter(|(_, v)| v.is_number())
            .map(|(k, _)| k.clone())
            .collect();
        let dim_keys: Vec<String> = first
            .iter()
            .filter(|(k, v)| !v.is_number() && k.as_str() != dimension)
            .map(|(k, _)| k.clone())
            .collect();

        let mut grouped: BTreeMap<Vec<String>, (Vec<(String, String)>, BTreeMap<String, f64>)> =
            BTreeMap::new();
        for row in &rows {
            let Some(obj) = row.as_object() else {
                continue;
            };
            let key: Vec<String> = dim_keys
                .iter()
                .map(|k| match obj.get(k) {
                    Some(serde_json::Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                })
                .collect();
            let entry = grouped.entry(key.clone()).or_insert_with(|| {
                (
                    dim_keys.iter().cloned().zip(key.iter().cloned()).collect(),
                    BTreeMap::new(),
                )
            });
            for measure in &measure_keys {
                if let Some(v) = obj.get(measure).and_then(|v| v.as_f64()) {
                    *entry.1.entry(measure.clone()).or_insert(0.0) += v;
                }
            }
        }

        let result_rows: Vec<serde_json::Value> = grouped
            .into_values()
            .map(|(pairs, sums)| {
                let mut row = serde_json::Map::new();
                for (k, v) in pairs {
                    row.insert(k, serde_json::json!(v));
                }
                for (k, v) in sums {
                    row.insert(k, serde_json::json!(round4(v)));
                }
                serde_json::Value::Object(row)
            })
            .collect();
        serde_json::json!({ "rows": result_rows })
    }

    fn apply_slice(data: &serde_json::Value, dimension: &str, value: &str) -> serde_json::Value {
        let rows = data
            .get("rows")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        let filtered: Vec<serde_json::Value> = rows
            .into_iter()
            .filter(|r| {
                r.get(dimension)
                    .map(|v| value_matches(v, value))
                    .unwrap_or(false)
            })
            .collect();
        serde_json::json!({ "rows": filtered })
    }

    fn apply_dice(data: &serde_json::Value, filters: &serde_json::Value) -> serde_json::Value {
        let rows = data
            .get("rows")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        let filter_map = filters.as_object().cloned().unwrap_or_default();

        let filtered: Vec<serde_json::Value> = rows
            .into_iter()
            .filter(|row| {
                filter_map.iter().all(|(key, val)| {
                    let Some(expect) = filter_value_to_str(val) else {
                        // 过滤值类型不支持（null / 数组 / 对象）→ 该条件不可能成立，
                        // 原实现会退化成与空串比较，同样是空结果但原因不同。
                        return false;
                    };
                    row.get(key)
                        .map(|v| value_matches(v, &expect))
                        .unwrap_or(false)
                })
            })
            .collect();
        serde_json::json!({ "rows": filtered })
    }
}

// ==================== 3. 预测洞察 ====================

pub struct PredictiveInsightEngine;

/// 拟合与异常检测所需的最少数据点（月）。少于这个数任何统计量都不可信。
const MIN_SERIES_POINTS: usize = 3;
/// 取历史序列的默认深度（月）。
const DEFAULT_HISTORY_MONTHS: i64 = 24;
/// 预测期数上限，避免一次请求生成百万行。
const MAX_FORECAST_PERIODS: usize = 120;

/// 某个指标在账务里的真实按月序列。
#[derive(Debug, Clone)]
pub(crate) struct MetricSeries {
    pub metric: String,
    /// 该 metric 实际匹配到的科目编码（去重、升序）。为空表示账务里没有匹配科目。
    pub account_codes: Vec<String>,
    /// (期间 YYYY-MM, 金额) 按期间升序。
    pub points: Vec<(String, f64)>,
}

impl MetricSeries {
    fn values(&self) -> Vec<f64> {
        self.points.iter().map(|(_, v)| *v).collect()
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateForecastRequest {
    pub target_metric: String,
    pub model_type: Option<String>,
    pub periods: Option<i32>,
    pub features: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DetectAnomaliesRequest {
    pub metric: String,
    pub threshold: Option<f64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TrainModelRequest {
    pub target_metric: String,
    pub model_type: Option<String>,
    pub features: Option<Vec<String>>,
}

impl PredictiveInsightEngine {
    /// 解析模型类型入参（空串/缺省取默认值）。
    fn parse_model_type(raw: Option<&str>) -> Result<ForecastModelType, sqlx::Error> {
        match raw.map(str::trim).filter(|s| !s.is_empty()) {
            Some(value) => ForecastModelType::from_str(value).ok_or_else(|| {
                reports_invalid_input(format!(
                    "非法 model_type: {value}，可选值: {}",
                    ForecastModelType::DB_VALUES.join("/")
                ))
            }),
            None => Ok(ForecastModelType::LinearRegression),
        }
    }

    /// 把 `metric` 规整成账务筛选条件。
    ///
    /// 支持三种写法，全部是显式匹配，不做业务口径猜测：
    /// - 科目类别：`asset` / `liability` / `equity` / `income` / `expense` / `cost`
    /// - 科目编码（等值或前缀）：`6001`
    /// - 科目名称（等值或包含）：`主营业务收入`
    fn normalize_metric(metric: &str) -> Result<String, sqlx::Error> {
        let value = metric.trim();
        if value.is_empty() {
            return Err(reports_invalid_input("metric 不能为空"));
        }
        if value.chars().count() > 64 {
            return Err(reports_invalid_input("metric 过长（最多 64 字符）"));
        }
        if value.contains('%') {
            return Err(reports_invalid_input(
                "metric 不支持 LIKE 通配符（%），请直接使用科目类别、科目编码或科目名称",
            ));
        }
        Ok(value.to_string())
    }

    /// 读取真实按月序列：`finance.core_finance_ledger` 按 `period` 聚合。
    ///
    /// 贷方为正的科目类别（liability / equity / income）按 `credit - debit` 计，
    /// 其余（asset / cost / expense）按 `debit - credit` 计，与
    /// `FinanceService::get_balance_items` 的借贷方向口径一致。
    async fn load_metric_series(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        metric: &str,
        months: i64,
    ) -> Result<MetricSeries, sqlx::Error> {
        let metric = Self::normalize_metric(metric)?;
        let limit = months.clamp(1, 120);
        let mut scope = db.scope_with(txn).await?;
        let rows: Vec<(String, f64, Vec<String>)> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT l.period, COALESCE(SUM(CASE WHEN a.account_type::text IN ('liability', 'equity', 'income') THEN l.credit - l.debit ELSE l.debit - l.credit END), 0)::float8 AS amount, COALESCE(array_agg(DISTINCT a.code) FILTER (WHERE a.code IS NOT NULL), '{}') AS account_codes FROM finance.core_finance_ledger l LEFT JOIN finance.core_finance_accounts a ON a.id = l.account_id AND a.tenant_id = l.tenant_id WHERE l.tenant_id = $1::uuid AND (a.account_type::text = $2::text OR a.code = $2::text OR a.code LIKE $2::text || '%' OR a.name = $2::text OR a.name LIKE '%' || $2::text || '%') GROUP BY l.period ORDER BY l.period DESC LIMIT $3"),
        )
        .bind(tenant_id)
        .bind(&metric)
        .bind(limit)
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;

        let mut account_codes: Vec<String> = Vec::new();
        let mut points: Vec<(String, f64)> = rows
            .into_iter()
            .map(|(period, amount, codes)| {
                for code in codes {
                    if !account_codes.contains(&code) {
                        account_codes.push(code);
                    }
                }
                (period, amount)
            })
            .collect();
        account_codes.sort();
        // SQL 取的是最近 N 期（倒序），这里翻回升序作为时间序列。
        points.reverse();
        Ok(MetricSeries {
            metric,
            account_codes,
            points,
        })
    }

    /// 序列可用性门槛：没有匹配科目 → 400；期间数不足 → 400。
    fn require_series(series: &MetricSeries) -> Result<(), sqlx::Error> {
        if series.account_codes.is_empty() {
            return Err(reports_invalid_input(format!(
                "指标 {} 在账务中未匹配到任何科目（可用写法：科目类别 income/expense/asset/liability/equity/cost、科目编码、科目名称）",
                series.metric
            )));
        }
        if series.points.len() < MIN_SERIES_POINTS {
            return Err(reports_insufficient_data(format!(
                "指标 {} 只有 {} 个期间的账务数据，至少需要 {} 个期间才够做统计推断",
                series.metric,
                series.points.len(),
                MIN_SERIES_POINTS
            )));
        }
        Ok(())
    }

    /// 最小二乘直线拟合：返回 (斜率, 截距, R², 残差标准差)。
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn fit_linear(values: &[f64]) -> (f64, f64, f64, f64) {
        let n = values.len() as f64;
        let sum_x: f64 = (0..values.len()).map(|i| i as f64).sum();
        let sum_y: f64 = values.iter().sum();
        let sum_xy: f64 = values.iter().enumerate().map(|(i, y)| i as f64 * y).sum();
        let sum_xx: f64 = (0..values.len()).map(|i| (i as f64) * (i as f64)).sum();
        let denom = n * sum_xx - sum_x * sum_x;
        let slope = if denom.abs() < f64::EPSILON {
            0.0
        } else {
            (n * sum_xy - sum_x * sum_y) / denom
        };
        let intercept = (sum_y - slope * sum_x) / n;
        let mean_y = sum_y / n;

        let mut ss_res = 0.0;
        let mut ss_tot = 0.0;
        for (i, y) in values.iter().enumerate() {
            let fitted = intercept + slope * i as f64;
            ss_res += (y - fitted).powi(2);
            ss_tot += (y - mean_y).powi(2);
        }
        let r2 = if ss_tot.abs() < f64::EPSILON {
            if ss_res.abs() < f64::EPSILON {
                1.0
            } else {
                0.0
            }
        } else {
            1.0 - ss_res / ss_tot
        };
        let dof = values.len().saturating_sub(2).max(1) as f64;
        (slope, intercept, r2, (ss_res / dof).sqrt())
    }

    /// 简单指数平滑（水平模型）：返回 (最后水平, R², 残差标准差)。
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn fit_exponential_smoothing(values: &[f64], alpha: f64) -> (f64, f64, f64) {
        let alpha = alpha.clamp(0.01, 0.99);
        let mut level = values[0];
        let mut ss_res = 0.0;
        let mut sum = 0.0;
        for y in values {
            // 单步预测值就是事前水平，残差 = 实际 - 事前水平。
            ss_res += (y - level).powi(2);
            sum += y;
            level = alpha * y + (1.0 - alpha) * level;
        }
        let mean = sum / values.len() as f64;
        let ss_tot: f64 = values.iter().map(|y| (y - mean).powi(2)).sum();
        let r2 = if ss_tot.abs() < f64::EPSILON {
            1.0
        } else {
            1.0 - ss_res / ss_tot
        };
        let dof = values.len().saturating_sub(1).max(1) as f64;
        (level, r2, (ss_res / dof).sqrt())
    }

    /// `YYYY-MM` 加 `offset` 个月，用于给预测点打期间标签。
    fn next_period_label(last: &str, offset: usize) -> String {
        let mut parts = last.split('-');
        let year: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1970);
        let month: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
        let step = i32::try_from(offset).unwrap_or(i32::MAX / 2);
        let total = year * 12 + (month - 1) + step;
        format!("{:04}-{:02}", total / 12, total % 12 + 1)
    }

    /// 按模型生成未来 `periods` 期预测：返回 (预测点, R², 残差标准差)。
    ///
    /// 原实现 `base = 100000.0` / `growth = 0.05` 硬编码指数增长，与 `target_metric`
    /// 和任何账务数据都无关，产出的「预测」是纯编造并写进 `finance_v57_insights`。
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn compute_forecast(
        series: &MetricSeries,
        model: &ForecastModelType,
        periods: usize,
    ) -> Result<(Vec<serde_json::Value>, f64, f64), sqlx::Error> {
        let values = series.values();
        let n = values.len();
        let (slope, level_or_intercept, r2, residual_std) = match model {
            ForecastModelType::LinearRegression => Self::fit_linear(&values),
            ForecastModelType::ExponentialSmoothing => {
                let (level, r2, std) = Self::fit_exponential_smoothing(&values, 0.3);
                (0.0, level, r2, std)
            }
            other => {
                return Err(reports_not_implemented(format!(
                    "模型 {} 需要 ARIMA / Prophet 依赖，本仓未引入，无法预测",
                    other.as_str()
                )))
            }
        };

        let last_label = series
            .points
            .last()
            .map(|(period, _)| period.clone())
            .unwrap_or_else(|| "1970-01".to_string());
        let spread = 1.96 * residual_std;
        let mut forecast = Vec::with_capacity(periods);
        for step in 0..periods {
            let value = if matches!(model, ForecastModelType::ExponentialSmoothing) {
                level_or_intercept
            } else {
                level_or_intercept + slope * (n + step) as f64
            };
            forecast.push(serde_json::json!({
                "period_offset": step + 1,
                "period": Self::next_period_label(&last_label, step + 1),
                "value": round4(value),
                "lower_bound": round4(value - spread),
                "upper_bound": round4(value + spread),
            }));
        }
        Ok((forecast, r2, residual_std))
    }

    /// 基于真实序列的 z-score 异常检测。
    ///
    /// 原实现 `data_points` 硬编码 `[100,120,115,130,110,500,125,140,118,135]`，
    /// 与 `metric` 无关：「异常」永远是那个 500。
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn detect_outliers(series: &MetricSeries, threshold: f64) -> serde_json::Value {
        let values = series.values();
        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;
        let variance = values.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
        let std_dev = variance.sqrt();

        let mut outliers = Vec::new();
        for (period, value) in &series.points {
            let z_score = if std_dev > 0.0 {
                (value - mean) / std_dev
            } else {
                0.0
            };
            if z_score.abs() > threshold {
                outliers.push(serde_json::json!({
                    "period": period,
                    "value": round4(*value),
                    "z_score": round4(z_score),
                }));
            }
        }

        serde_json::json!({
            "metric": series.metric,
            "account_codes": series.account_codes,
            "data_points": values.iter().map(|v| round4(*v)).collect::<Vec<_>>(),
            "mean": round4(mean),
            "std_dev": round4(std_dev),
            "threshold": threshold,
            "outliers": outliers,
        })
    }

    /// 基于真实序列的前后半期均值对比。
    ///
    /// 原实现硬编码 `[100,105,103,110,108,115,112,120,118,125]`，恒返回 `upward`。
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn analyze_trend(series: &MetricSeries) -> serde_json::Value {
        let values = series.values();
        let n = values.len();
        let split = n / 2;
        let first_half = values[..split].iter().sum::<f64>() / split.max(1) as f64;
        let second_half = values[split..].iter().sum::<f64>() / (n - split).max(1) as f64;
        let change_pct = if first_half.abs() > f64::EPSILON {
            (second_half - first_half) / first_half * 100.0
        } else {
            0.0
        };
        let direction = if change_pct > 2.0 {
            "upward"
        } else if change_pct < -2.0 {
            "downward"
        } else {
            "stable"
        };

        serde_json::json!({
            "metric": series.metric,
            "account_codes": series.account_codes,
            "direction": direction,
            "change_pct": round4(change_pct),
            "first_half_avg": round4(first_half),
            "second_half_avg": round4(second_half),
            "data_points": values.iter().map(|v| round4(*v)).collect::<Vec<_>>(),
        })
    }

    pub async fn generate_forecast(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: GenerateForecastRequest,
    ) -> Result<Insight, sqlx::Error> {
        let model = Self::parse_model_type(req.model_type.as_deref())?;
        if !model.is_implemented() {
            return Err(reports_not_implemented(format!(
                "模型 {} 需要 ARIMA / Prophet 依赖，本仓未引入；当前可用: linear_regression/exponential_smoothing",
                model.as_str()
            )));
        }
        let periods = match req.periods {
            Some(raw) => {
                if raw <= 0 {
                    return Err(reports_invalid_input("periods 必须为正整数"));
                }
                usize::try_from(raw).unwrap_or(MAX_FORECAST_PERIODS)
            }
            None => 12,
        };
        if periods > MAX_FORECAST_PERIODS {
            return Err(reports_invalid_input(format!(
                "periods 过大（{periods}），最多 {MAX_FORECAST_PERIODS} 期"
            )));
        }

        let series = Self::load_metric_series(
            db,
            txn,
            tenant_id,
            &req.target_metric,
            DEFAULT_HISTORY_MONTHS,
        )
        .await?;
        Self::require_series(&series)?;
        let (forecast, r2, residual_std) = Self::compute_forecast(&series, &model, periods)?;
        // 置信度用拟合 R²，而不是原实现的固定 0.85。
        let confidence = round4(r2.clamp(0.0, 1.0));
        let description = format!(
            "{} 未来 {} 期预测（{}，拟合 R²={}）",
            series.metric,
            periods,
            model.as_str(),
            round4(r2)
        );
        let data = serde_json::json!({
            "metric": series.metric,
            "model_type": model.as_str(),
            "account_codes": series.account_codes,
            "history": series
                .points
                .iter()
                .map(|(period, value)| serde_json::json!({"period": period, "value": round4(*value)}))
                .collect::<Vec<_>>(),
            "periods": periods,
            "r2": round4(r2),
            "residual_std": round4(residual_std),
            "forecast": forecast,
        });

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let insight = sqlx::query_as::<_, Insight>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_insights
                (id, tenant_id, insight_type, description, confidence, data)
            VALUES ($1, $2, 'forecast', $3, $4, $5)
            RETURNING id, insight_type, description, confidence, data, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(description)
        .bind(Some(confidence))
        .bind(&data)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(insight)
    }

    pub async fn detect_anomalies(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: DetectAnomaliesRequest,
    ) -> Result<Insight, sqlx::Error> {
        let threshold = match req.threshold {
            Some(value) if value.is_finite() && value > 0.0 && value <= 10.0 => value,
            Some(value) => {
                return Err(reports_invalid_input(format!(
                    "threshold 需在 (0, 10] 区间内，当前 {value}"
                )))
            }
            None => 2.0,
        };

        let series =
            Self::load_metric_series(db, txn, tenant_id, &req.metric, DEFAULT_HISTORY_MONTHS)
                .await?;
        Self::require_series(&series)?;
        let anomaly_data = Self::detect_outliers(&series, threshold);
        let outlier_count = anomaly_data
            .get("outliers")
            .and_then(|v| v.as_array())
            .map(Vec::len)
            .unwrap_or(0);
        let description = format!(
            "{} 异常检测（z-score 阈值 {}，{} 个期间中命中 {} 个）",
            series.metric,
            threshold,
            series.points.len(),
            outlier_count
        );

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let insight = sqlx::query_as::<_, Insight>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_insights
                (id, tenant_id, insight_type, description, confidence, data)
            VALUES ($1, $2, 'anomaly', $3, $4, $5)
            RETURNING id, insight_type, description, confidence, data, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(description)
        // 原实现固定写 0.90。z-score 无法推出一个「置信度」，如实置空，
        // 由 data 里的 mean / std_dev / data_points 供调用方自行判断。
        .bind(None::<f64>)
        .bind(&anomaly_data)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(insight)
    }

    pub async fn get_insights(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
        insight_type: Option<String>,
    ) -> Result<Vec<Insight>, sqlx::Error> {
        let query = "SELECT id, insight_type, description, confidence, data, created_at FROM finance.finance_v57_insights WHERE deleted_at IS NULL AND ($1::text IS NULL OR insight_type = $1) ORDER BY created_at DESC LIMIT 200";

        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let insights = sqlx::query_as::<_, Insight>(query)
            .bind(insight_type.as_deref())
            .fetch_all(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(insights)
    }

    pub async fn train_model(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        req: TrainModelRequest,
    ) -> Result<ForecastModel, sqlx::Error> {
        let model = Self::parse_model_type(req.model_type.as_deref())?;
        if !model.is_implemented() {
            return Err(reports_not_implemented(format!(
                "模型 {} 需要 ARIMA / Prophet 依赖，本仓未引入，无法训练；当前可用: linear_regression/exponential_smoothing",
                model.as_str()
            )));
        }

        // 原实现 `estimate_accuracy` 按模型名返回硬编码常数（0.82/0.88/0.91/0.93），
        // 根本不读数据。这里改用真实序列拟合，accuracy 取拟合 R²（截到 [0,1]）。
        let series = Self::load_metric_series(
            db,
            txn,
            tenant_id,
            &req.target_metric,
            DEFAULT_HISTORY_MONTHS,
        )
        .await?;
        Self::require_series(&series)?;
        let values = series.values();
        let r2 = match model {
            ForecastModelType::LinearRegression => Self::fit_linear(&values).2,
            _ => Self::fit_exponential_smoothing(&values, 0.3).1,
        };
        let accuracy = round4(r2.clamp(0.0, 1.0));

        let id = Uuid::new_v4();
        let now = Utc::now();
        let mut scope = db.scope_with(txn).await?;
        let model_row = sqlx::query_as::<_, ForecastModel>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_forecast_models
                (id, tenant_id, model_type, target_metric, features, accuracy, trained_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, model_type, target_metric, features, accuracy, trained_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(model.as_str())
        .bind(&series.metric)
        .bind(&req.features)
        .bind(Some(accuracy))
        .bind(now)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(model_row)
    }

    pub async fn list_models(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        _tenant_id: Option<Uuid>,
    ) -> Result<Vec<ForecastModel>, sqlx::Error> {
        // 系统通道例外（冻结文档 §2.1）：超管跨租户只读汇总
        let mut scope = db.scope_with(txn).await?;
        let models = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, model_type, target_metric, features, accuracy, trained_at FROM finance.finance_v57_forecast_models WHERE deleted_at IS NULL ORDER BY trained_at DESC NULLS LAST LIMIT 200"),
        )
        .fetch_all(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(models)
    }

    pub async fn get_model_accuracy(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        model_id: Uuid,
    ) -> Result<ForecastModel, sqlx::Error> {
        let mut scope = db.scope_with(txn).await?;
        let model = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, model_type, target_metric, features, accuracy, trained_at FROM finance.finance_v57_forecast_models WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"),
        )
        .bind(model_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(model)
    }

    pub async fn get_trend_analysis(
        db: &Db,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        metric: Option<String>,
    ) -> Result<Insight, sqlx::Error> {
        // 原实现缺省 `"revenue"`，但账务里并没有叫 revenue 的科目/类型，
        // 之前靠硬编码数据「总能出结果」把这个问题掩盖了。这里缺省改为 `income`（损益类合计）。
        let target = metric
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("income")
            .to_string();

        let series =
            Self::load_metric_series(db, txn, tenant_id, &target, DEFAULT_HISTORY_MONTHS).await?;
        Self::require_series(&series)?;
        let trend_data = Self::analyze_trend(&series);
        let direction = trend_data
            .get("direction")
            .and_then(|v| v.as_str())
            .unwrap_or("stable")
            .to_string();
        let change_pct = trend_data
            .get("change_pct")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let description = format!(
            "{} 趋势分析：{}（后半期较前半期 {:+.2}%），基于 {} 个期间",
            series.metric,
            direction,
            change_pct,
            series.points.len()
        );

        let id = Uuid::new_v4();
        let mut scope = db.scope_with(txn).await?;
        let insight = sqlx::query_as::<_, Insight>(only_own_schema_query!(
            "finance",
            r#"INSERT INTO finance.finance_v57_insights
                (id, tenant_id, insight_type, description, confidence, data)
            VALUES ($1, $2, 'trend', $3, $4, $5)
            RETURNING id, insight_type, description, confidence, data, created_at"#
        ))
        .bind(id)
        .bind(tenant_id)
        .bind(description)
        // 原实现固定写 0.80，同样是编造值。
        .bind(None::<f64>)
        .bind(&trend_data)
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(insight)
    }
}

// ==================== API Handlers ====================

// --- Report Templates ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ReportListQueryParams {
    pub status: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = CreateTemplateRequest,
    path = "/api/finance/finance-v57/report/template",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/report/template"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn create_template_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateTemplateRequest>,
) -> ApiResponse<ReportTemplate> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutomatedReportEngine::create_template(&db, txn, tenant_id, req).await {
        Ok(template) => ApiResponse::success(template, "模板创建成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/finance-v57/report/templates",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v57/report/templates"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn get_templates_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<ReportTemplate>> {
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
    match AutomatedReportEngine::get_templates(&db, txn, tenant_id).await {
        Ok(templates) => ApiResponse::success(templates, "查询成功"),
        Err(e) => map_reports_err(e),
    }
}

// --- Report Generation ---

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = GenerateReportRequest,
    path = "/api/finance/finance-v57/report/generate",
    tag = "Auto-Backfill",
    responses(
        (status = 200, description = "报表已按真实账务聚合生成"),
        (status = 400, description = "账务期间无效（period_start 晚于 period_end）"),
        (status = 500, description = "服务内部错误"),
        (status = 501, description = "该报表类型尚未接入真实账务聚合（仅 balance_sheet / income_statement）"),
    ),
)]
pub async fn generate_report_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<GenerateReportRequest>,
) -> ApiResponse<GeneratedReport> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 期间反向（start > end）会让 `report_period(period_end)` 生成一个调用方
    // 并不期望的月份，直接拒绝，而不是静默按 end 所在月聚合。
    if req.period_start > req.period_end {
        return crate::shared::err_resp(TopemsError::ValidationFailed(
            "账务期间无效：period_start 晚于 period_end".to_string(),
        ));
    }
    let report_type = req
        .report_type
        .clone()
        .unwrap_or_else(|| "balance_sheet".to_string());
    // 只有这两类报表有真实账务数据源（`FinanceService::get_balance_sheet` /
    // `get_income_statement`）。现金流量表等增强报表库内没有按活动分类的账务数据，
    // 诚实返回 501，而不是生成一份空报表。
    if !AutomatedReportEngine::is_supported_report_type(&report_type) {
        return ApiResponse::not_implemented(
            "该报表类型尚未接入真实账务聚合（当前支持 balance_sheet / income_statement），未生成报表",
        );
    }
    let db = state.db.clone();
    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutomatedReportEngine::generate_report(&service, &db, txn, tenant_id, req).await {
        Ok(report) => ApiResponse::success(report, "报表生成成功"),
        // `generate_report` 走 `TopemsError`（`build_report_data` 的 ValidationFailed
        // 需要映射成 400），不是 sqlx::Error，因此这里不使用 marker mapper。
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/finance-v57/reports",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v57/reports"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn list_reports_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ReportListQueryParams>,
) -> ApiResponse<Vec<GeneratedReport>> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    if let Some(raw) = params.status.as_deref().filter(|s| !s.trim().is_empty()) {
        if ReportStatus::from_str(raw).is_none() {
            let allowed = ReportStatus::ALL
                .iter()
                .map(ReportStatus::as_str)
                .collect::<Vec<_>>()
                .join("/");
            return ApiResponse::bad_request(&format!(
                "非法报表状态: {}，可选值: {}",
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
    match AutomatedReportEngine::list_reports(&db, txn, tenant_id, params.status).await {
        Ok(reports) => ApiResponse::success(reports, "查询成功"),
        Err(e) => map_reports_err(e),
    }
}

async fn get_report_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<GeneratedReport> {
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
    match AutomatedReportEngine::get_report(&db, txn, tenant_id, id).await {
        Ok(report) => ApiResponse::success(report, "查询成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/finance-v57/report/{id}/download",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/finance/finance-v57/report/{id}/download"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn download_report_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<GeneratedReport> {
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
    match AutomatedReportEngine::download_report(&db, txn, tenant_id, id).await {
        Ok(report) => ApiResponse::success(report, "下载成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:report:delete"])),
    path = "/api/finance/finance-v57/report/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "delete /api/finance/finance-v57/report/{id}"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn delete_report_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutomatedReportEngine::delete_report(&db, txn, tenant_id, id).await {
        Ok(_) => ApiResponse::success((), "删除成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = ScheduleReportRequest,
    path = "/api/finance/finance-v57/report/schedule",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/report/schedule"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn schedule_report_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ScheduleReportRequest>,
) -> ApiResponse<ReportTemplate> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match AutomatedReportEngine::schedule_report(&db, txn, tenant_id, req).await {
        Ok(template) => ApiResponse::success(template, "调度设置成功"),
        Err(e) => map_reports_err(e),
    }
}

// --- Analysis ---

#[derive(Debug, Deserialize)]
pub struct AnalysisHistoryQueryParams {
    pub dimension: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = AnalyzeRequest,
    path = "/api/finance/finance-v57/analysis",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/analysis"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn analyze_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AnalyzeRequest>,
) -> ApiResponse<AnalysisResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match MultiDimensionalAnalyzer::analyze(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "分析完成"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = PivotRequest,
    path = "/api/finance/finance-v57/analysis/pivot",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/analysis/pivot"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn pivot_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<PivotRequest>,
) -> ApiResponse<AnalysisResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match MultiDimensionalAnalyzer::pivot(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "Pivot 完成"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = DrillDownRequest,
    path = "/api/finance/finance-v57/analysis/drill-down",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/analysis/drill-down"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn drill_down_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<DrillDownRequest>,
) -> ApiResponse<AnalysisResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match MultiDimensionalAnalyzer::drill_down(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "Drill-down 完成"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = RollUpRequest,
    path = "/api/finance/finance-v57/analysis/roll-up",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/analysis/roll-up"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn roll_up_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RollUpRequest>,
) -> ApiResponse<AnalysisResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match MultiDimensionalAnalyzer::roll_up(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "Roll-up 完成"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = SliceRequest,
    path = "/api/finance/finance-v57/analysis/slice",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/analysis/slice"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn slice_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<SliceRequest>,
) -> ApiResponse<AnalysisResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match MultiDimensionalAnalyzer::slice(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "Slice 完成"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = DiceRequest,
    path = "/api/finance/finance-v57/analysis/dice",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/analysis/dice"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn dice_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<DiceRequest>,
) -> ApiResponse<AnalysisResult> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match MultiDimensionalAnalyzer::dice(&db, txn, tenant_id, req).await {
        Ok(result) => ApiResponse::success(result, "Dice 完成"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/finance-v57/analysis/history",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v57/analysis/history"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn get_analysis_history_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<AnalysisResult>> {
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
    match MultiDimensionalAnalyzer::get_analysis_history(&db, txn, tenant_id).await {
        Ok(results) => ApiResponse::success(results, "查询成功"),
        Err(e) => map_reports_err(e),
    }
}

// --- Insights ---

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct InsightsQueryParams {
    pub insight_type: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct TrendQueryParams {
    pub metric: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = GenerateForecastRequest,
    path = "/api/finance/finance-v57/forecast",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/forecast"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn generate_forecast_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<GenerateForecastRequest>,
) -> ApiResponse<Insight> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match PredictiveInsightEngine::generate_forecast(&db, txn, tenant_id, req).await {
        Ok(insight) => ApiResponse::success(insight, "预测生成成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = DetectAnomaliesRequest,
    path = "/api/finance/finance-v57/anomaly/detect",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/anomaly/detect"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
async fn detect_anomalies_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<DetectAnomaliesRequest>,
) -> ApiResponse<Insight> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match PredictiveInsightEngine::detect_anomalies(&db, txn, tenant_id, req).await {
        Ok(insight) => ApiResponse::success(insight, "异常检测完成"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/finance-v57/insights",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v57/insights"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn get_insights_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<InsightsQueryParams>,
) -> ApiResponse<Vec<Insight>> {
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
    match PredictiveInsightEngine::get_insights(&db, txn, tenant_id, params.insight_type).await {
        Ok(insights) => ApiResponse::success(insights, "查询成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body = TrainModelRequest,
    path = "/api/finance/finance-v57/model/train",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/model/train"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn train_model_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<TrainModelRequest>,
) -> ApiResponse<ForecastModel> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match PredictiveInsightEngine::train_model(&db, txn, tenant_id, req).await {
        Ok(model) => ApiResponse::success(model, "模型训练成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/finance-v57/models",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v57/models"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn list_models_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vec<ForecastModel>> {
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
    match PredictiveInsightEngine::list_models(&db, txn, tenant_id).await {
        Ok(models) => ApiResponse::success(models, "查询成功"),
        Err(e) => map_reports_err(e),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/finance-v57/trend",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v57/trend"), (status = 500, description = "服务内部错误"), (status = 501, description = "未实现：V57 报表分析线待实现，暂以 501 返回")),
)]
pub async fn get_trend_handler(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<TrendQueryParams>,
) -> ApiResponse<Insight> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let db = state.db.clone();
    let tenant_id = get_tenant_id_from_claims(&claims);
    match PredictiveInsightEngine::get_trend_analysis(&db, txn, tenant_id, params.metric).await {
        Ok(insight) => ApiResponse::success(insight, "趋势分析完成"),
        Err(e) => map_reports_err(e),
    }
}

// ==================== 路由注册 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        // --- Report Generation ---
        .route(
            "/finance-v57/report/generate",
            axum::routing::post(generate_report_handler),
        )
        .route(
            "/finance-v57/reports",
            axum::routing::get(list_reports_handler),
        )
        .route(
            "/finance-v57/report/{id}",
            axum::routing::get(get_report_handler),
        )
        .route(
            "/finance-v57/report/{id}/download",
            axum::routing::get(download_report_handler),
        )
        .route(
            "/finance-v57/report/{id}",
            axum::routing::delete(delete_report_handler),
        )
        .route(
            "/finance-v57/report/template",
            axum::routing::post(create_template_handler),
        )
        .route(
            "/finance-v57/report/templates",
            axum::routing::get(get_templates_handler),
        )
        .route(
            "/finance-v57/report/schedule",
            axum::routing::post(schedule_report_handler),
        )
        // --- Multi-dimensional Analysis ---
        .route(
            "/finance-v57/analysis",
            axum::routing::post(analyze_handler),
        )
        .route(
            "/finance-v57/analysis/pivot",
            axum::routing::post(pivot_handler),
        )
        .route(
            "/finance-v57/analysis/drill-down",
            axum::routing::post(drill_down_handler),
        )
        .route(
            "/finance-v57/analysis/roll-up",
            axum::routing::post(roll_up_handler),
        )
        .route(
            "/finance-v57/analysis/slice",
            axum::routing::post(slice_handler),
        )
        .route(
            "/finance-v57/analysis/dice",
            axum::routing::post(dice_handler),
        )
        .route(
            "/finance-v57/analysis/history",
            axum::routing::get(get_analysis_history_handler),
        )
        // --- Predictive Insights ---
        .route(
            "/finance-v57/forecast",
            axum::routing::post(generate_forecast_handler),
        )
        .route(
            "/finance-v57/anomaly/detect",
            axum::routing::post(detect_anomalies_handler),
        )
        .route(
            "/finance-v57/insights",
            axum::routing::get(get_insights_handler),
        )
        .route(
            "/finance-v57/model/train",
            axum::routing::post(train_model_handler),
        )
        .route(
            "/finance-v57/models",
            axum::routing::get(list_models_handler),
        )
        .route("/finance-v57/trend", axum::routing::get(get_trend_handler))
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
    fn enum_report_type() {
        roundtrip(&ReportType::BalanceSheet);
        roundtrip(&ReportType::IncomeStatement);
        roundtrip(&ReportType::CashFlow);
        roundtrip(&ReportType::AR);
        roundtrip(&ReportType::AP);
        roundtrip(&ReportType::Tax);
    }

    #[test]
    fn enum_report_layout() {
        roundtrip(&ReportLayout::JSON);
        roundtrip(&ReportLayout::CSV);
        roundtrip(&ReportLayout::PDF);
        roundtrip(&ReportLayout::Excel);
    }

    #[test]
    fn enum_report_schedule() {
        roundtrip(&ReportSchedule::Daily);
        roundtrip(&ReportSchedule::Weekly);
        roundtrip(&ReportSchedule::Monthly);
        roundtrip(&ReportSchedule::Quarterly);
        roundtrip(&ReportSchedule::Yearly);
    }

    #[test]
    fn enum_report_status() {
        roundtrip(&ReportStatus::Pending);
        roundtrip(&ReportStatus::Generating);
        roundtrip(&ReportStatus::Completed);
        roundtrip(&ReportStatus::Failed);
    }

    #[test]
    fn enum_analysis_dimension_name() {
        roundtrip(&AnalysisDimensionName::Time);
        roundtrip(&AnalysisDimensionName::Department);
        roundtrip(&AnalysisDimensionName::Project);
        roundtrip(&AnalysisDimensionName::CostCenter);
        roundtrip(&AnalysisDimensionName::Region);
        roundtrip(&AnalysisDimensionName::Product);
    }

    #[test]
    fn enum_forecast_model_type() {
        roundtrip(&ForecastModelType::LinearRegression);
        roundtrip(&ForecastModelType::ExponentialSmoothing);
        roundtrip(&ForecastModelType::ARIMA);
        roundtrip(&ForecastModelType::Prophet);
    }

    #[test]
    fn enum_insight_type() {
        roundtrip(&InsightType::Trend);
        roundtrip(&InsightType::Anomaly);
        roundtrip(&InsightType::Forecast);
        roundtrip(&InsightType::Recommendation);
    }

    #[test]
    fn struct_report_template() {
        let v = ReportTemplate {
            id: Uuid::new_v4(),
            name: "月报模板".into(),
            report_type: "balance_sheet".into(),
            layout: "json".into(),
            parameters: Some(serde_json::json!({"level":"summary"})),
            schedule: Some("monthly".into()),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_generated_report() {
        let v = GeneratedReport {
            id: Uuid::new_v4(),
            template_id: Some(Uuid::new_v4()),
            period_start: Utc::now(),
            period_end: Utc::now(),
            data: Some(serde_json::json!({"total":100})),
            generated_at: Utc::now(),
            status: "completed".into(),
            format: "json".into(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_analysis_dimension() {
        let v = AnalysisDimension {
            id: Uuid::new_v4(),
            name: "time".into(),
            hierarchy: Some(vec!["year".into(), "quarter".into(), "month".into()]),
            filters: Some(serde_json::json!({"year":2024})),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_analysis_result() {
        let v = AnalysisResult {
            id: Uuid::new_v4(),
            dimensions: vec!["time".into(), "department".into()],
            measures: vec!["revenue".into(), "cost".into()],
            data: Some(serde_json::json!([{}])),
            aggregations: Some(serde_json::json!({"revenue":"sum"})),
            created_at: Utc::now(),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_forecast_model() {
        let v = ForecastModel {
            id: Uuid::new_v4(),
            model_type: "arima".into(),
            target_metric: "revenue".into(),
            features: Some(vec!["gdp".into(), "season".into()]),
            accuracy: Some(0.88),
            trained_at: Some(Utc::now()),
        };
        roundtrip(&v);
    }

    #[test]
    fn struct_insight() {
        let v = Insight {
            id: Uuid::new_v4(),
            insight_type: "trend".into(),
            description: "收入上升趋势".into(),
            confidence: Some(0.92),
            data: Some(serde_json::json!({"slope":1000})),
            created_at: Utc::now(),
        };
        roundtrip(&v);
    }

    // ===== enum as_str / from_str pure function tests =====

    #[test]
    fn report_type_as_str_all_variants() {
        assert_eq!(ReportType::BalanceSheet.as_str(), "balance_sheet");
        assert_eq!(ReportType::IncomeStatement.as_str(), "income_statement");
        assert_eq!(ReportType::CashFlow.as_str(), "cash_flow");
        assert_eq!(ReportType::AR.as_str(), "ar");
        assert_eq!(ReportType::AP.as_str(), "ap");
        assert_eq!(ReportType::Tax.as_str(), "tax");
    }

    #[test]
    fn report_type_from_str_all_variants() {
        assert_eq!(
            ReportType::from_str("balance_sheet"),
            Some(ReportType::BalanceSheet)
        );
        assert_eq!(
            ReportType::from_str("income_statement"),
            Some(ReportType::IncomeStatement)
        );
        assert_eq!(
            ReportType::from_str("cash_flow"),
            Some(ReportType::CashFlow)
        );
        assert_eq!(ReportType::from_str("ar"), Some(ReportType::AR));
        assert_eq!(ReportType::from_str("ap"), Some(ReportType::AP));
        assert_eq!(ReportType::from_str("tax"), Some(ReportType::Tax));
    }

    #[test]
    fn report_type_from_str_rejects_unknown() {
        assert_eq!(ReportType::from_str("unknown"), None);
        assert_eq!(ReportType::from_str(""), None);
        assert_eq!(ReportType::from_str("BalanceSheet"), None);
        // 早前实现把拼错的值静默回退成 Tax，会在生成报表时取到另一张表。
        assert_eq!(ReportType::from_str("balance_sheett"), None);
        assert_eq!(
            ReportType::from_str(" balance_sheet "),
            Some(ReportType::BalanceSheet)
        );
    }

    #[test]
    fn report_layout_as_str_all_variants() {
        assert_eq!(ReportLayout::JSON.as_str(), "json");
        assert_eq!(ReportLayout::CSV.as_str(), "csv");
        assert_eq!(ReportLayout::PDF.as_str(), "pdf");
        assert_eq!(ReportLayout::Excel.as_str(), "excel");
    }

    #[test]
    fn report_layout_from_str_all_variants() {
        assert_eq!(ReportLayout::from_str("json"), Some(ReportLayout::JSON));
        assert_eq!(ReportLayout::from_str("csv"), Some(ReportLayout::CSV));
        assert_eq!(ReportLayout::from_str("pdf"), Some(ReportLayout::PDF));
        assert_eq!(ReportLayout::from_str("excel"), Some(ReportLayout::Excel));
    }

    #[test]
    fn report_layout_from_str_rejects_unknown() {
        assert_eq!(ReportLayout::from_str("unknown"), None);
        assert_eq!(ReportLayout::from_str(""), None);
        assert_eq!(ReportLayout::from_str("xlsx"), None);
        assert_eq!(ReportLayout::from_str("PDF"), None);
    }

    #[test]
    fn report_schedule_as_str_all_variants() {
        assert_eq!(ReportSchedule::Daily.as_str(), "daily");
        assert_eq!(ReportSchedule::Weekly.as_str(), "weekly");
        assert_eq!(ReportSchedule::Monthly.as_str(), "monthly");
        assert_eq!(ReportSchedule::Quarterly.as_str(), "quarterly");
        assert_eq!(ReportSchedule::Yearly.as_str(), "yearly");
    }

    #[test]
    fn report_schedule_from_str_all_variants() {
        assert_eq!(
            ReportSchedule::from_str("daily"),
            Some(ReportSchedule::Daily)
        );
        assert_eq!(
            ReportSchedule::from_str("weekly"),
            Some(ReportSchedule::Weekly)
        );
        assert_eq!(
            ReportSchedule::from_str("monthly"),
            Some(ReportSchedule::Monthly)
        );
        assert_eq!(
            ReportSchedule::from_str("quarterly"),
            Some(ReportSchedule::Quarterly)
        );
        assert_eq!(
            ReportSchedule::from_str("yearly"),
            Some(ReportSchedule::Yearly)
        );
    }

    #[test]
    fn report_schedule_from_str_rejects_unknown() {
        assert_eq!(ReportSchedule::from_str("unknown"), None);
        assert_eq!(ReportSchedule::from_str(""), None);
        // 拼错的调度周期会落库成「永远不会触发」的模板。
        assert_eq!(ReportSchedule::from_str("weeklyy"), None);
    }

    #[test]
    fn report_status_as_str_all_variants() {
        assert_eq!(ReportStatus::Pending.as_str(), "pending");
        assert_eq!(ReportStatus::Generating.as_str(), "generating");
        assert_eq!(ReportStatus::Completed.as_str(), "completed");
        assert_eq!(ReportStatus::Failed.as_str(), "failed");
    }

    #[test]
    fn report_status_from_str_all_variants() {
        assert_eq!(
            ReportStatus::from_str("pending"),
            Some(ReportStatus::Pending)
        );
        assert_eq!(
            ReportStatus::from_str("generating"),
            Some(ReportStatus::Generating)
        );
        assert_eq!(
            ReportStatus::from_str("completed"),
            Some(ReportStatus::Completed)
        );
        assert_eq!(ReportStatus::from_str("failed"), Some(ReportStatus::Failed));
    }

    #[test]
    fn report_status_from_str_rejects_unknown() {
        assert_eq!(ReportStatus::from_str("unknown"), None);
        assert_eq!(ReportStatus::from_str(""), None);
        assert_eq!(ReportStatus::from_str("COMPLETED"), None);
    }

    #[test]
    fn analysis_dimension_name_as_str_all_variants() {
        assert_eq!(AnalysisDimensionName::Time.as_str(), "time");
        assert_eq!(AnalysisDimensionName::Department.as_str(), "department");
        assert_eq!(AnalysisDimensionName::Project.as_str(), "project");
        assert_eq!(AnalysisDimensionName::CostCenter.as_str(), "cost_center");
        assert_eq!(AnalysisDimensionName::Region.as_str(), "region");
        assert_eq!(AnalysisDimensionName::Product.as_str(), "product");
    }

    #[test]
    fn analysis_dimension_name_from_str_all_variants() {
        assert_eq!(
            AnalysisDimensionName::from_str("time"),
            Some(AnalysisDimensionName::Time)
        );
        assert_eq!(
            AnalysisDimensionName::from_str("department"),
            Some(AnalysisDimensionName::Department)
        );
        assert_eq!(
            AnalysisDimensionName::from_str("project"),
            Some(AnalysisDimensionName::Project)
        );
        assert_eq!(
            AnalysisDimensionName::from_str("cost_center"),
            Some(AnalysisDimensionName::CostCenter)
        );
        assert_eq!(
            AnalysisDimensionName::from_str("region"),
            Some(AnalysisDimensionName::Region)
        );
        assert_eq!(
            AnalysisDimensionName::from_str("product"),
            Some(AnalysisDimensionName::Product)
        );
    }

    #[test]
    fn analysis_dimension_name_from_str_rejects_unknown() {
        assert_eq!(AnalysisDimensionName::from_str("unknown"), None);
        assert_eq!(AnalysisDimensionName::from_str(""), None);
        assert_eq!(AnalysisDimensionName::from_str("costcenter"), None);
    }

    #[test]
    fn forecast_model_type_as_str_all_variants() {
        assert_eq!(
            ForecastModelType::LinearRegression.as_str(),
            "linear_regression"
        );
        assert_eq!(
            ForecastModelType::ExponentialSmoothing.as_str(),
            "exponential_smoothing"
        );
        assert_eq!(ForecastModelType::ARIMA.as_str(), "arima");
        assert_eq!(ForecastModelType::Prophet.as_str(), "prophet");
    }

    #[test]
    fn forecast_model_type_from_str_all_variants() {
        assert_eq!(
            ForecastModelType::from_str("linear_regression"),
            Some(ForecastModelType::LinearRegression)
        );
        assert_eq!(
            ForecastModelType::from_str("exponential_smoothing"),
            Some(ForecastModelType::ExponentialSmoothing)
        );
        assert_eq!(
            ForecastModelType::from_str("arima"),
            Some(ForecastModelType::ARIMA)
        );
        assert_eq!(
            ForecastModelType::from_str("prophet"),
            Some(ForecastModelType::Prophet)
        );
    }

    #[test]
    fn forecast_model_type_from_str_rejects_unknown() {
        assert_eq!(ForecastModelType::from_str("unknown"), None);
        assert_eq!(ForecastModelType::from_str(""), None);
        assert_eq!(
            ForecastModelType::from_str("prophet "),
            Some(ForecastModelType::Prophet)
        );
    }

    #[test]
    fn only_two_forecast_models_are_implemented() {
        // 本仓没有 ARIMA / Prophet 依赖，这两个模型必须显式 501，不能给假 accuracy。
        assert!(ForecastModelType::LinearRegression.is_implemented());
        assert!(ForecastModelType::ExponentialSmoothing.is_implemented());
        assert!(!ForecastModelType::ARIMA.is_implemented());
        assert!(!ForecastModelType::Prophet.is_implemented());
    }

    #[test]
    fn insight_type_as_str_all_variants() {
        assert_eq!(InsightType::Trend.as_str(), "trend");
        assert_eq!(InsightType::Anomaly.as_str(), "anomaly");
        assert_eq!(InsightType::Forecast.as_str(), "forecast");
        assert_eq!(InsightType::Recommendation.as_str(), "recommendation");
    }

    #[test]
    fn insight_type_from_str_all_variants() {
        assert_eq!(InsightType::from_str("trend"), Some(InsightType::Trend));
        assert_eq!(InsightType::from_str("anomaly"), Some(InsightType::Anomaly));
        assert_eq!(
            InsightType::from_str("forecast"),
            Some(InsightType::Forecast)
        );
        assert_eq!(
            InsightType::from_str("recommendation"),
            Some(InsightType::Recommendation)
        );
    }

    #[test]
    fn insight_type_from_str_rejects_unknown() {
        assert_eq!(InsightType::from_str("unknown"), None);
        assert_eq!(InsightType::from_str(""), None);
    }

    // ===== business logic pure function tests =====

    #[test]
    fn supported_report_types_are_only_real_sources() {
        // 只有这两类有真实账务聚合；其余类型必须在 handler 前置 501，不得生成空报表。
        assert!(AutomatedReportEngine::is_supported_report_type(
            "balance_sheet"
        ));
        assert!(AutomatedReportEngine::is_supported_report_type(
            "income_statement"
        ));
        assert!(!AutomatedReportEngine::is_supported_report_type(
            "cash_flow"
        ));
        assert!(!AutomatedReportEngine::is_supported_report_type(""));
    }

    #[test]
    fn report_period_uses_month_of_period_end() {
        let end = DateTime::parse_from_rfc3339("2026-06-30T23:59:59Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(AutomatedReportEngine::report_period(end), "2026-06");
        let end2 = DateTime::parse_from_rfc3339("2026-01-15T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(AutomatedReportEngine::report_period(end2), "2026-01");
    }

    fn bucket(period: &str, account_type: &str, debit: f64, credit: f64) -> LedgerBucket {
        LedgerBucket {
            period: period.to_string(),
            account_type: account_type.to_string(),
            debit,
            credit,
            balance: debit - credit,
            net: debit - credit,
        }
    }

    #[test]
    fn project_buckets_aggregates_real_ledger_by_time() {
        // 原 `build_pivot_data` 完全忽略数据源，恒返回 3 行 `{dim}_{i}` / (i+1)*1000，
        // `analyze` / `pivot` 的「分析结果」是编造后写库的。
        let buckets = vec![
            bucket("2026-01", "income", 1000.0, 0.0),
            bucket("2026-02", "income", 2000.0, 0.0),
            bucket("2026-02", "expense", 500.0, 0.0),
        ];
        let dims = vec!["time".to_string()];
        let measures = vec!["debit".to_string(), "net".to_string()];
        let data = MultiDimensionalAnalyzer::project_buckets(&buckets, &dims, &measures);
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["time"], "2026-01");
        assert!((rows[0]["debit"].as_f64().unwrap() - 1000.0).abs() < 1e-9);
        assert_eq!(rows[1]["time"], "2026-02");
        // 同一期间跨科目类别合并
        assert!((rows[1]["debit"].as_f64().unwrap() - 2500.0).abs() < 1e-9);
        assert!((rows[1]["net"].as_f64().unwrap() - 2500.0).abs() < 1e-9);
        assert!(!rows[0].as_object().unwrap().contains_key("region_0"));
    }

    #[test]
    fn project_buckets_by_account_type_sums_measures() {
        let buckets = vec![
            bucket("2026-01", "income", 1000.0, 100.0),
            bucket("2026-02", "income", 500.0, 0.0),
        ];
        let dims = vec!["account_type".to_string()];
        let measures = vec!["debit".to_string(), "credit".to_string()];
        let data = MultiDimensionalAnalyzer::project_buckets(&buckets, &dims, &measures);
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["account_type"], "income");
        assert!((rows[0]["debit"].as_f64().unwrap() - 1500.0).abs() < 1e-9);
        assert!((rows[0]["credit"].as_f64().unwrap() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn project_buckets_without_dimensions_returns_single_total_row() {
        let buckets = vec![
            bucket("2026-01", "income", 1000.0, 0.0),
            bucket("2026-02", "expense", 300.0, 0.0),
        ];
        let data = MultiDimensionalAnalyzer::project_buckets(&buckets, &[], &["debit".to_string()]);
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert!((rows[0]["debit"].as_f64().unwrap() - 1300.0).abs() < 1e-9);
    }

    #[test]
    fn project_buckets_empty_ledger_returns_no_rows() {
        let data = MultiDimensionalAnalyzer::project_buckets(
            &[],
            &["time".to_string()],
            &["debit".to_string()],
        );
        assert!(data["rows"].as_array().unwrap().is_empty());
    }

    #[test]
    fn drill_rollup_slice_reject_dimension_outside_result_set() {
        // 结果集只有 time/account_type 两个真实维度；在下钻/上卷/切片上再传 department，
        // 必须报 501，而不是让它按一个不存在的 key 过滤出一张空表。
        let dims = vec!["time".to_string(), "account_type".to_string()];
        for bad in ["department", "project", "cost_center", "region", "product"] {
            let err = MultiDimensionalAnalyzer::ensure_dimension_in_result(&dims, bad).unwrap_err();
            let text = err.to_string();
            assert!(
                text.contains(REPORTS_NOT_IMPLEMENTED_MARKER),
                "{bad}: {text}"
            );
            assert!(text.contains(bad), "{bad}: {text}");
        }
        assert!(MultiDimensionalAnalyzer::ensure_dimension_in_result(&dims, "time").is_ok());
        assert!(
            MultiDimensionalAnalyzer::ensure_dimension_in_result(&dims, "account_type").is_ok()
        );
        let empty = MultiDimensionalAnalyzer::ensure_dimension_in_result(&dims, "  ").unwrap_err();
        assert!(empty.to_string().contains(REPORTS_INVALID_INPUT_MARKER));
    }

    #[test]
    fn dice_rejects_filter_keys_outside_result_set() {
        let dims = vec!["time".to_string()];
        let ok = serde_json::json!({ "time": "2026-01" });
        assert!(MultiDimensionalAnalyzer::validate_dice_filters(&ok, &dims).is_ok());

        let bad = serde_json::json!({ "department": "销售部" });
        let err = MultiDimensionalAnalyzer::validate_dice_filters(&bad, &dims).unwrap_err();
        assert!(err.to_string().contains(REPORTS_NOT_IMPLEMENTED_MARKER));

        let not_object = serde_json::json!(["time"]);
        let err = MultiDimensionalAnalyzer::validate_dice_filters(&not_object, &dims).unwrap_err();
        assert!(err.to_string().contains(REPORTS_INVALID_INPUT_MARKER));
    }

    #[test]
    fn validate_dimensions_rejects_unsupported_dimension() {
        // 账务表没有 department 列，按它做 OLAP 只能编数据 → 必须 501。
        let err =
            MultiDimensionalAnalyzer::validate_dimensions(&["department".to_string()]).unwrap_err();
        let text = err.to_string();
        assert!(text.contains(REPORTS_NOT_IMPLEMENTED_MARKER), "{text}");
        assert!(text.contains("department"), "{text}");
    }

    #[test]
    fn validate_dimensions_accepts_ledger_dimensions_and_dedups() {
        let ok = MultiDimensionalAnalyzer::validate_dimensions(&[
            "time".to_string(),
            "account_type".to_string(),
        ])
        .unwrap();
        assert_eq!(ok, vec!["time".to_string(), "account_type".to_string()]);

        let dup = MultiDimensionalAnalyzer::validate_dimensions(&[
            "time".to_string(),
            "time".to_string(),
        ])
        .unwrap_err();
        assert!(dup.to_string().contains(REPORTS_INVALID_INPUT_MARKER));

        let empty = MultiDimensionalAnalyzer::validate_dimensions(&["  ".to_string()]).unwrap_err();
        assert!(empty.to_string().contains(REPORTS_INVALID_INPUT_MARKER));
    }

    #[test]
    fn validate_measures_rejects_unknown_and_empty() {
        let empty = MultiDimensionalAnalyzer::validate_measures(&[]).unwrap_err();
        assert!(empty.to_string().contains(REPORTS_INVALID_INPUT_MARKER));

        // 以前 measures 不做校验，任意字符串都会被当成度量名写进结果。
        let bad =
            MultiDimensionalAnalyzer::validate_measures(&["revenue".to_string()]).unwrap_err();
        let text = bad.to_string();
        assert!(text.contains(REPORTS_INVALID_INPUT_MARKER), "{text}");
        assert!(text.contains("debit"), "{text}");

        let ok = MultiDimensionalAnalyzer::validate_measures(&[
            "debit".to_string(),
            "credit".to_string(),
            "net".to_string(),
            "balance".to_string(),
        ])
        .unwrap();
        assert_eq!(ok.len(), 4);
    }

    #[test]
    fn split_period_filter_separates_range_and_row_filters() {
        let filters = serde_json::json!({
            "period_from": "2026-01",
            "period_to": "2026-06",
            "account_type": "income"
        });
        let (from, to, rest) = MultiDimensionalAnalyzer::split_period_filter(Some(&filters));
        assert_eq!(from.as_deref(), Some("2026-01"));
        assert_eq!(to.as_deref(), Some("2026-06"));
        let rest = rest.unwrap();
        assert_eq!(rest["account_type"], "income");
        assert!(rest.get("period_from").is_none());

        let (from, to, rest) = MultiDimensionalAnalyzer::split_period_filter(None);
        assert!(from.is_none() && to.is_none() && rest.is_none());

        // 只有期间没有其他条件时，行级过滤应为 None（不做多余的 dice）。
        let only_range = serde_json::json!({"period_from": "2026-01"});
        let (_, _, rest) = MultiDimensionalAnalyzer::split_period_filter(Some(&only_range));
        assert!(rest.is_none());
    }

    #[test]
    fn compute_aggregations_sum_count_avg_min_max() {
        let data = serde_json::json!({
            "rows": [
                {"rev": 100.0, "cost": 10.0},
                {"rev": 200.0, "cost": 20.0},
                {"rev": 300.0, "cost": 30.0},
            ]
        });
        let measures = vec!["rev".to_string(), "cost".to_string()];
        let agg = MultiDimensionalAnalyzer::compute_aggregations(&data, &measures);
        assert!((agg["rev"]["sum"].as_f64().unwrap() - 600.0).abs() < 1e-9);
        assert_eq!(agg["rev"]["count"].as_i64().unwrap(), 3);
        assert!((agg["rev"]["avg"].as_f64().unwrap() - 200.0).abs() < 1e-9);
        assert!((agg["rev"]["min"].as_f64().unwrap() - 100.0).abs() < 1e-9);
        assert!((agg["rev"]["max"].as_f64().unwrap() - 300.0).abs() < 1e-9);
        assert!((agg["cost"]["sum"].as_f64().unwrap() - 60.0).abs() < 1e-9);
    }

    #[test]
    fn compute_aggregations_empty_rows_returns_zero() {
        let data = serde_json::json!({"rows": []});
        let measures = vec!["rev".to_string()];
        let agg = MultiDimensionalAnalyzer::compute_aggregations(&data, &measures);
        assert!((agg["rev"]["sum"].as_f64().unwrap() - 0.0).abs() < 1e-9);
        assert_eq!(agg["rev"]["count"].as_i64().unwrap(), 0);
        assert!((agg["rev"]["avg"].as_f64().unwrap() - 0.0).abs() < 1e-9);
    }

    #[test]
    fn apply_drill_down_uses_exact_match() {
        // 原实现用 `s.contains(value)`：下钻到 `east` 会连 `northeast` 一起命中，
        // 与 slice 的精确匹配语义不一致。
        let data = serde_json::json!({
            "rows": [
                {"account_type": "east_1"},
                {"account_type": "west_2"},
                {"account_type": "east_3"},
                {"account_type": "northeast"},
            ]
        });
        let result = MultiDimensionalAnalyzer::apply_drill_down(&data, "account_type", "east");
        assert!(result["rows"].as_array().unwrap().is_empty());

        let exact =
            serde_json::json!({"rows": [{"account_type": "east"}, {"account_type": "northeast"}]});
        let result = MultiDimensionalAnalyzer::apply_drill_down(&exact, "account_type", "east");
        let rows = result["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["account_type"], "east");
    }

    #[test]
    fn apply_drill_down_no_match_returns_empty() {
        let data = serde_json::json!({"rows": [{"region": "east"}]});
        let result = MultiDimensionalAnalyzer::apply_drill_down(&data, "region", "north");
        assert_eq!(result["rows"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn apply_roll_up_merges_the_dimension_and_sums_measures() {
        // 原实现按 `row["id"]` 分组，但行里从来没有 `id` 字段 → 所有行塌成一行，
        // 且只对 `count` 加 1，各度量根本没有聚合。
        let data = serde_json::json!({
            "rows": [
                {"time": "2026-01", "account_type": "income", "debit": 100.0},
                {"time": "2026-01", "account_type": "expense", "debit": 30.0},
                {"time": "2026-02", "account_type": "income", "debit": 200.0},
            ]
        });
        let result = MultiDimensionalAnalyzer::apply_roll_up(&data, "account_type");
        let rows = result["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        // 每个期间一行，`account_type` 已被上卷掉
        for row in rows {
            assert!(row.get("account_type").is_none(), "{row}");
        }
        assert_eq!(rows[0]["time"], "2026-01");
        assert!((rows[0]["debit"].as_f64().unwrap() - 130.0).abs() < 1e-9);
        assert_eq!(rows[1]["time"], "2026-02");
        assert!((rows[1]["debit"].as_f64().unwrap() - 200.0).abs() < 1e-9);
    }

    #[test]
    fn apply_roll_up_of_only_dimension_collapses_to_one_row() {
        let data = serde_json::json!({
            "rows": [
                {"time": "2026-01", "debit": 100.0},
                {"time": "2026-02", "debit": 200.0},
            ]
        });
        let result = MultiDimensionalAnalyzer::apply_roll_up(&data, "time");
        let rows = result["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert!((rows[0]["debit"].as_f64().unwrap() - 300.0).abs() < 1e-9);
    }

    #[test]
    fn apply_roll_up_empty_rows_returns_empty() {
        let data = serde_json::json!({"rows": []});
        let result = MultiDimensionalAnalyzer::apply_roll_up(&data, "time");
        assert!(result["rows"].as_array().unwrap().is_empty());
    }

    #[test]
    fn apply_slice_filters_by_exact_match() {
        let data = serde_json::json!({
            "rows": [
                {"region": "east"},
                {"region": "west"},
                {"region": "east"},
            ]
        });
        let result = MultiDimensionalAnalyzer::apply_slice(&data, "region", "east");
        assert_eq!(result["rows"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn apply_slice_no_match_returns_empty() {
        let data = serde_json::json!({"rows": [{"region": "east"}]});
        let result = MultiDimensionalAnalyzer::apply_slice(&data, "region", "north");
        assert_eq!(result["rows"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn apply_dice_filters_by_multiple_conditions() {
        let data = serde_json::json!({
            "rows": [
                {"region": "east", "product": "A"},
                {"region": "west", "product": "A"},
                {"region": "east", "product": "B"},
            ]
        });
        let filters = serde_json::json!({"region": "east", "product": "A"});
        let result = MultiDimensionalAnalyzer::apply_dice(&data, &filters);
        assert_eq!(result["rows"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn apply_dice_empty_filters_returns_all() {
        let data = serde_json::json!({"rows": [{"region": "east"}, {"region": "west"}]});
        let filters = serde_json::json!({});
        let result = MultiDimensionalAnalyzer::apply_dice(&data, &filters);
        assert_eq!(result["rows"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn apply_dice_matches_numeric_filter_values() {
        // 原实现 `val.as_str().unwrap_or("")`：过滤条件给数字时恒为 None → 比空串 →
        // 永远不命中，dice 返回空结果。
        let data = serde_json::json!({
            "rows": [
                {"year": 2026, "region": "east"},
                {"year": 2025, "region": "east"},
            ]
        });
        let filters = serde_json::json!({"year": 2026});
        let result = MultiDimensionalAnalyzer::apply_dice(&data, &filters);
        let rows = result["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["year"], 2026);
    }

    #[test]
    fn apply_dice_rejects_unsupported_filter_value_types() {
        let data = serde_json::json!({"rows": [{"region": "east"}]});
        let filters = serde_json::json!({"region": null});
        let result = MultiDimensionalAnalyzer::apply_dice(&data, &filters);
        assert!(result["rows"].as_array().unwrap().is_empty());
    }

    #[test]
    fn value_matches_handles_strings_numbers_and_bools() {
        assert!(value_matches(&serde_json::json!("east"), "east"));
        assert!(!value_matches(&serde_json::json!("east_1"), "east"));
        assert!(value_matches(&serde_json::json!(2026), "2026"));
        assert!(value_matches(&serde_json::json!(true), "true"));
        assert!(!value_matches(&serde_json::Value::Null, ""));
        assert!(!value_matches(&serde_json::json!([1, 2]), "1"));
    }

    #[test]
    fn round4_keeps_four_decimals_and_guards_non_finite() {
        assert!((round4(1.23456) - 1.2346).abs() < 1e-9);
        assert!((round4(-1.23456) + 1.2346).abs() < 1e-9);
        assert_eq!(round4(f64::NAN), 0.0);
        assert_eq!(round4(f64::INFINITY), 0.0);
    }

    #[test]
    fn validate_enum_arg_accepts_blank_and_rejects_unknown() {
        assert_eq!(
            validate_enum_arg("layout", Some("  "), &ReportLayout::DB_VALUES).unwrap(),
            None
        );
        assert_eq!(
            validate_enum_arg("layout", None, &ReportLayout::DB_VALUES).unwrap(),
            None
        );
        assert_eq!(
            validate_enum_arg("layout", Some("csv"), &ReportLayout::DB_VALUES).unwrap(),
            Some("csv".to_string())
        );
        let err = validate_enum_arg("layout", Some("xlsx"), &ReportLayout::DB_VALUES).unwrap_err();
        let text = err.to_string();
        assert!(text.contains(REPORTS_INVALID_INPUT_MARKER), "{text}");
        assert!(text.contains("json/csv/pdf/excel"), "{text}");
    }

    fn series(values: &[f64]) -> MetricSeries {
        MetricSeries {
            metric: "income".to_string(),
            account_codes: vec!["6001".to_string()],
            points: values
                .iter()
                .enumerate()
                .map(|(i, v)| (format!("2026-{:02}", i + 1), *v))
                .collect(),
        }
    }

    #[test]
    fn fit_linear_recovers_exact_line() {
        // y = 100 + 10x，R² 必须为 1、残差为 0。
        let values: Vec<f64> = vec![100.0, 110.0, 120.0, 130.0, 140.0, 150.0];
        let (slope, intercept, r2, residual_std) = PredictiveInsightEngine::fit_linear(&values);
        assert!((slope - 10.0).abs() < 1e-9, "slope={slope}");
        assert!((intercept - 100.0).abs() < 1e-9, "intercept={intercept}");
        assert!((r2 - 1.0).abs() < 1e-9, "r2={r2}");
        assert!(residual_std.abs() < 1e-9, "std={residual_std}");
    }

    #[test]
    fn fit_linear_flat_series_has_zero_slope() {
        let values = vec![500.0; 5];
        let (slope, intercept, r2, _) = PredictiveInsightEngine::fit_linear(&values);
        assert!(slope.abs() < 1e-9);
        assert!((intercept - 500.0).abs() < 1e-9);
        // 完全平坦的序列：SS_tot = 0 且 SS_res = 0 → R² = 1
        assert!((r2 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn fit_exponential_smoothing_tracks_level() {
        let values = vec![100.0, 100.0, 100.0, 100.0];
        let (level, r2, residual_std) =
            PredictiveInsightEngine::fit_exponential_smoothing(&values, 0.3);
        assert!((level - 100.0).abs() < 1e-9);
        assert!((r2 - 1.0).abs() < 1e-9);
        assert!(residual_std.abs() < 1e-9);
    }

    #[test]
    fn compute_forecast_uses_real_series_not_hardcoded_base() {
        // 原实现 `base = 100000.0` / `growth = 0.05`，与 metric 和账务无关。
        // 这里给一条从 1000 起步、每期 +100 的真实序列，预测必须延续这条线。
        let data = series(&[1000.0, 1100.0, 1200.0, 1300.0]);
        let (forecast, r2, residual_std) = PredictiveInsightEngine::compute_forecast(
            &data,
            &ForecastModelType::LinearRegression,
            3,
        )
        .unwrap();
        assert_eq!(forecast.len(), 3);
        // 序列最后一期是 1300（index 3），下一期应为 1400
        assert!((forecast[0]["value"].as_f64().unwrap() - 1400.0).abs() < 1e-6);
        assert!((forecast[1]["value"].as_f64().unwrap() - 1500.0).abs() < 1e-6);
        assert!((forecast[2]["value"].as_f64().unwrap() - 1600.0).abs() < 1e-6);
        assert!((r2 - 1.0).abs() < 1e-9);
        assert!(residual_std.abs() < 1e-9);
        // 期间标签必须从真实最后期间继续
        assert_eq!(forecast[0]["period"], "2026-05");
    }

    #[test]
    fn compute_forecast_exponential_smoothing_is_flat_level() {
        let data = series(&[1000.0, 1200.0, 1400.0]);
        let (forecast, _, _) = PredictiveInsightEngine::compute_forecast(
            &data,
            &ForecastModelType::ExponentialSmoothing,
            2,
        )
        .unwrap();
        // 水平模型对未来每期给同一个水平值
        let first = forecast[0]["value"].as_f64().unwrap();
        let second = forecast[1]["value"].as_f64().unwrap();
        assert!((first - second).abs() < 1e-9);
        assert!(first > 0.0);
    }

    #[test]
    fn compute_forecast_rejects_unimplemented_models() {
        let data = series(&[1000.0, 1100.0, 1200.0]);
        for model in [ForecastModelType::ARIMA, ForecastModelType::Prophet] {
            let err = PredictiveInsightEngine::compute_forecast(&data, &model, 3).unwrap_err();
            assert!(err.to_string().contains(REPORTS_NOT_IMPLEMENTED_MARKER));
        }
    }

    #[test]
    fn compute_forecast_zero_periods_returns_empty_vec() {
        let data = series(&[1000.0, 1100.0, 1200.0]);
        let (forecast, _, _) = PredictiveInsightEngine::compute_forecast(
            &data,
            &ForecastModelType::LinearRegression,
            0,
        )
        .unwrap();
        assert!(forecast.is_empty());
    }

    #[test]
    fn detect_outliers_flags_the_spike_in_the_given_series() {
        // 原实现 `data_points` 硬编码，异常永远是那个 500；这里异常由入参序列决定。
        let data = series(&[
            100.0, 120.0, 115.0, 130.0, 110.0, 500.0, 125.0, 140.0, 118.0, 135.0,
        ]);
        let result = PredictiveInsightEngine::detect_outliers(&data, 2.0);
        let outliers = result["outliers"].as_array().unwrap();
        assert_eq!(outliers.len(), 1);
        assert!((outliers[0]["value"].as_f64().unwrap() - 500.0).abs() < 1e-9);
        assert_eq!(outliers[0]["period"], "2026-06");
    }

    #[test]
    fn detect_outliers_high_threshold_finds_none() {
        let data = series(&[100.0, 120.0, 115.0, 130.0]);
        let result = PredictiveInsightEngine::detect_outliers(&data, 100.0);
        assert!(result["outliers"].as_array().unwrap().is_empty());
    }

    #[test]
    fn detect_outliers_on_flat_series_has_zero_std() {
        let data = series(&[100.0, 100.0, 100.0]);
        let result = PredictiveInsightEngine::detect_outliers(&data, 2.0);
        assert!((result["std_dev"].as_f64().unwrap()).abs() < 1e-9);
        assert!(result["outliers"].as_array().unwrap().is_empty());
    }

    #[test]
    fn parse_model_type_defaults_and_rejects_unknown() {
        assert_eq!(
            PredictiveInsightEngine::parse_model_type(None).unwrap(),
            ForecastModelType::LinearRegression
        );
        assert_eq!(
            PredictiveInsightEngine::parse_model_type(Some("  ")).unwrap(),
            ForecastModelType::LinearRegression
        );
        assert_eq!(
            PredictiveInsightEngine::parse_model_type(Some("arima")).unwrap(),
            ForecastModelType::ARIMA
        );
        let err = PredictiveInsightEngine::parse_model_type(Some("lstm")).unwrap_err();
        assert!(err.to_string().contains(REPORTS_INVALID_INPUT_MARKER));
    }

    #[test]
    fn normalize_metric_rejects_blank_and_wildcards() {
        assert!(PredictiveInsightEngine::normalize_metric("  ")
            .unwrap_err()
            .to_string()
            .contains(REPORTS_INVALID_INPUT_MARKER));
        assert!(PredictiveInsightEngine::normalize_metric("100%")
            .unwrap_err()
            .to_string()
            .contains(REPORTS_INVALID_INPUT_MARKER));
        assert_eq!(
            PredictiveInsightEngine::normalize_metric(" income ").unwrap(),
            "income"
        );
    }

    #[test]
    fn require_series_enforces_minimum_points() {
        let unmatched = MetricSeries {
            metric: "nope".to_string(),
            account_codes: Vec::new(),
            points: Vec::new(),
        };
        assert!(PredictiveInsightEngine::require_series(&unmatched)
            .unwrap_err()
            .to_string()
            .contains(REPORTS_INVALID_INPUT_MARKER));

        let too_short = series(&[100.0, 200.0]);
        assert!(PredictiveInsightEngine::require_series(&too_short)
            .unwrap_err()
            .to_string()
            .contains(REPORTS_INSUFFICIENT_DATA_MARKER));

        assert!(PredictiveInsightEngine::require_series(&series(&[100.0, 200.0, 300.0])).is_ok());
    }

    #[test]
    fn next_period_label_crosses_year_boundary() {
        assert_eq!(
            PredictiveInsightEngine::next_period_label("2026-12", 1),
            "2027-01"
        );
        assert_eq!(
            PredictiveInsightEngine::next_period_label("2026-12", 12),
            "2027-12"
        );
        assert_eq!(
            PredictiveInsightEngine::next_period_label("2026-01", 0),
            "2026-01"
        );
        assert_eq!(
            PredictiveInsightEngine::next_period_label("2026-06", 6),
            "2026-12"
        );
    }

    #[test]
    fn analyze_trend_direction_follows_the_given_series() {
        // 原实现硬编码 10 个点、恒返回 upward。
        let data = series(&[
            100.0, 105.0, 103.0, 110.0, 108.0, 115.0, 112.0, 120.0, 118.0, 125.0,
        ]);
        let result = PredictiveInsightEngine::analyze_trend(&data);
        assert_eq!(result["direction"], "upward");
        assert!((result["first_half_avg"].as_f64().unwrap() - 105.2).abs() < 0.01);
        assert!((result["second_half_avg"].as_f64().unwrap() - 118.0).abs() < 0.01);
    }

    #[test]
    fn analyze_trend_detects_downward_and_stable() {
        let down = series(&[200.0, 190.0, 180.0, 120.0, 110.0, 100.0]);
        assert_eq!(
            PredictiveInsightEngine::analyze_trend(&down)["direction"],
            "downward"
        );

        let stable = series(&[100.0, 100.0, 100.0, 100.0, 100.0, 100.0]);
        assert_eq!(
            PredictiveInsightEngine::analyze_trend(&stable)["direction"],
            "stable"
        );
    }
}
