//! 整改承诺兑现（T191）。
//!
//! 前面几步都在往前推：待办、催办、定向提醒。但主管真正被问的是另一句——
//! 「答应的事，最后有几件按时做到了？」。这里把 po_health_actions 上登记的
//! 承诺日期与闭环时间对一遍，给出按期率、平均延误和按人的兑现情况。
//!
//! 口径：
//! - 承诺 = 登记了 due_date 的整改动作；没承诺日的只计数，不进比率；
//! - 已闭环（status=closed）：闭环日 ≤ 承诺日算按期，晚于承诺日算超期；
//! - 在办（open/notified）：承诺日已过算在办逾期，否则算在办在期；
//! - 闭环日取 updated_at 的东八区日期，与 due_date 同口径比较；
//! - 比率与严重度由纯函数算，列表/统计/前端共用一套规则。

use crate::modules::po_health_owner_closure::owner_name_of;
use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use chrono::NaiveDate;
use serde::Serialize;
use sqlx::Row;
use std::collections::BTreeMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const OVERDUE_LIMIT: usize = 10;
const LATE_LIMIT: usize = 8;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-commitment", get(board))
}

/// 按期率（百分比，保留一位小数）：只在已闭环且有承诺的样本上算。
#[must_use]
pub fn on_time_rate(on_time: u32, late: u32) -> Option<f64> {
    let total = on_time + late;
    if total == 0 {
        return None;
    }
    Some((f64::from(on_time) * 1000.0 / f64::from(total)).round() / 10.0)
}

/// 超期天数：闭环日晚于承诺日才算，负数记 0。
#[must_use]
pub fn late_days(due: &NaiveDate, closed_on: &NaiveDate) -> i64 {
    (*closed_on - *due).num_days().max(0)
}

