//! V39.0 AC-11: 主数据质量规则引擎
//!
//! 提供质量规则的 CRUD、批量执行质量检查、查询质量报告功能。
//! 支持 6 种规则类型：必填、格式（正则）、范围（min/max）、唯一性、引用完整性、自定义 SQL。
//! 从 master_data_refs.rs 拆分。

use axum::extract::{Extension, Path, Query, State};
use axum::Json;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};

use super::master_data_refs::{MasterDataRef, MasterDataRow};
use super::ApiState;

/// 规则类型枚举
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityRuleType {
    /// 必填
    Required,
    /// 格式校验（正则）
    Format,
    /// 范围校验（min/max）
    Range,
    /// 唯一性
    Uniqueness,
    /// 引用完整性
    Reference,
    /// 自定义 SQL
    Custom,
}

impl QualityRuleType {
    fn from_str(s: &str) -> Self {
        match s {
            "required" => Self::Required,
            "format" => Self::Format,
            "range" => Self::Range,
            "uniqueness" => Self::Uniqueness,
            "reference" => Self::Reference,
            "custom" => Self::Custom,
            other => {
                // 库里出现未知规则类型说明数据脏：静默按 required 处理会让它变成
                // 「全量记录必填缺失」的假问题，至少要留下告警便于排查。
                tracing::warn!("[erp-mdm] 未知的质量规则类型 `{}`，按 required 处理", other);
                Self::Required
            }
        }
    }
    fn as_str(&self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Format => "format",
            Self::Range => "range",
            Self::Uniqueness => "uniqueness",
            Self::Reference => "reference",
            Self::Custom => "custom",
        }
    }
}

/// 规则严重级别
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum QualitySeverity {
    /// 错误（必须修复）
    #[default]
    Error,
    /// 警告
    Warning,
    /// 提示
    Info,
}

