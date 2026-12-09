//! 主数据治理成熟度评估模块（契约类型保留，评估能力待实现）
//!
//! 从 master_data_refs.rs 拆分出来的独立模块（V47.0 AC-19 Part 1）。
//!
//! 历史实现用 `build_synthetic_assessment` 按固定偏移量合成 8 个维度的分数、优劣势与
//! 改进动作，并预置两次「历史评估」供对比演示，与实际主数据治理状态无关。该实现已移除，
//! 4 个端点统一返回 501；类型定义保留以便将来按真实指标（质量规则执行结果、标准覆盖率、
//! 血缘完整度等）落库重新实现。
//!
//! 评估维度：数据质量、数据治理、数据标准、数据生命周期、数据安全、数据集成、数据管家、数据架构
//! 成熟度等级：初始级(1) → 发展级(2) → 定义级(3) → 管理级(4) → 优化级(5)

use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};

use crate::modules::ApiState;
use topems_shared_core::response::ApiResponse;

// ==================== 治理成熟度评估类型 ====================

/// 治理成熟度评估维度
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum MaturityDimension {
    DataQuality,
    DataGovernance,
    DataStandards,
    DataLifecycle,
    DataSecurity,
    DataIntegration,
    DataStewardship,
    DataArchitecture,
}

/// 成熟度等级（1-5 级）
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MaturityLevel {
    Initial,
    Developing,
    Defined,
    Managed,
    Optimizing,
}

/// 单维度评分
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DimensionScore {
    pub dimension: MaturityDimension,
    pub dimension_label: String,
    pub score: f64,
    pub level: MaturityLevel,
    pub level_label: String,
    pub strengths: Vec<String>,
    pub weaknesses: Vec<String>,
    pub improvement_actions: Vec<String>,
}

/// 改进动作
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImprovementAction {
    pub action_id: String,
    pub dimension: MaturityDimension,
    pub dimension_label: String,
    pub priority: String,
    pub description: String,
    pub estimated_effort: String,
    pub expected_impact: String,
    pub timeline: String,
}

/// 成熟度评估结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaturityAssessment {
    pub assessment_id: String,
    pub assessed_at: chrono::DateTime<chrono::Utc>,
    pub dimensions: Vec<DimensionScore>,
    pub overall_score: f64,
    pub overall_level: MaturityLevel,
    pub overall_level_label: String,
    pub recommendations: Vec<String>,
}

/// 两次评估对比结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssessmentComparison {
    pub baseline: MaturityAssessment,
    pub current: MaturityAssessment,
    pub score_delta: f64,
    pub level_delta: i32,
    pub dimension_deltas: Vec<DimensionDelta>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DimensionDelta {
    pub dimension: MaturityDimension,
    pub dimension_label: String,
    pub score_delta: f64,
    pub level_delta: i32,
}

/// 改进计划
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImprovementPlan {
    pub plan_id: String,
    pub generated_at: chrono::DateTime<chrono::Utc>,
    pub actions: Vec<ImprovementAction>,
    pub total_effort: String,
    pub estimated_timeline: String,
    pub expected_overall_score_gain: f64,
}

const MATURITY_NOT_IMPLEMENTED: &str =
    "成熟度评估尚未实现：当前没有可核实的主数据治理指标数据源，请先接入质量规则、标准与血缘的真实统计";

#[derive(Debug, Deserialize)]
pub struct CompareAssessmentsRequest {
    pub baseline_id: String,
    pub current_id: String,
}

// ==================== 成熟度评估 Handlers ====================

/// GET /maturity/assess — 执行全面成熟度评估
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/maturity/assess",
    tag = "Master Data",
    operation_id = "assess_maturity_handler",
    responses(
        (status = 200, description = "OK"),
        (status = 501, description = "成熟度评估尚未实现（无可核实的治理指标数据源）"),
        (status = 500, description = "内部错误"),
    )
)]
pub async fn assess_maturity_handler(
    State(_state): State<ApiState>,
) -> ApiResponse<MaturityAssessment> {
    ApiResponse::not_implemented(MATURITY_NOT_IMPLEMENTED)
}

/// GET /maturity/history — 获取历史评估记录
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/maturity/history",
    tag = "Master Data",
    operation_id = "get_maturity_history_handler",
    responses(
        (status = 200, description = "OK"),
        (status = 501, description = "成熟度评估尚未实现（无可核实的治理指标数据源）"),
        (status = 500, description = "内部错误"),
    )
)]
pub async fn get_maturity_history_handler(
    State(_state): State<ApiState>,
) -> ApiResponse<Vec<MaturityAssessment>> {
    ApiResponse::not_implemented(MATURITY_NOT_IMPLEMENTED)
}

/// POST /maturity/compare — 对比两次评估结果
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/api/erp/master-data-refs/maturity/compare",
    tag = "Master Data",
    operation_id = "compare_assessments_handler",
    responses(
        (status = 200, description = "OK"),
        (status = 501, description = "成熟度评估尚未实现（无可核实的治理指标数据源）"),
        (status = 500, description = "内部错误"),
    )
)]
pub async fn compare_assessments_handler(
    State(_state): State<ApiState>,
    Json(_req): Json<CompareAssessmentsRequest>,
) -> ApiResponse<AssessmentComparison> {
    ApiResponse::not_implemented(MATURITY_NOT_IMPLEMENTED)
}

/// GET /maturity/improvement-plan — 生成改进计划
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data-refs/maturity/improvement-plan",
    tag = "Master Data",
    operation_id = "get_improvement_plan_handler",
    responses(
        (status = 200, description = "OK"),
        (status = 501, description = "成熟度评估尚未实现（无可核实的治理指标数据源）"),
        (status = 500, description = "内部错误"),
    )
)]
pub async fn get_improvement_plan_handler(
    State(_state): State<ApiState>,
) -> ApiResponse<ImprovementPlan> {
    ApiResponse::not_implemented(MATURITY_NOT_IMPLEMENTED)
}
