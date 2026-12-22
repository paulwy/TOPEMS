//! HRM 工作台概览（/dashboard）
//!
//! 前端 `hrmDashboardApi.getOverview()` 调用 `GET /api/hrm/dashboard`。
//! 历史上该路由以「零值兜底」实现，接口恒返回 0 / 空数组，
//! 与 `/employees/stats` 等真实聚合口径直接矛盾（有员工却报 0 人），属于编造数据。
//! 现改为按真实聚合出数，口径与各列表页/统计接口保持一致：
//! - total_employees：在职（status='active'）员工数
//! - new_hires：近 30 天入职的在职员工数
//! - on_leave：今天处于已批准休假区间内的员工数（去重）
//! - avg_salary：在职员工的平均月薪（`hrm.employees.monthly_salary`，>0 才计入）
//! - department_distribution：在职员工按部门分布（未分配部门归入「未分配」）
//! - hire_trend：近 6 个自然月的入职人数（按月，格式 YYYY-MM）
//! - education_distribution：在职员工按学历分布（空值归入「未填写」）
//!
//! 所有查询都在租户 RLS 事务内执行（`only_own_schema_query!` + `RlsTxnCell`），
//! 不做任何估算或补零以外的推断。

use axum::{extract::Extension, routing::get, Router};
use serde::Serialize;
use sqlx::FromRow;

use super::ApiState;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/dashboard", get(get_dashboard))
}

/// 顶部统计卡口径（单行聚合）
#[derive(Debug, FromRow)]
struct DashboardCore {
    total_employees: i64,
    new_hires: i64,
    avg_salary: f64,
}

/// 名称 + 计数的通用分布行（部门/学历/入职趋势共用）
#[derive(Debug, FromRow, Serialize)]
struct NamedCount {
    name: String,
    value: i64,
}

/// 分布行 → JSON 数组（保持查询顺序，不做二次排序）
fn named_series(rows: Vec<NamedCount>) -> Vec<serde_json::Value> {
    rows.into_iter()
        .map(|row| serde_json::json!({ "name": row.name, "value": row.value }))
        .collect()
}

/// GET /dashboard — HRM 工作台概览（真实聚合）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["hrm:dashboard:read"])),
    path = "/dashboard",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "dashboard"
)]
pub async fn get_dashboard(
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");

    // 1) 员工总量 / 近 30 天入职 / 平均月薪
    let core = sqlx::query_as::<_, DashboardCore>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT
            COUNT(*) FILTER (WHERE status = 'active')::bigint AS total_employees,
            COUNT(*) FILTER (
                WHERE status = 'active'
                  AND hire_date IS NOT NULL
                  AND hire_date >= CURRENT_DATE - INTERVAL '30 days'
            )::bigint AS new_hires,
            COALESCE(
                AVG(monthly_salary) FILTER (WHERE status = 'active' AND monthly_salary > 0),
                0
            )::float8 AS avg_salary
        FROM hrm.employees
        WHERE deleted_at IS NULL
        "#
    ))
    .fetch_one(&mut **txn)
    .await;

    let core = match core {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("工作台员工聚合失败: {}", e);
            return ApiResponse::<serde_json::Value>::server_error("工作台员工聚合失败");
        }
    };

    // 2) 今日在假（已批准且覆盖今天的休假，按员工去重）
    let on_leave = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT COUNT(DISTINCT employee_id)::bigint
        FROM hrm.leave_records
        WHERE deleted_at IS NULL
          AND status = 'approved'
          AND start_date::date <= CURRENT_DATE
          AND end_date::date >= CURRENT_DATE
        "#
    ))
    .fetch_one(&mut **txn)
    .await;

    let on_leave = match on_leave {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("工作台在假人数统计失败: {}", e);
            return ApiResponse::<serde_json::Value>::server_error("工作台在假人数统计失败");
        }
    };

    // 3) 部门分布（在职员工；未挂部门归入「未分配」）
    let departments = sqlx::query_as::<_, NamedCount>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT COALESCE(d.name, '未分配') AS name, COUNT(*)::bigint AS value
        FROM hrm.employees e
        LEFT JOIN hrm.departments d
               ON d.id = e.department_id AND d.deleted_at IS NULL
        WHERE e.deleted_at IS NULL
          AND e.status = 'active'
        GROUP BY 1
        ORDER BY value DESC, name
        "#
    ))
    .fetch_all(&mut **txn)
    .await;

    let departments = match departments {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("工作台部门分布统计失败: {}", e);
            return ApiResponse::<serde_json::Value>::server_error("工作台部门分布统计失败");
        }
    };

    // 4) 近 6 个自然月入职趋势
    let hire_trend = sqlx::query_as::<_, NamedCount>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT to_char(date_trunc('month', hire_date), 'YYYY-MM') AS name,
               COUNT(*)::bigint AS value
        FROM hrm.employees
        WHERE deleted_at IS NULL
          AND hire_date IS NOT NULL
          AND hire_date >= date_trunc('month', CURRENT_DATE) - INTERVAL '5 months'
        GROUP BY 1
        ORDER BY 1
        "#
    ))
    .fetch_all(&mut **txn)
    .await;

    let hire_trend = match hire_trend {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("工作台入职趋势统计失败: {}", e);
            return ApiResponse::<serde_json::Value>::server_error("工作台入职趋势统计失败");
        }
    };

    // 5) 学历分布（在职员工；空值归入「未填写」）
    let education = sqlx::query_as::<_, NamedCount>(only_own_schema_query!(
        "hrm",
        r#"
        SELECT COALESCE(NULLIF(TRIM(education), ''), '未填写') AS name,
               COUNT(*)::bigint AS value
        FROM hrm.employees
        WHERE deleted_at IS NULL
          AND status = 'active'
        GROUP BY 1
        ORDER BY value DESC, name
        "#
    ))
    .fetch_all(&mut **txn)
    .await;

    let education = match education {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("工作台学历分布统计失败: {}", e);
            return ApiResponse::<serde_json::Value>::server_error("工作台学历分布统计失败");
        }
    };

    ApiResponse::success(
        serde_json::json!({
            "total_employees": core.total_employees,
            "new_hires": core.new_hires,
            "on_leave": on_leave,
            "avg_salary": core.avg_salary,
            "department_distribution": named_series(departments),
            "hire_trend": named_series(hire_trend),
            "education_distribution": named_series(education)
        }),
        "获取工作台概览成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_series_keeps_order_and_shape() {
        let rows = vec![
            NamedCount {
                name: "研发部".into(),
                value: 3,
            },
            NamedCount {
                name: "未分配".into(),
                value: 1,
            },
        ];
        let series = named_series(rows);
        assert_eq!(series.len(), 2);
        assert_eq!(series[0]["name"], "研发部");
        assert_eq!(series[0]["value"], 3);
        assert_eq!(series[1]["name"], "未分配");
    }

    #[test]
    fn named_series_empty_stays_empty() {
        assert!(named_series(Vec::new()).is_empty());
    }
}