impl QualitySeverity {
    fn from_str(s: &str) -> Self {
        match s {
            "error" => Self::Error,
            "warning" => Self::Warning,
            "info" => Self::Info,
            other => {
                tracing::warn!("[erp-mdm] 未知的质量严重级别 `{}`，按 error 处理", other);
                Self::Error
            }
        }
    }
    fn as_str(&self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

/// 质量规则定义
#[derive(Debug, Clone, serde::Serialize)]
pub struct QualityRule {
    pub id: uuid::Uuid,
    pub name: String,
    pub description: String,
    pub domain: String,
    pub field_name: String,
    pub rule_type: QualityRuleType,
    pub severity: QualitySeverity,
    pub config: serde_json::Value,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// 质量检查结果
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QualityIssue {
    pub rule_id: uuid::Uuid,
    pub rule_name: String,
    pub master_data_id: String,
    pub field_name: String,
    pub current_value: Option<String>,
    pub expected: String,
    pub severity: QualitySeverity,
    /// 自动修复建议
    pub suggestion: Option<String>,
}

/// 质量报告
#[derive(Debug, Clone, serde::Serialize)]
pub struct QualityReport {
    pub id: uuid::Uuid,
    pub domain: Option<String>,
    pub total_checked: u64,
    pub total_issues: u64,
    pub errors: u64,
    pub warnings: u64,
    pub info: u64,
    pub issues: Vec<QualityIssue>,
    pub generated_at: chrono::DateTime<chrono::Utc>,
}

// --- 请求/查询类型 ---

#[derive(Debug, Deserialize)]
pub struct CreateQualityRuleRequest {
    pub name: String,
    pub description: Option<String>,
    pub domain: String,
    pub field_name: String,
    pub rule_type: QualityRuleType,
    pub severity: Option<QualitySeverity>,
    pub config: Option<serde_json::Value>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateQualityRuleRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub domain: Option<String>,
    pub field_name: Option<String>,
    pub rule_type: Option<QualityRuleType>,
    pub severity: Option<QualitySeverity>,
    pub config: Option<serde_json::Value>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct ListQualityRulesQuery {
    pub domain: Option<String>,
    pub is_active: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RunQualityCheckRequest {
    pub domain: Option<String>,
    pub rule_ids: Option<Vec<uuid::Uuid>>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct QualityReportQuery {
    pub domain: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

const QUALITY_RULE_COLUMNS: &str =
    "id, name, description, domain, field_name, rule_type, severity, config, is_active, created_at, updated_at";

// --- 内部辅助 ---

fn quality_rule_from_row(row: &sqlx::postgres::PgRow) -> Result<QualityRule, sqlx::Error> {
    use sqlx::Row;
    let rule_type_str: String = row.try_get("rule_type")?;
    let severity_str: String = row.try_get("severity")?;
    Ok(QualityRule {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        domain: row.try_get("domain")?,
        field_name: row.try_get("field_name")?,
        rule_type: QualityRuleType::from_str(&rule_type_str),
        severity: QualitySeverity::from_str(&severity_str),
        config: row.try_get("config")?,
        is_active: row.try_get("is_active")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
fn quality_report_from_row(row: &sqlx::postgres::PgRow) -> Result<QualityReport, sqlx::Error> {
    use sqlx::Row;
    let issues_val: serde_json::Value = row.try_get("issues")?;
    let issues: Vec<QualityIssue> = match serde_json::from_value(issues_val) {
        Ok(v) => v,
        Err(e) => {
            // 历史报告可能是旧格式。这里的取舍是「留一条 error 日志 + 明细降级为空集」，
            // 让看板继续出数，同时把故障留在日志里可查；明细为空时不要据此判定「零问题」，
            // total_issues/errors/warnings 仍以库列（total_issues 等）为准，不由本函数推算。
            tracing::error!("[erp-mdm] 质量报告 issues 反序列化失败: {}", e);
            Vec::new()
        }
    };
    Ok(QualityReport {
        id: row.try_get("id")?,
        domain: row.try_get("domain")?,
        total_checked: row.try_get::<i64, _>("total_checked")? as u64,
        total_issues: row.try_get::<i64, _>("total_issues")? as u64,
        errors: row.try_get::<i64, _>("errors")? as u64,
        warnings: row.try_get::<i64, _>("warnings")? as u64,
        info: row.try_get::<i64, _>("info")? as u64,
        issues,
        generated_at: row.try_get("generated_at")?,
    })
}

/// 从 MasterDataRef 中按字段名提取值
fn get_record_field(record: &MasterDataRef, field_name: &str) -> Option<String> {
    match field_name {
        "master_data_id" => Some(record.master_data_id.clone()),
        "tenant_id" => Some(record.tenant_id.clone()),
        "domain" => Some(record.domain.clone()),
        "code" => Some(record.code.clone()),
        "name" => record.name.clone(),
        "status" => Some(record.status.clone()),
        "source_service" => Some(record.source_service.clone()),
        "local_entity_type" => record.local_entity_type.clone(),
        "local_entity_id" => record.local_entity_id.clone(),
        _ => None,
    }
}

/// 校验 SQL 标识符（防注入）
fn is_valid_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !s.chars().next().map(|c| c.is_numeric()).unwrap_or(false)
}

/// 质量规则可作用的字段白名单，必须与 [`get_record_field`] 的支持范围一致。
///
/// 规则落到白名单外的字段上时 `get_record_field` 恒返回 `None`：Required 规则会把
/// 全部记录误报成缺失，Format/Range 规则则永远不命中，属于静默误判。因此写入
/// 规则时直接拒绝未知字段，而不是等执行阶段产出假问题。
const SUPPORTED_QUALITY_FIELDS: [&str; 9] = [
    "master_data_id",
    "tenant_id",
    "domain",
    "code",
    "name",
    "status",
    "source_service",
    "local_entity_type",
    "local_entity_id",
];

fn validate_rule_field(field_name: &str) -> Result<(), String> {
    if SUPPORTED_QUALITY_FIELDS.contains(&field_name) {
        Ok(())
    } else {
        Err(format!(
            "不支持的校验字段 `{}`，可选：{}",
            field_name,
            SUPPORTED_QUALITY_FIELDS.join(", ")
        ))
    }
}

/// 去掉首尾空白后要求非空（规则名称/业务域/字段名共用）
fn normalize_rule_text(value: &str, label: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(format!("{}不能为空", label))
    } else {
        Ok(trimmed.to_string())
    }
}

/// 取 SQL 的首个标识符词（跳过前导空白与 `(`），用于判断语句类型。
fn leading_keyword(sql_lower: &str) -> Option<&str> {
    let start = sql_lower.find(|c: char| c.is_ascii_alphanumeric() || c == '_')?;
    let rest = &sql_lower[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

/// 按「完整标识符词」判断是否出现禁用关键字。
///
/// 原实现直接 `lower.contains("update")`，会把列名 `updated_at` / `deleted_at` /
/// `created_at` 当成写操作，导致带软删或时间过滤的合法只读规则在执行期被判非法。
fn contains_forbidden_keyword(sql_lower: &str, keywords: &[&str]) -> bool {
    let mut word = String::new();
    for ch in sql_lower.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            word.push(ch);
        } else if !word.is_empty() {
            if keywords.contains(&word.as_str()) {
                return true;
            }
            word.clear();
        }
    }
    if !word.is_empty() && keywords.contains(&word.as_str()) {
        return true;
    }
    false
}

/// 自定义规则 SQL 的最低限度只读形态校验
///
/// 作用范围只有「形态」这一层：首词必须是 SELECT/WITH、去掉尾部一个分号后不得再有
/// 分号（挡多语句）、不得出现写操作/DDL 关键字（按完整标识符词匹配，所以
/// `deleted_at` / `created_at` 这类列名不会被误杀）。
///
/// 它**不是**「已封住任意 SQL 入口」的沙箱：`WITH x AS (...) SELECT ...` 里调用
/// 副作用函数（如 `pg_terminate_backend`）、`SELECT ... INTO`、`copy` 之外的
/// 危险函数等都不在这一层判据内。真正的护栏是执行角色只有只读权限；
/// 这一层只负责把明显非 SELECT 的文本提前挡掉，避免把误配当规则跑。
fn is_read_only_query(sql: &str) -> bool {
    let trimmed = sql.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() || trimmed.contains(';') {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    // 首词必须是 select / with：用完整词判断，避免 `selectivity` 这类标识符混过
    if !matches!(leading_keyword(&lower), Some("select") | Some("with")) {
        return false;
    }
    const FORBIDDEN: [&str; 11] = [
        "insert", "update", "delete", "drop", "alter", "truncate", "grant", "create", "copy",
        "call", "vacuum",
    ];
    !contains_forbidden_keyword(&lower, &FORBIDDEN)
}

// --- CRUD handlers ---

/// V39.0 AC-11: 创建质量规则
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/api/erp/master-data-refs/quality-rules",
    tag = "Master Data",
    operation_id = "create_quality_rule",
    responses((status = 200, description = "OK")),
)]
pub async fn create_quality_rule(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateQualityRuleRequest>,
) -> ApiResponse<QualityRule> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let name = match normalize_rule_text(&req.name, "规则名称") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let domain = match normalize_rule_text(&req.domain, "业务域") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let field_name = match normalize_rule_text(&req.field_name, "校验字段") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if let Err(msg) = validate_rule_field(&field_name) {
        return ApiResponse::bad_request(&msg);
    }
    let id = uuid::Uuid::new_v4();
    let now = chrono::Utc::now();
    let description = req.description.unwrap_or_default();
    let severity = req.severity.unwrap_or_default();
    let config = req.config.unwrap_or(serde_json::json!({}));
    let is_active = req.is_active.unwrap_or(true);

    let result = sqlx::query(
        only_own_schema_query!("erp", r#"INSERT INTO erp.erp_master_data_quality_rules
           (id, name, description, domain, field_name, rule_type, severity, config, is_active, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)"#),
    )
    .bind(id)
    .bind(&name)
    .bind(&description)
    .bind(&domain)
    .bind(&field_name)
    .bind(req.rule_type.as_str())
    .bind(severity.as_str())
    .bind(&config)
    .bind(is_active)
    .bind(now)
    .bind(now)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(_) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                QualityRule {
                    id,
                    name,
                    description,
                    domain,
                    field_name,
                    rule_type: req.rule_type,
                    severity,
                    config,
                    is_active,
                    created_at: now,
                    updated_at: now,
                },
                "质量规则创建成功",
            )
        }
        Err(e) => {
            tracing::warn!("[erp-mdm] 创建质量规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("创建质量规则失败", e))
        }
    }
}

/// V39.0 AC-11: 列出质量规则（支持 domain 过滤 + 分页）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/quality-rules",
    tag = "Master Data",
    operation_id = "list_quality_rules",
    params(ListQualityRulesQuery),
    responses((status = 200, description = "OK")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn list_quality_rules(
    State(_state): State<ApiState>,
    Query(params): Query<ListQualityRulesQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<QualityRule>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let domain = params
        .domain
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());

    // 软删过滤是必须的：此前列表不带 deleted_at 条件，已删除的规则仍会出现在列表里，
    // 前端还能继续「编辑/删除」一条已删规则。total 也不能用 items.len()，那是当页条数。
    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        r#"SELECT COUNT(*)::bigint FROM erp.erp_master_data_quality_rules
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR domain = $1)
             AND ($2::bool IS NULL OR is_active = $2)"#
    ))
    .bind(domain)
    .bind(params.is_active)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(total) => total,
        Err(e) => {
            tracing::error!("[erp-mdm] 统计质量规则失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询质量规则失败", e));
        }
    };

    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {QUALITY_RULE_COLUMNS} FROM erp.erp_master_data_quality_rules \
         WHERE deleted_at IS NULL \
           AND ($1::text IS NULL OR domain = $1) \
           AND ($2::bool IS NULL OR is_active = $2) \
         ORDER BY created_at DESC, id DESC LIMIT $3 OFFSET $4"
    )))
    .bind(domain)
    .bind(params.is_active)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match rows {
        Ok(rows) => {
            let mut items = Vec::with_capacity(rows.len());
            for row in &rows {
                match quality_rule_from_row(row) {
                    Ok(rule) => items.push(rule),
                    Err(e) => {
                        tracing::error!("[erp-mdm] 解析质量规则失败: {}", e);
                        return ApiResponse::from(TopemsError::internal("解析质量规则失败", e));
                    }
                }
            }
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "质量规则列表",
            )
        }
        Err(e) => {
            tracing::error!("[erp-mdm] 查询质量规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询质量规则失败", e))
        }
    }
}
/// V39.0 AC-11: 获取质量规则详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/quality-rules/{rule_id}",
    tag = "Master Data",
    operation_id = "get_quality_rule",
    responses((status = 200, description = "OK")),
)]
pub async fn get_quality_rule(
    State(_state): State<ApiState>,
    Path(rule_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QualityRule> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let rid = match uuid::Uuid::parse_str(&rule_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的规则 ID"),
    };

    let sql = format!(
        "SELECT {} FROM erp.erp_master_data_quality_rules WHERE deleted_at IS NULL AND id = $1",
        QUALITY_RULE_COLUMNS
    );
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(rid)
        .fetch_optional(&mut **txn)
        .await
    {
        Ok(Some(row)) => match quality_rule_from_row(&row) {
            Ok(rule) => ApiResponse::success(rule, "质量规则详情"),
            Err(e) => {
                tracing::warn!("[erp-mdm] 解析质量规则失败: {}", e);
                ApiResponse::from(TopemsError::internal("解析规则失败", e))
            }
        },
        Ok(None) => ApiResponse::not_found("未找到质量规则"),
        Err(e) => {
            tracing::warn!("[erp-mdm] 查询质量规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询失败", e))
        }
    }
}

