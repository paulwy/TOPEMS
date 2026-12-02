//! 送货预约（`/scm/delivery-appointment`）的概览统计。
//!
//! 该页面原来读 `/delivery-appointments/stats`，但那个统计的 `total` 与
//! `by_status` 两条 SQL 都漏了 `deleted_at IS NULL`：演示数据里 4 条预约有
//! 2 条已软删，于是概览卡写「预约总数 4」，列表底部却写「共 2 条」，
//! 同一个页面上两个数字互相打架。
//!
//! 更糟的是列表接口本身：`SELECT` 没有 `deleted_at IS NULL`，`COUNT(*)` 有，
//! 一次返回 4 行、total 却是 2，前端"共 2 条"下面摆着 4 行数据，翻页也会错。
//!
//! 本模块统一出一份口径干净的概览：所有计数都过滤软删，状态分布与排期分布
//! 分开算，前端卡片与列表 total 从此同源。

use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use super::ApiState;
use crate::shared::permission::{
    check_permission, check_scm_code, require_tenant_bind, ModulePermission,
};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/delivery-appointments/overview", get(delivery_overview))
}

/// 排期分布：按「是否该到了」切分未完结的预约。
#[derive(Debug, Clone, Serialize, Default)]
pub struct ScheduleBucket {
    /// 送货日期已过、仍未报到
    pub overdue: i64,
    /// 送货日期就是今天
    pub today: i64,
    /// 未来 7 天内（不含今天）
    pub next_7_days: i64,
    /// 7 天以后
    pub later: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeliveryOverview {
    /// 有效预约总数（已排除软删）
    pub total: i64,
    /// 按状态分布（已排除软删）
    pub by_status: std::collections::BTreeMap<String, i64>,
    pub schedule: ScheduleBucket,
    /// 待审批
    pub pending_approval: i64,
    /// 已批准、等车到
    pub awaiting_arrival: i64,
    /// 已报到、未完成
    pub in_progress: i64,
    pub completed: i64,
    pub canceled: i64,
    /// 完成率 = 已完成 / (已完成 + 待审批 + 已批准 + 在途)，取消不计入分母
    pub completion_rate: f64,
    /// 准点率 = 已完成且实际到货日期 <= 预约日期 / 已完成
    pub on_time_rate: f64,
    /// 已完成但迟到
    pub late: i64,
}

/// 百分比，保留一位小数；分母为 0 返回 0。
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub fn percent(part: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss, clippy::as_conversions)]
    let v = part as f64 * 100.0 / total as f64;
    (v * 10.0).round() / 10.0
}

/// 完成率：分母剔除取消单，避免「取消越多完成率越高」的错觉。
pub fn completion_rate(completed: i64, pending: i64, approved: i64, in_progress: i64) -> f64 {
    percent(completed, completed + pending + approved + in_progress)
}

/// 把「距今天数」映射到排期桶。`days` 为负表示已过预约日。
pub fn schedule_bucket(days: i64) -> u8 {
    if days < 0 {
        0 // overdue
    } else if days == 0 {
        1 // today
    } else if days <= 7 {
        2 // next_7_days
    } else {
        3 // later
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/delivery-appointments/overview",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/delivery-overview"
)]
pub async fn delivery_overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:read", &ModulePermission::PurchaseOrderRead) {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    match check_permission(
        &state.db,
        &claims,
        &ModulePermission::SupplierDeliveryAppointmentRead,
    )
    .await
    {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut overview = DeliveryOverview::default();

    let status_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status, COUNT(*)::int8 AS count
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        GROUP BY status
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    if let Ok(rows) = status_rows {
        for row in rows {
            let status: String = row.try_get("status").unwrap_or_default();
            let count: i64 = row.try_get("count").unwrap_or(0);
            overview.total += count;
            match status.as_str() {
                "pending" => overview.pending_approval += count,
                "approved" => overview.awaiting_arrival += count,
                "arrived" | "in_progress" => overview.in_progress += count,
                "completed" => overview.completed += count,
                "canceled" | "cancelled" | "rejected" => overview.canceled += count,
                _ => {}
            }
            overview.by_status.insert(status, count);
        }
    }

    // 排期桶：只统计还没到货的（待审批/已批准），按「距今天数」分组。
    let bucket_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        -- date - date 返回 int4，直接 try_get::<i64> 会解码失败被吞成 0，必须显式 ::int8
        SELECT (delivery_date - CURRENT_DATE)::int8 AS days, COUNT(*)::int8 AS count
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid
          AND deleted_at IS NULL
          AND status IN ('pending', 'approved')
        GROUP BY 1
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    if let Ok(rows) = bucket_rows {
        for row in rows {
            let days: i64 = row.try_get("days").unwrap_or(0);
            let count: i64 = row.try_get("count").unwrap_or(0);
            match schedule_bucket(days) {
                0 => overview.schedule.overdue += count,
                1 => overview.schedule.today += count,
                2 => overview.schedule.next_7_days += count,
                _ => overview.schedule.later += count,
            }
        }
    }

    let late = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid
          AND deleted_at IS NULL
          AND status = 'completed'
          AND actual_arrival_time IS NOT NULL
          AND actual_arrival_time::date > delivery_date
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);
    overview.late = late;

    overview.completion_rate = completion_rate(
        overview.completed,
        overview.pending_approval,
        overview.awaiting_arrival,
        overview.in_progress,
    );
    let on_time = (overview.completed - overview.late).max(0);
    overview.on_time_rate = percent(on_time, overview.completed);

    ApiResponse::success(
        serde_json::to_value(overview).unwrap_or_else(|_| serde_json::json!({})),
        "获取送货预约概览成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_guards_zero_denominator() {
        assert_eq!(percent(0, 0), 0.0);
        assert_eq!(percent(1, 3), 33.3);
        assert_eq!(percent(2, 2), 100.0);
    }

    #[test]
    fn completion_rate_excludes_canceled() {
        // 4 待审 + 1 批准 + 1 在途 + 2 完成 → 2/8 = 25.0
        assert_eq!(completion_rate(2, 4, 1, 1), 25.0);
        // 全部取消 → 分母 0 → 0，不是 100
        assert_eq!(completion_rate(0, 0, 0, 0), 0.0);
    }

    #[test]
    fn schedule_bucket_maps_day_offsets() {
        assert_eq!(schedule_bucket(-3), 0);
        assert_eq!(schedule_bucket(0), 1);
        assert_eq!(schedule_bucket(1), 2);
        assert_eq!(schedule_bucket(7), 2);
        assert_eq!(schedule_bucket(8), 3);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