/// 严重度：有人在办逾期就是 alert；有超期闭环、或按期率不满时 watch。
#[must_use]
pub fn severity_of(open_overdue: u32, late: u32) -> &'static str {
    if open_overdue > 0 {
        "alert"
    } else if late > 0 {
        "watch"
    } else {
        "ok"
    }
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OwnerCommitRow {
    /// 责任人姓名；没有责任人时为 None。
    pub owner_name: Option<String>,
    /// 聚合键：有责任人时为姓名，没有则为 unassigned。
    pub owner_key: String,
    pub promised: u32,
    pub on_time: u32,
    pub late: u32,
    pub open_intime: u32,
    pub open_overdue: u32,
    pub on_time_rate: Option<f64>,
    pub avg_late_days: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverdueRow {
    pub po_no: String,
    pub owner_name: Option<String>,
    pub due_date: String,
    pub days_overdue: i64,
    pub status: String,
    pub status_label: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LateRow {
    pub po_no: String,
    pub owner_name: Option<String>,
    pub due_date: String,
    pub closed_on: String,
    pub days_late: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitmentBoard {
    pub as_of: String,
    pub promised: u32,
    pub on_time: u32,
    pub late: u32,
    pub open_intime: u32,
    pub open_overdue: u32,
    pub no_promise: u32,
    pub on_time_rate: Option<f64>,
    pub avg_late_days: Option<f64>,
    pub severity: String,
    pub hint: String,
    pub owners: Vec<OwnerCommitRow>,
    pub overdue: Vec<OverdueRow>,
    pub late_list: Vec<LateRow>,
}

fn today_cst() -> NaiveDate {
    let now = chrono::Utc::now();
    (now + chrono::Duration::hours(8)).date_naive()
}

fn action_status_label(status: &str) -> &'static str {
    match status {
        "closed" => "已闭环",
        "notified" => "已通知供应商",
        _ => "待处置",
    }
}

/// 一条整改动作的兑现归类。
enum Commit {
    NoPromise,
    OpenIntime,
    OpenOverdue(i64),
    OnTime,
    Late(i64),
}

fn classify(
    status: &str,
    due: Option<NaiveDate>,
    closed: Option<NaiveDate>,
    today: NaiveDate,
) -> Commit {
    let Some(due) = due else {
        return Commit::NoPromise;
    };
    if status == "closed" {
        return match closed {
            Some(c) if late_days(&due, &c) > 0 => Commit::Late(late_days(&due, &c)),
            Some(_) => Commit::OnTime,
            // 闭环但取不到闭环日：按期末处理，不倒推成超期。
            None => Commit::OnTime,
        };
    }
    if due < today {
        Commit::OpenOverdue((today - due).num_days())
    } else {
        Commit::OpenIntime
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-commitment",
    operation_id = "scm_po_health_commitment_get",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
// 理由（clippy::cast_*，2026-12-05）：本函数只把计数器/金额转 f64 算比率与百分比，值域远小于 2^53，精度损失与符号翻转不可能发生；crate 级 deny 下按「函数级 allow + 理由」口径放行。
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub(crate) async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<CommitmentBoard> {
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

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               COALESCE(owner_name, '') AS owner_name,
               status,
               due_date,
               CASE WHEN status = 'closed'
                    THEN (updated_at AT TIME ZONE 'Asia/Shanghai')::date
               END AS closed_on
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        ORDER BY due_date NULLS LAST, po_no
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取整改承诺失败", e));
        }
    };

    let today = today_cst();
    let mut owners: BTreeMap<String, OwnerCommitRow> = BTreeMap::new();
    let mut promised = 0u32;
    let mut on_time = 0u32;
    let mut late = 0u32;
    let mut open_intime = 0u32;
    let mut open_overdue = 0u32;
    let mut no_promise = 0u32;
    let mut late_days_sum: i64 = 0;
    let mut overdue_rows: Vec<OverdueRow> = Vec::new();
    let mut late_rows: Vec<LateRow> = Vec::new();

    for r in &rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let raw_owner: String = r.try_get("owner_name").unwrap_or_default();
        let owner_name = owner_name_of(Some(raw_owner.as_str()));
        let owner_key = owner_name
            .clone()
            .unwrap_or_else(|| "unassigned".to_string());
        let status: String = r.try_get("status").unwrap_or_default();
        let due: Option<NaiveDate> = r.try_get("due_date").ok().flatten();
        let closed: Option<NaiveDate> = r.try_get("closed_on").ok().flatten();
        if due.is_some() {
            promised += 1;
        }

        let entry = owners.entry(owner_key.clone()).or_insert(OwnerCommitRow {
            owner_name: owner_name.clone(),
            owner_key: owner_key.clone(),
            promised: 0,
            on_time: 0,
            late: 0,
            open_intime: 0,
            open_overdue: 0,
            on_time_rate: None,
            avg_late_days: None,
        });
        if due.is_some() {
            entry.promised += 1;
        }

        match classify(&status, due, closed, today) {
            Commit::NoPromise => no_promise += 1,
            Commit::OpenIntime => {
                open_intime += 1;
                entry.open_intime += 1;
            }
            Commit::OpenOverdue(days) => {
                open_overdue += 1;
                entry.open_overdue += 1;
                overdue_rows.push(OverdueRow {
                    po_no: po_no.clone(),
                    owner_name: owner_name.clone(),
                    due_date: due.map(|d| d.to_string()).unwrap_or_default(),
                    days_overdue: days,
                    status: status.clone(),
                    status_label: action_status_label(&status).to_string(),
                });
            }
            Commit::OnTime => {
                on_time += 1;
                entry.on_time += 1;
            }
            Commit::Late(days) => {
                late += 1;
                late_days_sum += days;
                entry.late += 1;
                if let (Some(d), Some(c)) = (due, closed) {
                    late_rows.push(LateRow {
                        po_no: po_no.clone(),
                        owner_name: owner_name.clone(),
                        due_date: d.to_string(),
                        closed_on: c.to_string(),
                        days_late: days,
                    });
                }
            }
        }
    }

    let rate = on_time_rate(on_time, late);
    let avg_late = if late == 0 {
        None
    } else {
        Some((late_days_sum as f64 / f64::from(late) * 10.0).round() / 10.0)
    };

    let mut owner_list: Vec<OwnerCommitRow> = owners
        .into_values()
        .map(|mut o| {
            o.on_time_rate = on_time_rate(o.on_time, o.late);
            o
        })
        .collect();
    owner_list.sort_by(|a, b| {
        b.open_overdue
            .cmp(&a.open_overdue)
            .then(b.late.cmp(&a.late))
            .then(b.promised.cmp(&a.promised))
            .then(a.owner_key.cmp(&b.owner_key))
    });

    overdue_rows.sort_by(|a, b| b.days_overdue.cmp(&a.days_overdue));
    overdue_rows.truncate(OVERDUE_LIMIT);
    late_rows.sort_by(|a, b| a.closed_on.cmp(&b.closed_on));
    if late_rows.len() > LATE_LIMIT {
        late_rows.drain(..late_rows.len() - LATE_LIMIT);
    }

    let severity = severity_of(open_overdue, late).to_string();
    let hint = build_hint(promised, on_time, late, open_overdue, rate, avg_late);

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        CommitmentBoard {
            as_of: today.to_string(),
            promised,
            on_time,
            late,
            open_intime,
            open_overdue,
            no_promise,
            on_time_rate: rate,
            avg_late_days: avg_late,
            severity,
            hint,
            owners: owner_list,
            overdue: overdue_rows,
            late_list: late_rows,
        },
        "ok",
    )
}