/// V39.0 AC-11: 更新质量规则
#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/api/erp/master-data-refs/quality-rules/{rule_id}",
    tag = "Master Data",
    operation_id = "update_quality_rule",
    responses((status = 200, description = "OK")),
)]
pub async fn update_quality_rule(
    State(_state): State<ApiState>,
    Path(rule_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateQualityRuleRequest>,
) -> ApiResponse<QualityRule> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let rid = match uuid::Uuid::parse_str(&rule_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的规则 ID"),
    };

    // 先查询现有规则
    let sql_select = format!(
        "SELECT {} FROM erp.erp_master_data_quality_rules WHERE deleted_at IS NULL AND id = $1",
        QUALITY_RULE_COLUMNS
    );
    let existing = match sqlx::query(sqlx::AssertSqlSafe(sql_select))
        .bind(rid)
        .fetch_optional(&mut **txn)
        .await
    {
        Ok(Some(row)) => quality_rule_from_row(&row),
        Ok(None) => return ApiResponse::not_found("未找到质量规则"),
        Err(e) => {
            tracing::warn!("[erp-mdm] 查询质量规则失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询失败", e));
        }
    };

    let existing = match existing {
        Ok(r) => r,
        Err(e) => return ApiResponse::from(TopemsError::internal("解析失败", e)),
    };

    let now = chrono::Utc::now();
    let name = req.name.unwrap_or(existing.name);
    let description = req.description.unwrap_or(existing.description);
    let domain = req.domain.unwrap_or(existing.domain);
    let field_name = req.field_name.unwrap_or(existing.field_name);
    let rule_type = req.rule_type.unwrap_or(existing.rule_type);
    let severity = req.severity.unwrap_or(existing.severity);
    let config = req.config.unwrap_or(existing.config);
    let is_active = req.is_active.unwrap_or(existing.is_active);

    // 与创建同口径校验：空白名称/域/字段名、以及白名单外的字段都会让规则
    // 在执行阶段静默失效（恒不命中或全量误报），这里直接拒绝。
    let name = match normalize_rule_text(&name, "规则名称") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let domain = match normalize_rule_text(&domain, "业务域") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let field_name = match normalize_rule_text(&field_name, "校验字段") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if let Err(msg) = validate_rule_field(&field_name) {
        return ApiResponse::bad_request(&msg);
    }

    let result = sqlx::query(only_own_schema_query!(
        "erp",
        r#"UPDATE erp.erp_master_data_quality_rules
           SET name = $1, description = $2, domain = $3, field_name = $4,
               rule_type = $5, severity = $6, config = $7, is_active = $8, updated_at = $9
           WHERE id = $10 AND deleted_at IS NULL"#
    ))
    .bind(&name)
    .bind(&description)
    .bind(&domain)
    .bind(&field_name)
    .bind(rule_type.as_str())
    .bind(severity.as_str())
    .bind(&config)
    .bind(is_active)
    .bind(now)
    .bind(rid)
    .execute(&mut **txn)
    .await;

    match result {
        // 查询命中但 UPDATE 落空，说明规则在两条语句之间被软删了：按 404 处理，
        // 避免「更新成功」的假象。
        Ok(res) if res.rows_affected() == 0 => ApiResponse::not_found("未找到质量规则"),
        Ok(_) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                QualityRule {
                    id: rid,
                    name,
                    description,
                    domain,
                    field_name,
                    rule_type,
                    severity,
                    config,
                    is_active,
                    created_at: existing.created_at,
                    updated_at: now,
                },
                "质量规则更新成功",
            )
        }
        Err(e) => {
            tracing::warn!("[erp-mdm] 更新质量规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新失败", e))
        }
    }
}

