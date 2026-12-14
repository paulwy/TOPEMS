//! 智能匹配模块
//!
//! 从 master_data_refs.rs 拆分出来的独立模块。
//! 提供主数据实体的智能匹配、重复检测和合并建议功能。
//!
//! 算法：Levenshtein + Jaro-Winkler + 拼音/缩写匹配 + 多字段加权

// 本模块 4 条端点全部在进程内 SmartMatcherStore（LazyLock）里跑，文件内 sqlx 出现 0 次；
// 匹配对象是 build_entity_profiles() 里硬编码的 6 域样本（C001 华信科技、C002 盛达贸易…，
// 电话统一 13800138000、地址统一「北京市朝阳区」、价格统一 99.50），
// 重复组也是对这些样本做 Levenshtein/Jaro-Winkler 相似度算出来的。
// 现统一诚实 501，算法与样本删除，types 与请求 DTO 保留待整模块下线清理。

const MATCH_NOT_IMPLEMENTED: &str = "主数据智能匹配未接入真实数据：此前匹配对象是代码里写死的 6 域样本（C001 华信科技、S001 原材料供应商A 等，电话/地址/价格均为固定值），匹配与重复组都是对这些样本算相似度，结果存进程内 LazyLock，重启即丢；没有查询任何主数据实体表。";

use axum::{extract::Path, extract::Query, extract::State, Json};
use serde::{Deserialize, Serialize};

use crate::modules::ApiState;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

// ==================== 共享实体画像类型 ====================

// ==================== 智能匹配类型 ====================

/// 匹配类型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    Exact,
    Fuzzy,
    Phonetic,
    Abbreviation,
    Synonym,
    Partial,
}

impl MatchType {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Fuzzy => "fuzzy",
            Self::Phonetic => "phonetic",
            Self::Abbreviation => "abbreviation",
            Self::Synonym => "synonym",
            Self::Partial => "partial",
        }
    }
}

/// 单字段匹配详情
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchField {
    pub field_name: String,
    pub source_value: String,
    pub target_value: String,
    pub similarity: f64,
    pub match_type: String,
}

/// 匹配结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchResult {
    pub source_id: String,
    pub target_id: String,
    pub target_name: String,
    pub match_score: f64,
    pub match_fields: Vec<MatchField>,
    pub match_details: String,
    pub confidence: f64,
    pub recommendation: String,
}

/// 重复组
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateGroup {
    pub group_id: String,
    pub domain: String,
    pub entities: Vec<String>,
    pub confidence: f64,
    pub primary_entity_id: String,
    pub merge_recommendation: String,
}

// --- 匹配请求/查询类型 ---

#[derive(Debug, Deserialize)]
pub struct FindMatchesRequest {
    pub domain: Option<String>,
    pub threshold: Option<f64>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct FindDuplicatesQuery {
    pub domain: Option<String>,
    pub min_confidence: Option<f64>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct SuggestMergeRequest {
    pub group_id: String,
    pub primary_entity_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DuplicateGroupsQuery {
    pub domain: Option<String>,
}

// ==================== 智能匹配算法 ====================

// ==================== 智能匹配存储 ====================

// ==================== 智能匹配 handlers ====================

/// POST /matching/find-matches/{id} — 为指定实体查找匹配
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/matching/find-matches/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "实体ID")),
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn matching_find_matches(
    State(_state): State<ApiState>,
    Path(_source_id): Path<String>,
    Json(_req): Json<FindMatchesRequest>,
) -> ApiResponse<Vec<MatchResult>> {
    ApiResponse::not_implemented(MATCH_NOT_IMPLEMENTED)
}

/// GET /matching/duplicates — 重复实体列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/matching/duplicates",
    tag = "MasterDataRefs",
    operation_id = "matching_find_duplicates",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
#[allow(clippy::indexing_slicing)] // 有界循环/显式守卫（len 校验、min 保护、position 定位），索引数学安全
pub async fn matching_find_duplicates(
    State(_state): State<ApiState>,
    Query(_params): Query<FindDuplicatesQuery>,
) -> ApiResponse<PaginatedResponse<MatchResult>> {
    ApiResponse::not_implemented(MATCH_NOT_IMPLEMENTED)
}

/// GET /matching/duplicate-groups — 重复组列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/matching/duplicate-groups",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn matching_get_duplicate_groups(
    State(_state): State<ApiState>,
    Query(_params): Query<DuplicateGroupsQuery>,
) -> ApiResponse<Vec<DuplicateGroup>> {
    ApiResponse::not_implemented(MATCH_NOT_IMPLEMENTED)
}

