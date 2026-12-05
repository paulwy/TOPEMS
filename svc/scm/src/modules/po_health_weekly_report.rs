//! 整改周报（T185）。
//!
//! 前面几批都在解决「看得见」：总览给分数、趋势给方向。到了周会现场，
//! 主管要的是能直接念出来的一段话——本周新挂了多少、闭环多少、升级几次、
//! 催了几批、谁在收尾。这一步把这些按自然周切好。

use std::collections::HashMap;

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-weekly-report", get(report))
}

#[derive(Debug, Deserialize)]
pub struct ReportQuery {
    pub weeks: Option<i64>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeekRow {
    pub start: String,
    pub end: String,
    pub new_actions: i64,
    pub closed_actions: i64,
    /// 新增 - 闭环，正数是缺口在扩大。
    pub net: i64,
    pub escalated: i64,
    pub reminded_batches: i64,
    /// 闭环最多的责任人，逗号分隔（最多 3 位）。
    pub top_owners: String,
    /// 当周最后一条健康度快照分数；没有则为 null。
    pub score: Option<i32>,
    pub note: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyReport {
    pub weeks: i64,
    pub rows: Vec<WeekRow>,
    /// 可直接粘进周会纪要的纯文本。
    pub digest: String,
}

#[must_use]
pub fn net_note(new_actions: i64, closed_actions: i64) -> &'static str {
    let net = new_actions - closed_actions;
    if net > 0 {
        "缺口扩大"
    } else if net < 0 {
        "在收口"
    } else {
        "进出持平"
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-weekly-report",
    operation_id = "scm_po_health_weekly_report",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn report(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ReportQuery>,
) -> ApiResponse<WeeklyReport> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let weeks = q.weeks.unwrap_or(4).clamp(1, 12);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH weeks AS (
            SELECT date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                   - (i * 7) AS start_date
            FROM generate_series(0, $2::integer - 1) AS i
        ),
        a AS (
            SELECT date_trunc('week', created_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(*)::bigint AS cnt
            FROM scm.po_health_actions
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL
            GROUP BY 1
        ),
        c AS (
            SELECT date_trunc('week', updated_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(*)::bigint AS cnt
            FROM scm.po_health_actions
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status = 'closed'
            GROUP BY 1
        ),
        e AS (
            SELECT date_trunc('week', created_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(*)::bigint AS cnt
            FROM scm.po_health_escalation_notices
            WHERE tenant_id = $1::uuid
            GROUP BY 1
        ),
        r AS (
            SELECT date_trunc('week', created_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(DISTINCT batch_no)::bigint AS cnt
            FROM scm.po_health_reminders
            WHERE tenant_id = $1::uuid
            GROUP BY 1
        )
        SELECT to_char(w.start_date, 'MM-DD') AS start,
               to_char(w.start_date + 6, 'MM-DD') AS end,
               to_char(w.start_date, 'YYYY-MM-DD') AS wk_start,
               to_char(w.start_date + 6, 'YYYY-MM-DD') AS wk_end,
               COALESCE(a.cnt, 0)::bigint AS new_actions,
               COALESCE(c.cnt, 0)::bigint AS closed_actions,
               COALESCE(e.cnt, 0)::bigint AS escalated,
               COALESCE(r.cnt, 0)::bigint AS reminded
        FROM weeks w
        LEFT JOIN a ON a.wk = w.start_date
        LEFT JOIN c ON c.wk = w.start_date
        LEFT JOIN e ON e.wk = w.start_date
        LEFT JOIN r ON r.wk = w.start_date
        ORDER BY w.start_date ASC
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4));

    let rows = match sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改周报汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报汇总失败", e));
        }
    };

    let owner_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT to_char(date_trunc('week', updated_at AT TIME ZONE 'Asia/Shanghai')::date,
                       'YYYY-MM-DD') AS wk,
               owner_name,
               COUNT(*)::bigint AS cnt
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid
          AND deleted_at IS NULL
          AND status = 'closed'
          AND owner_name IS NOT NULL
          AND updated_at >= date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                           - (($2::integer - 1) * 7)
        GROUP BY 1, 2
        ORDER BY 1 ASC, cnt DESC
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4));

