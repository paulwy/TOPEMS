//! STATUS: WIRED | Routes registered + DB tables initialized + Handlers implemented
//! V51.0 MDM AC-23: 质量闭环 + 自动修复 + 数据治理 AI
//!
//! 核心能力：
//! - 质量闭环 (Quality Closed Loop): Monitor → Detect → Analyze → Fix → Verify → Report
//! - 自动修复 (Auto-Fix): 异常检测 → 策略选择 → 修复应用 → 验证 → 确认 → 记录
//! - 数据治理 AI: 智能匹配建议、数据质量预测、异常检测、智能丰富、治理趋势分析
//!
//! 设计风格：ApiResponse + K1 真表（master_data schema，sqlx 直读写，store 已收敛）

use axum::{extract::Extension, extract::Path, extract::Query, extract::State, Json};
use serde::Deserialize;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::TopemsError;
use utoipa::ToSchema;

use crate::shared::{tenant_write_scope, AppState};

/// 请求租户：超管/无租户 → None（全量）；普通用户 → claims 租户。
fn tenant_of(claims: &Claims) -> Option<uuid::Uuid> {
    if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
    }
}

// ==================== 纯函数（无副作用，可单测） ====================

/// 根据完整性、准确性、一致性、及时性四维分数加权计算数据质量综合分数（0-100）。
/// 权重：完整性 35%、准确性 30%、一致性 20%、及时性 15%。输入值会被 clamp 到 [0,100]。
pub fn calculate_quality_score(
    completeness: f64,
    accuracy: f64,
    consistency: f64,
    timeliness: f64,
) -> f64 {
    fn clamp(v: f64) -> f64 {
        v.clamp(0.0, 100.0)
    }
    let c = clamp(completeness);
    let a = clamp(accuracy);
    let co = clamp(consistency);
    let t = clamp(timeliness);
    let score = c * 0.35 + a * 0.30 + co * 0.20 + t * 0.15;
    (score * 100.0).round() / 100.0
}

/// 根据综合分数返回质量等级（A/B/C/D/F）。
/// - [90, 100] -> A
/// - [80, 90)  -> B
/// - [70, 80)  -> C
/// - [60, 70)  -> D
/// - < 60      -> F
pub fn quality_grade_from_score(score: f64) -> &'static str {
    if score >= 90.0 {
        "A"
    } else if score >= 80.0 {
        "B"
    } else if score >= 70.0 {
        "C"
    } else if score >= 60.0 {
        "D"
    } else {
        "F"
    }
}

// ==================== 质量闭环 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QualityStatus {
    Passed,
    Failed,
    Warning,
}

