use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::scope::{Db, ScopedTxn};
use utoipa::ToSchema;

use topems_shared_core::response::ApiResponse;

// ==================== Pure functions ====================

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// Calculates the average progress from a slice of progress percentages.
///
/// Returns `0.0` for an empty slice.
pub fn calculate_average_progress(progresses: &[f64]) -> f64 {
    if progresses.is_empty() {
        return 0.0;
    }
    let sum: f64 = progresses.iter().sum();
    sum / progresses.len() as f64
}

/// Counts risk scores by level, returning `(low, medium, high, critical)`.
///
/// Uses the same thresholds as `risk::risk_level_from_score`:
/// 1–5 low, 6–12 medium, 13–19 high, 20–25 critical.
pub fn count_risks_by_level(scores: &[u32]) -> (u64, u64, u64, u64) {
    let mut low = 0u64;
    let mut medium = 0u64;
    let mut high = 0u64;
    let mut critical = 0u64;
    for &s in scores {
        match s {
            1..=5 => low += 1,
            6..=12 => medium += 1,
            13..=19 => high += 1,
            20..=25 => critical += 1,
            _ => low += 1,
        }
    }
    (low, medium, high, critical)
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// Calculates a completion rate as a percentage.
///
/// Returns `0.0` when `total` is zero or negative.
pub fn calculate_completion_rate(completed: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    let rate = (completed as f64 / total as f64) * 100.0;
    rate.clamp(0.0, 100.0)
}

// ============ 类型定义 ============

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PmStatistics {
    pub total_projects: i64,
    pub draft_projects: i64,
    pub pending_projects: i64,
    pub active_projects: i64,
    pub completed_projects: i64,
    pub cancelled_projects: i64,

    pub total_contracts: i64,
    pub pending_contracts: i64,
    pub active_contracts: i64,
    pub completed_contracts: i64,

    pub total_budget: f64,
    pub spent_budget: f64,
    pub budget_usage_rate: f64,

    pub total_risks: i64,
    pub open_risks: i64,
    pub closed_risks: i64,

    pub total_tasks: i64,
    pub pending_tasks: i64,
    pub in_progress_tasks: i64,
    pub completed_tasks: i64,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_time_projects: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delayed_projects: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub average_progress: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high_risk_projects: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub medium_risk_projects: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_risk_projects: Option<i64>,
}

impl Default for PmStatistics {
    fn default() -> Self {
        Self {
            total_projects: 0,
            draft_projects: 0,
            pending_projects: 0,
            active_projects: 0,
            completed_projects: 0,
            cancelled_projects: 0,
            total_contracts: 0,
            pending_contracts: 0,
            active_contracts: 0,
            completed_contracts: 0,
            total_budget: 0.0,
            spent_budget: 0.0,
            budget_usage_rate: 0.0,
            total_risks: 0,
            open_risks: 0,
            closed_risks: 0,
            total_tasks: 0,
            pending_tasks: 0,
            in_progress_tasks: 0,
            completed_tasks: 0,
            on_time_projects: None,
            delayed_projects: None,
            average_progress: None,
            high_risk_projects: None,
            medium_risk_projects: None,
            low_risk_projects: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProjectStatistics {
    pub total_projects: i64,
    pub by_status: Vec<StatusCount>,
    pub by_type: Vec<TypeCount>,
    pub by_leader: Vec<LeaderCount>,
    pub average_progress: f64,
    pub on_time_rate: f64,
    pub high_risk_count: i64,
}

impl Default for ProjectStatistics {
    fn default() -> Self {
        Self {
            total_projects: 0,
            by_status: Vec::new(),
            by_type: Vec::new(),
            by_leader: Vec::new(),
            average_progress: 0.0,
            on_time_rate: 0.0,
            high_risk_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
pub struct StatusCount {
    pub status: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
pub struct TypeCount {
    #[serde(rename = "type")]
    pub project_type: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
pub struct LeaderCount {
    pub leader: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ContractStatistics {
    pub total_contracts: i64,
    pub by_status: Vec<StatusCount>,
    pub by_type: Vec<TypeCount>,
    pub total_amount: f64,
    pub avg_amount: f64,
}

impl Default for ContractStatistics {
    fn default() -> Self {
        Self {
            total_contracts: 0,
            by_status: Vec::new(),
            by_type: Vec::new(),
            total_amount: 0.0,
            avg_amount: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BudgetStatistics {
    pub total_budget: f64,
    pub allocated_budget: f64,
    pub spent_budget: f64,
    pub remaining_budget: f64,
    pub budget_usage_rate: f64,
    pub by_category: Vec<CategoryCount>,
}

impl Default for BudgetStatistics {
    fn default() -> Self {
        Self {
            total_budget: 0.0,
            allocated_budget: 0.0,
            spent_budget: 0.0,
            remaining_budget: 0.0,
            budget_usage_rate: 0.0,
            by_category: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CategoryCount {
    pub category: String,
    pub total: f64,
    pub spent: f64,
}

impl Default for CategoryCount {
    fn default() -> Self {
        Self {
            category: String::new(),
            total: 0.0,
            spent: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
pub struct RiskStatistics {
    pub total_risks: i64,
    pub open_risks: i64,
    pub closed_risks: i64,
    pub by_level: Vec<LevelCount>,
    pub by_category: Vec<CategoryCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
pub struct LevelCount {
    pub level: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TaskStatistics {
    pub total_tasks: i64,
    pub by_status: Vec<StatusCount>,
    pub by_priority: Vec<PriorityCount>,
    pub completion_rate: f64,
    pub overdue_count: i64,
}

impl Default for TaskStatistics {
    fn default() -> Self {
        Self {
            total_tasks: 0,
            by_status: Vec::new(),
            by_priority: Vec::new(),
            completion_rate: 0.0,
            overdue_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
pub struct PriorityCount {
    pub priority: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
pub struct DashboardOverview {
    pub projects: ProjectStatistics,
    pub contracts: ContractStatistics,
    pub budget: BudgetStatistics,
    pub risks: RiskStatistics,
    pub tasks: TaskStatistics,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StatsQuery {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub status: Option<String>,
    pub limit: Option<i64>,
}

// ============ 路由 ============

pub fn create_routes(db: Db) -> Router {
    Router::new()
        .route("/statistics", get(get_statistics))
        .route("/statistics/projects", get(get_project_statistics))
        .route("/statistics/contracts", get(get_contract_statistics))
        .route("/statistics/budget", get(get_budget_statistics))
        .route("/statistics/risks", get(get_risk_statistics))
        .route("/statistics/tasks", get(get_task_statistics))
        .route("/statistics/dashboard", get(get_dashboard))
        .with_state(db)
}

#[cfg(test)]
#[allow(clippy::as_conversions)]
mod tests {
    use super::*;
    use sqlx::postgres::PgConnectOptions;
    use sqlx::PgPool;
    use std::str::FromStr;

    fn make_pool() -> PgPool {
        let opts = PgConnectOptions::from_str("postgres://localhost/test").unwrap();
        sqlx::Pool::connect_lazy_with(opts)
    }

    #[tokio::test]
    async fn test_create_routes_returns_router() {
        let router = create_routes(Db::new(make_pool(), "pm, public, shared"));
        let _ = router;
    }

    // ---- calculate_average_progress ----

    #[test]
    fn test_avg_progress_empty() {
        assert_eq!(calculate_average_progress(&[]), 0.0);
    }

    #[test]
    fn test_avg_progress_single() {
        assert_eq!(calculate_average_progress(&[50.0]), 50.0);
    }

    #[test]
    fn test_avg_progress_all_same() {
        assert_eq!(calculate_average_progress(&[75.0, 75.0, 75.0]), 75.0);
    }

    #[test]
    fn test_avg_progress_varied() {
        let result = calculate_average_progress(&[0.0, 50.0, 100.0]);
        assert!((result - 50.0).abs() < 1e-9);
    }

    #[test]
    fn test_avg_progress_large() {
        let data: Vec<f64> = (0..=100).map(|i| i as f64).collect();
        let result = calculate_average_progress(&data);
        assert!((result - 50.0).abs() < 1e-9);
    }

    // ---- count_risks_by_level ----

    #[test]
    fn test_count_risks_empty() {
        assert_eq!(count_risks_by_level(&[]), (0, 0, 0, 0));
    }

    #[test]
    fn test_count_risks_only_low() {
        assert_eq!(count_risks_by_level(&[1, 2, 3, 5]), (4, 0, 0, 0));
    }

    #[test]
    fn test_count_risks_only_medium() {
        assert_eq!(count_risks_by_level(&[6, 8, 12]), (0, 3, 0, 0));
    }

    #[test]
    fn test_count_risks_only_high() {
        assert_eq!(count_risks_by_level(&[13, 15, 19]), (0, 0, 3, 0));
    }

    #[test]
    fn test_count_risks_only_critical() {
        assert_eq!(count_risks_by_level(&[20, 22, 25]), (0, 0, 0, 3));
    }

    #[test]
    fn test_count_risks_mixed() {
        assert_eq!(
            count_risks_by_level(&[1, 5, 6, 12, 13, 19, 20, 25]),
            (2, 2, 2, 2)
        );
    }

    #[test]
    fn test_count_risks_out_of_range_low() {
        assert_eq!(count_risks_by_level(&[0, 100, 999]), (3, 0, 0, 0));
    }

    #[test]
    fn test_count_risks_boundaries() {
        assert_eq!(
            count_risks_by_level(&[1, 5, 6, 12, 13, 19, 20, 25]),
            (2, 2, 2, 2)
        );
    }

    // ---- calculate_completion_rate ----

    #[test]
    fn test_completion_rate_zero_total() {
        assert_eq!(calculate_completion_rate(5, 0), 0.0);
        assert_eq!(calculate_completion_rate(5, -1), 0.0);
    }

    #[test]
    fn test_completion_rate_none_completed() {
        assert_eq!(calculate_completion_rate(0, 10), 0.0);
    }

    #[test]
    fn test_completion_rate_all_done() {
        assert_eq!(calculate_completion_rate(10, 10), 100.0);
    }

    #[test]
    fn test_completion_rate_half() {
        assert_eq!(calculate_completion_rate(5, 10), 50.0);
    }

    #[test]
    fn test_completion_rate_over_done_clamps() {
        assert_eq!(calculate_completion_rate(15, 10), 100.0);
    }

    #[test]
    fn test_completion_rate_negative_completed() {
        assert_eq!(calculate_completion_rate(-5, 10), 0.0);
    }

    // ---- StatsQuery Deserialize ----

    #[test]
    fn test_stats_query_deserialize_empty() {
        let json = r#"{}"#;
        let q: StatsQuery = serde_json::from_str(json).unwrap();
        assert!(q.start_date.is_none());
        assert!(q.end_date.is_none());
        assert!(q.status.is_none());
        assert!(q.limit.is_none());
    }

    #[test]
    fn test_stats_query_deserialize_full() {
        let json =
            r#"{"start_date":"2024-01-01","end_date":"2024-12-31","status":"active","limit":50}"#;
        let q: StatsQuery = serde_json::from_str(json).unwrap();
        assert_eq!(q.start_date, Some("2024-01-01".to_string()));
        assert_eq!(q.end_date, Some("2024-12-31".to_string()));
        assert_eq!(q.status, Some("active".to_string()));
        assert_eq!(q.limit, Some(50));
    }

    #[test]
    fn test_stats_query_deserialize_partial() {
        let json = r#"{"status":"pending"}"#;
        let q: StatsQuery = serde_json::from_str(json).unwrap();
        assert_eq!(q.status, Some("pending".to_string()));
        assert!(q.start_date.is_none());
        assert!(q.limit.is_none());
    }

    #[test]
    fn test_stats_query_deserialize_limit_zero() {
        let json = r#"{"limit":0}"#;
        let q: StatsQuery = serde_json::from_str(json).unwrap();
        assert_eq!(q.limit, Some(0));
    }

    #[test]
    fn test_stats_query_deserialize_limit_negative() {
        let json = r#"{"limit":-10}"#;
        let q: StatsQuery = serde_json::from_str(json).unwrap();
        assert_eq!(q.limit, Some(-10));
    }

    // ---- Default impls ----

    #[test]
    fn test_pm_statistics_default() {
        let d = PmStatistics::default();
        assert_eq!(d.total_projects, 0);
        assert_eq!(d.total_budget, 0.0);
        assert!(d.on_time_projects.is_none());
    }

    #[test]
    fn test_project_statistics_default() {
        let d = ProjectStatistics::default();
        assert_eq!(d.total_projects, 0);
        assert!(d.by_status.is_empty());
    }

    #[test]
    fn test_status_count_default() {
        let d = StatusCount::default();
        assert_eq!(d.status, "");
        assert_eq!(d.count, 0);
    }

    #[test]
    fn test_type_count_default() {
        let d = TypeCount::default();
        assert_eq!(d.project_type, "");
        assert_eq!(d.count, 0);
    }

    #[test]
    fn test_leader_count_default() {
        let d = LeaderCount::default();
        assert_eq!(d.leader, "");
        assert_eq!(d.count, 0);
    }

    #[test]
    fn test_contract_statistics_default() {
        let d = ContractStatistics::default();
        assert_eq!(d.total_contracts, 0);
        assert_eq!(d.total_amount, 0.0);
    }

    #[test]
    fn test_budget_statistics_default() {
        let d = BudgetStatistics::default();
        assert_eq!(d.total_budget, 0.0);
        assert_eq!(d.remaining_budget, 0.0);
    }

    #[test]
    fn test_category_count_default() {
        let d = CategoryCount::default();
        assert_eq!(d.category, "");
        assert_eq!(d.total, 0.0);
    }

    #[test]
    fn test_risk_statistics_default() {
        let d = RiskStatistics::default();
        assert_eq!(d.total_risks, 0);
        assert!(d.by_level.is_empty());
    }

    #[test]
    fn test_level_count_default() {
        let d = LevelCount::default();
        assert_eq!(d.level, "");
        assert_eq!(d.count, 0);
    }

    #[test]
    fn test_task_statistics_default() {
        let d = TaskStatistics::default();
        assert_eq!(d.total_tasks, 0);
        assert_eq!(d.overdue_count, 0);
    }

    #[test]
    fn test_priority_count_default() {
        let d = PriorityCount::default();
        assert_eq!(d.priority, "");
        assert_eq!(d.count, 0);
    }

    #[test]
    fn test_dashboard_overview_default() {
        let d = DashboardOverview::default();
        assert_eq!(d.projects.total_projects, 0);
        assert_eq!(d.budget.total_budget, 0.0);
    }

    // ---- Clone impls ----

    #[test]
    fn test_pm_statistics_clone() {
        let d = PmStatistics::default();
        let c = d.clone();
        assert_eq!(c.total_projects, d.total_projects);
    }

    #[test]
    fn test_dashboard_overview_clone() {
        let d = DashboardOverview::default();
        let c = d.clone();
        assert_eq!(c.projects.total_projects, d.projects.total_projects);
    }

    // ---- Serde roundtrips for statistics structs ----

    #[test]
    fn test_pm_statistics_roundtrip() {
        let s = PmStatistics {
            total_projects: 10,
            draft_projects: 2,
            pending_projects: 1,
            active_projects: 5,
            completed_projects: 2,
            cancelled_projects: 0,
            total_contracts: 5,
            pending_contracts: 1,
            active_contracts: 3,
            completed_contracts: 1,
            total_budget: 100000.0,
            spent_budget: 50000.0,
            budget_usage_rate: 50.0,
            total_risks: 3,
            open_risks: 2,
            closed_risks: 1,
            total_tasks: 100,
            pending_tasks: 20,
            in_progress_tasks: 30,
            completed_tasks: 50,
            on_time_projects: Some(8),
            delayed_projects: Some(2),
            average_progress: Some(75.5),
            high_risk_projects: Some(1),
            medium_risk_projects: Some(2),
            low_risk_projects: Some(7),
        };
        let json = serde_json::to_string(&s).unwrap();
        let parsed: PmStatistics = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.total_projects, 10);
        assert_eq!(parsed.budget_usage_rate, 50.0);
        assert_eq!(parsed.on_time_projects, Some(8));
    }

    #[test]
    fn test_pm_statistics_skip_serializing_none() {
        let s = PmStatistics::default();
        let json = serde_json::to_string(&s).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(v.get("on_time_projects").is_none());
        assert!(v.get("average_progress").is_none());
    }

    #[test]
    fn test_status_count_roundtrip() {
        let s = StatusCount {
            status: "active".to_string(),
            count: 42,
        };
        let json = serde_json::to_string(&s).unwrap();
        let parsed: StatusCount = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.status, "active");
        assert_eq!(parsed.count, 42);
    }

    #[test]
    fn test_type_count_rename() {
        let t = TypeCount {
            project_type: "internal".to_string(),
            count: 5,
        };
        let json = serde_json::to_value(&t).unwrap();
        assert_eq!(json["type"], "internal");
        assert_eq!(json["count"], 5);
    }
}

// ============ Handler（内部逻辑抽取，避免 extractor 直接调用） ============

async fn build_pm_statistics(db: &mut ScopedTxn<'_>) -> PmStatistics {
    PmStatistics {
        total_projects: query_count(db, "SELECT COUNT(*) FROM pm.projects").await,
        draft_projects: query_count(
            db,
            "SELECT COUNT(*) FROM pm.projects WHERE status = 'draft'",
        )
        .await,
        pending_projects: query_count(
            db,
            "SELECT COUNT(*) FROM pm.projects WHERE status = 'pending_approval'",
        )
        .await,
        active_projects: query_count(
            db,
            "SELECT COUNT(*) FROM pm.projects WHERE status = 'active'",
        )
        .await,
        completed_projects: query_count(
            db,
            "SELECT COUNT(*) FROM pm.projects WHERE status = 'completed'",
        )
        .await,
        cancelled_projects: query_count(
            db,
            "SELECT COUNT(*) FROM pm.projects WHERE status = 'cancelled'",
        )
        .await,

        total_contracts: query_count(db, "SELECT COUNT(*) FROM pm.contracts").await,
        pending_contracts: query_count(
            db,
            "SELECT COUNT(*) FROM pm.contracts WHERE status = 'pending'",
        )
        .await,
        active_contracts: query_count(
            db,
            "SELECT COUNT(*) FROM pm.contracts WHERE status = 'active'",
        )
        .await,
        completed_contracts: query_count(
            db,
            "SELECT COUNT(*) FROM pm.contracts WHERE status = 'completed'",
        )
        .await,

        total_budget: query_sum(db, "SELECT COALESCE(SUM(total_amount), 0) FROM pm.budgets").await,
        spent_budget: query_sum(db, "SELECT COALESCE(SUM(spent_amount), 0) FROM pm.budgets").await,
        budget_usage_rate: 0.0,

        total_risks: query_count(db, "SELECT COUNT(*) FROM pm.project_risks").await,
        open_risks: query_count(
            db,
            "SELECT COUNT(*) FROM pm.project_risks WHERE status IN ('identified', 'mitigated')",
        )
        .await,
        closed_risks: query_count(
            db,
            "SELECT COUNT(*) FROM pm.project_risks WHERE status = 'closed'",
        )
        .await,

        total_tasks: query_count(db, "SELECT COUNT(*) FROM pm.pm_tasks").await,
        pending_tasks: query_count(db, "SELECT COUNT(*) FROM pm.pm_tasks WHERE status = 'todo'")
            .await,
        in_progress_tasks: query_count(
            db,
            "SELECT COUNT(*) FROM pm.pm_tasks WHERE status = 'in_progress'",
        )
        .await,
        completed_tasks: query_count(db, "SELECT COUNT(*) FROM pm.pm_tasks WHERE status = 'done'")
            .await,

        on_time_projects: None,
        delayed_projects: None,
        average_progress: None,
        high_risk_projects: None,
        medium_risk_projects: None,
        low_risk_projects: None,
    }
}

/// 统计端点共用的过滤窗口：`start_date` / `end_date` / `status` / `limit`。
///
/// 这几个参数一直在 spec 里声明、前端也能传，但 handler 全部写成 `Query(_params)`，
/// 后端一个都没用。这里把它们收敛成值对象：解析失败明确 400，成功则用于所有查询。
#[derive(Debug, Clone, Default)]
struct StatsFilter {
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
    status: Option<String>,
    /// 列表型结果的截断条数（1..=200），不影响标量汇总。
    limit: Option<usize>,
}

impl StatsFilter {
    fn parse(q: &StatsQuery) -> Result<Self, String> {
        fn ts(raw: Option<&str>, field: &str) -> Result<Option<DateTime<Utc>>, String> {
            let Some(v) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(None);
            };
            if let Ok(dt) = DateTime::parse_from_rfc3339(v) {
                return Ok(Some(dt.with_timezone(&Utc)));
            }
            if let Ok(d) = NaiveDate::parse_from_str(v, "%Y-%m-%d") {
                let naive = d
                    .and_hms_opt(0, 0, 0)
                    .ok_or_else(|| format!("{field} 无法解析为当日零点"))?;
                return Ok(Some(naive.and_utc()));
            }
            Err(format!("{field} 需为 YYYY-MM-DD 或 RFC3339 时间"))
        }

        let start = ts(q.start_date.as_deref(), "start_date")?;
        let end = ts(q.end_date.as_deref(), "end_date")?;
        if let (Some(s), Some(e)) = (start, end) {
            if s >= e {
                return Err("start_date 必须早于 end_date".to_string());
            }
        }
        let status = q
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let limit = match q.limit {
            None => None,
            Some(n) if n <= 0 => return Err("limit 必须为正整数".to_string()),
            Some(n) => Some(usize::try_from(n.min(200)).unwrap_or(200)),
        };
        Ok(Self {
            start,
            end,
            status,
            limit,
        })
    }

    fn take<T>(&self, rows: Vec<T>) -> Vec<T> {
        match self.limit {
            Some(n) => rows.into_iter().take(n).collect(),
            None => rows,
        }
    }
}

/// 统一谓词：`$1` 状态、`$2` 起、`$3` 止，全部按「给值才筛」处理。
///
/// 用宏而不是常量：`concat!` 只接受字面量，宏展开后仍是编译期常量，
/// 不会退化成运行时拼 SQL。
macro_rules! pm_filter {
    () => {
        "($1::text IS NULL OR status = $1) \
         AND ($2::timestamptz IS NULL OR created_at >= $2) \
         AND ($3::timestamptz IS NULL OR created_at < $3)"
    };
}

macro_rules! scoped_rows {
    ($db:expr, $f:expr, $sql:expr) => {
        sqlx::query_as($sql)
            .bind($f.status.clone())
            .bind($f.start)
            .bind($f.end)
            .fetch_all(&mut *$db)
            .await
    };
}

macro_rules! scoped_scalar {
    ($db:expr, $f:expr, $sql:expr) => {
        sqlx::query_scalar($sql)
            .bind($f.status.clone())
            .bind($f.start)
            .bind($f.end)
            .fetch_one(&mut *$db)
            .await
    };
}

const PROJECT_STATUS_SQL: &str = concat!(
    "SELECT status, COUNT(*) FROM pm.projects WHERE ",
    pm_filter!(),
    " GROUP BY status"
);
const PROJECT_TYPE_SQL: &str = concat!(
    "SELECT project_type, COUNT(*) FROM pm.projects WHERE ",
    pm_filter!(),
    " GROUP BY project_type"
);
const PROJECT_LEADER_SQL: &str = concat!(
    "SELECT leader, COUNT(*) FROM pm.projects WHERE leader IS NOT NULL AND ",
    pm_filter!(),
    " GROUP BY leader ORDER BY COUNT(*) DESC"
);

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
async fn build_project_statistics(
    db: &mut ScopedTxn<'_>,
    f: &StatsFilter,
) -> Result<ProjectStatistics, sqlx::Error> {
    let total_projects: i64 = scoped_scalar!(
        db,
        f,
        concat!("SELECT COUNT(*) FROM pm.projects WHERE ", pm_filter!())
    )?;

    let by_status: Vec<StatusCount> = scoped_rows!(db, f, PROJECT_STATUS_SQL)?
        .into_iter()
        .map(|(status, count): (String, i64)| StatusCount { status, count })
        .collect();

    let by_type: Vec<TypeCount> = scoped_rows!(db, f, PROJECT_TYPE_SQL)?
        .into_iter()
        .map(|(project_type, count): (String, i64)| TypeCount {
            project_type,
            count,
        })
        .collect();

    let by_leader: Vec<LeaderCount> = scoped_rows!(db, f, PROJECT_LEADER_SQL)?
        .into_iter()
        .map(|(leader, count): (String, i64)| LeaderCount { leader, count })
        .collect();

    // 窗口内项目的平均进度（不再固定只看 status='active'，否则 status 过滤会互相打架）。
    let average_progress: f64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COALESCE(AVG(progress), 0)::float8 FROM pm.projects WHERE ",
            pm_filter!()
        )
    )?;

    let high_risk_count: i64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COUNT(*) FROM pm.projects WHERE risk_level = 'high' AND ",
            pm_filter!()
        )
    )?;

    // 表里没有「计划完成日期 vs 实际完成日期」的区分，按时率暂时等价于完成占比。
    let completed_projects: i64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COUNT(*) FROM pm.projects WHERE status = 'completed' AND ",
            pm_filter!()
        )
    )?;

    let on_time_rate = if total_projects > 0 {
        completed_projects as f64 / total_projects as f64 * 100.0
    } else {
        0.0
    };

    Ok(ProjectStatistics {
        total_projects,
        by_status: f.take(by_status),
        by_type: f.take(by_type),
        by_leader: f.take(by_leader),
        average_progress,
        on_time_rate,
        high_risk_count,
    })
}

const CONTRACT_STATUS_SQL: &str = concat!(
    "SELECT status, COUNT(*) FROM pm.contracts WHERE ",
    pm_filter!(),
    " GROUP BY status"
);
const CONTRACT_TYPE_SQL: &str = concat!(
    "SELECT contract_type, COUNT(*) FROM pm.contracts WHERE ",
    pm_filter!(),
    " GROUP BY contract_type"
);

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
async fn build_contract_statistics(
    db: &mut ScopedTxn<'_>,
    f: &StatsFilter,
) -> Result<ContractStatistics, sqlx::Error> {
    let total_contracts: i64 = scoped_scalar!(
        db,
        f,
        concat!("SELECT COUNT(*) FROM pm.contracts WHERE ", pm_filter!())
    )?;

    let by_status: Vec<StatusCount> = scoped_rows!(db, f, CONTRACT_STATUS_SQL)?
        .into_iter()
        .map(|(status, count): (String, i64)| StatusCount { status, count })
        .collect();

    let by_type: Vec<TypeCount> = scoped_rows!(db, f, CONTRACT_TYPE_SQL)?
        .into_iter()
        .map(|(project_type, count): (String, i64)| TypeCount {
            project_type,
            count,
        })
        .collect();

    let total_amount: f64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COALESCE(SUM(amount), 0)::float8 FROM pm.contracts WHERE ",
            pm_filter!()
        )
    )?;

    let avg_amount = if total_contracts > 0 {
        total_amount / total_contracts as f64
    } else {
        0.0
    };

    Ok(ContractStatistics {
        total_contracts,
        by_status: f.take(by_status),
        by_type: f.take(by_type),
        total_amount,
        avg_amount,
    })
}

/// 预算明细（`pm.pm_budget_items`）是独立台账，没有指向 `pm.budgets` 的外键，
/// 因此按明细表自己的 `created_at` 过滤，`status` 过滤对它不适用。
const BUDGET_ITEM_SQL: &str =
    "SELECT COALESCE(category, 'uncategorized'), SUM(budget_amount)::float8, SUM(spent_amount)::float8
       FROM pm.pm_budget_items
      WHERE ($1::timestamptz IS NULL OR created_at >= $1)
        AND ($2::timestamptz IS NULL OR created_at < $2)
      GROUP BY category";

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
async fn build_budget_statistics(
    db: &mut ScopedTxn<'_>,
    f: &StatsFilter,
) -> Result<BudgetStatistics, sqlx::Error> {
    let total_budget: f64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COALESCE(SUM(total_amount), 0)::float8 FROM pm.budgets WHERE ",
            pm_filter!()
        )
    )?;
    let allocated_budget: f64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COALESCE(SUM(allocated_amount), 0)::float8 FROM pm.budgets WHERE ",
            pm_filter!()
        )
    )?;
    let spent_budget: f64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COALESCE(SUM(spent_amount), 0)::float8 FROM pm.budgets WHERE ",
            pm_filter!()
        )
    )?;

    let by_category: Vec<CategoryCount> = sqlx::query_as(BUDGET_ITEM_SQL)
        .bind(f.start)
        .bind(f.end)
        .fetch_all(&mut *db)
        .await?
        .into_iter()
        .map(
            |(category, total, spent): (String, f64, f64)| CategoryCount {
                category,
                total,
                spent,
            },
        )
        .collect();

    let remaining_budget = total_budget - spent_budget;
    let budget_usage_rate = if total_budget > 0.0 {
        spent_budget / total_budget * 100.0
    } else {
        0.0
    };

    Ok(BudgetStatistics {
        total_budget,
        allocated_budget,
        spent_budget,
        remaining_budget,
        budget_usage_rate,
        by_category: f.take(by_category),
    })
}

const RISK_LEVEL_SQL: &str = concat!(
    "SELECT COALESCE(risk_level, 'unknown'), COUNT(*) FROM pm.project_risks WHERE ",
    pm_filter!(),
    " GROUP BY risk_level"
);
const RISK_TYPE_SQL: &str = concat!(
    "SELECT COALESCE(risk_category, 'uncategorized'), COUNT(*), SUM(CASE WHEN status = 'closed' THEN 1 ELSE 0 END)
       FROM pm.project_risks WHERE ",
    pm_filter!(),
    " GROUP BY risk_category"
);

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
async fn build_risk_statistics(
    db: &mut ScopedTxn<'_>,
    f: &StatsFilter,
) -> Result<RiskStatistics, sqlx::Error> {
    let total_risks: i64 = scoped_scalar!(
        db,
        f,
        concat!("SELECT COUNT(*) FROM pm.project_risks WHERE ", pm_filter!())
    )?;

    let open_risks: i64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COUNT(*) FROM pm.project_risks WHERE status IN ('identified', 'mitigated') AND ",
            pm_filter!()
        )
    )?;

    let closed_risks: i64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COUNT(*) FROM pm.project_risks WHERE status = 'closed' AND ",
            pm_filter!()
        )
    )?;

    let by_level: Vec<LevelCount> = scoped_rows!(db, f, RISK_LEVEL_SQL)?
        .into_iter()
        .map(|(level, count): (String, i64)| LevelCount { level, count })
        .collect();

    let by_category: Vec<CategoryCount> = scoped_rows!(db, f, RISK_TYPE_SQL)?
        .into_iter()
        .map(
            |(category, total, spent): (String, i64, i64)| CategoryCount {
                category,
                total: total as f64,
                spent: spent as f64,
            },
        )
        .collect();

    Ok(RiskStatistics {
        total_risks,
        open_risks,
        closed_risks,
        by_level: f.take(by_level),
        by_category: f.take(by_category),
    })
}

const TASK_STATUS_SQL: &str = concat!(
    "SELECT status, COUNT(*) FROM pm.pm_tasks WHERE ",
    pm_filter!(),
    " GROUP BY status"
);
const TASK_PRIORITY_SQL: &str = concat!(
    "SELECT COALESCE(priority, 'normal'), COUNT(*) FROM pm.pm_tasks WHERE ",
    pm_filter!(),
    " GROUP BY priority"
);

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
async fn build_task_statistics(
    db: &mut ScopedTxn<'_>,
    f: &StatsFilter,
) -> Result<TaskStatistics, sqlx::Error> {
    let total_tasks: i64 = scoped_scalar!(
        db,
        f,
        concat!("SELECT COUNT(*) FROM pm.pm_tasks WHERE ", pm_filter!())
    )?;

    let by_status: Vec<StatusCount> = scoped_rows!(db, f, TASK_STATUS_SQL)?
        .into_iter()
        .map(|(status, count): (String, i64)| StatusCount { status, count })
        .collect();

    let by_priority: Vec<PriorityCount> = scoped_rows!(db, f, TASK_PRIORITY_SQL)?
        .into_iter()
        .map(|(priority, count): (String, i64)| PriorityCount { priority, count })
        .collect();

    let completed: i64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COUNT(*) FROM pm.pm_tasks WHERE status = 'done' AND ",
            pm_filter!()
        )
    )?;
    let completion_rate = if total_tasks > 0 {
        completed as f64 / total_tasks as f64 * 100.0
    } else {
        0.0
    };

    let overdue_count: i64 = scoped_scalar!(
        db,
        f,
        concat!(
            "SELECT COUNT(*) FROM pm.pm_tasks
              WHERE status NOT IN ('done')
                AND end_date < CURRENT_TIMESTAMP AND ",
            pm_filter!()
        )
    )?;

    Ok(TaskStatistics {
        total_tasks,
        by_status: f.take(by_status),
        by_priority: f.take(by_priority),
        completion_rate,
        overdue_count,
    })
}

// ============ 路由 Handler（附加 utoipa 宏） ============

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/statistics",
    tag = "pm_statistics",
    responses(
        (status = 200, description = "PM 综合统计数据", body = ApiResponse<PmStatistics>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_statistics(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PmStatistics> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let stats = build_pm_statistics(&mut scope).await;
    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }
    ApiResponse::success(stats, "统计数据获取成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/statistics/projects",
    tag = "pm_statistics",
    params(
        ("start_date" = Option<String>, Query, description = "开始日期"),
        ("end_date" = Option<String>, Query, description = "结束日期"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("limit" = Option<i64>, Query, description = "返回条数限制"),
    ),
    responses(
        (status = 200, description = "项目维度统计", body = ApiResponse<ProjectStatistics>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_project_statistics(
    State(db): State<Db>,
    Query(params): Query<StatsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ProjectStatistics> {
    let filter = match StatsFilter::parse(&params) {
        Ok(f) => f,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let stats = match build_project_statistics(&mut scope, &filter).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "PM 统计查询失败");
            return ApiResponse::server_error("统计数据查询失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }
    ApiResponse::success(stats, "项目统计数据获取成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/statistics/contracts",
    tag = "pm_statistics",
    params(
        ("start_date" = Option<String>, Query, description = "开始日期"),
        ("end_date" = Option<String>, Query, description = "结束日期"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("limit" = Option<i64>, Query, description = "返回条数限制"),
    ),
    responses(
        (status = 200, description = "合同维度统计", body = ApiResponse<ContractStatistics>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_contract_statistics(
    State(db): State<Db>,
    Query(params): Query<StatsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ContractStatistics> {
    let filter = match StatsFilter::parse(&params) {
        Ok(f) => f,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let stats = match build_contract_statistics(&mut scope, &filter).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "PM 统计查询失败");
            return ApiResponse::server_error("统计数据查询失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }
    ApiResponse::success(stats, "合同统计数据获取成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:budget:read"])),
    path = "/statistics/budget",
    tag = "pm_statistics",
    params(
        ("start_date" = Option<String>, Query, description = "开始日期"),
        ("end_date" = Option<String>, Query, description = "结束日期"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("limit" = Option<i64>, Query, description = "返回条数限制"),
    ),
    responses(
        (status = 200, description = "预算维度统计", body = ApiResponse<BudgetStatistics>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_budget_statistics(
    State(db): State<Db>,
    Query(params): Query<StatsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<BudgetStatistics> {
    let filter = match StatsFilter::parse(&params) {
        Ok(f) => f,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let stats = match build_budget_statistics(&mut scope, &filter).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "PM 统计查询失败");
            return ApiResponse::server_error("统计数据查询失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }
    ApiResponse::success(stats, "预算统计数据获取成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:risk:read"])),
    path = "/statistics/risks",
    tag = "pm_statistics",
    params(
        ("start_date" = Option<String>, Query, description = "开始日期"),
        ("end_date" = Option<String>, Query, description = "结束日期"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("limit" = Option<i64>, Query, description = "返回条数限制"),
    ),
    responses(
        (status = 200, description = "风险维度统计", body = ApiResponse<RiskStatistics>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_risk_statistics(
    State(db): State<Db>,
    Query(params): Query<StatsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RiskStatistics> {
    let filter = match StatsFilter::parse(&params) {
        Ok(f) => f,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let stats = match build_risk_statistics(&mut scope, &filter).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "PM 统计查询失败");
            return ApiResponse::server_error("统计数据查询失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }
    ApiResponse::success(stats, "风险统计数据获取成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:task:read"])),
    path = "/statistics/tasks",
    tag = "pm_statistics",
    params(
        ("start_date" = Option<String>, Query, description = "开始日期"),
        ("end_date" = Option<String>, Query, description = "结束日期"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("limit" = Option<i64>, Query, description = "返回条数限制"),
    ),
    responses(
        (status = 200, description = "任务维度统计", body = ApiResponse<TaskStatistics>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_task_statistics(
    State(db): State<Db>,
    Query(params): Query<StatsQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<TaskStatistics> {
    let filter = match StatsFilter::parse(&params) {
        Ok(f) => f,
        Err(e) => return ApiResponse::bad_request(&e),
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let stats = match build_task_statistics(&mut scope, &filter).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "PM 统计查询失败");
            return ApiResponse::server_error("统计数据查询失败");
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }
    ApiResponse::success(stats, "任务统计数据获取成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/statistics/dashboard",
    tag = "pm_statistics",
    responses(
        (status = 200, description = "PM 仪表板综合数据", body = ApiResponse<DashboardOverview>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_dashboard(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DashboardOverview> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let all = StatsFilter::default();
    let (projects, contracts, budget, risks, tasks) = match (
        build_project_statistics(&mut scope, &all).await,
        build_contract_statistics(&mut scope, &all).await,
        build_budget_statistics(&mut scope, &all).await,
        build_risk_statistics(&mut scope, &all).await,
        build_task_statistics(&mut scope, &all).await,
    ) {
        (Ok(p), Ok(c), Ok(b), Ok(r), Ok(t)) => (p, c, b, r, t),
        _ => return ApiResponse::server_error("仪表板统计查询失败"),
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }

    let dashboard = DashboardOverview {
        projects,
        contracts,
        budget,
        risks,
        tasks,
    };

    ApiResponse::success(dashboard, "仪表板数据获取成功")
}

// ============ 辅助函数 ============

async fn query_count(db: &mut ScopedTxn<'_>, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(&mut *db)
        .await
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "统计查询失败，按降级值继续");
            0
        })
}

async fn query_sum(db: &mut ScopedTxn<'_>, sql: &str) -> f64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(&mut *db)
        .await
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "统计查询失败，按降级值继续");
            0.0
        })
}

async fn query_status_counts(db: &mut ScopedTxn<'_>, sql: &str) -> Vec<StatusCount> {
    sqlx::query_as::<_, (String, i64)>(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut *db)
        .await
        .unwrap_or_else(|e| {
            tracing::error!(error = %e, "统计查询失败，按降级值继续");
            Vec::new()
        })
        .into_iter()
        .map(|(status, count)| StatusCount { status, count })
        .collect()
}

#[cfg(test)]
mod tests_calc {
    use super::*;

    // ---- calculate_average_progress ----

    #[test]
    fn test_avg_progress_empty() {
        assert_eq!(calculate_average_progress(&[]), 0.0);
    }

    #[test]
    fn test_avg_progress_single() {
        assert_eq!(calculate_average_progress(&[75.0]), 75.0);
    }

    #[test]
    fn test_avg_progress_multiple() {
        assert!((calculate_average_progress(&[50.0, 75.0, 100.0]) - 75.0).abs() < 1e-9);
    }

    #[test]
    fn test_avg_progress_all_zero() {
        assert_eq!(calculate_average_progress(&[0.0, 0.0, 0.0]), 0.0);
    }

    #[test]
    fn test_avg_progress_mixed() {
        let result = calculate_average_progress(&[10.0, 20.0, 30.0, 40.0]);
        assert!((result - 25.0).abs() < 1e-9);
    }

    // ---- count_risks_by_level ----

    #[test]
    fn test_count_risks_empty() {
        assert_eq!(count_risks_by_level(&[]), (0, 0, 0, 0));
    }

    #[test]
    fn test_count_risks_all_levels() {
        // 1=low, 6=medium, 13=high, 20=critical
        assert_eq!(count_risks_by_level(&[1, 6, 13, 20]), (1, 1, 1, 1));
    }

    #[test]
    fn test_count_risks_all_low() {
        assert_eq!(count_risks_by_level(&[1, 2, 3, 4, 5]), (5, 0, 0, 0));
    }

    #[test]
    fn test_count_risks_mixed() {
        // low: 3, 5 (2), medium: 8, 12 (2), high: 15 (1), critical: 25 (1)
        assert_eq!(count_risks_by_level(&[3, 5, 8, 12, 15, 25]), (2, 2, 1, 1));
    }

    #[test]
    fn test_count_risks_out_of_range_defaults_low() {
        assert_eq!(count_risks_by_level(&[0, 100]), (2, 0, 0, 0));
    }

    // ---- calculate_completion_rate ----

    #[test]
    fn test_completion_rate_zero_total() {
        assert_eq!(calculate_completion_rate(5, 0), 0.0);
        assert_eq!(calculate_completion_rate(5, -1), 0.0);
    }

    #[test]
    fn test_completion_rate_half() {
        assert!((calculate_completion_rate(5, 10) - 50.0).abs() < 1e-9);
    }

    #[test]
    fn test_completion_rate_full() {
        assert!((calculate_completion_rate(10, 10) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn test_completion_rate_none() {
        assert_eq!(calculate_completion_rate(0, 10), 0.0);
    }

    #[test]
    fn test_completion_rate_clamps_overflow() {
        assert_eq!(calculate_completion_rate(15, 10), 100.0);
    }
}

#[cfg(test)]
mod stats_filter_tests {
    use super::*;

    fn q(
        start: Option<&str>,
        end: Option<&str>,
        status: Option<&str>,
        limit: Option<i64>,
    ) -> StatsQuery {
        StatsQuery {
            start_date: start.map(str::to_string),
            end_date: end.map(str::to_string),
            status: status.map(str::to_string),
            limit,
        }
    }

    fn parse_ok(q: &StatsQuery) -> StatsFilter {
        match StatsFilter::parse(q) {
            Ok(f) => f,
            Err(e) => panic!("应解析成功，实际报错: {e}"),
        }
    }

    #[test]
    fn empty_means_no_filter() {
        let f = parse_ok(&q(None, None, None, None));
        assert!(f.start.is_none() && f.end.is_none() && f.status.is_none() && f.limit.is_none());
    }

    #[test]
    fn date_only_is_midnight_utc() {
        let f = parse_ok(&q(Some("2026-01-01"), Some("2026-12-31"), None, None));
        assert_eq!(
            f.start.map(|t| t.to_rfc3339()).unwrap_or_default(),
            "2026-01-01T00:00:00+00:00"
        );
        assert_eq!(
            f.end.map(|t| t.to_rfc3339()).unwrap_or_default(),
            "2026-12-31T00:00:00+00:00"
        );
    }

    #[test]
    fn blank_status_is_none() {
        let f = parse_ok(&q(None, None, Some("   "), None));
        assert!(f.status.is_none());
    }

    #[test]
    fn reversed_range_and_bad_limit_are_rejected() {
        assert!(
            StatsFilter::parse(&q(Some("2026-12-31"), Some("2026-01-01"), None, None)).is_err()
        );
        assert!(StatsFilter::parse(&q(None, None, None, Some(0))).is_err());
        assert!(StatsFilter::parse(&q(Some("01/01/2026"), None, None, None)).is_err());
    }

    #[test]
    fn limit_is_clamped_to_200() {
        let f = parse_ok(&q(None, None, None, Some(9999)));
        assert_eq!(f.limit, Some(200));
    }
}