/// V39.0 AC-11: 删除质量规则
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/api/erp/master-data-refs/quality-rules/{rule_id}",
    tag = "Master Data",
    operation_id = "delete_quality_rule",
    responses((status = 200, description = "OK")),
)]
pub async fn delete_quality_rule(
    State(_state): State<ApiState>,
    Path(rule_id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let rid = match uuid::Uuid::parse_str(&rule_id) {
        Ok(u) => u,
        Err(_) => return ApiResponse::bad_request("无效的规则 ID"),
    };

    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.erp_master_data_quality_rules SET deleted_at = NOW() \
         WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(rid)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(res) => {
            if res.rows_affected() == 0 {
                ApiResponse::not_found("未找到质量规则")
            } else {
                if let Some(t) = guard.take() {
                    if let Err(e) = t.commit().await {
                        tracing::error!("事务提交失败: {}", e);
                        return ApiResponse::server_error("事务提交失败");
                    }
                }
                ApiResponse::success(
                    serde_json::json!({ "rule_id": rule_id, "deleted": true }),
                    "质量规则删除成功",
                )
            }
        }
        Err(e) => {
            tracing::warn!("[erp-mdm] 删除质量规则失败: {}", e);
            ApiResponse::from(TopemsError::internal("删除失败", e))
        }
    }
}

// --- 规则执行引擎 ---

/// V39.0 AC-11: 批量执行质量检查
///
/// 查询 erp_master_data_refs → 对每条记录应用匹配规则 → 收集问题 → 生成并持久化报告
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/master-data-refs/quality-check",
    tag = "Master Data",
    operation_id = "run_quality_check",
    responses((status = 200, description = "OK")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn run_quality_check(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RunQualityCheckRequest>,
) -> ApiResponse<QualityReport> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    // 1. 加载规则。SQL 故障必须向上报错：此前加载失败会降级成空规则，
    //    上层再把「空规则」当「无匹配规则」回 404，真实故障被掩盖成业务状态。
    let rules = match load_quality_rules(
        txn,
        &state.db,
        req.domain.as_deref(),
        req.rule_ids.as_deref(),
    )
    .await
    {
        Ok(rules) => rules,
        Err(e) => return ApiResponse::from(e),
    };
    if rules.is_empty() {
        return ApiResponse::not_found("未找到匹配的质量规则");
    }

    // 2. 加载主数据记录（排除软删与已销毁）
    let records = match load_records_for_quality(txn, &state.db, req.domain.as_deref()).await {
        Ok(records) => records,
        Err(e) => return ApiResponse::from(e),
    };

    // 3. 逐条规则执行校验
    let mut all_issues = Vec::new();
    for rule in &rules {
        if !rule.is_active {
            continue;
        }
        match execute_rule(txn, &state.db, rule, &records).await {
            Ok(issues) => all_issues.extend(issues),
            Err(e) => {
                tracing::error!("[erp-mdm] 质量规则 {} 执行失败: {}", rule.id, e);
                return ApiResponse::from(e);
            }
        }
    }

    // 4. 统计并构建报告
    let errors = all_issues
        .iter()
        .filter(|i| matches!(i.severity, QualitySeverity::Error))
        .count() as u64;
    let warnings = all_issues
        .iter()
        .filter(|i| matches!(i.severity, QualitySeverity::Warning))
        .count() as u64;
    let info = all_issues
        .iter()
        .filter(|i| matches!(i.severity, QualitySeverity::Info))
        .count() as u64;

    let report = QualityReport {
        id: uuid::Uuid::new_v4(),
        domain: req.domain.clone(),
        total_checked: records.len() as u64,
        total_issues: all_issues.len() as u64,
        errors,
        warnings,
        info,
        issues: all_issues,
        generated_at: chrono::Utc::now(),
    };

    // 5. 持久化报告
    let issues_json = serde_json::to_value(&report.issues).unwrap_or(serde_json::json!([]));
    let total_checked = records.len() as u64;
    let total_issues = report.total_issues;
    let persisted = sqlx::query(only_own_schema_query!(
        "erp",
        r#"INSERT INTO erp.erp_master_data_quality_reports
           (id, domain, total_checked, total_issues, errors, warnings, info, issues, generated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)"#
    ))
    .bind(report.id)
    .bind(&report.domain)
    .bind(report.total_checked as i64)
    .bind(report.total_issues as i64)
    .bind(report.errors as i64)
    .bind(report.warnings as i64)
    .bind(report.info as i64)
    .bind(&issues_json)
    .bind(report.generated_at)
    .execute(&mut **txn)
    .await;

    if let Err(e) = persisted {
        tracing::error!("质量报告持久化失败: {}", e);
        return ApiResponse::from(TopemsError::internal("质量报告持久化失败", e));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        report,
        &format!(
            "质量检查完成：检查 {} 条记录，发现 {} 个问题",
            total_checked, total_issues
        ),
    )
}