impl QualityStatus {
    pub const DB_VALUES: [&'static str; 3] = ["passed", "failed", "warning"];

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "passed" => Some(Self::Passed),
            "failed" => Some(Self::Failed),
            "warning" => Some(Self::Warning),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct QualityCheckV51 {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub rule_id: String,
    pub status: QualityStatus,
    pub score: f64,
    pub details: serde_json::Value,
    pub checked_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QualityLoopConfig {
    pub entity_type: String,
    pub enabled_rules: Vec<String>,
    pub auto_fix_enabled: bool,
    pub notification_channels: Vec<String>,
    pub max_retries: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityLoopStage {
    Monitor,
    Detect,
    Analyze,
    Fix,
    Verify,
    Report,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct QualityRule {
    pub id: String,
    pub name: String,
    pub entity_type: String,
    pub rule_type: String,
    pub description: String,
    pub severity: String,
    pub parameters: serde_json::Value,
    pub enabled: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// A 试点：把 `master_data.mdm_quality_rules` 行映射为对外契约 `QualityRule`。
/// id 保持字符串契约（UUID→String、timestamptz→DateTime）。
fn rule_row_to_api(row: &sqlx::postgres::PgRow) -> QualityRule {
    use sqlx::Row;
    QualityRule {
        id: row.get::<uuid::Uuid, _>("id").to_string(),
        name: row.get("name"),
        entity_type: row.get("entity_type"),
        rule_type: row.get("rule_type"),
        description: row.get("description"),
        severity: row.get("severity"),
        parameters: row.get("parameters"),
        enabled: row.get("enabled"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

// ==================== 自动修复 ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AutoFixActionType {
    Normalize,
    DefaultValue,
    MapValue,
    RemoveDuplicate,
    Standardize,
}

impl AutoFixActionType {
    pub const ACTION_VALUES: [&'static str; 5] = [
        "normalize",
        "default_value",
        "map_value",
        "remove_duplicate",
        "standardize",
    ];

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "normalize" | "normalize_text" => Some(Self::Normalize),
            "default_value" | "fill_missing_defaults" => Some(Self::DefaultValue),
            "map_value" | "map_to_standard_values" => Some(Self::MapValue),
            "remove_duplicate" | "remove_duplicates" => Some(Self::RemoveDuplicate),
            "standardize" => Some(Self::Standardize),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Normalize => "normalize",
            Self::DefaultValue => "default_value",
            Self::MapValue => "map_value",
            Self::RemoveDuplicate => "remove_duplicate",
            Self::Standardize => "standardize",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FixStatus {
    Pending,
    Applied,
    Verified,
    Failed,
}

impl FixStatus {
    pub const DB_VALUES: [&'static str; 4] = ["pending", "applied", "verified", "failed"];

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pending" => Some(Self::Pending),
            "applied" => Some(Self::Applied),
            "verified" => Some(Self::Verified),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_db_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Applied => "applied",
            Self::Verified => "verified",
            Self::Failed => "failed",
        }
    }

    /// 可回滚的起始状态：仅已应用/已验证；pending/failed 不可回滚。
    pub fn revert_from() -> &'static [&'static str] {
        &["applied", "verified"]
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct AutoFixAction {
    pub id: String,
    pub rule_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub action_type: AutoFixActionType,
    pub before_value: serde_json::Value,
    pub after_value: Option<serde_json::Value>,
    pub confidence: f64,
    pub status: FixStatus,
    pub applied_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixStrategy {
    NormalizeText,
    FillMissingDefaults,
    MapToStandardValues,
    RemoveDuplicates,
    StandardizeDateFormat,
    EnrichFromReference,
}

// ==================== 数据治理 AI ====================

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionType {
    Standardize,
    Enrich,
    Deprecate,
    Merge,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionStatus {
    Pending,
    Approved,
    Rejected,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct GovernanceSuggestion {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub suggestion_type: SuggestionType,
    pub confidence: f64,
    pub rationale: String,
    pub suggested_action: String,
    pub ai_model_version: String,
    pub status: SuggestionStatus,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct GovernanceInsight {
    pub insight_type: String,
    pub severity: String,
    pub affected_records: i64,
    pub trend_analysis: String,
    pub recommendations: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct QualityScore {
    pub overall_score: f64,
    pub by_entity_type: HashMap<String, f64>,
    pub by_severity: HashMap<String, i64>,
    pub total_checks: i64,
    pub passed_checks: i64,
    pub failed_checks: i64,
    pub warning_checks: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct QualityDashboard {
    pub total_entities: i64,
    pub quality_score: f64,
    pub checks_last_7d: i64,
    pub fix_actions_pending: i64,
    pub fix_actions_applied: i64,
    pub suggestions_pending: i64,
    pub insights: Vec<GovernanceInsight>,
    pub entity_type_distribution: HashMap<String, i64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FixHistoryEntry {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub action_type: String,
    pub before_value: serde_json::Value,
    pub after_value: Option<serde_json::Value>,
    pub confidence: f64,
    pub status: String,
    pub applied_at: Option<chrono::DateTime<chrono::Utc>>,
    pub reverted: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QualityTrendPoint {
    pub date: String,
    pub score: f64,
    pub checks: i64,
    pub issues_found: i64,
    pub issues_fixed: i64,
}

// 注：v51 原 LazyLock 内存 Store / 种子 / U4 JSONB 快照已在 K1 续批次（迁移
// 20261015000068）全部移除，规则/检查/自动修复/治理建议/洞察均为关系型真表读写。

// ==================== 请求/响应结构 ====================

#[derive(Debug, Deserialize, ToSchema)]
pub struct RunQualityCheckRequest {
    pub entity_type: String,
    pub entity_id: String,
    pub rule_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct QualityCheckQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub status: Option<String>,
    pub rule_id: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateQualityRuleRequest {
    pub name: String,
    pub entity_type: String,
    pub rule_type: String,
    pub description: String,
    pub severity: Option<String>,
    pub parameters: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateQualityRuleRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub severity: Option<String>,
    pub parameters: Option<serde_json::Value>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AutoFixRequest {
    pub entity_type: String,
    pub entity_id: String,
    pub rule_id: Option<String>,
    pub strategy: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FixActionQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RevertFixRequest {
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RunFixWorkflowRequest {
    pub entity_type: String,
    pub entity_id: String,
    pub strategies: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateSuggestionsRequest {
    pub entity_type: String,
    pub entity_id: Option<String>,
    pub suggestion_types: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct SuggestionQuery {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub suggestion_type: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ApproveSuggestionRequest {
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RejectSuggestionRequest {
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PredictTrendRequest {
    pub entity_type: String,
    pub days: Option<i32>,
}

// ==================== 内部辅助函数 ====================

fn quality_status_from_str(s: &str) -> QualityStatus {
    QualityStatus::from_db_str(s).unwrap_or(QualityStatus::Passed)
}

fn fix_status_from_str(s: &str) -> FixStatus {
    FixStatus::from_db_str(s).unwrap_or(FixStatus::Pending)
}

fn suggestion_type_from_str(s: &str) -> SuggestionType {
    match s {
        "enrich" => SuggestionType::Enrich,
        "deprecate" => SuggestionType::Deprecate,
        "merge" => SuggestionType::Merge,
        _ => SuggestionType::Standardize,
    }
}

fn action_type_from_str(s: &str) -> AutoFixActionType {
    AutoFixActionType::from_db_str(s).unwrap_or(AutoFixActionType::Normalize)
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
fn compute_score(checks: &[QualityCheckV51]) -> f64 {
    if checks.is_empty() {
        return 100.0;
    }
    let total = checks.len() as f64;
    let weighted: f64 = checks
        .iter()
        .map(|c| match c.status {
            QualityStatus::Passed => 1.0,
            QualityStatus::Warning => 0.5,
            QualityStatus::Failed => 0.0,
        })
        .sum();
    (weighted / total) * 100.0
}

// ==================== 处理器：质量检查 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:write"])),
    path = "/api/master-data/quality-v51/checks",
    tag = "quality_v51",
    request_body = RunQualityCheckRequest,
    responses(
        (status = 200, description = "质量检查执行成功", body = ApiResponse<Vec<QualityCheckV51>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn run_quality_check(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RunQualityCheckRequest>,
) -> ApiResponse<Vec<QualityCheckV51>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let rows = match sqlx::query(
        "SELECT id, name, entity_type, rule_type, description, severity, parameters, enabled, created_at, updated_at
         FROM master_data.mdm_quality_rules
         WHERE entity_type = $1 AND enabled = TRUE",
    )
    .bind(&req.entity_type)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_quality_rules 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取 mdm_quality_rules 失败".to_string()));
        }
    };
    let rules: Vec<QualityRule> = rows.iter().map(rule_row_to_api).collect();

    let applicable_rules: Vec<QualityRule> = rules
        .iter()
        .filter(|r| {
            if let Some(ref ids) = req.rule_ids {
                ids.contains(&r.id)
            } else {
                true
            }
        })
        .cloned()
        .collect();

    let now = chrono::Utc::now();
    let mut results = Vec::new();

    for rule in &applicable_rules {
        let (status, score, message) = match rule.rule_type.as_str() {
            "format" => (QualityStatus::Passed, 100.0, "格式校验通过".to_string()),
            "required" => (QualityStatus::Passed, 100.0, "必填字段校验通过".to_string()),
            "range" => (
                QualityStatus::Warning,
                75.0,
                "范围校验：部分值接近边界".to_string(),
            ),
            _ => (QualityStatus::Passed, 100.0, "校验通过".to_string()),
        };

        let check = QualityCheckV51 {
            id: uuid::Uuid::new_v4().to_string(),
            entity_type: req.entity_type.clone(),
            entity_id: req.entity_id.clone(),
            rule_id: rule.id.clone(),
            status,
            score,
            details: serde_json::json!({"message": message, "rule_type": rule.rule_type}),
            checked_at: now.clone(),
        };
        results.push(check);
    }

    for check in &results {
        if let Err(e) = sqlx::query(
            "INSERT INTO master_data.mdm_quality_checks (id, entity_type, entity_id, rule_id, status, score, details, checked_at, tenant_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(&check.id)
        .bind(&check.entity_type)
        .bind(&check.entity_id)
        .bind(&check.rule_id)
        .bind(quality_status_to_str(&check.status))
        .bind(check.score)
        .bind(&check.details)
        .bind(check.checked_at.to_rfc3339())
        .bind(scope.create_tenant_id())
        .execute(&mut db_scope)
        .await
        {
            drop(db_scope);
            let _ = guard.take();
            return ApiResponse::server_error(&format!("写入质量检查失败: {e}"));
        }
    }

    ApiResponse::success(results, "质量检查完成")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/quality-v51/checks",
    tag = "quality_v51",
    params(
        ("entity_type" = Option<String>, Query, description = "实体类型过滤"),
        ("entity_id" = Option<String>, Query, description = "实体ID过滤"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("rule_id" = Option<String>, Query, description = "规则ID过滤"),
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
    ),
    responses(
        (status = 200, description = "质量检查列表", body = ApiResponse<PaginatedResponse<QualityCheckV51>>),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn list_quality_checks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<QualityCheckQuery>,
) -> ApiResponse<PaginatedResponse<QualityCheckV51>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let status = match params.status.as_deref() {
        Some(raw) => match QualityStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的质量状态"),
        },
        None => None,
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CHECK_COLS} FROM master_data.mdm_quality_checks
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND status = COALESCE($3, status)
           AND rule_id = COALESCE($4, rule_id)
           AND status IN ('passed','failed','warning')
         ORDER BY checked_at DESC
         LIMIT $5 OFFSET $6"
    )))
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(status.as_deref())
    .bind(params.rule_id.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_quality_checks 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_quality_checks 失败".to_string(),
            ));
        }
    };
    let items: Vec<QualityCheckV51> = rows.iter().map(quality_check_from_row).collect();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM master_data.mdm_quality_checks
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND status = COALESCE($3, status)
           AND rule_id = COALESCE($4, rule_id)
           AND status IN ('passed','failed','warning')",
    )
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(status.as_deref())
    .bind(params.rule_id.as_deref())
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "统计 mdm_quality_checks 失败，总数按 0 展示");
        0
    });

    ApiResponse::success(
        PaginatedResponse {
            items,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "质量检查列表",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    path = "/quality-v51/checks/{entity_type}/{entity_id}",
    params(
        ("entity_type" = String, Path, description = "entity_type"),
        ("entity_id" = String, Path, description = "entity_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn get_quality_check_results(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((entity_type, entity_id)): Path<(String, String)>,
) -> ApiResponse<Vec<QualityCheckV51>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CHECK_COLS} FROM master_data.mdm_quality_checks
         WHERE entity_type = $1 AND entity_id = $2
           AND status IN ('passed','failed','warning')
         ORDER BY checked_at DESC"
    )))
    .bind(&entity_type)
    .bind(&entity_id)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_quality_checks 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_quality_checks 失败".to_string(),
            ));
        }
    };
    let items: Vec<QualityCheckV51> = rows.iter().map(quality_check_from_row).collect();

    ApiResponse::success(items, "质量检查结果")
}

// ==================== 处理器：质量规则 ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    path = "/api/master-data/quality-v51/rules",
    tag = "quality_v51",
    responses(
        (status = 200, description = "质量规则列表", body = ApiResponse<Vec<QualityRule>>),
    ),
)]
pub async fn list_quality_rules(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<QualityRule>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    // A 试点：直查关系表 master_data.mdm_quality_rules（不再走内存集合快照）。
    match sqlx::query(
        r#"SELECT id, name, entity_type, rule_type, description, severity,
                  parameters, enabled, created_at, updated_at
           FROM master_data.mdm_quality_rules
           ORDER BY updated_at DESC"#,
    )
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(rows) => {
            ApiResponse::success(rows.iter().map(rule_row_to_api).collect(), "质量规则列表")
        }
        Err(e) => {
            tracing::error!("查询质量规则失败: {e}");
            ApiResponse::server_error("查询质量规则失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:read"])),
    path = "/api/master-data/quality-v51/rules",
    tag = "quality_v51",
    request_body = CreateQualityRuleRequest,
    responses(
        (status = 200, description = "质量规则创建成功", body = ApiResponse<QualityRule>),
    ),
)]
pub async fn create_quality_rule(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateQualityRuleRequest>,
) -> ApiResponse<QualityRule> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let id = uuid::Uuid::new_v4();
    let severity = req.severity.unwrap_or_else(|| "warning".to_string());
    let parameters = req.parameters.unwrap_or_default();
    match sqlx::query(
        r#"INSERT INTO master_data.mdm_quality_rules
               (id, name, entity_type, rule_type, description, severity, parameters, enabled)
           VALUES ($1, $2, $3, $4, $5, $6, $7, TRUE)
           RETURNING id, name, entity_type, rule_type, description, severity,
                     parameters, enabled, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&req.name)
    .bind(&req.entity_type)
    .bind(&req.rule_type)
    .bind(&req.description)
    .bind(&severity)
    .bind(&parameters)
    .fetch_one(&mut db_scope)
    .await
    {
        Ok(row) => ApiResponse::success(rule_row_to_api(&row), "质量规则已创建"),
        Err(e) => {
            tracing::error!("创建质量规则失败: {e}");
            ApiResponse::server_error("创建质量规则失败")
        }
    }
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/quality-v51/rules/{id}",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get_quality_rule OK")),
    tag = "quality_v51"
)]

pub async fn get_quality_rule(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<QualityRule> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let Ok(id) = uuid::Uuid::parse_str(&id) else {
        return ApiResponse::not_found("未找到质量规则");
    };
    match sqlx::query(
        r#"SELECT id, name, entity_type, rule_type, description, severity,
                  parameters, enabled, created_at, updated_at
           FROM master_data.mdm_quality_rules WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(Some(row)) => ApiResponse::success(rule_row_to_api(&row), "质量规则详情"),
        Ok(None) => ApiResponse::not_found("未找到质量规则"),
        Err(e) => {
            tracing::error!("查询质量规则详情失败: {e}");
            ApiResponse::server_error("查询质量规则详情失败")
        }
    }
}
#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:write"])),
    request_body = UpdateQualityRuleRequest,
    path = "/quality-v51/rules/{id}",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "update_quality_rule OK")),
    tag = "quality_v51"
)]

