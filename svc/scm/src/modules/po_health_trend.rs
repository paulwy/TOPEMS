//! 整改健康度趋势（T184）。
//!
//! T183 只能回答「现在多少分」，答不了「是在变好还是变差」——主管看到 46 分
//! 的第一反应就是问上周多少。这一步把每天的分数留痕，趋势才说得清。
//!
//! 口径：
//! - 每天最多一条快照（tenant + 日期唯一），重复记录取当天最新一次覆盖；
//! - 快照只存分数与四个关键扣分项，明细仍由总览实时算；
//! - 趋势返回按日期升序的点位，带与上一点的分数差。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::po_health_overview::{counts_of, grade_label, grade_of};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/health-trend", get(trend))
        .route(
            "/purchase-orders/health-trend/snapshot",
            post(take_snapshot),
        )
}

#[derive(Debug, Deserialize)]
pub struct TrendQuery {
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrendPoint {
    pub date: String,
    pub score: i32,
    pub grade: String,
    pub grade_label: String,
    pub actions_overdue: i64,
    pub notices_pending: i64,
    pub receipts_overdue: i64,
    pub behind_owners: i64,
    /// 与上一点的分数差；首点为 0。
    pub delta: i32,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HealthTrend {
    pub days: i64,
    pub points: Vec<TrendPoint>,
    /// 最新一点相对上一点的分数变化。
    pub latest_delta: i32,
    pub direction: String,
    pub hint: String,
}

fn direction_of(delta: i32) -> &'static str {
    if delta > 0 {
        "up"
    } else if delta < 0 {
        "down"
    } else {
        "flat"
    }
}

#[must_use]
pub fn delta_label(delta: i32) -> String {
    if delta > 0 {
        format!("+{delta}")
    } else {
        delta.to_string()
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-trend",
    operation_id = "scm_po_health_trend",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn trend(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<TrendQuery>,
) -> ApiResponse<HealthTrend> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(14).clamp(1, 90);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT to_char(snapshot_date, 'YYYY-MM-DD') AS day,
               score, grade,
               actions_overdue, notices_pending, receipts_overdue, behind_owners
        FROM scm.po_health_snapshots
        WHERE tenant_id = $1::uuid
          AND snapshot_date >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - ($2::integer - 1)
        ORDER BY snapshot_date ASC
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(days).unwrap_or(14));

    let rows = match sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改健康度趋势查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改健康度趋势查询失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut points = Vec::with_capacity(rows.len());
    let mut prev: Option<i32> = None;
    for row in &rows {
        let score: i32 = row.try_get("score").unwrap_or(0);
        let grade: String = row.try_get("grade").unwrap_or_else(|_| "alert".to_string());
        let delta = prev.map_or(0, |p| score - p);
        points.push(TrendPoint {
            date: row.try_get("day").unwrap_or_default(),
            score,
            grade_label: grade_label(&grade).to_string(),
            grade,
            actions_overdue: i64::from(row.try_get::<i32, _>("actions_overdue").unwrap_or(0)),
            notices_pending: i64::from(row.try_get::<i32, _>("notices_pending").unwrap_or(0)),
            receipts_overdue: i64::from(row.try_get::<i32, _>("receipts_overdue").unwrap_or(0)),
            behind_owners: i64::from(row.try_get::<i32, _>("behind_owners").unwrap_or(0)),
            delta,
        });
        prev = Some(score);
    }

    let latest_delta = points.last().map_or(0, |p| p.delta);
    let direction = direction_of(latest_delta).to_string();
    let hint = match points.last() {
        None => format!("{days} 天内还没有快照，点「记今天」开始留痕"),
        Some(last) => {
            let trend_word = match direction.as_str() {
                "up" => "比上次高",
                "down" => "比上次低",
                _ => "与上次持平",
            };
            format!(
                "最近一条 {} 为 {} 分（{}），{} {} 分；窗口内共 {} 条快照",
                last.date,
                last.score,
                last.grade_label,
                trend_word,
                latest_delta.abs(),
                points.len()
            )
        }
    };

    ApiResponse::success(
        HealthTrend {
            days,
            points,
            latest_delta,
            direction,
            hint,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-trend/snapshot",
    operation_id = "scm_po_health_trend_snapshot",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn take_snapshot(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<TrendPoint> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let counts = match counts_of(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改健康度快照取数失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改健康度快照取数失败", e));
        }
    };
    let score = counts.score();
    let grade = grade_of(score).to_string();

    let today_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_health_snapshots
            (tenant_id, snapshot_date, score, grade,
             actions_overdue, notices_pending, receipts_overdue, behind_owners)
        VALUES (
            $1::uuid,
            (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date,
            $2, $3, $4, $5, $6, $7
        )
        ON CONFLICT (tenant_id, snapshot_date) DO UPDATE SET
            score = EXCLUDED.score,
            grade = EXCLUDED.grade,
            actions_overdue = EXCLUDED.actions_overdue,
            notices_pending = EXCLUDED.notices_pending,
            receipts_overdue = EXCLUDED.receipts_overdue,
            behind_owners = EXCLUDED.behind_owners,
            created_at = now()
        RETURNING to_char(snapshot_date, 'YYYY-MM-DD') AS day, score, grade
        "#
    ))
    .bind(tenant)
    .bind(score)
    .bind(&grade)
    .bind(i32::try_from(counts.actions_overdue).unwrap_or(0))
    .bind(i32::try_from(counts.notices_pending).unwrap_or(0))
    .bind(i32::try_from(counts.receipts_overdue).unwrap_or(0))
    .bind(i32::try_from(counts.behind_owners).unwrap_or(0));

    let row = match today_sql.fetch_one(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改健康度快照写入失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改健康度快照写入失败", e));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("整改健康度快照提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改健康度快照提交失败", e));
        }
    }

    ApiResponse::success(
        TrendPoint {
            date: row.try_get("day").unwrap_or_default(),
            score: row.try_get("score").unwrap_or(score),
            grade_label: grade_label(&grade).to_string(),
            grade,
            actions_overdue: counts.actions_overdue,
            notices_pending: counts.notices_pending,
            receipts_overdue: counts.receipts_overdue,
            behind_owners: counts.behind_owners,
            delta: 0,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_and_label() {
        assert_eq!(direction_of(6), "up");
        assert_eq!(direction_of(-6), "down");
        assert_eq!(direction_of(0), "flat");
        assert_eq!(delta_label(6), "+6");
        assert_eq!(delta_label(-6), "-6");
        assert_eq!(delta_label(0), "0");
    }
}