fn build_hint(
    promised: u32,
    on_time: u32,
    late: u32,
    open_overdue: u32,
    rate: Option<f64>,
    avg_late: Option<f64>,
) -> String {
    if promised == 0 {
        return "还没有登记承诺日的整改动作，先在整改跟踪里填承诺日期，才能算兑现。".to_string();
    }
    let mut s = format!("承诺 {promised} 条：按期 {on_time} / 超期 {late}");
    if let Some(r) = rate {
        s.push_str(&format!("，按期率 {r:.1}%"));
    }
    if let Some(d) = avg_late {
        s.push_str(&format!("，平均延误 {d:.1} 天"));
    }
    if open_overdue > 0 {
        s.push_str(&format!(
            "；另有 {open_overdue} 条在办已过承诺日，尽快约责任人过一遍。"
        ));
    } else {
        s.push_str("；在办件均未过承诺日。");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
    }

    #[test]
    fn rate_rounds_to_one_decimal() {
        assert_eq!(on_time_rate(3, 1), Some(75.0));
        assert_eq!(on_time_rate(2, 1), Some(66.7));
        assert_eq!(on_time_rate(0, 0), None);
        assert_eq!(on_time_rate(2, 0), Some(100.0));
    }

    #[test]
    fn late_days_never_negative() {
        assert_eq!(late_days(&d("2026-12-01"), &d("2026-12-05")), 4);
        assert_eq!(late_days(&d("2026-12-05"), &d("2026-12-05")), 0);
        assert_eq!(late_days(&d("2026-12-08"), &d("2026-12-05")), 0);
    }

    #[test]
    fn severity_priority() {
        assert_eq!(severity_of(1, 0), "alert");
        assert_eq!(severity_of(0, 2), "watch");
        assert_eq!(severity_of(0, 0), "ok");
    }

    #[test]
    fn classify_branches() {
        let today = d("2026-12-05");
        assert!(matches!(
            classify("open", Some(d("2026-12-04")), None, today),
            Commit::OpenOverdue(1)
        ));
        assert!(matches!(
            classify("open", Some(d("2026-12-08")), None, today),
            Commit::OpenIntime
        ));
        assert!(matches!(
            classify(
                "closed",
                Some(d("2026-12-01")),
                Some(d("2026-12-06")),
                today
            ),
            Commit::Late(5)
        ));
        assert!(matches!(
            classify(
                "closed",
                Some(d("2026-12-01")),
                Some(d("2026-12-01")),
                today
            ),
            Commit::OnTime
        ));
        assert!(matches!(
            classify("open", None, None, today),
            Commit::NoPromise
        ));
    }
}