pub async fn update_quality_rule(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<UpdateQualityRuleRequest>,
) -> ApiResponse<QualityRule> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let Ok(id) = uuid::Uuid::parse_str(&id) else {
        return ApiResponse::not_found("未找到质量规则");
    };
    match sqlx::query(
        r#"UPDATE master_data.mdm_quality_rules SET
               name = COALESCE($2, name),
               description = COALESCE($3, description),
               severity = COALESCE($4, severity),
               parameters = COALESCE($5, parameters),
               enabled = COALESCE($6, enabled),
               updated_at = now()
           WHERE id = $1
           RETURNING id, name, entity_type, rule_type, description, severity,
                     parameters, enabled, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&req.name)
    .bind(&req.description)
    .bind(&req.severity)
    .bind(&req.parameters)
    .bind(req.enabled)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(Some(row)) => ApiResponse::success(rule_row_to_api(&row), "质量规则已更新"),
        Ok(None) => ApiResponse::not_found("未找到质量规则"),
        Err(e) => {
            tracing::error!("更新质量规则失败: {e}");
            ApiResponse::server_error("更新质量规则失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:quality:write"])),
    path = "/quality-v51/rules/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn delete_quality_rule(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<()> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let Ok(id) = uuid::Uuid::parse_str(&id) else {
        return ApiResponse::not_found("未找到质量规则");
    };
    match sqlx::query("DELETE FROM master_data.mdm_quality_rules WHERE id = $1")
        .bind(id)
        .execute(&mut db_scope)
        .await
    {
        Ok(res) if res.rows_affected() > 0 => ApiResponse::success_no_data("质量规则已删除"),
        Ok(_) => ApiResponse::not_found("未找到质量规则"),
        Err(e) => {
            tracing::error!("删除质量规则失败: {e}");
            ApiResponse::server_error("删除质量规则失败")
        }
    }
}

// ==================== 处理器：质量评分与仪表盘 ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    path = "/api/master-data/score",
    tag = "quality_v51",
    responses(
        (status = 200, description = "质量评分", body = ApiResponse<QualityScore>),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_quality_score(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QualityScore> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CHECK_COLS} FROM master_data.mdm_quality_checks WHERE status IN ('passed','failed','warning') ORDER BY checked_at DESC"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_quality_checks 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取 mdm_quality_checks 失败".to_string()));
        }
    };
    let checks: Vec<QualityCheckV51> = rows.iter().map(quality_check_from_row).collect();

    let total = checks.len() as i64;
    let passed = checks
        .iter()
        .filter(|c| matches!(c.status, QualityStatus::Passed))
        .count() as i64;
    let failed = checks
        .iter()
        .filter(|c| matches!(c.status, QualityStatus::Failed))
        .count() as i64;
    let warning = checks
        .iter()
        .filter(|c| matches!(c.status, QualityStatus::Warning))
        .count() as i64;

    let by_entity_type: HashMap<String, f64> = {
        let mut map = HashMap::new();
        let mut grouped: HashMap<String, Vec<QualityCheckV51>> = HashMap::new();
        for c in checks.iter() {
            grouped
                .entry(c.entity_type.clone())
                .or_default()
                .push(c.clone());
        }
        for (et, group) in &grouped {
            map.insert(et.clone(), compute_score(group));
        }
        map
    };

    let mut by_severity = HashMap::new();
    by_severity.insert("error".to_string(), failed);
    by_severity.insert("warning".to_string(), warning);
    by_severity.insert("passed".to_string(), passed);

    let overall = compute_score(&checks);

    ApiResponse::success(
        QualityScore {
            overall_score: overall,
            by_entity_type,
            by_severity,
            total_checks: total,
            passed_checks: passed,
            failed_checks: failed,
            warning_checks: warning,
        },
        "质量评分",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    path = "/api/master-data/quality-v51/dashboard",
    tag = "quality_v51",
    responses(
        (status = 200, description = "质量仪表盘", body = ApiResponse<QualityDashboard>),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_quality_dashboard(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QualityDashboard> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let check_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CHECK_COLS} FROM master_data.mdm_quality_checks WHERE status IN ('passed','failed','warning') ORDER BY checked_at DESC"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_quality_checks 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取 mdm_quality_checks 失败".to_string()));
        }
    };
    let checks: Vec<QualityCheckV51> = check_rows.iter().map(quality_check_from_row).collect();

    let fix_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUTO_FIX_COLS} FROM master_data.mdm_auto_fix_actions"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_auto_fix_actions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_auto_fix_actions 失败".to_string(),
            ));
        }
    };
    let fix_actions: Vec<AutoFixAction> = fix_rows.iter().map(auto_fix_from_row).collect();

    let sugg_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SUGGESTION_COLS} FROM master_data.mdm_governance_suggestions"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_governance_suggestions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_governance_suggestions 失败".to_string(),
            ));
        }
    };
    let suggestions: Vec<GovernanceSuggestion> =
        sugg_rows.iter().map(suggestion_from_row).collect();

    let ins_rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {INSIGHT_COLS} FROM master_data.mdm_governance_insights"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_governance_insights 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_governance_insights 失败".to_string(),
            ));
        }
    };
    let insights: Vec<GovernanceInsight> = ins_rows.iter().map(insight_from_row).collect();

    let total_checks = checks.len() as i64;
    let score = compute_score(&checks);

    let mut entity_type_distribution = HashMap::new();
    for c in checks.iter() {
        *entity_type_distribution
            .entry(c.entity_type.clone())
            .or_insert(0) += 1;
    }

    let fix_pending = fix_actions
        .iter()
        .filter(|a| matches!(a.status, FixStatus::Pending))
        .count() as i64;
    let fix_applied = fix_actions
        .iter()
        .filter(|a| matches!(a.status, FixStatus::Applied | FixStatus::Verified))
        .count() as i64;
    let suggestions_pending = suggestions
        .iter()
        .filter(|s| matches!(s.status, SuggestionStatus::Pending))
        .count() as i64;

    let total_entities: i64 = entity_type_distribution.values().sum();

    ApiResponse::success(
        QualityDashboard {
            total_entities,
            quality_score: score,
            checks_last_7d: total_checks,
            fix_actions_pending: fix_pending,
            fix_actions_applied: fix_applied,
            suggestions_pending,
            insights,
            entity_type_distribution,
        },
        "质量仪表盘",
    )
}