    let owners = match owner_sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改周报责任人汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报责任人汇总失败", e));
        }
    };

    let score_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT to_char(snapshot_date, 'YYYY-MM-DD') AS day, score
        FROM scm.po_health_snapshots
        WHERE tenant_id = $1::uuid
          AND snapshot_date >= date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                              - (($2::integer - 1) * 7)
        ORDER BY snapshot_date ASC
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4));

    let scores = match score_sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改周报分数汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报分数汇总失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut owner_map: HashMap<String, Vec<String>> = HashMap::new();
    for row in &owners {
        let wk: String = row.try_get("wk").unwrap_or_default();
        let name: String = row.try_get("owner_name").unwrap_or_default();
        let cnt: i64 = row.try_get("cnt").unwrap_or(0);
        owner_map
            .entry(wk)
            .or_default()
            .push(format!("{name}({cnt})"));
    }

    let mut rows_out = Vec::with_capacity(rows.len());
    for row in &rows {
        let start: String = row.try_get("start").unwrap_or_default();
        let end: String = row.try_get("end").unwrap_or_default();
        let new_actions: i64 = row.try_get("new_actions").unwrap_or(0);
        let closed_actions: i64 = row.try_get("closed_actions").unwrap_or(0);
        let escalated: i64 = row.try_get("escalated").unwrap_or(0);
        let reminded: i64 = row.try_get("reminded").unwrap_or(0);
        let net = new_actions - closed_actions;
        let wk_start: String = row.try_get("wk_start").unwrap_or_default();
        let wk_end: String = row.try_get("wk_end").unwrap_or_default();
        let top = owner_map
            .get(&wk_start)
            .map(|v| v.iter().take(3).cloned().collect::<Vec<_>>().join("、"))
            .unwrap_or_default();
        let score = scores
            .iter()
            .filter_map(|s| {
                let day: String = s.try_get("day").unwrap_or_default();
                let val: i32 = s.try_get("score").unwrap_or(0);
                if day.as_str() <= wk_end.as_str() {
                    Some(val)
                } else {
                    None
                }
            })
            .last();
        let note = net_note(new_actions, closed_actions).to_string();
        rows_out.push(WeekRow {
            start,
            end,
            new_actions,
            closed_actions,
            net,
            escalated,
            reminded_batches: reminded,
            top_owners: top,
            score,
            note,
        });
    }

    let digest = build_digest(&rows_out);
    ApiResponse::success(
        WeeklyReport {
            weeks,
            rows: rows_out,
            digest,
        },
        "ok",
    )
}

fn build_digest(rows: &[WeekRow]) -> String {
    if rows.is_empty() {
        return "本周暂无整改数据".to_string();
    }
    let mut lines = String::from("整改周报\n");
    for r in rows {
        lines.push_str(&format!(
            "· {}~{}：新挂 {} 张、闭环 {} 张（{} {}），升级 {} 次，催办 {} 批{}\n",
            r.start,
            r.end,
            r.new_actions,
            r.closed_actions,
            r.net,
            r.note,
            r.escalated,
            r.reminded_batches,
            r.score
                .map_or(String::new(), |s| format!("，周末 {} 分", s))
        ));
    }
    if let Some(last) = rows.last() {
        if !last.top_owners.is_empty() {
            lines.push_str(&format!("本周收尾主力：{}\n", last.top_owners));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_note_reads_gap() {
        assert_eq!(net_note(3, 1), "缺口扩大");
        assert_eq!(net_note(1, 3), "在收口");
        assert_eq!(net_note(2, 2), "进出持平");
    }

    #[test]
    fn digest_mentions_each_week() {
        let rows = vec![WeekRow {
            start: "11-24".into(),
            end: "11-30".into(),
            new_actions: 2,
            closed_actions: 5,
            net: -3,
            escalated: 1,
            reminded_batches: 2,
            top_owners: "张伟(4)".into(),
            score: Some(38),
            note: "在收口".into(),
        }];
        let text = build_digest(&rows);
        assert!(text.contains("11-24~11-30"));
        assert!(text.contains("周末 38 分"));
        assert!(text.contains("张伟(4)"));
    }
}
