//! DSH Agent 性能监控 API 处理器
//!
//! 提供性能指标查询、Prometheus 指标导出等 REST API 端点。

use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::dsh::agent::performance::{ExecutionMetrics, ToolMetrics};
use topems_shared_core::response::ApiResponse;
use crate::shared::AppState;

// ============================================================================
// 响应类型
// ============================================================================

/// 性能指标响应
#[derive(Debug, Serialize, Deserialize)]
pub struct PerformanceMetricsResponse {
    /// 执行指标
    pub execution: ExecutionMetrics,
    /// 工具指标
    pub tools: Vec<ToolMetrics>,
    /// 历史记录数量
    pub history_size: usize,
}

// 响应信封统一走 topems_shared_core（`{code, success, data, message, timestamp}`）。
//
// 历史：这里曾自定义 `ApiResponse { code: i32, message, data }`，用 `code: 0` 表示成功。
// 与全站 `code: u16`（200 成功）、`success: bool` 两套口径并存，前端统一解包器按
// `success` 判断，导致本模块四个端点在页面上始终被当作失败。现改为共享信封。

// ============================================================================
// API 处理器
// ============================================================================

/// 获取性能指标
///
/// GET /dsh/agent/performance/metrics
#[utoipa::path(
    security(("BearerAuth" = ["ai:read"])),
    get,
    path = "/api/ai/dsh/agent/performance/metrics",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn get_performance_metrics(State(state): State<AppState>) -> ApiResponse<PerformanceMetricsResponse> {
    info!("获取 DSH Agent 性能指标");

    // 检查性能监控器是否可用
    let monitor = match &state.dsh_agent_performance_monitor {
        Some(m) => m,
        None => return ApiResponse::unavailable("性能监控未启用"),
    };

    // 获取指标
    let execution = monitor.get_metrics();
    let tools = monitor.get_tool_metrics();
    let history_size = monitor.history_size();

    let response = PerformanceMetricsResponse {
        execution,
        tools,
        history_size,
    };

    ApiResponse::success(response, "获取性能指标成功")
}

/// 导出 Prometheus 格式指标
///
/// GET /dsh/agent/performance/prometheus
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ai:read"])),
    path = "/dsh/agent/performance/prometheus",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn export_prometheus_metrics(State(state): State<AppState>) -> impl IntoResponse {
    info!("导出 DSH Agent Prometheus 指标");

    // 检查性能监控器是否可用
    let monitor = match &state.dsh_agent_performance_monitor {
        Some(m) => m,
        None => {
            return (
                StatusCode::OK,
                "# Performance monitor not enabled\n".to_string(),
            )
                .into_response();
        }
    };

    // 导出 Prometheus 格式指标
    let metrics = monitor.export_prometheus_metrics();

    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        metrics,
    )
        .into_response()
}

/// 重置性能指标
///
/// POST /dsh/agent/performance/reset
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/dsh/agent/performance/reset",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn reset_performance_metrics(State(state): State<AppState>) -> ApiResponse<serde_json::Value> {
    info!("重置 DSH Agent 性能指标");

    // 检查性能监控器是否可用
    let monitor = match &state.dsh_agent_performance_monitor {
        Some(m) => m,
        None => return ApiResponse::unavailable("性能监控未启用"),
    };

    // 重置指标
    monitor.reset();

    ApiResponse::success(serde_json::Value::Null, "性能指标已重置")
}

/// 获取工具性能指标
///
/// GET /dsh/agent/performance/tools/{tool_name}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ai:read"])),
    path = "/dsh/agent/performance/tools/{tool_name}",
    params(
        ("tool_name" = String, Path, description = "tool_name")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn get_tool_performance(
    State(state): State<AppState>,
    axum::extract::Path(tool_name): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    info!(tool = %tool_name, "获取工具性能指标");

    // 检查性能监控器是否可用
    let monitor = match &state.dsh_agent_performance_monitor {
        Some(m) => m,
        None => return ApiResponse::unavailable("性能监控未启用"),
    };

    // 获取工具指标
    match monitor.get_tool_metric(&tool_name) {
        Some(metrics) => ApiResponse::success(
            serde_json::to_value(&metrics).unwrap_or(serde_json::Value::Null),
            "获取工具指标成功",
        ),
        None => ApiResponse::success(
            serde_json::json!({ "tool": tool_name, "metrics": [] }),
            "工具暂无指标数据",
        ),
    }
}