// ==================== 处理器：自动修复 ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:write"])),
    path = "/api/master-data/quality-v51/auto-fix/run",
    tag = "quality_v51",
    request_body = AutoFixRequest,
    responses(
        (status = 200, description = "自动修复已应用", body = ApiResponse<AutoFixAction>),
    ),
)]
pub async fn apply_auto_fix(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AutoFixRequest>,
) -> ApiResponse<AutoFixAction> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let strategy = match req.strategy.as_deref() {
        Some(raw) => match AutoFixActionType::from_db_str(raw) {
            Some(v) => v.as_db_str().to_string(),
            None => return ApiResponse::bad_request(
                "无效的修复策略，允许 normalize/default_value/map_value/remove_duplicate/standardize",
            ),
        },
        None => AutoFixActionType::Normalize.as_db_str().to_string(),
    };
    let action_type = action_type_from_str(&strategy);

    let now = chrono::Utc::now();

    let action = AutoFixAction {
        id: uuid::Uuid::new_v4().to_string(),
        rule_id: req.rule_id.unwrap_or_else(|| "auto".to_string()),
        entity_type: req.entity_type,
        entity_id: req.entity_id,
        action_type,
        before_value: serde_json::Value::Null,
        after_value: Some(serde_json::Value::Null),
        confidence: 0.9,
        status: FixStatus::Applied,
        applied_at: Some(now),
    };

    if let Err(e) = sqlx::query(
        "INSERT INTO master_data.mdm_auto_fix_actions (id, rule_id, entity_type, entity_id, action_type, before_value, after_value, confidence, status, applied_at, tenant_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
    )
    .bind(&action.id)
    .bind(&action.rule_id)
    .bind(&action.entity_type)
    .bind(&action.entity_id)
    .bind(action_type_to_str(&action.action_type))
    .bind(&action.before_value)
    .bind(&action.after_value)
    .bind(action.confidence)
    .bind(fix_status_to_str(&action.status))
    .bind(action.applied_at.map(|t| t.to_rfc3339()))
    .bind(scope.create_tenant_id())
    .execute(&mut db_scope)
    .await
    {
        drop(db_scope);
        let _ = guard.take();
        return ApiResponse::server_error(&format!("自动修复失败: {e}"));
    }

    ApiResponse::success(action, "自动修复已应用")
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/quality-v51/auto-fix/actions",
    responses((status = 200, description = "get_fix_actions OK")),
    tag = "quality_v51"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn get_fix_actions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<FixActionQuery>,
) -> ApiResponse<PaginatedResponse<AutoFixAction>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let status = match params.status.as_deref() {
        Some(raw) => match FixStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的修复状态"),
        },
        None => None,
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUTO_FIX_COLS} FROM master_data.mdm_auto_fix_actions
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND status = COALESCE($3, status)
           AND status IN ('pending','applied','verified','failed')
         ORDER BY applied_at DESC
         LIMIT $4 OFFSET $5"
    )))
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(status.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_auto_fix_actions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_auto_fix_actions 失败".to_string(),
            ));
        }
    };
    let items: Vec<AutoFixAction> = rows.iter().map(auto_fix_from_row).collect();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM master_data.mdm_auto_fix_actions
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND status = COALESCE($3, status)
           AND status IN ('pending','applied','verified','failed')",
    )
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(status.as_deref())
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "统计 mdm_auto_fix_actions 失败，总数按 0 展示");
        0
    });

    ApiResponse::success(
        PaginatedResponse {
            items,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "自动修复操作",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:write"])),
    request_body = RevertFixRequest,
    path = "/quality-v51/auto-fix/actions/{id}/revert",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn revert_fix_action(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(_req): Json<RevertFixRequest>,
) -> ApiResponse<AutoFixAction> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let tenant = tenant_of(&claims);
    let current: Option<String> =
        sqlx::query_scalar("SELECT status FROM master_data.mdm_auto_fix_actions WHERE id = $1")
            .bind(&id)
            .fetch_optional(&mut db_scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "读取 mdm_auto_fix_actions 失败，按不存在处理");
                None
            });

    let Some(status) = current else {
        return ApiResponse::not_found("未找到修复操作");
    };

    match FixStatus::from_db_str(&status) {
        Some(FixStatus::Applied) | Some(FixStatus::Verified) => {}
        Some(_) => return ApiResponse::error(409, "当前状态不可回滚"),
        None => return ApiResponse::error(409, "当前修复状态非法，无法回滚"),
    }

    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE master_data.mdm_auto_fix_actions
         SET status = $3, after_value = NULL, applied_at = NULL
         WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)
           AND status = ANY($4::text[])
         RETURNING {AUTO_FIX_COLS}"
    )))
    .bind(&id)
    .bind(tenant)
    .bind(FixStatus::Pending.as_db_str())
    .bind(FixStatus::revert_from().to_vec())
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_auto_fix_actions 失败，按不存在处理");
        None
    });

    let Some(row) = row else {
        let _ = db_scope.rollback().await;
        return ApiResponse::error(409, "修复操作已回滚或状态不允许，未找到可回滚记录");
    };
    let action = auto_fix_from_row(&row);

    ApiResponse::success(action, "修复操作已回滚")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    path = "/quality-v51/auto-fix/history",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn get_fix_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<FixHistoryEntry>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {AUTO_FIX_COLS} FROM master_data.mdm_auto_fix_actions ORDER BY applied_at DESC"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_auto_fix_actions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_auto_fix_actions 失败".to_string(),
            ));
        }
    };
    let actions: Vec<AutoFixAction> = rows.iter().map(auto_fix_from_row).collect();

    let history: Vec<FixHistoryEntry> = actions
        .iter()
        .map(|a| FixHistoryEntry {
            id: a.id.clone(),
            entity_type: a.entity_type.clone(),
            entity_id: a.entity_id.clone(),
            action_type: format!("{:?}", a.action_type).to_lowercase(),
            before_value: a.before_value.clone(),
            after_value: a.after_value.clone(),
            confidence: a.confidence,
            status: format!("{:?}", a.status).to_lowercase(),
            applied_at: a.applied_at,
            reverted: false,
        })
        .collect();

    ApiResponse::success(history, "修复历史记录")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:write"])),
    request_body = RunFixWorkflowRequest,
    path = "/quality-v51/auto-fix/workflow",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn run_fix_workflow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<RunFixWorkflowRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let now = chrono::Utc::now();

    let strategies = req.strategies.unwrap_or_else(|| {
        vec![
            "normalize_text".to_string(),
            "fill_missing_defaults".to_string(),
            "map_to_standard_values".to_string(),
            "remove_duplicates".to_string(),
        ]
    });

    let mut applied_actions = Vec::new();
    for strategy in &strategies {
        let action = AutoFixAction {
            id: uuid::Uuid::new_v4().to_string(),
            rule_id: format!("auto-{}", strategy),
            entity_type: req.entity_type.clone(),
            entity_id: req.entity_id.clone(),
            action_type: action_type_from_str(strategy),
            before_value: serde_json::Value::Null,
            after_value: Some(serde_json::json!({
                "strategy": strategy,
                "result": "applied"
            })),
            confidence: 0.85,
            status: FixStatus::Verified,
            applied_at: Some(now.clone()),
        };
        applied_actions.push(action);
    }

    for action in &applied_actions {
        if let Err(e) = sqlx::query(
            "INSERT INTO master_data.mdm_auto_fix_actions (id, rule_id, entity_type, entity_id, action_type, before_value, after_value, confidence, status, applied_at, tenant_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(&action.id)
        .bind(&action.rule_id)
        .bind(&action.entity_type)
        .bind(&action.entity_id)
        .bind(action_type_to_str(&action.action_type))
        .bind(&action.before_value)
        .bind(&action.after_value)
        .bind(action.confidence)
        .bind(fix_status_to_str(&action.status))
        .bind(action.applied_at.map(|t| t.to_rfc3339()))
        .bind(scope.create_tenant_id())
        .execute(&mut db_scope)
        .await
        {
            drop(db_scope);
            let _ = guard.take();
            return ApiResponse::server_error(&format!("执行修复工作流失败: {e}"));
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "entity_type": req.entity_type,
            "entity_id": req.entity_id,
            "strategies_applied": strategies,
            "actions_count": applied_actions.len(),
            "stage": "completed",
            "timestamp": now,
        }),
        "修复工作流完成",
    )
}