/// V39.0 AC-11: 查询质量报告（分页 + domain 过滤）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/quality-report",
    tag = "Master Data",
    operation_id = "get_quality_report",
    params(QualityReportQuery),
    responses((status = 200, description = "OK")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_quality_report(
    State(_state): State<ApiState>,
    Query(params): Query<QualityReportQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<QualityReport>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let domain = params
        .domain
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty());

    // 报告表在 20261007000004 补了 deleted_at：不过滤会把撤销掉的报告继续展示；
    // total 也不能用 items.len()（那是当页条数）。
    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "erp",
        r#"SELECT COUNT(*)::bigint FROM erp.erp_master_data_quality_reports
           WHERE deleted_at IS NULL AND ($1::text IS NULL OR domain = $1)"#
    ))
    .bind(domain)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(total) => total,
        Err(e) => {
            tracing::error!("[erp-mdm] 统计质量报告失败: {}", e);
            return ApiResponse::from(TopemsError::internal("质量报告统计失败", e));
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "erp",
        r#"SELECT id, domain, total_checked, total_issues, errors, warnings, info, issues, generated_at
           FROM erp.erp_master_data_quality_reports
           WHERE deleted_at IS NULL AND ($1::text IS NULL OR domain = $1)
           ORDER BY generated_at DESC, id DESC
           LIMIT $2 OFFSET $3"#
    ))
    .bind(domain)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match rows {
        Ok(rows) => {
            let mut items = Vec::with_capacity(rows.len());
            for row in &rows {
                match quality_report_from_row(row) {
                    Ok(report) => items.push(report),
                    Err(e) => {
                        // 跳过坏行会让 total 与实际条数不一致，也会把故障藏起来，直接报错。
                        tracing::error!("[erp-mdm] 质量报告行解析失败: {}", e);
                        return ApiResponse::from(TopemsError::internal("质量报告解析失败", e));
                    }
                }
            }
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "质量报告列表",
            )
        }
        Err(e) => {
            tracing::error!("[erp-mdm] 查询质量报告失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询质量报告失败", e))
        }
    }
}
// --- 内部执行逻辑 ---

/// 加载质量规则（按 domain 过滤，或按 rule_ids 指定）
/// 加载质量规则（按 rule_ids 或 domain 过滤，其余情况取全部启用规则）
///
/// 失败必须向上传播：此前 `scope_with` 失败或 SQL 报错都返回空列表，上层又把
/// 「空规则」当「无匹配规则」回 404，真实故障被掩盖成业务状态。
async fn load_quality_rules(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    domain: Option<&str>,
    rule_ids: Option<&[uuid::Uuid]>,
) -> Result<Vec<QualityRule>, TopemsError> {
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| TopemsError::internal("获取租户作用域失败", e))?;
    let domain = domain.map(str::trim).filter(|d| !d.is_empty());

    let rows = if let Some(ids) = rule_ids {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let placeholders: Vec<String> = (1..=ids.len()).map(|i| format!("${}", i)).collect();
        // 整条语句只能有一处 WHERE：原实现把 `deleted_at IS NULL` 写进 sql_base，
        // 再拼一段 `WHERE ...`，生成 `... WHERE deleted_at IS NULL WHERE ...` 语法
        // 错误，导致所有质量检查 100% 返回「未找到匹配的质量规则」。
        let sql = format!(
            "SELECT {} FROM erp.erp_master_data_quality_rules \
             WHERE deleted_at IS NULL AND id IN ({})",
            QUALITY_RULE_COLUMNS,
            placeholders.join(", ")
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
        for id in ids {
            query = query.bind(id);
        }
        query
            .fetch_all(&mut scope)
            .await
            .map_err(|e| TopemsError::internal("加载质量规则失败", e))?
    } else if let Some(d) = domain {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {} FROM erp.erp_master_data_quality_rules \
             WHERE deleted_at IS NULL AND is_active = TRUE AND domain = $1",
            QUALITY_RULE_COLUMNS
        )))
        .bind(d)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| TopemsError::internal("加载质量规则失败", e))?
    } else {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {} FROM erp.erp_master_data_quality_rules \
             WHERE deleted_at IS NULL AND is_active = TRUE",
            QUALITY_RULE_COLUMNS
        )))
        .fetch_all(&mut scope)
        .await
        .map_err(|e| TopemsError::internal("加载质量规则失败", e))?
    };

    // 解析失败的行不能静默丢弃：少一条规则就是一批漏检，必须让调用方看到 500。
    let mut rules = Vec::with_capacity(rows.len());
    for row in &rows {
        rules.push(
            quality_rule_from_row(row).map_err(|e| TopemsError::internal("解析质量规则失败", e))?,
        );
    }
    Ok(rules)
}

/// 单次质量检查最多扫描的主数据记录数
const MAX_QUALITY_CHECK_RECORDS: i64 = 50_000;

/// 加载主数据记录用于质量检查（排除软删与已销毁）
///
/// 扫描量设上限，避免一次检查把整张主数据表读进内存（域内几十万行会直接打爆
/// 请求内存与超时预算）；触顶时告警，提示按 domain 缩小范围分批检查。
async fn load_records_for_quality(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    domain: Option<&str>,
) -> Result<Vec<MasterDataRef>, TopemsError> {
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| TopemsError::internal("获取租户作用域失败", e))?;
    let domain = domain.map(str::trim).filter(|d| !d.is_empty());
    let rows = sqlx::query_as::<_, MasterDataRow>(only_own_schema_query!(
        "erp",
        r#"SELECT * FROM erp.erp_master_data_refs
           WHERE deleted_at IS NULL AND status <> 'destroyed'
             AND ($1::text IS NULL OR domain = $1)
           ORDER BY master_data_id
           LIMIT $2"#
    ))
    .bind(domain)
    .bind(MAX_QUALITY_CHECK_RECORDS)
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::internal("加载主数据记录失败", e))?;

    let loaded = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    if loaded >= MAX_QUALITY_CHECK_RECORDS {
        tracing::warn!(
            "[erp-mdm] 质量检查记录数达到上限 {}，本次仅检查前 {} 条（建议按 domain 分批）",
            MAX_QUALITY_CHECK_RECORDS,
            MAX_QUALITY_CHECK_RECORDS
        );
    }
    Ok(rows.into_iter().map(Into::into).collect())
}

/// 根据 rule_type 执行不同校验
async fn execute_rule(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    rule: &QualityRule,
    records: &[MasterDataRef],
) -> Result<Vec<QualityIssue>, TopemsError> {
    match rule.rule_type {
        QualityRuleType::Required => Ok(check_required(rule, records)),
        QualityRuleType::Format => Ok(check_format(rule, records)),
        QualityRuleType::Range => Ok(check_range(rule, records)),
        QualityRuleType::Uniqueness => Ok(check_uniqueness(txn, rule, records).await),
        QualityRuleType::Reference => check_reference(txn, db, rule, records).await,
        QualityRuleType::Custom => check_custom_sql(txn, db, rule, records).await,
    }
}
/// Required: 字段必填校验
pub fn check_required(rule: &QualityRule, records: &[MasterDataRef]) -> Vec<QualityIssue> {
    let default_value = rule.config.get("default_value").and_then(|v| v.as_str());
    records
        .iter()
        .filter_map(|r| {
            let val = get_record_field(r, &rule.field_name);
            // 纯空白不是有效值：原实现用 is_empty()，`"  "` 会被当成已填。
            let is_empty = val.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true);
            if is_empty {
                Some(QualityIssue {
                    rule_id: rule.id,
                    rule_name: rule.name.clone(),
                    master_data_id: r.master_data_id.clone(),
                    field_name: rule.field_name.clone(),
                    current_value: val,
                    expected: default_value
                        .map(|d| format!("非空值（建议默认: {}）", d))
                        .unwrap_or_else(|| "非空值".to_string()),
                    severity: rule.severity.clone(),
                    suggestion: default_value.map(|d| format!("填充默认值: {}", d)),
                })
            } else {
                None
            }
        })
        .collect()
}

