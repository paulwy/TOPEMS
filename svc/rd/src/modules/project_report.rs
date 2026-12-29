use axum::{
    extract::{Extension, Path, Query, State},
    routing::get,
    Router,
};
use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Row};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use topems_shared_core::response::ApiResponse;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub total_projects: i64,
    pub active_projects: i64,
    pub completed_projects: i64,
    pub delayed_projects: i64,
    pub total_budget: Decimal,
    pub total_actual_cost: Decimal,
    pub avg_progress: f64,
    pub total_members: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendData {
    pub date: String,
    pub project_count: i64,
    pub completed_count: i64,
    pub avg_progress: f64,
    pub total_budget: Decimal,
    pub total_cost: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTypeStats {
    pub project_type: String,
    pub count: i64,
    pub total_budget: Decimal,
    pub avg_progress: f64,
}

/// 绩效指标。三个 `_rate` 字段按 `money-type-convention.md` §2 刻度表出 **0–100 百分数**
/// （`_rate` = 百分数、`_ratio` = 0–1 分数）；分子分母都是计数而非金额，故保持 `f64`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceMetrics {
    pub on_time_delivery_rate: f64,
    pub budget_adherence_rate: f64,
    pub avg_completion_time_days: f64,
    pub resource_utilization_rate: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReportQuery {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub project_type: Option<String>,
}

pub fn create_routes() -> Router<super::ApiState> {
    Router::<super::ApiState>::new()
        .route("/reports/projects/summary", get(get_project_summary))
        .route("/reports/projects/trends", get(get_project_trends))
        .route("/reports/projects/types", get(get_project_type_stats))
        .route(
            "/reports/projects/performance",
            get(get_performance_metrics),
        )
        .route(
            "/reports/projects/{id}/details",
            get(get_project_detail_report),
        )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/reports/projects/summary",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "project_report"
)]
#[allow(clippy::as_conversions)]
pub async fn get_project_summary(
    State(_state): State<super::ApiState>,
    Query(query): Query<ReportQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ProjectSummary> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let start_date = query.start_date.clone().unwrap_or_else(|| {
        (Utc::now() - Duration::days(30))
            .format("%Y-%m-%d")
            .to_string()
    });
    let end_date = query
        .end_date
        .clone()
        .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());

    let result = sqlx::query(
        r#"
        SELECT 
            COUNT(*) as total_projects,
            COALESCE(SUM(CASE WHEN status = 'active' THEN 1 ELSE 0 END), 0) as active_projects,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END), 0) as completed_projects,
            COALESCE(SUM(CASE WHEN status = 'delayed' OR (end_date < NOW() AND status != 'completed') THEN 1 ELSE 0 END), 0) as delayed_projects,
            COALESCE(SUM(budget), 0) as total_budget,
            COALESCE(SUM(actual_cost), 0) as total_actual_cost,
            COALESCE(AVG(progress)::FLOAT8, 0) as avg_progress
        FROM rs.projects
        WHERE created_at >= $1::timestamptz::timestamptz AND created_at <= $2::timestamptz
        "#
    )
    .bind(format!("{} 00:00:00", start_date))
    .bind(format!("{} 23:59:59", end_date))
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(row) => {
            let member_count: i64 = sqlx::query(
                r#"
                SELECT COUNT(DISTINCT employee_id) as total_members
                FROM rs.project_members
                WHERE status = 'active'
                "#,
            )
            .fetch_one(&mut **txn)
            .await
            .map(|r| r.get("total_members"))
            .unwrap_or(0);

            let summary = ProjectSummary {
                total_projects: row.get("total_projects"),
                active_projects: row.get::<Option<i64>, _>("active_projects").unwrap_or(0),
                completed_projects: row.get::<Option<i64>, _>("completed_projects").unwrap_or(0),
                delayed_projects: row.get::<Option<i64>, _>("delayed_projects").unwrap_or(0),
                total_budget: row
                    .get::<Option<Decimal>, _>("total_budget")
                    .unwrap_or(Decimal::ZERO),
                total_actual_cost: row
                    .get::<Option<Decimal>, _>("total_actual_cost")
                    .unwrap_or(Decimal::ZERO),
                avg_progress: row.get::<Option<f64>, _>("avg_progress").unwrap_or(0.0),
                total_members: member_count,
            };

            ApiResponse::success(summary, "获取项目汇总成功")
        }
        Err(e) => {
            tracing::error!("获取项目汇总失败: {}", e);
            ApiResponse::server_error("获取项目汇总失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/reports/projects/trends",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "project_report"
)]
pub async fn get_project_trends(
    State(_state): State<super::ApiState>,
    Query(query): Query<ReportQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<TrendData>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let start_date = query.start_date.clone().unwrap_or_else(|| {
        (Utc::now() - Duration::days(90))
            .format("%Y-%m-%d")
            .to_string()
    });

    let result = sqlx::query(
        r#"
        SELECT 
            DATE_TRUNC('week', created_at) as period,
            COUNT(*) as project_count,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END), 0) as completed_count,
            COALESCE(AVG(progress)::FLOAT8, 0) as avg_progress,
            COALESCE(SUM(budget), 0) as total_budget,
            COALESCE(SUM(actual_cost), 0) as total_cost
        FROM rs.projects
        WHERE created_at >= $1::timestamptz
        GROUP BY DATE_TRUNC('week', created_at)
        ORDER BY period ASC
        "#,
    )
    .bind(format!("{} 00:00:00", start_date))
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let trends: Vec<TrendData> = rows
                .into_iter()
                .map(|row| TrendData {
                    date: row
                        .get::<Option<DateTime<Utc>>, _>("period")
                        .map(|p| p.format("%Y-%m-%d").to_string())
                        .unwrap_or_default(),
                    project_count: row.get("project_count"),
                    completed_count: row.get("completed_count"),
                    avg_progress: row.get::<Option<f64>, _>("avg_progress").unwrap_or(0.0),
                    total_budget: row
                        .get::<Option<Decimal>, _>("total_budget")
                        .unwrap_or(Decimal::ZERO),
                    total_cost: row
                        .get::<Option<Decimal>, _>("total_cost")
                        .unwrap_or(Decimal::ZERO),
                })
                .collect();

            ApiResponse::success(trends, "获取项目趋势成功")
        }
        Err(e) => {
            tracing::error!("获取项目趋势失败: {}", e);
            ApiResponse::server_error("获取项目趋势失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/reports/projects/types",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "project_report"
)]
pub async fn get_project_type_stats(
    State(_state): State<super::ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<ProjectTypeStats>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let result = sqlx::query(
        r#"
        SELECT 
            project_type,
            COUNT(*) as count,
            COALESCE(SUM(budget), 0) as total_budget,
            COALESCE(AVG(progress)::FLOAT8, 0) as avg_progress
        FROM rs.projects
        GROUP BY project_type
        ORDER BY count DESC
        "#,
    )
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let stats: Vec<ProjectTypeStats> = rows
                .into_iter()
                .map(|row| ProjectTypeStats {
                    project_type: row.get("project_type"),
                    count: row.get("count"),
                    total_budget: row
                        .get::<Option<Decimal>, _>("total_budget")
                        .unwrap_or(Decimal::ZERO),
                    avg_progress: row.get::<Option<f64>, _>("avg_progress").unwrap_or(0.0),
                })
                .collect();

            ApiResponse::success(stats, "获取项目类型统计成功")
        }
        Err(e) => {
            tracing::error!("获取项目类型统计失败: {}", e);
            ApiResponse::server_error("获取项目类型统计失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/reports/projects/performance",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "project_report"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_performance_metrics(
    State(_state): State<super::ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PerformanceMetrics> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let on_time_result = sqlx::query(
        r#"
        SELECT 
            COUNT(*) as total,
            COALESCE(SUM(CASE WHEN actual_end_date <= end_date THEN 1 ELSE 0 END), 0) as on_time
        FROM rs.projects
        WHERE status = 'completed' AND end_date IS NOT NULL
        "#,
    )
    .fetch_one(&mut **txn)
    .await;

    let budget_result = sqlx::query(
        r#"
        SELECT 
            COUNT(*) as total,
            COALESCE(SUM(CASE WHEN actual_cost <= budget THEN 1 ELSE 0 END), 0) as on_budget
        FROM rs.projects
        WHERE status = 'completed' AND budget IS NOT NULL AND actual_cost IS NOT NULL
        "#,
    )
    .fetch_one(&mut **txn)
    .await;

    let duration_result = sqlx::query(
        r#"
        SELECT COALESCE(AVG(EXTRACT(DAY FROM (actual_end_date - start_date)))::FLOAT8, 0) as avg_days
        FROM rs.projects
        WHERE status = 'completed' AND start_date IS NOT NULL
        "#,
    )
    .fetch_one(&mut **txn)
    .await;

    let utilization_result = sqlx::query(
        r#"
        SELECT 
            COALESCE(AVG(allocation)::FLOAT8, 0) as avg_allocation,
            COUNT(*) as total_members
        FROM rs.project_members
        WHERE status = 'active'
        "#,
    )
    .fetch_one(&mut **txn)
    .await;

    match (
        on_time_result,
        budget_result,
        duration_result,
        utilization_result,
    ) {
        (Ok(on_time), Ok(budget), Ok(duration), Ok(utilization)) => {
            // 注意：这里的分母是 `COUNT(*)`（已完工项目数），不是预算金额——
            // SQL 别名 `total` 曾被误读成金额字段，改名以消除歧义。
            let completed_on_schedule: i64 = on_time.get("total");
            let on_time_count: i64 = on_time.get("on_time");
            let on_time_rate = if completed_on_schedule > 0 {
                (on_time_count as f64 / completed_on_schedule as f64) * 100.0
            } else {
                0.0
            };

            let completed_with_budget: i64 = budget.get("total");
            let on_budget_count: i64 = budget.get("on_budget");
            let budget_rate = if completed_with_budget > 0 {
                (on_budget_count as f64 / completed_with_budget as f64) * 100.0
            } else {
                0.0
            };

            let metrics = PerformanceMetrics {
                on_time_delivery_rate: round_ratio_to_4dp(on_time_rate),
                budget_adherence_rate: round_ratio_to_4dp(budget_rate),
                avg_completion_time_days: duration.get::<Option<f64>, _>("avg_days").unwrap_or(0.0),
                resource_utilization_rate: round_ratio_to_4dp(
                    utilization
                        .get::<Option<f64>, _>("avg_allocation")
                        .unwrap_or(0.0)
                        * 100.0,
                ),
            };

            ApiResponse::success(metrics, "获取绩效指标成功")
        }
        _ => ApiResponse::server_error("获取绩效指标失败"),
    }
}

/// 比率出网前统一保留 4 位小数（`money-type-convention.md` §3.4），
/// 避免 `1/3` 这类除法把 f64 的浮点长尾带进响应体。
fn round_ratio_to_4dp(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ProjectDetailReport {
    pub id: Uuid,
    pub name: String,
    pub project_type: String,
    pub status: String,
    pub progress: i32,
    pub budget: Option<Decimal>,
    pub actual_cost: Option<Decimal>,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub phase_count: i64,
    pub completed_phases: i64,
    pub milestone_count: i64,
    pub achieved_milestones: i64,
    pub member_count: i64,
    pub contract_count: i64,
    pub contract_total_amount: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/reports/projects/{id}/details",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "project_report"
)]
pub async fn get_project_detail_report(
    State(_state): State<super::ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ProjectDetailReport> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let project = sqlx::query_as::<_, ProjectDetailReport>(
        r#"
        SELECT 
            p.id, p.name, p.project_type, p.status, 
            COALESCE(p.progress, 0) as progress,
            p.budget, p.actual_cost, p.start_date, p.end_date,
            COALESCE((SELECT COUNT(*) FROM rs.project_phases WHERE project_id = p.id), 0) as phase_count,
            COALESCE((SELECT SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END) FROM rs.project_phases WHERE project_id = p.id), 0) as completed_phases,
            COALESCE((SELECT COUNT(*) FROM rs.project_milestones WHERE project_id = p.id), 0) as milestone_count,
            COALESCE((SELECT SUM(CASE WHEN status = 'achieved' THEN 1 ELSE 0 END) FROM rs.project_milestones WHERE project_id = p.id), 0) as achieved_milestones,
            COALESCE((SELECT COUNT(*) FROM rs.project_members WHERE project_id = p.id), 0) as member_count,
            0 as contract_count,
            0 as contract_total_amount
        FROM rs.projects p
        WHERE p.id = $1
        "#
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match project {
        Ok(Some(report)) => ApiResponse::success(report, "获取项目详情报告成功"),
        Ok(None) => ApiResponse::not_found("项目不存在"),
        Err(e) => {
            tracing::error!("获取项目详情报告失败: {}", e);
            ApiResponse::server_error("获取项目详情报告失败")
        }
    }
}

#[cfg(test)]
mod ratio_scale_tests {
    use super::round_ratio_to_4dp;

    #[test]
    fn test_round_ratio_to_4dp_strips_float_tail() {
        // 1/3 = 33.33333333333333，出网必须是 33.3333
        assert_eq!(round_ratio_to_4dp(100.0 / 3.0), 33.3333);
        assert_eq!(round_ratio_to_4dp(2.0 / 3.0 * 100.0), 66.6667);
        // 整数与 0 不被改变
        assert_eq!(round_ratio_to_4dp(0.0), 0.0);
        assert_eq!(round_ratio_to_4dp(75.0), 75.0);
    }
}