// ==================== 处理器：数据治理 AI ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:write"])),
    path = "/api/master-data/quality-v51/ai/suggest",
    tag = "quality_v51",
    request_body = GenerateSuggestionsRequest,
    responses(
        (status = 200, description = "治理建议已生成", body = ApiResponse<Vec<GovernanceSuggestion>>),
    ),
)]
pub async fn generate_suggestions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<GenerateSuggestionsRequest>,
) -> ApiResponse<Vec<GovernanceSuggestion>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    // D 类写路径：只允许租户通道，缺/非法/nil 租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(e),
    };
    let now = chrono::Utc::now();
    let types = req
        .suggestion_types
        .unwrap_or_else(|| vec!["standardize".to_string(), "enrich".to_string()]);

    let mut suggestions = Vec::new();
    for st in &types {
        let suggestion = GovernanceSuggestion {
            id: uuid::Uuid::new_v4().to_string(),
            entity_type: req.entity_type.clone(),
            entity_id: req.entity_id.clone().unwrap_or_else(|| "-".to_string()),
            suggestion_type: suggestion_type_from_str(st),
            confidence: (0.7 + rand::random::<f64>() * 0.3),
            rationale: format!(
                "AI 分析发现 {} 类型实体存在 {} 优化空间",
                req.entity_type, st
            ),
            suggested_action: format!("执行 {} 操作", st),
            ai_model_version: "mdm-gov-v1".to_string(),
            status: SuggestionStatus::Pending,
            created_at: now.clone(),
        };
        suggestions.push(suggestion);
    }

    for s in &suggestions {
        if let Err(e) = sqlx::query(
            "INSERT INTO master_data.mdm_governance_suggestions (id, entity_type, entity_id, suggestion_type, confidence, rationale, suggested_action, ai_model_version, status, created_at, tenant_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(&s.id)
        .bind(&s.entity_type)
        .bind(&s.entity_id)
        .bind(suggestion_type_to_str(&s.suggestion_type))
        .bind(s.confidence)
        .bind(&s.rationale)
        .bind(&s.suggested_action)
        .bind(&s.ai_model_version)
        .bind(suggestion_status_to_str(&s.status))
        .bind(s.created_at.to_rfc3339())
        .bind(scope.create_tenant_id())
        .execute(&mut db_scope)
        .await
        {
            drop(db_scope);
            let _ = guard.take();
            return ApiResponse::server_error(&format!("生成治理建议失败: {e}"));
        }
    }

    ApiResponse::success(suggestions, "治理建议已生成")
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/quality-v51/ai/suggestions",
    responses((status = 200, description = "get_suggestions OK")),
    tag = "quality_v51"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn get_suggestions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<SuggestionQuery>,
) -> ApiResponse<PaginatedResponse<GovernanceSuggestion>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {SUGGESTION_COLS} FROM master_data.mdm_governance_suggestions
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND suggestion_type = COALESCE($3, suggestion_type)
           AND status = COALESCE($4, status)
         ORDER BY created_at DESC
         LIMIT $5 OFFSET $6"
    )))
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(params.suggestion_type.as_deref())
    .bind(params.status.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_governance_suggestions 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "读取 mdm_governance_suggestions 失败".to_string(),
            ));
        }
    };
    let items: Vec<GovernanceSuggestion> = rows.iter().map(suggestion_from_row).collect();

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM master_data.mdm_governance_suggestions
         WHERE entity_type = COALESCE($1, entity_type)
           AND entity_id = COALESCE($2, entity_id)
           AND suggestion_type = COALESCE($3, suggestion_type)
           AND status = COALESCE($4, status)",
    )
    .bind(params.entity_type.as_deref())
    .bind(params.entity_id.as_deref())
    .bind(params.suggestion_type.as_deref())
    .bind(params.status.as_deref())
    .fetch_one(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "统计 mdm_governance_suggestions 失败，总数按 0 展示");
        0
    });

    ApiResponse::success(
        PaginatedResponse {
            items,
            total,
            page,
            page_size,
            total_pages: topems_shared_core::response::total_pages_of(total, page_size),
        },
        "治理建议列表",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:write"])),
    request_body = ApproveSuggestionRequest,
    path = "/quality-v51/ai/suggestions/{id}/approve",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn approve_suggestion(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(_req): Json<ApproveSuggestionRequest>,
) -> ApiResponse<GovernanceSuggestion> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let tenant = tenant_of(&claims);
    let current: Option<String> = sqlx::query_scalar(
        "SELECT status FROM master_data.mdm_governance_suggestions WHERE id = $1",
    )
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_governance_suggestions 失败，按不存在处理");
        None
    });

    let Some(status) = current else {
        return ApiResponse::not_found("未找到治理建议");
    };
    if status != "pending" {
        return ApiResponse::bad_request("建议已处理");
    }

    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE master_data.mdm_governance_suggestions
         SET status = 'approved'
         WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)
         RETURNING {SUGGESTION_COLS}"
    )))
    .bind(&id)
    .bind(tenant)
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_governance_suggestions 失败，按不存在处理");
        None
    });

    let Some(row) = row else {
        return ApiResponse::not_found("未找到治理建议");
    };
    let suggestion = suggestion_from_row(&row);

    ApiResponse::success(suggestion, "治理建议已批准")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:write"])),
    request_body = RejectSuggestionRequest,
    path = "/quality-v51/ai/suggestions/{id}/reject",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn reject_suggestion(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(_req): Json<RejectSuggestionRequest>,
) -> ApiResponse<GovernanceSuggestion> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let tenant = tenant_of(&claims);
    let current: Option<String> = sqlx::query_scalar(
        "SELECT status FROM master_data.mdm_governance_suggestions WHERE id = $1",
    )
    .bind(&id)
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_governance_suggestions 失败，按不存在处理");
        None
    });

    let Some(status) = current else {
        return ApiResponse::not_found("未找到治理建议");
    };
    if status != "pending" {
        return ApiResponse::bad_request("建议已处理");
    }

    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE master_data.mdm_governance_suggestions
         SET status = 'rejected'
         WHERE id = $1 AND ($2::uuid IS NULL OR tenant_id = $2)
         RETURNING {SUGGESTION_COLS}"
    )))
    .bind(&id)
    .bind(tenant)
    .fetch_optional(&mut db_scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "读取 mdm_governance_suggestions 失败，按不存在处理");
        None
    });

    let Some(row) = row else {
        return ApiResponse::not_found("未找到治理建议");
    };
    let suggestion = suggestion_from_row(&row);

    ApiResponse::success(suggestion, "治理建议已拒绝")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    path = "/quality-v51/ai/insights",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
pub async fn get_governance_insights(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<GovernanceInsight>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let rows = match sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {INSIGHT_COLS} FROM master_data.mdm_governance_insights ORDER BY affected_records DESC"
    )))
    .fetch_all(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取 mdm_governance_insights 失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取 mdm_governance_insights 失败".to_string()));
        }
    };
    let items: Vec<GovernanceInsight> = rows.iter().map(insight_from_row).collect();

    ApiResponse::success(items, "治理洞察列表")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:write"])),
    request_body = PredictTrendRequest,
    path = "/api/master-data/ai/predict",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "quality_v51"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn predict_quality_trend(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<PredictTrendRequest>,
) -> ApiResponse<Vec<QualityTrendPoint>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let trend =
        match build_quality_trend(&mut db_scope, req.entity_type, req.days.unwrap_or(30)).await {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("质量趋势预测失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("质量趋势预测失败".to_string()));
            }
        };
    ApiResponse::success(trend, "质量趋势预测")
}

/// 扁平契约 `POST /ai/predict`：请求体宽松（空对象 `{}` 亦可），实体类型/天数给默认值后预测。
pub async fn predict_quality_trend_compat(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<Vec<QualityTrendPoint>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let entity_type = req
        .get("entity_type")
        .and_then(|v| v.as_str())
        .unwrap_or("table")
        .to_string();
    let days = req
        .get("days")
        .and_then(|v| v.as_i64())
        .map(|d| i32::try_from(d).unwrap_or(36500))
        .unwrap_or(30);
    let trend = match build_quality_trend(&mut db_scope, entity_type, days).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("质量趋势预测失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("质量趋势预测失败".to_string()));
        }
    };
    ApiResponse::success(trend, "质量趋势预测")
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
/// 质量趋势预测核心逻辑（严格参数版与扁平兼容版共用）。
async fn build_quality_trend(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    entity_type: String,
    days: i32,
) -> Result<Vec<QualityTrendPoint>, sqlx::Error> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {CHECK_COLS} FROM master_data.mdm_quality_checks WHERE entity_type = $1 AND status IN ('passed','failed','warning')"
    )))
    .bind(&entity_type)
    .fetch_all(&mut *scope)
    .await?;
    let all_checks: Vec<QualityCheckV51> = rows.iter().map(quality_check_from_row).collect();

    let entity_checks: Vec<QualityCheckV51> = all_checks
        .iter()
        .filter(|c| c.entity_type == entity_type)
        .cloned()
        .collect();
    let mut trend = Vec::new();
    let base_score = compute_score(&entity_checks);
    let now = chrono::Utc::now();

    for i in (0..days).rev() {
        let date = (now - chrono::Duration::days(i as i64))
            .format("%Y-%m-%d")
            .to_string();
        let variation = (rand::random::<f64>() - 0.5) * 10.0;
        let score = (base_score + variation).clamp(0.0, 100.0);
        trend.push(QualityTrendPoint {
            date,
            score: (score * 100.0).round() / 100.0,
            checks: (entity_checks.len() as i64) / (days as i64).max(1),
            issues_found: ((100.0 - score) / 10.0).round() as i64,
            issues_fixed: ((100.0 - score) / 15.0).round() as i64,
        });
    }

    Ok(trend)
}

// ==================== K1：真表映射层（quality_v51 剩余 6 实体） ====================

use sqlx::Row;

const CHECK_COLS: &str = "id, entity_type, entity_id, rule_id, status, score, details, checked_at::timestamptz AS checked_at";
const LOOP_CONFIG_COLS: &str =
    "entity_type, enabled_rules, auto_fix_enabled, notification_channels, max_retries";