/// Format: 格式校验（正则）
pub fn check_format(rule: &QualityRule, records: &[MasterDataRef]) -> Vec<QualityIssue> {
    let pattern = match rule.config.get("pattern").and_then(|v| v.as_str()) {
        Some(p) => p,
        None => return vec![],
    };
    let re = match regex::Regex::new(pattern) {
        Ok(re) => re,
        Err(e) => {
            tracing::warn!("[erp-mdm] 质量规则 {} 正则无效: {}", rule.id, e);
            return vec![];
        }
    };
    records
        .iter()
        .filter_map(|r| {
            let val = get_record_field(r, &rule.field_name);
            match &val {
                Some(v) if !v.is_empty() => {
                    if !re.is_match(v) {
                        Some(QualityIssue {
                            rule_id: rule.id,
                            rule_name: rule.name.clone(),
                            master_data_id: r.master_data_id.clone(),
                            field_name: rule.field_name.clone(),
                            current_value: val,
                            expected: format!("符合正则: {}", pattern),
                            severity: rule.severity.clone(),
                            suggestion: Some(format!("格式化以符合 {}", pattern)),
                        })
                    } else {
                        None
                    }
                }
                _ => None,
            }
        })
        .collect()
}

/// Range: 范围校验（min/max）
pub fn check_range(rule: &QualityRule, records: &[MasterDataRef]) -> Vec<QualityIssue> {
    let min = rule.config.get("min").and_then(|v| v.as_f64());
    let max = rule.config.get("max").and_then(|v| v.as_f64());
    records
        .iter()
        .filter_map(|r| {
            let val = get_record_field(r, &rule.field_name);
            let num = val.as_ref().and_then(|v| v.parse::<f64>().ok())?;
            let too_low = min.map(|m| num < m).unwrap_or(false);
            let too_high = max.map(|m| num > m).unwrap_or(false);
            if !too_low && !too_high {
                return None;
            }
            let range_str = match (min, max) {
                (Some(lo), Some(hi)) => format!("[{}, {}]", lo, hi),
                (Some(lo), None) => format!(">= {}", lo),
                (None, Some(hi)) => format!("<= {}", hi),
                _ => "范围内".to_string(),
            };
            let suggested = if too_low {
                min.map(|m| m.to_string())
            } else if too_high {
                max.map(|m| m.to_string())
            } else {
                Some(num.to_string())
            };
            Some(QualityIssue {
                rule_id: rule.id,
                rule_name: rule.name.clone(),
                master_data_id: r.master_data_id.clone(),
                field_name: rule.field_name.clone(),
                current_value: val,
                expected: range_str.clone(),
                severity: rule.severity.clone(),
                suggestion: Some(format!("调整值到 {}", range_str)),
            })
            .map(|mut issue| {
                if let Some(ref s) = suggested {
                    issue.suggestion = Some(format!("调整值到 {}（建议: {}）", issue.expected, s));
                }
                issue
            })
        })
        .collect()
}

/// Uniqueness: 唯一性校验（检查 records 集合内的重复值）
#[allow(clippy::indexing_slicing)] // 有界循环/显式守卫（len 校验、min 保护、position 定位），索引数学安全
async fn check_uniqueness(
    _txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    rule: &QualityRule,
    records: &[MasterDataRef],
) -> Vec<QualityIssue> {
    use std::collections::HashMap;
    let mut value_map: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, r) in records.iter().enumerate() {
        if let Some(val) = get_record_field(r, &rule.field_name) {
            if !val.is_empty() {
                value_map.entry(val).or_default().push(i);
            }
        }
    }
    let mut issues = Vec::new();
    for (val, indices) in &value_map {
        if indices.len() > 1 {
            for &i in indices {
                let r = &records[i];
                let suffix = &r.master_data_id[..r.master_data_id.len().min(8)];
                issues.push(QualityIssue {
                    rule_id: rule.id,
                    rule_name: rule.name.clone(),
                    master_data_id: r.master_data_id.clone(),
                    field_name: rule.field_name.clone(),
                    current_value: Some(val.clone()),
                    expected: "唯一值".to_string(),
                    severity: rule.severity.clone(),
                    suggestion: Some(format!("添加后缀以保持唯一性，如: {}-{}", val, suffix)),
                });
            }
        }
    }
    issues
}

