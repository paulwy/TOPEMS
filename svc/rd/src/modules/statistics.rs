use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use topems_shared_core::response::ApiResponse;

use crate::models::{ExperimentStatus, FormulaStatus};
use crate::modules::rd_project_status::RdProjectStatus;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsStatistics {
    pub total_projects: i64,
    pub pending_projects: i64,
    pub in_progress_projects: i64,
    pub completed_projects: i64,
    pub cancelled_projects: i64,

    pub total_experiments: i64,
    pub pending_experiments: i64,
    pub in_progress_experiments: i64,
    pub completed_experiments: i64,

    pub total_formulas: i64,
    pub draft_formulas: i64,
    pub approved_formulas: i64,

    pub total_tasks: i64,
}

pub fn create_routes() -> Router<super::ApiState> {
    Router::<super::ApiState>::new().route("/statistics", get(get_statistics))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/statistics",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "statistics"
)]
pub async fn get_statistics(
    State(_state): State<super::ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RsStatistics> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let total_projects_row = sqlx::query_as("SELECT COUNT(*) FROM rs.rs_projects")
        .fetch_one(&mut **txn)
        .await;
    let total_projects: (i64,) = match total_projects_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：total_projects");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let pending_projects_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.rs_projects WHERE status = $1")
            .bind(RdProjectStatus::Pending.as_db_str())
            .fetch_one(&mut **txn)
            .await;
    let pending_projects: (i64,) = match pending_projects_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：pending_projects");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let in_progress_projects_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.rs_projects WHERE status = $1")
            .bind(RdProjectStatus::InProgress.as_db_str())
            .fetch_one(&mut **txn)
            .await;
    let in_progress_projects: (i64,) = match in_progress_projects_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：in_progress_projects");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let completed_projects_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.rs_projects WHERE status = $1")
            .bind(RdProjectStatus::Completed.as_db_str())
            .fetch_one(&mut **txn)
            .await;
    let completed_projects: (i64,) = match completed_projects_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：completed_projects");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let cancelled_projects_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.rs_projects WHERE status = $1")
            .bind(RdProjectStatus::Cancelled.as_db_str())
            .fetch_one(&mut **txn)
            .await;
    let cancelled_projects: (i64,) = match cancelled_projects_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：cancelled_projects");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let total_experiments_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.experiments WHERE deleted_at IS NULL")
            .fetch_one(&mut **txn)
            .await;
    let total_experiments: (i64,) = match total_experiments_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：total_experiments");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let pending_experiments_row = sqlx::query_as(
        "SELECT COUNT(*) FROM rs.experiments WHERE deleted_at IS NULL AND status = $1",
    )
    .bind(ExperimentStatus::Planned.as_db_str())
    .fetch_one(&mut **txn)
    .await;
    let pending_experiments: (i64,) = match pending_experiments_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：pending_experiments");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let in_progress_experiments_row = sqlx::query_as(
        "SELECT COUNT(*) FROM rs.experiments WHERE deleted_at IS NULL AND status = $1",
    )
    .bind(ExperimentStatus::InProgress.as_db_str())
    .fetch_one(&mut **txn)
    .await;
    let in_progress_experiments: (i64,) = match in_progress_experiments_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：in_progress_experiments");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let completed_experiments_row = sqlx::query_as(
        "SELECT COUNT(*) FROM rs.experiments WHERE deleted_at IS NULL AND status = $1",
    )
    .bind(ExperimentStatus::Completed.as_db_str())
    .fetch_one(&mut **txn)
    .await;
    let completed_experiments: (i64,) = match completed_experiments_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：completed_experiments");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let total_formulas_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.formulas WHERE deleted_at IS NULL")
            .fetch_one(&mut **txn)
            .await;
    let total_formulas: (i64,) = match total_formulas_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：total_formulas");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let draft_formulas_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.formulas WHERE deleted_at IS NULL AND status = $1")
            .bind(FormulaStatus::Draft.as_db_str())
            .fetch_one(&mut **txn)
            .await;
    let draft_formulas: (i64,) = match draft_formulas_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：draft_formulas");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let approved_formulas_row =
        sqlx::query_as("SELECT COUNT(*) FROM rs.formulas WHERE deleted_at IS NULL AND status = $1")
            .bind(FormulaStatus::Approved.as_db_str())
            .fetch_one(&mut **txn)
            .await;
    let approved_formulas: (i64,) = match approved_formulas_row {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "研发统计计数查询失败：approved_formulas");
            return ApiResponse::server_error("研发统计查询失败，请重试");
        }
    };

    let stats = RsStatistics {
        total_projects: total_projects.0,
        pending_projects: pending_projects.0,
        in_progress_projects: in_progress_projects.0,
        completed_projects: completed_projects.0,
        cancelled_projects: cancelled_projects.0,
        total_experiments: total_experiments.0,
        pending_experiments: pending_experiments.0,
        in_progress_experiments: in_progress_experiments.0,
        completed_experiments: completed_experiments.0,
        total_formulas: total_formulas.0,
        draft_formulas: draft_formulas.0,
        approved_formulas: approved_formulas.0,
        total_tasks: 0,
    };

    ApiResponse::success(stats, "统计数据获取成功")
}