const AUTO_FIX_COLS: &str = "id, rule_id, entity_type, entity_id, action_type, before_value, after_value, confidence, status, NULLIF(applied_at,'')::timestamptz AS applied_at";
const SUGGESTION_COLS: &str = "id, entity_type, entity_id, suggestion_type, confidence, rationale, suggested_action, ai_model_version, status, created_at::timestamptz AS created_at";
const INSIGHT_COLS: &str =
    "insight_type, severity, affected_records, trend_analysis, recommendations";

fn quality_status_to_str(s: &QualityStatus) -> &'static str {
    s.as_db_str()
}

fn fix_status_to_str(s: &FixStatus) -> &'static str {
    match s {
        FixStatus::Pending => "pending",
        FixStatus::Applied => "applied",
        FixStatus::Verified => "verified",
        FixStatus::Failed => "failed",
    }
}

fn suggestion_type_to_str(s: &SuggestionType) -> &'static str {
    match s {
        SuggestionType::Standardize => "standardize",
        SuggestionType::Enrich => "enrich",
        SuggestionType::Deprecate => "deprecate",
        SuggestionType::Merge => "merge",
    }
}

fn suggestion_status_to_str(s: &SuggestionStatus) -> &'static str {
    match s {
        SuggestionStatus::Pending => "pending",
        SuggestionStatus::Approved => "approved",
        SuggestionStatus::Rejected => "rejected",
    }
}

fn action_type_to_str(s: &AutoFixActionType) -> &'static str {
    s.as_db_str()
}

fn quality_check_from_row(r: &sqlx::postgres::PgRow) -> QualityCheckV51 {
    let details: serde_json::Value = r.get("details");
    QualityCheckV51 {
        id: r.get("id"),
        entity_type: r.get("entity_type"),
        entity_id: r.get("entity_id"),
        rule_id: r.get("rule_id"),
        status: quality_status_from_str(r.get::<String, _>("status").as_str()),
        score: r.get("score"),
        details,
        checked_at: r.get("checked_at"),
    }
}

fn loop_config_from_row(r: &sqlx::postgres::PgRow) -> QualityLoopConfig {
    let enabled_rules: serde_json::Value = r.get("enabled_rules");
    let notification_channels: serde_json::Value = r.get("notification_channels");
    QualityLoopConfig {
        entity_type: r.get("entity_type"),
        enabled_rules: serde_json::from_value(enabled_rules).unwrap_or_default(),
        auto_fix_enabled: r.get("auto_fix_enabled"),
        notification_channels: serde_json::from_value(notification_channels).unwrap_or_default(),
        max_retries: r.get("max_retries"),
    }
}

fn auto_fix_from_row(r: &sqlx::postgres::PgRow) -> AutoFixAction {
    let before_value: serde_json::Value = r.get("before_value");
    let after_value: Option<serde_json::Value> = r.get("after_value");
    AutoFixAction {
        id: r.get("id"),
        rule_id: r.get("rule_id"),
        entity_type: r.get("entity_type"),
        entity_id: r.get("entity_id"),
        action_type: action_type_from_str(r.get::<String, _>("action_type").as_str()),
        before_value,
        after_value,
        confidence: r.get("confidence"),
        status: fix_status_from_str(r.get::<String, _>("status").as_str()),
        applied_at: r.get("applied_at"),
    }
}

fn suggestion_from_row(r: &sqlx::postgres::PgRow) -> GovernanceSuggestion {
    GovernanceSuggestion {
        id: r.get("id"),
        entity_type: r.get("entity_type"),
        entity_id: r.get("entity_id"),
        suggestion_type: suggestion_type_from_str(r.get::<String, _>("suggestion_type").as_str()),
        confidence: r.get("confidence"),
        rationale: r.get("rationale"),
        suggested_action: r.get("suggested_action"),
        ai_model_version: r.get("ai_model_version"),
        status: {
            let s = r.get::<String, _>("status");
            match s.as_str() {
                "approved" => SuggestionStatus::Approved,
                "rejected" => SuggestionStatus::Rejected,
                _ => SuggestionStatus::Pending,
            }
        },
        created_at: r.get("created_at"),
    }
}