/// Reference: 引用完整性校验
///
/// config 需包含 ref_table 和 ref_column，校验字段值在被引用表中是否存在
async fn check_reference(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    rule: &QualityRule,
    records: &[MasterDataRef],
) -> Result<Vec<QualityIssue>, TopemsError> {
    let ref_table = match rule.config.get("ref_table").and_then(|v| v.as_str()) {
        Some(t) => t,
        None => return Ok(vec![]),
    };
    let ref_column = match rule.config.get("ref_column").and_then(|v| v.as_str()) {
        Some(c) => c,
        None => return Ok(vec![]),
    };
    if !is_valid_identifier(ref_table) || !is_valid_identifier(ref_column) {
        tracing::warn!("[erp-mdm] 引用规则 {} 的表/列名无效", rule.id);
        return Ok(vec![]);
    }
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| TopemsError::internal("获取租户作用域失败", e))?;
    let sql = format!(
        "SELECT 1 FROM {} WHERE {} = $1 LIMIT 1",
        ref_table, ref_column
    );
    let mut issues = Vec::new();
    for r in records {
        let val = match get_record_field(r, &rule.field_name) {
            Some(v) if !v.is_empty() => v,
            _ => continue,
        };
        // 逐条探测（N+1）是既有产品口径：查询失败按「值不存在」记问题，注释即约定。
        let exists: Option<i32> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(&val)
            .fetch_optional(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, field = %rule.field_name, value = %val, "校验值存在性查询失败，将按值不存在记为问题");
                None
            });
        if exists.is_none() {
            issues.push(QualityIssue {
                rule_id: rule.id,
                rule_name: rule.name.clone(),
                master_data_id: r.master_data_id.clone(),
                field_name: rule.field_name.clone(),
                current_value: Some(val.clone()),
                expected: format!("在 {}.{} 中存在", ref_table, ref_column),
                severity: rule.severity.clone(),
                suggestion: Some(format!(
                    "清除引用或创建 {}.{}={} 的被引用记录",
                    ref_table, ref_column, val
                )),
            });
        }
    }
    Ok(issues)
}
/// Custom: 自定义 SQL 校验
///
/// config 需包含 sql，SQL 应返回 master_data_id 列（违反规则的记录 ID）
async fn check_custom_sql(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    rule: &QualityRule,
    records: &[MasterDataRef],
) -> Result<Vec<QualityIssue>, TopemsError> {
    let sql_text = match rule.config.get("sql").and_then(|v| v.as_str()) {
        Some(s) => s.trim(),
        None => return Ok(vec![]),
    };
    if !is_read_only_query(sql_text) {
        // 库里存的 SQL 会被直接执行，等于任意 SQL 入口；拦下后必须报错而不是
        // 静默跳过，否则规则配错会表现为「检查通过」。
        return Err(TopemsError::ValidationFailed(format!(
            "自定义规则 {} 的 SQL 仅允许单条只读 SELECT/WITH 查询",
            rule.id
        )));
    }
    let suggestion = rule
        .config
        .get("suggestion")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| TopemsError::internal("获取租户作用域失败", e))?;
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql_text))
        .fetch_all(&mut scope)
        .await
        .map_err(|e| TopemsError::internal("自定义规则 SQL 执行失败", e))?;
    use sqlx::Row;
    let violating_ids: std::collections::HashSet<String> = rows
        .iter()
        .filter_map(|r| r.try_get::<String, _>("master_data_id").ok())
        .collect();
    let issues: Vec<QualityIssue> = records
        .iter()
        .filter_map(|r| {
            if violating_ids.contains(&r.master_data_id) {
                Some(QualityIssue {
                    rule_id: rule.id,
                    rule_name: rule.name.clone(),
                    master_data_id: r.master_data_id.clone(),
                    field_name: rule.field_name.clone(),
                    current_value: get_record_field(r, &rule.field_name),
                    expected: "满足自定义规则".to_string(),
                    severity: rule.severity.clone(),
                    suggestion: suggestion.clone(),
                })
            } else {
                None
            }
        })
        .collect();
    Ok(issues)
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    #[test]
    fn test_quality_rule_type_serialization() {
        let rule_type = QualityRuleType::Required;
        let json = serde_json::to_value(&rule_type).unwrap();
        assert_eq!(json, "required");
    }

    #[test]
    fn test_quality_rule_type_format() {
        let rule_type = QualityRuleType::Format;
        let json = serde_json::to_value(&rule_type).unwrap();
        assert_eq!(json, "format");
    }

    #[test]
    fn test_quality_rule_type_range() {
        let rule_type = QualityRuleType::Range;
        let json = serde_json::to_value(&rule_type).unwrap();
        assert_eq!(json, "range");
    }

    #[test]
    fn test_quality_rule_type_uniqueness() {
        let rule_type = QualityRuleType::Uniqueness;
        let json = serde_json::to_value(&rule_type).unwrap();
        assert_eq!(json, "uniqueness");
    }

    #[test]
    fn test_quality_rule_type_reference() {
        let rule_type = QualityRuleType::Reference;
        let json = serde_json::to_value(&rule_type).unwrap();
        assert_eq!(json, "reference");
    }

    #[test]
    fn test_quality_rule_type_custom() {
        let rule_type = QualityRuleType::Custom;
        let json = serde_json::to_value(&rule_type).unwrap();
        assert_eq!(json, "custom");
    }

    #[test]
    fn test_quality_rule_type_deserialize() {
        let json = r#""format""#;
        let rule_type: QualityRuleType = serde_json::from_str(json).unwrap();
        assert!(matches!(rule_type, QualityRuleType::Format));
    }

    #[test]
    fn test_quality_severity_default() {
        let severity = QualitySeverity::default();
        assert!(matches!(severity, QualitySeverity::Error));
    }

    #[test]
    fn test_quality_severity_serialization() {
        let severity = QualitySeverity::Error;
        let json = serde_json::to_value(&severity).unwrap();
        assert_eq!(json, "error");
    }

    #[test]
    fn test_quality_severity_warning() {
        let severity = QualitySeverity::Warning;
        let json = serde_json::to_value(&severity).unwrap();
        assert_eq!(json, "warning");
    }

    #[test]
    fn test_quality_severity_info() {
        let severity = QualitySeverity::Info;
        let json = serde_json::to_value(&severity).unwrap();
        assert_eq!(json, "info");
    }

    #[test]
    fn test_quality_severity_deserialize() {
        let json = r#""warning""#;
        let severity: QualitySeverity = serde_json::from_str(json).unwrap();
        assert!(matches!(severity, QualitySeverity::Warning));
    }

    #[test]
    fn supported_quality_fields_all_readable_by_get_record_field() {
        // 白名单与 get_record_field 是两处手写清单，必须自证一致：
        // 白名单里每个字段都要能被 get_record_field 取到值，否则规则落到该字段上
        // 会被创建接口放行、执行期却恒取 None（Required 全量误报 / Format 永不命中）。
        let record = MasterDataRef {
            master_data_id: "md-1".to_string(),
            tenant_id: "t-1".to_string(),
            domain: "customer".to_string(),
            code: "C001".to_string(),
            name: Some("华东客户".to_string()),
            status: "active".to_string(),
            source_service: "crm".to_string(),
            local_entity_type: Some("customer".to_string()),
            local_entity_id: Some("e-1".to_string()),
            last_synced_at: Utc::now(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            archived_at: None,
            archived_by: None,
            archive_reason: None,
            destroy_scheduled_at: None,
            destroy_reason: None,
            destroy_scheduled_by: None,
            destroyed_at: None,
            destroyed_by: None,
        };
        for field in SUPPORTED_QUALITY_FIELDS {
            assert!(
                get_record_field(&record, field).is_some(),
                "白名单字段 {field} 在 get_record_field 里取不到值，两处清单已漂移"
            );
        }
        assert!(get_record_field(&record, "not_a_field").is_none());
    }

    #[test]
    fn test_quality_rule_serialization() {
        let rule = QualityRule {
            id: Uuid::nil(),
            name: "必填校验".to_string(),
            description: "校验名称字段必填".to_string(),
            domain: "customer".to_string(),
            field_name: "name".to_string(),
            rule_type: QualityRuleType::Required,
            severity: QualitySeverity::Error,
            config: serde_json::json!({}),
            is_active: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let json = serde_json::to_value(&rule).unwrap();
        assert_eq!(json["name"], "必填校验");
        assert_eq!(json["domain"], "customer");
        assert_eq!(json["field_name"], "name");
        assert_eq!(json["rule_type"], "required");
        assert_eq!(json["severity"], "error");
        assert_eq!(json["is_active"], true);
    }

    #[test]
    fn test_quality_issue_serialization() {
        let issue = QualityIssue {
            rule_id: Uuid::nil(),
            rule_name: "必填校验".to_string(),
            master_data_id: "md1".to_string(),
            field_name: "name".to_string(),
            current_value: None,
            expected: "非空".to_string(),
            severity: QualitySeverity::Error,
            suggestion: Some("请填写名称".to_string()),
        };
        let json = serde_json::to_value(&issue).unwrap();
        assert_eq!(json["rule_name"], "必填校验");
        assert_eq!(json["master_data_id"], "md1");
        assert_eq!(json["field_name"], "name");
        assert_eq!(json["expected"], "非空");
        assert_eq!(json["severity"], "error");
        assert_eq!(json["suggestion"], "请填写名称");
    }

    #[test]
    fn test_quality_issue_with_value() {
        let issue = QualityIssue {
            rule_id: Uuid::nil(),
            rule_name: "格式校验".to_string(),
            master_data_id: "md2".to_string(),
            field_name: "email".to_string(),
            current_value: Some("invalid-email".to_string()),
            expected: "有效邮箱格式".to_string(),
            severity: QualitySeverity::Warning,
            suggestion: None,
        };
        let json = serde_json::to_value(&issue).unwrap();
        assert_eq!(json["current_value"], "invalid-email");
        assert_eq!(json["severity"], "warning");
        assert!(json["suggestion"].is_null());
    }

    fn sample_record(name: Option<&str>) -> MasterDataRef {
        let now = Utc::now();
        MasterDataRef {
            master_data_id: "md-1".to_string(),
            tenant_id: Uuid::nil().to_string(),
            domain: "customer".to_string(),
            code: "C-1".to_string(),
            name: name.map(str::to_string),
            status: "active".to_string(),
            source_service: "crm".to_string(),
            local_entity_type: None,
            local_entity_id: None,
            last_synced_at: now,
            created_at: now,
            updated_at: now,
            archived_at: None,
            archived_by: None,
            archive_reason: None,
            destroy_scheduled_at: None,
            destroy_reason: None,
            destroy_scheduled_by: None,
            destroyed_at: None,
            destroyed_by: None,
        }
    }

    fn required_name_rule() -> QualityRule {
        QualityRule {
            id: Uuid::nil(),
            name: "名称必填".to_string(),
            description: String::new(),
            domain: "customer".to_string(),
            field_name: "name".to_string(),
            rule_type: QualityRuleType::Required,
            severity: QualitySeverity::Error,
            config: serde_json::json!({}),
            is_active: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn test_check_required_treats_blank_as_missing() {
        let rule = required_name_rule();
        // 纯空白不是有效值：原实现用 is_empty()，`"   "` 会被当成已填。
        assert_eq!(
            check_required(&rule, &[sample_record(Some("   "))]).len(),
            1
        );
        assert_eq!(check_required(&rule, &[sample_record(None)]).len(), 1);
        assert!(check_required(&rule, &[sample_record(Some("张三"))]).is_empty());
    }

    #[test]
    fn test_validate_rule_field_accepts_supported_only() {
        for field in SUPPORTED_QUALITY_FIELDS {
            assert!(validate_rule_field(field).is_ok(), "{field} 应被支持");
        }
        let err = validate_rule_field("email").unwrap_err();
        assert!(err.contains("email"), "错误信息应点名非法字段: {err}");
    }

    #[test]
    fn test_normalize_rule_text_trims_and_rejects_blank() {
        assert_eq!(
            normalize_rule_text("  customer ", "业务域").unwrap(),
            "customer"
        );
        assert!(normalize_rule_text("   ", "业务域").is_err());
    }

    #[test]
    fn test_is_read_only_query_accepts_select_and_with() {
        assert!(is_read_only_query("SELECT master_data_id FROM erp.t"));
        assert!(is_read_only_query("  select master_data_id from erp.t;  "));
        assert!(is_read_only_query(
            "WITH bad AS (SELECT master_data_id FROM erp.t) SELECT * FROM bad"
        ));
    }

    #[test]
    fn test_is_read_only_query_allows_lifecycle_columns() {
        // 列名里含 create/update/delete 子串的合法只读查询不能被当成写操作
        assert!(is_read_only_query(
            "SELECT master_data_id FROM erp.t WHERE deleted_at IS NULL AND created_at > now()"
        ));
        assert!(is_read_only_query(
            "SELECT updated_at, created_by FROM erp.t ORDER BY updated_at DESC"
        ));
    }

    #[test]
    fn test_is_read_only_query_rejects_writes_and_multi_statement() {
        assert!(!is_read_only_query("UPDATE erp.t SET name = 'x'"));
        assert!(!is_read_only_query("DELETE FROM erp.t"));
        assert!(!is_read_only_query("DROP TABLE erp.t"));
        // 分号拼多语句必须拦下（去掉尾部一个分号后仍含分号）
        assert!(!is_read_only_query("SELECT 1; DROP TABLE erp.t"));
        assert!(!is_read_only_query(""));
        // 首词不是 select/with 的变体仍要拦下
        assert!(!is_read_only_query("INSERT INTO erp.t VALUES (1)"));
        assert!(!is_read_only_query("TRUNCATE erp.t"));
    }
}