/// POST /matching/suggest-merge — 合并建议
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/matching/suggest-merge",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "预制样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn matching_suggest_merge(
    State(_state): State<ApiState>,
    Json(_req): Json<SuggestMergeRequest>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(MATCH_NOT_IMPLEMENTED)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_match_type_serialization() {
        let match_type = MatchType::Exact;
        let json = serde_json::to_value(&match_type).unwrap();
        assert_eq!(json, "exact");
    }

    #[test]
    fn test_match_type_fuzzy() {
        let match_type = MatchType::Fuzzy;
        let json = serde_json::to_value(&match_type).unwrap();
        assert_eq!(json, "fuzzy");
    }

    #[test]
    fn test_match_type_phonetic() {
        let match_type = MatchType::Phonetic;
        let json = serde_json::to_value(&match_type).unwrap();
        assert_eq!(json, "phonetic");
    }

    #[test]
    fn test_match_type_deserialize() {
        let match_type: MatchType = serde_json::from_str("\"synonym\"").unwrap();
        assert!(matches!(match_type, MatchType::Synonym));
    }

    #[test]
    fn test_match_field_serialization() {
        let field = MatchField {
            field_name: "name".to_string(),
            source_value: "张三".to_string(),
            target_value: "张叁".to_string(),
            similarity: 0.85,
            match_type: "fuzzy".to_string(),
        };
        let json = serde_json::to_value(&field).unwrap();
        assert_eq!(json["field_name"], "name");
        assert_eq!(json["source_value"], "张三");
        assert_eq!(json["target_value"], "张叁");
        assert_eq!(json["similarity"], 0.85);
        assert_eq!(json["match_type"], "fuzzy");
    }

    #[test]
    fn test_match_result_serialization() {
        let result = MatchResult {
            source_id: "src1".to_string(),
            target_id: "tgt1".to_string(),
            target_name: "目标实体".to_string(),
            match_score: 0.92,
            match_fields: vec![],
            match_details: "高度匹配".to_string(),
            confidence: 0.95,
            recommendation: "merge".to_string(),
        };
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["source_id"], "src1");
        assert_eq!(json["target_id"], "tgt1");
        assert_eq!(json["target_name"], "目标实体");
        assert_eq!(json["match_score"], 0.92);
        assert_eq!(json["confidence"], 0.95);
        assert_eq!(json["recommendation"], "merge");
    }

    #[test]
    fn test_duplicate_group_serialization() {
        let group = DuplicateGroup {
            group_id: "group1".to_string(),
            domain: "customer".to_string(),
            entities: vec!["ent1".to_string(), "ent2".to_string()],
            confidence: 0.88,
            primary_entity_id: "ent1".to_string(),
            merge_recommendation: "自动合并".to_string(),
        };
        let json = serde_json::to_value(&group).unwrap();
        assert_eq!(json["group_id"], "group1");
        assert_eq!(json["domain"], "customer");
        assert_eq!(json["entities"].as_array().unwrap().len(), 2);
        assert_eq!(json["confidence"], 0.88);
        assert_eq!(json["primary_entity_id"], "ent1");
        assert_eq!(json["merge_recommendation"], "自动合并");
    }

    #[test]
    fn test_find_matches_request_deserialize() {
        let json = r#"{"domain": "customer", "threshold": 0.8, "limit": 10}"#;
        let request: FindMatchesRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.domain.as_deref(), Some("customer"));
        assert_eq!(request.threshold, Some(0.8));
        assert_eq!(request.limit, Some(10));
    }

    #[test]
    fn test_find_duplicates_query_deserialize() {
        let query = "domain=customer&min_confidence=0.7&page=1&page_size=20";
        let params: FindDuplicatesQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.domain.as_deref(), Some("customer"));
        assert_eq!(params.min_confidence, Some(0.7));
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
    }

    #[test]
    fn test_suggest_merge_request_deserialize() {
        let json = r#"{"group_id": "group1", "primary_entity_id": "ent1"}"#;
        let request: SuggestMergeRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.group_id, "group1");
        assert_eq!(request.primary_entity_id.as_deref(), Some("ent1"));
    }

    #[test]
    fn test_duplicate_groups_query_deserialize() {
        let query = "domain=customer";
        let params: DuplicateGroupsQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.domain.as_deref(), Some("customer"));
    }
}