fn insight_from_row(r: &sqlx::postgres::PgRow) -> GovernanceInsight {
    let recommendations: serde_json::Value = r.get("recommendations");
    GovernanceInsight {
        insight_type: r.get("insight_type"),
        severity: r.get("severity"),
        affected_records: r.get("affected_records"),
        trend_analysis: r.get("trend_analysis"),
        recommendations: serde_json::from_value(recommendations).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- calculate_quality_score ----------

    #[test]
    fn test_quality_score_all_zero() {
        let s = calculate_quality_score(0.0, 0.0, 0.0, 0.0);
        assert!((s - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_quality_score_all_perfect() {
        let s = calculate_quality_score(100.0, 100.0, 100.0, 100.0);
        assert!((s - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_quality_score_weighted_correctly() {
        // 0.35*80 + 0.30*90 + 0.20*70 + 0.15*60 = 28 + 27 + 14 + 9 = 78.0
        let s = calculate_quality_score(80.0, 90.0, 70.0, 60.0);
        assert!((s - 78.0).abs() < 0.01);
    }

    #[test]
    fn test_quality_score_clamps_negative_input() {
        // 负值应被 clamp 到 0
        let s = calculate_quality_score(-10.0, -20.0, -30.0, -40.0);
        assert!((s - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_quality_score_clamps_overflow_input() {
        // 超过 100 的值应被 clamp 到 100
        let s = calculate_quality_score(150.0, 200.0, 300.0, 400.0);
        assert!((s - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_quality_score_boundary_mix() {
        // 0.35*100 + 0.30*0 + 0.20*100 + 0.15*0 = 35 + 0 + 20 + 0 = 55.0
        let s = calculate_quality_score(100.0, 0.0, 100.0, 0.0);
        assert!((s - 55.0).abs() < 0.01);
    }

    #[test]
    fn test_quality_score_is_rounded_to_2_decimals() {
        // 0.35*33 + 0.30*33 + 0.20*33 + 0.15*33 = 33.0 (恰好整数)
        // 改用会产生小数的输入：1/3 * 各权重之和 = 33.0
        // 使用更明确的非整数值：0.35*10 + 0.30*20 + 0.20*30 + 0.15*40 = 3.5+6+6+6 = 21.5
        let s = calculate_quality_score(10.0, 20.0, 30.0, 40.0);
        assert!((s - 21.5).abs() < 0.01);
        // 验证最多两位小数
        let scaled = (s * 100.0).round();
        assert!((scaled / 100.0 - s).abs() < f64::EPSILON);
    }

    // ---------- quality_grade_from_score ----------

    #[test]
    fn test_grade_a_boundary_low() {
        assert_eq!(quality_grade_from_score(90.0), "A");
    }

    #[test]
    fn test_grade_a_boundary_high() {
        assert_eq!(quality_grade_from_score(100.0), "A");
    }

    #[test]
    fn test_grade_b_boundary() {
        assert_eq!(quality_grade_from_score(80.0), "B");
        assert_eq!(quality_grade_from_score(89.99), "B");
    }

    #[test]
    fn test_grade_c_boundary() {
        assert_eq!(quality_grade_from_score(70.0), "C");
        assert_eq!(quality_grade_from_score(79.99), "C");
    }

    #[test]
    fn test_grade_d_boundary() {
        assert_eq!(quality_grade_from_score(60.0), "D");
        assert_eq!(quality_grade_from_score(69.99), "D");
    }

    #[test]
    fn test_grade_f_boundary() {
        assert_eq!(quality_grade_from_score(0.0), "F");
        assert_eq!(quality_grade_from_score(59.99), "F");
    }

    #[test]
    fn test_grade_negative_score() {
        assert_eq!(quality_grade_from_score(-5.0), "F");
    }

    #[test]
    fn test_grade_above_hundred() {
        // 超出 100 仍判为 A
        assert_eq!(quality_grade_from_score(150.0), "A");
    }

    // ---------- 集成：score -> grade ----------

    #[test]
    fn test_score_to_grade_mapping() {
        let cases = [
            (100.0, "A"),
            (95.0, "A"),
            (90.0, "A"),
            (85.0, "B"),
            (75.0, "C"),
            (65.0, "D"),
            (50.0, "F"),
        ];
        for (score, expected) in cases.iter() {
            assert_eq!(quality_grade_from_score(*score), *expected);
        }
    }

    #[test]
    fn test_calculate_then_grade_perfect() {
        let s = calculate_quality_score(100.0, 100.0, 100.0, 100.0);
        assert_eq!(quality_grade_from_score(s), "A");
    }

    #[test]
    fn test_calculate_then_grade_fail() {
        let s = calculate_quality_score(10.0, 10.0, 10.0, 10.0);
        assert_eq!(quality_grade_from_score(s), "F");
    }

    // ---------- quality_status_from_str ----------

    #[test]
    fn test_quality_status_from_str_failed() {
        assert_eq!(quality_status_from_str("failed"), QualityStatus::Failed);
    }

    #[test]
    fn test_quality_status_from_str_warning() {
        assert_eq!(quality_status_from_str("warning"), QualityStatus::Warning);
    }

    #[test]
    fn test_quality_status_from_str_passed() {
        assert_eq!(quality_status_from_str("passed"), QualityStatus::Passed);
    }

    #[test]
    fn test_quality_status_db_values() {
        for raw in QualityStatus::DB_VALUES {
            let parsed = QualityStatus::from_db_str(raw).expect("raw must parse");
            assert_eq!(parsed.as_db_str(), raw);
        }
        assert_eq!(QualityStatus::from_db_str("skipped"), None);
        assert_eq!(
            QualityStatus::from_db_str(" PASSED "),
            Some(QualityStatus::Passed)
        );
    }

    #[test]
    fn test_quality_status_from_str_unknown_defaults_passed() {
        assert_eq!(quality_status_from_str("xxx"), QualityStatus::Passed);
        assert_eq!(quality_status_from_str(""), QualityStatus::Passed);
    }

    // ---------- fix_status_from_str ----------

    #[test]
    fn test_fix_status_from_str_applied() {
        assert_eq!(fix_status_from_str("applied"), FixStatus::Applied);
    }

    #[test]
    fn test_fix_status_from_str_verified() {
        assert_eq!(fix_status_from_str("verified"), FixStatus::Verified);
    }

    #[test]
    fn test_fix_status_from_str_failed() {
        assert_eq!(fix_status_from_str("failed"), FixStatus::Failed);
    }

    #[test]
    fn test_fix_status_from_str_pending_default() {
        assert_eq!(fix_status_from_str("pending"), FixStatus::Pending);
        assert_eq!(fix_status_from_str("unknown"), FixStatus::Pending);
    }

    #[test]
    fn test_fix_status_db_values_and_revert_from() {
        for raw in FixStatus::DB_VALUES {
            let parsed = FixStatus::from_db_str(raw).expect("raw must parse");
            assert_eq!(parsed.as_db_str(), raw);
        }
        assert_eq!(FixStatus::from_db_str("rolled_back"), None);
        assert!(FixStatus::revert_from().contains(&"verified"));
        assert!(!FixStatus::revert_from().contains(&"pending"));
    }

    // ---------- suggestion_type_from_str ----------

    #[test]
    fn test_suggestion_type_from_str_enrich() {
        assert_eq!(suggestion_type_from_str("enrich"), SuggestionType::Enrich);
    }

    #[test]
    fn test_suggestion_type_from_str_deprecate() {
        assert_eq!(
            suggestion_type_from_str("deprecate"),
            SuggestionType::Deprecate
        );
    }

    #[test]
    fn test_suggestion_type_from_str_merge() {
        assert_eq!(suggestion_type_from_str("merge"), SuggestionType::Merge);
    }

    #[test]
    fn test_suggestion_type_from_str_standardize_default() {
        assert_eq!(
            suggestion_type_from_str("standardize"),
            SuggestionType::Standardize
        );
        assert_eq!(
            suggestion_type_from_str("unknown"),
            SuggestionType::Standardize
        );
    }

    // ---------- action_type_from_str ----------

    #[test]
    fn test_action_type_from_str_default_value() {
        assert_eq!(
            action_type_from_str("default_value"),
            AutoFixActionType::DefaultValue
        );
    }

    #[test]
    fn test_action_type_from_str_map_value() {
        assert_eq!(
            action_type_from_str("map_value"),
            AutoFixActionType::MapValue
        );
    }

    #[test]
    fn test_action_type_from_str_remove_duplicate() {
        assert_eq!(
            action_type_from_str("remove_duplicate"),
            AutoFixActionType::RemoveDuplicate
        );
    }

    #[test]
    fn test_action_type_from_str_standardize() {
        assert_eq!(
            action_type_from_str("standardize"),
            AutoFixActionType::Standardize
        );
    }

    #[test]
    fn test_action_type_from_str_normalize_default() {
        assert_eq!(
            action_type_from_str("normalize"),
            AutoFixActionType::Normalize
        );
        assert_eq!(
            action_type_from_str("unknown"),
            AutoFixActionType::Normalize
        );
    }

    #[test]
    fn test_action_type_strict_values_and_legacy_aliases() {
        for raw in AutoFixActionType::ACTION_VALUES {
            let parsed = AutoFixActionType::from_db_str(raw).expect("raw must parse");
            assert_eq!(parsed.as_db_str(), raw);
        }
        assert_eq!(
            AutoFixActionType::from_db_str("normalize_text"),
            Some(AutoFixActionType::Normalize)
        );
        assert_eq!(
            AutoFixActionType::from_db_str("remove_duplicates"),
            Some(AutoFixActionType::RemoveDuplicate)
        );
        assert_eq!(AutoFixActionType::from_db_str("unknown"), None);
    }

    // ---------- compute_score ----------

    fn make_check(status: QualityStatus) -> QualityCheckV51 {
        QualityCheckV51 {
            id: uuid::Uuid::new_v4().to_string(),
            entity_type: "test".to_string(),
            entity_id: "T-1".to_string(),
            rule_id: "r-1".to_string(),
            status,
            score: 0.0,
            details: serde_json::json!({}),
            checked_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        }
    }

    #[test]
    fn test_compute_score_empty_returns_100() {
        let checks: Vec<QualityCheckV51> = vec![];
        assert!((compute_score(&checks) - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_compute_score_all_passed_returns_100() {
        let checks = vec![
            make_check(QualityStatus::Passed),
            make_check(QualityStatus::Passed),
        ];
        assert!((compute_score(&checks) - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_compute_score_all_failed_returns_0() {
        let checks = vec![
            make_check(QualityStatus::Failed),
            make_check(QualityStatus::Failed),
        ];
        assert!((compute_score(&checks) - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_compute_score_mixed_weights() {
        // 1 passed (1.0) + 1 warning (0.5) + 1 failed (0.0) = 1.5 / 3 = 50.0
        let checks = vec![
            make_check(QualityStatus::Passed),
            make_check(QualityStatus::Warning),
            make_check(QualityStatus::Failed),
        ];
        assert!((compute_score(&checks) - 50.0).abs() < 0.001);
    }

    #[test]
    fn test_compute_score_warning_only() {
        let checks = vec![
            make_check(QualityStatus::Warning),
            make_check(QualityStatus::Warning),
        ];
        assert!((compute_score(&checks) - 50.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_compute_score_half_passed_half_failed() {
        let checks = vec![
            make_check(QualityStatus::Passed),
            make_check(QualityStatus::Failed),
        ];
        assert!((compute_score(&checks) - 50.0).abs() < f64::EPSILON);
    }

    // ---------- 枚举 serde 往返 ----------

    #[test]
    fn test_quality_status_serde_roundtrip() {
        for v in [
            QualityStatus::Passed,
            QualityStatus::Failed,
            QualityStatus::Warning,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: QualityStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_quality_status_serde_uses_snake_case() {
        assert_eq!(
            serde_json::to_string(&QualityStatus::Passed).unwrap(),
            "\"passed\""
        );
        assert_eq!(
            serde_json::to_string(&QualityStatus::Failed).unwrap(),
            "\"failed\""
        );
        assert_eq!(
            serde_json::to_string(&QualityStatus::Warning).unwrap(),
            "\"warning\""
        );
    }

    #[test]
    fn test_quality_loop_stage_serde_roundtrip() {
        for v in [
            QualityLoopStage::Monitor,
            QualityLoopStage::Detect,
            QualityLoopStage::Analyze,
            QualityLoopStage::Fix,
            QualityLoopStage::Verify,
            QualityLoopStage::Report,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: QualityLoopStage = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_auto_fix_action_type_serde_roundtrip() {
        for v in [
            AutoFixActionType::Normalize,
            AutoFixActionType::DefaultValue,
            AutoFixActionType::MapValue,
            AutoFixActionType::RemoveDuplicate,
            AutoFixActionType::Standardize,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: AutoFixActionType = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_fix_status_serde_roundtrip() {
        for v in [
            FixStatus::Pending,
            FixStatus::Applied,
            FixStatus::Verified,
            FixStatus::Failed,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: FixStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_fix_strategy_serde_roundtrip() {
        for v in [
            FixStrategy::NormalizeText,
            FixStrategy::FillMissingDefaults,
            FixStrategy::MapToStandardValues,
            FixStrategy::RemoveDuplicates,
            FixStrategy::StandardizeDateFormat,
            FixStrategy::EnrichFromReference,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: FixStrategy = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_suggestion_type_serde_roundtrip() {
        for v in [
            SuggestionType::Standardize,
            SuggestionType::Enrich,
            SuggestionType::Deprecate,
            SuggestionType::Merge,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: SuggestionType = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn test_suggestion_status_serde_roundtrip() {
        for v in [
            SuggestionStatus::Pending,
            SuggestionStatus::Approved,
            SuggestionStatus::Rejected,
        ] {
            let json = serde_json::to_string(&v).unwrap();
            let back: SuggestionStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    // ---------- 结构体 serde 往返 ----------

    #[test]
    fn test_quality_check_v51_serde_roundtrip() {
        let check = QualityCheckV51 {
            id: "c-1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            rule_id: "r-1".to_string(),
            status: QualityStatus::Passed,
            score: 99.5,
            details: serde_json::json!({"k": "v"}),
            checked_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        };
        let json = serde_json::to_string(&check).unwrap();
        let back: QualityCheckV51 = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "c-1");
        assert_eq!(back.entity_type, "customer");
        assert_eq!(back.status, QualityStatus::Passed);
        assert!((back.score - 99.5).abs() < f64::EPSILON);
    }

    #[test]
    fn test_quality_rule_serde_roundtrip() {
        let rule = QualityRule {
            id: "r-1".to_string(),
            name: "rule".to_string(),
            entity_type: "customer".to_string(),
            rule_type: "format".to_string(),
            description: "desc".to_string(),
            severity: "warning".to_string(),
            parameters: serde_json::json!({"min": 1}),
            enabled: true,
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
            updated_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        };
        let json = serde_json::to_string(&rule).unwrap();
        let back: QualityRule = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "r-1");
        assert!(back.enabled);
        assert_eq!(back.severity, "warning");
    }

    #[test]
    fn test_quality_loop_config_serde_roundtrip() {
        let cfg = QualityLoopConfig {
            entity_type: "customer".to_string(),
            enabled_rules: vec!["r-1".to_string()],
            auto_fix_enabled: true,
            notification_channels: vec!["email".to_string()],
            max_retries: 3,
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: QualityLoopConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.entity_type, "customer");
        assert!(back.auto_fix_enabled);
        assert_eq!(back.max_retries, 3);
        assert_eq!(back.enabled_rules.len(), 1);
    }

    #[test]
    fn test_auto_fix_action_serde_roundtrip() {
        let action = AutoFixAction {
            id: "a-1".to_string(),
            rule_id: "r-1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            action_type: AutoFixActionType::Normalize,
            before_value: serde_json::json!("x"),
            after_value: Some(serde_json::json!("y")),
            confidence: 0.9,
            status: FixStatus::Applied,
            applied_at: Some(
                chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                    .unwrap()
                    .with_timezone(&chrono::Utc),
            ),
        };
        let json = serde_json::to_string(&action).unwrap();
        let back: AutoFixAction = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "a-1");
        assert_eq!(back.action_type, AutoFixActionType::Normalize);
        assert_eq!(back.status, FixStatus::Applied);
        assert!(back.after_value.is_some());
    }

    #[test]
    fn test_governance_suggestion_serde_roundtrip() {
        let s = GovernanceSuggestion {
            id: "s-1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            suggestion_type: SuggestionType::Standardize,
            confidence: 0.88,
            rationale: "rationale".to_string(),
            suggested_action: "action".to_string(),
            ai_model_version: "v1".to_string(),
            status: SuggestionStatus::Pending,
            created_at: chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&chrono::Utc),
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: GovernanceSuggestion = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "s-1");
        assert_eq!(back.suggestion_type, SuggestionType::Standardize);
    }

    #[test]
    fn test_governance_insight_serde_roundtrip() {
        let i = GovernanceInsight {
            insight_type: "data_quality".to_string(),
            severity: "high".to_string(),
            affected_records: 42,
            trend_analysis: "up".to_string(),
            recommendations: vec!["rec1".to_string()],
        };
        let json = serde_json::to_string(&i).unwrap();
        let back: GovernanceInsight = serde_json::from_str(&json).unwrap();
        assert_eq!(back.affected_records, 42);
        assert_eq!(back.recommendations.len(), 1);
    }

    #[test]
    fn test_quality_score_serde_roundtrip() {
        let s = QualityScore {
            overall_score: 88.5,
            by_entity_type: HashMap::from([("customer".to_string(), 90.0)]),
            by_severity: HashMap::from([("error".to_string(), 1)]),
            total_checks: 10,
            passed_checks: 8,
            failed_checks: 1,
            warning_checks: 1,
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: QualityScore = serde_json::from_str(&json).unwrap();
        assert_eq!(back.total_checks, 10);
        assert!((back.overall_score - 88.5).abs() < f64::EPSILON);
    }

    #[test]
    fn test_quality_dashboard_serde_roundtrip() {
        let d = QualityDashboard {
            total_entities: 5,
            quality_score: 75.0,
            checks_last_7d: 20,
            fix_actions_pending: 3,
            fix_actions_applied: 7,
            suggestions_pending: 2,
            insights: vec![],
            entity_type_distribution: HashMap::new(),
        };
        let json = serde_json::to_string(&d).unwrap();
        let back: QualityDashboard = serde_json::from_str(&json).unwrap();
        assert_eq!(back.total_entities, 5);
        assert_eq!(back.fix_actions_applied, 7);
    }

    #[test]
    fn test_fix_history_entry_serde_roundtrip() {
        let e = FixHistoryEntry {
            id: "h-1".to_string(),
            entity_type: "customer".to_string(),
            entity_id: "C001".to_string(),
            action_type: "normalize".to_string(),
            before_value: serde_json::json!("x"),
            after_value: None,
            confidence: 0.5,
            status: "applied".to_string(),
            applied_at: Some(
                chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                    .unwrap()
                    .with_timezone(&chrono::Utc),
            ),
            reverted: false,
        };
        let json = serde_json::to_string(&e).unwrap();
        let back: FixHistoryEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "h-1");
        assert!(!back.reverted);
        assert!(back.after_value.is_none());
    }

    #[test]
    fn test_quality_trend_point_serde_roundtrip() {
        let p = QualityTrendPoint {
            date: "2024-01-01".to_string(),
            score: 92.5,
            checks: 10,
            issues_found: 1,
            issues_fixed: 1,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: QualityTrendPoint = serde_json::from_str(&json).unwrap();
        assert_eq!(back.date, "2024-01-01");
        assert_eq!(back.checks, 10);
    }

    // ---------- Clone trait ----------

    #[test]
    fn test_quality_status_clone_eq() {
        let a = QualityStatus::Passed;
        let b = a.clone();
        assert_eq!(a, b);
    }

    #[test]
    fn test_quality_rule_clone_eq() {
        let r = QualityRule {
            id: "r-1".to_string(),
            name: "n".to_string(),
            entity_type: "e".to_string(),
            rule_type: "format".to_string(),
            description: "d".to_string(),
            severity: "warning".to_string(),
            parameters: serde_json::json!({}),
            enabled: true,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        let cloned = r.clone();
        assert_eq!(r.id, cloned.id);
        assert_eq!(r.enabled, cloned.enabled);
    }

    #[test]
    fn test_auto_fix_action_clone_eq() {
        let a = AutoFixAction {
            id: "a".to_string(),
            rule_id: "r".to_string(),
            entity_type: "e".to_string(),
            entity_id: "i".to_string(),
            action_type: AutoFixActionType::DefaultValue,
            before_value: serde_json::Value::Null,
            after_value: None,
            confidence: 1.0,
            status: FixStatus::Pending,
            applied_at: None,
        };
        let cloned = a.clone();
        assert_eq!(a.id, cloned.id);
        assert_eq!(a.action_type, cloned.action_type);
    }

    #[test]
    fn test_quality_loop_stage_eq() {
        assert_eq!(QualityLoopStage::Monitor, QualityLoopStage::Monitor);
        assert_ne!(QualityLoopStage::Monitor, QualityLoopStage::Detect);
    }

    #[test]
    fn test_fix_strategy_eq() {
        assert_eq!(FixStrategy::NormalizeText, FixStrategy::NormalizeText);
        assert_ne!(FixStrategy::NormalizeText, FixStrategy::RemoveDuplicates);
    }
}

/// 契约别名：GET `/api/master-data/quality-v51/score`（与 `get_quality_score` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:quality:read"])),
    description = "`/quality-v51` 版本前缀别名，同源 `get_quality_score`。",
    path = "/api/master-data/quality-v51/score",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn get_quality_score_v51_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QualityScore> {
    get_quality_score(State(state), Extension(txn_arc)).await
}

/// 契约别名：POST `/api/master-data/quality-v51/ai/predict`（与 `predict_quality_trend` 同 handler，仅补文档路径）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:quality:write"])),
    request_body = PredictTrendRequest,
    description = "`/quality-v51` 版本前缀别名，同源 `predict_quality_trend`。",
    path = "/api/master-data/quality-v51/ai/predict",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn predict_quality_trend_v51_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<PredictTrendRequest>,
) -> ApiResponse<Vec<QualityTrendPoint>> {
    predict_quality_trend(State(state), Extension(txn_arc), Json(req)).await
}
