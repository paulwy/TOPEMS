// ==================== 自动分类类型 ====================

// 本模块 6 条端点全部在进程内 AutoClassifierStore（LazyLock）里跑，文件内 sqlx 出现 0 次；
// 分类树是 build_preset_categories() 写死的（客户/供应商/物料/员工/科目/组织及其子类），
// 规则是 build_preset_rules() 写死的，被分类对象是 matching 模块里那批硬编码样本，
// 学到的规则也只 push 进内存 Vec。
// 现统一诚实 501，预制分类树/规则与打分删除，types 与请求 DTO 保留待整模块下线清理。

const CLASSIFY_NOT_IMPLEMENTED: &str = "主数据自动分类未接入真实数据：此前分类树与规则是代码里写死的（客户/供应商/物料/员工/科目/组织），被分类对象是硬编码样本，学到的规则只存在进程内 LazyLock，重启即丢；没有查询任何分类表或实体表。";

use axum::extract::{Json, Path, Query, State};
use serde::Deserialize;

use topems_shared_core::response::ApiResponse;

use super::ApiState;

/// 分类结果
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassificationResult {
    pub entity_id: String,
    pub domain: String,
    pub suggested_category: String,
    pub category_path: String,
    pub confidence: f64,
    pub alternative_categories: Vec<String>,
    pub features_used: Vec<String>,
    pub reasoning: String,
}

/// 分类类别
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub domain: String,
    pub description: String,
    pub keywords: Vec<String>,
    pub rules: Vec<String>,
    pub entity_count: i64,
}

/// 分类规则
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassificationRule {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub conditions: Vec<String>,
    pub category_id: String,
    pub priority: i32,
    pub confidence: f64,
    pub enabled: bool,
    pub learned: bool,
}

/// 分类模型
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassificationModel {
    pub categories: Vec<Category>,
    pub rules: Vec<ClassificationRule>,
    pub accuracy: f64,
    pub trained_at: chrono::DateTime<chrono::Utc>,
    pub training_samples: i64,
}

// --- 分类请求/查询类型 ---

#[derive(Debug, Deserialize)]
pub struct BatchClassifyRequest {
    pub domain: Option<String>,
    pub entity_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct ListCategoriesQuery {
    pub domain: Option<String>,
    pub parent_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LearnRuleRequest {
    pub name: String,
    pub domain: String,
    pub conditions: Vec<String>,
    pub category_id: String,
    pub priority: Option<i32>,
    pub confidence: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct ClassificationStatsQuery {
    pub domain: Option<String>,
}

// ==================== 自动分类算法 ====================

// ==================== 自动分类存储 ====================

// ==================== 自动分类 handlers ====================

/// POST /classification/classify/{id} — 分类单个实体
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/classification/classify/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "实体ID")),
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn classification_classify_entity(
    State(_state): State<ApiState>,
    Path(_entity_id): Path<String>,
) -> ApiResponse<ClassificationResult> {
    ApiResponse::not_implemented(CLASSIFY_NOT_IMPLEMENTED)
}

/// POST /classification/batch-classify — 批量分类
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/classification/batch-classify",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn classification_batch_classify(
    State(_state): State<ApiState>,
    Json(_req): Json<BatchClassifyRequest>,
) -> ApiResponse<Vec<ClassificationResult>> {
    ApiResponse::not_implemented(CLASSIFY_NOT_IMPLEMENTED)
}

/// GET /classification/suggest-tags/{id} — 标签推荐
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/classification/suggest-tags/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "实体ID")),
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn classification_suggest_tags(
    State(_state): State<ApiState>,
    Path(_entity_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CLASSIFY_NOT_IMPLEMENTED)
}

/// GET /classification/categories — 分类类别列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/classification/categories",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn classification_list_categories(
    State(_state): State<ApiState>,
    Query(_params): Query<ListCategoriesQuery>,
) -> ApiResponse<Vec<Category>> {
    ApiResponse::not_implemented(CLASSIFY_NOT_IMPLEMENTED)
}

/// POST /classification/learn-rule — 学习新规则
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/classification/learn-rule",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn classification_learn_rule(
    State(_state): State<ApiState>,
    Json(_req): Json<LearnRuleRequest>,
) -> ApiResponse<ClassificationRule> {
    ApiResponse::not_implemented(CLASSIFY_NOT_IMPLEMENTED)
}

/// GET /classification/stats — 分类统计
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/classification/stats",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn classification_get_stats(
    State(_state): State<ApiState>,
    Query(_params): Query<ClassificationStatsQuery>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(CLASSIFY_NOT_IMPLEMENTED)
}
