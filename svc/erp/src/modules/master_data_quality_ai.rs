// ==================== 主数据质量 AI 类型 ====================

use axum::extract::{Json, Path, Query, State};
use serde::Deserialize;

use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

use super::ApiState;

/// 质量风险等级
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityRiskLevel {
    /// 低风险
    Low,
    /// 中风险
    Medium,
    /// 高风险
    High,
    /// 严重风险
    Critical,
}

impl QualityRiskLevel {
    fn from_score(score: f64) -> Self {
        if score >= 85.0 {
            Self::Low
        } else if score >= 70.0 {
            Self::Medium
        } else if score >= 50.0 {
            Self::High
        } else {
            Self::Critical
        }
    }
    fn as_str(&self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

/// 主数据质量 AI 评分（加权多维度）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QualityAiScore {
    pub entity_id: String,
    pub domain: String,
    /// 综合质量分（0-100）
    pub overall_score: f64,
    /// 完整性评分（必填字段填充率）
    pub completeness_score: f64,
    /// 准确性评分（格式/范围校验通过率）
    pub accuracy_score: f64,
    /// 一致性评分（跨字段/跨服务一致性）
    pub consistency_score: f64,
    /// 时效性评分（数据新鲜度）
    pub timeliness_score: f64,
    /// 唯一性评分（重复检测）
    pub uniqueness_score: f64,
    /// 有效性评分（引用完整性 + 业务规则）
    pub validity_score: f64,
    pub risk_level: String,
    pub risk_factors: Vec<String>,
    pub recommendations: Vec<String>,
    pub scored_at: chrono::DateTime<chrono::Utc>,
}

/// 质量异常（Z-Score / IQR / 阈值规则检测）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct QualityAnomaly {
    pub id: String,
    pub entity_id: String,
    pub domain: String,
    /// anomaly_type: z_score / iqr / threshold / null_spike / format_violation
    pub anomaly_type: String,
    /// severity: info / warning / error / critical
    pub severity: String,
    pub description: String,
    pub detected_value: String,
    pub expected_range: String,
    pub confidence: f64,
    pub detected_at: chrono::DateTime<chrono::Utc>,
}

/// 质量预测（基于历史趋势线性回归）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct QualityPrediction {
    pub entity_id: String,
    pub domain: String,
    /// predicted_quality_trend: improving / stable / declining
    pub predicted_quality_trend: String,
    pub predicted_issues: Vec<String>,
    pub confidence: f64,
    pub factors: Vec<String>,
    pub prediction_date: String,
}

// --- 质量 AI 请求/查询类型 ---

#[derive(Debug, Deserialize)]
pub struct BatchScoreRequest {
    pub domain: Option<String>,
    pub entity_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct QualityAnomalyQuery {
    pub domain: Option<String>,
    pub entity_id: Option<String>,
    pub severity: Option<String>,
    pub anomaly_type: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PredictQualityRequest {
    pub horizon_days: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct QualityAiStatsQuery {
    pub domain: Option<String>,
}

/// POST /quality-ai/score/{id} — 单实体质量评分
// 本模块 6 条端点全部在进程内 QualityAiStore（LazyLock）里跑，文件内 sqlx 出现 0 次；
// 评分对象是 build_entity_profiles() 硬编码的 6 域样本（C001/优质客户A 等），
// 评分/异常/预测全是对这些写死样本做算术与线性回归，与库里的主数据无关。
// 现统一诚实 501，模拟算法删除，types 与请求 DTO 保留待整模块下线清理。

const QAI_NOT_IMPLEMENTED: &str = "主数据质量 AI 未接入真实数据：此前评分对象是代码里写死的 6 域实体样本（C001 优质客户A 等），评分/异常检测/趋势预测都是对这些样本做算术与线性回归，结果存进程内 LazyLock，重启即丢；库里没有对应样本表，也没有接 MDM 实体表。";

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality-ai/score/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "实体ID")),
    responses((status = 200, description = "质量 AI（当前未实现）"),(status = 501, description = "硬编码样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn quality_ai_score_entity(
    State(_state): State<ApiState>,
    Path(_entity_id): Path<String>,
) -> ApiResponse<QualityAiScore> {
    ApiResponse::not_implemented(QAI_NOT_IMPLEMENTED)
}

/// POST /quality-ai/batch-score — 批量评分
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/erp/master-data/quality-ai/batch-score",
    tag = "Master Data",
    responses((status = 200, description = "质量 AI（当前未实现）"),(status = 501, description = "硬编码样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn quality_ai_batch_score(
    State(_state): State<ApiState>,
    Json(_req): Json<BatchScoreRequest>,
) -> ApiResponse<Vec<QualityAiScore>> {
    ApiResponse::not_implemented(QAI_NOT_IMPLEMENTED)
}

/// GET /quality-ai/anomalies — 异常列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/master-data/quality-ai/anomalies",
    tag = "MasterDataRefs",
    operation_id = "quality_ai_get_anomalies",
    responses((status = 200, description = "质量 AI（当前未实现）"),(status = 501, description = "硬编码样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn quality_ai_get_anomalies(
    State(_state): State<ApiState>,
    Query(_params): Query<QualityAnomalyQuery>,
) -> ApiResponse<PaginatedResponse<QualityAnomaly>> {
    ApiResponse::not_implemented(QAI_NOT_IMPLEMENTED)
}

/// POST /quality-ai/predict/{id} — 质量预测
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/master-data/quality-ai/predict/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "实体ID")),
    responses((status = 200, description = "质量 AI（当前未实现）"),(status = 501, description = "硬编码样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn quality_ai_predict_quality(
    State(_state): State<ApiState>,
    Path(_entity_id): Path<String>,
    Query(_req): Query<PredictQualityRequest>,
) -> ApiResponse<QualityPrediction> {
    ApiResponse::not_implemented(QAI_NOT_IMPLEMENTED)
}

/// GET /quality-ai/predict/{id} — 质量预测（读写同源，GET 版供前端预测查询）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/master-data/quality-ai/predict/{id}",
    tag = "Master Data",
    params(("id" = String, Path, description = "实体ID")),
    responses((status = 200, description = "质量 AI（当前未实现）"),(status = 501, description = "硬编码样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
pub async fn quality_ai_predict_quality_get(
    _state: axum::extract::State<ApiState>,
    _id: axum::extract::Path<String>,
    _req: axum::extract::Query<PredictQualityRequest>,
) -> ApiResponse<QualityPrediction> {
    ApiResponse::not_implemented(QAI_NOT_IMPLEMENTED)
}

/// GET /quality-ai/stats — 质量 AI 统计
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/master-data/quality-ai/stats",
    tag = "Master Data",
    responses((status = 200, description = "质量 AI（当前未实现）"),(status = 501, description = "硬编码样本 + 内存计算，无真实数据源"),(status = 500, description = "服务内部错误")),
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn quality_ai_get_stats(
    State(_state): State<ApiState>,
    Query(_params): Query<QualityAiStatsQuery>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(QAI_NOT_IMPLEMENTED)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_quality_risk_level_serialization() {
        let level = QualityRiskLevel::Low;
        let json = serde_json::to_value(&level).unwrap();
        assert_eq!(json, "low");
    }

    #[test]
    fn test_quality_risk_level_medium() {
        let level = QualityRiskLevel::Medium;
        let json = serde_json::to_value(&level).unwrap();
        assert_eq!(json, "medium");
    }

    #[test]
    fn test_quality_risk_level_high() {
        let level = QualityRiskLevel::High;
        let json = serde_json::to_value(&level).unwrap();
        assert_eq!(json, "high");
    }

    #[test]
    fn test_quality_risk_level_critical() {
        let level = QualityRiskLevel::Critical;
        let json = serde_json::to_value(&level).unwrap();
        assert_eq!(json, "critical");
    }

    #[test]
    fn test_quality_risk_level_deserialize() {
        let level: QualityRiskLevel = serde_json::from_str("\"high\"").unwrap();
        assert!(matches!(level, QualityRiskLevel::High));
    }

    #[test]
    fn test_quality_ai_score_serialization() {
        let score = QualityAiScore {
            entity_id: "ent1".to_string(),
            domain: "customer".to_string(),
            overall_score: 92.5,
            completeness_score: 95.0,
            accuracy_score: 90.0,
            consistency_score: 93.0,
            timeliness_score: 88.0,
            uniqueness_score: 97.0,
            validity_score: 91.0,
            risk_level: "low".to_string(),
            risk_factors: vec!["时效性偏低".to_string()],
            recommendations: vec!["更新客户联系信息".to_string()],
            scored_at: "2024-01-01T00:00:00Z"
                .parse::<chrono::DateTime<chrono::Utc>>()
                .unwrap(),
        };
        let json = serde_json::to_value(&score).unwrap();
        assert_eq!(json["entity_id"], "ent1");
        assert_eq!(json["domain"], "customer");
        assert_eq!(json["overall_score"], 92.5);
        assert_eq!(json["completeness_score"], 95.0);
        assert_eq!(json["risk_level"], "low");
        assert_eq!(json["risk_factors"][0], "时效性偏低");
    }

    #[test]
    fn test_quality_anomaly_serialization() {
        let anomaly = QualityAnomaly {
            id: "anom1".to_string(),
            entity_id: "ent1".to_string(),
            domain: "customer".to_string(),
            anomaly_type: "z_score".to_string(),
            severity: "warning".to_string(),
            description: "客户名称长度异常".to_string(),
            detected_value: "255".to_string(),
            expected_range: "1-100".to_string(),
            confidence: 0.95,
            detected_at: "2024-01-01T00:00:00Z"
                .parse::<chrono::DateTime<chrono::Utc>>()
                .unwrap(),
        };
        let json = serde_json::to_value(&anomaly).unwrap();
        assert_eq!(json["id"], "anom1");
        assert_eq!(json["anomaly_type"], "z_score");
        assert_eq!(json["severity"], "warning");
        assert_eq!(json["confidence"], 0.95);
    }

    #[test]
    fn test_quality_prediction_serialization() {
        let prediction = QualityPrediction {
            entity_id: "ent1".to_string(),
            domain: "customer".to_string(),
            predicted_quality_trend: "declining".to_string(),
            predicted_issues: vec!["数据时效性下降".to_string()],
            confidence: 0.85,
            factors: vec!["最近30天未更新".to_string()],
            prediction_date: "2024-01-01".to_string(),
        };
        let json = serde_json::to_value(&prediction).unwrap();
        assert_eq!(json["entity_id"], "ent1");
        assert_eq!(json["predicted_quality_trend"], "declining");
        assert_eq!(json["confidence"], 0.85);
        assert_eq!(json["prediction_date"], "2024-01-01");
    }

    #[test]
    fn test_batch_score_request_deserialize() {
        let json = r#"{"domain": "customer", "entity_ids": ["ent1", "ent2"]}"#;
        let request: BatchScoreRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.domain.as_deref(), Some("customer"));
        assert_eq!(request.entity_ids.as_ref().unwrap().len(), 2);
    }

    #[test]
    fn test_quality_anomaly_query_deserialize() {
        let query = "domain=customer&entity_id=ent1&severity=warning&anomaly_type=z_score&page=1&page_size=20";
        let params: QualityAnomalyQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.domain.as_deref(), Some("customer"));
        assert_eq!(params.entity_id.as_deref(), Some("ent1"));
        assert_eq!(params.severity.as_deref(), Some("warning"));
        assert_eq!(params.anomaly_type.as_deref(), Some("z_score"));
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
    }

    #[test]
    fn test_predict_quality_request_deserialize() {
        let json = r#"{"horizon_days": 30}"#;
        let request: PredictQualityRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.horizon_days, Some(30));
    }

    #[test]
    fn test_quality_ai_stats_query_deserialize() {
        let query = "domain=customer";
        let params: QualityAiStatsQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.domain.as_deref(), Some("customer"));
    }
}
