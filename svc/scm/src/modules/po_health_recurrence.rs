//! 问题复发雷达（T192）。
//!
//! 整改最怕「闭环了但没根治」：同一类问题换个单号又冒出来，台账上看不出来。
//! 每次登记整改时都留了命中项快照（flags，`|` 分隔），这里按命中项反查：
//! 某类问题已经闭环过、现在又出现在在办单上，就是复发。
//!
//! 口径：
//! - 命中项做小写归一、去空、去重，未知项原样展示；
//! - 已闭环（closed）计「销号次数」，在办（open/notified）计「又出现」；
//! - 两者都大于 0 判为复发；
//! - 另外点出「闭环了但备注为空」的单：没留复盘，下次还得重新查。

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
use crate::modules::po_health_supplier_scorecard::{load_scores, WATCH_SCORE};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const TOKEN_LIMIT: usize = 20;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-recurrence", get(board))
}

/// 把 `a|b|c` 拆成归一化命中项：去空、小写、去重。
#[must_use]
pub fn normalize_flags(flags: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in flags.split('|') {
        let t = part.trim().to_lowercase();
        if t.is_empty() || out.contains(&t) {
            continue;
        }
        out.push(t);
    }
    out
}

/// 复发：销号过、且现在又在办。
#[must_use]
pub fn is_recurring(closed: u32, open: u32) -> bool {
    closed > 0 && open > 0
}

/// 命中项中文名；未收录的按原码展示，避免静默吞掉。
#[must_use]
pub fn flag_label(code: &str) -> &str {
    match code {
        "no_contract" => "无合同",
        "contract_invalid" => "合同失效",
        "no_requisition" => "无请购",
        "over_quota" => "超配额",
        "price_above_contract" => "高于合同价",
        "no_batch" => "无批次",
        "late_delivery" => "交期延误",
        "qty_mismatch" => "数量不符",
        "supplier_scorecard" => "供应商考核低分",
        other => other,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurrenceToken {
    pub flag: String,
    pub label: String,
    pub closed_count: u32,
    pub open_count: u32,
    pub recurring: bool,
    pub open_pos: Vec<String>,
    pub closed_pos: Vec<String>,
    pub last_closed_po: Option<String>,
    pub last_closed_on: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedWithoutNote {
    pub po_no: String,
    /// 责任人姓名；没有责任人时为 None。
    pub owner_name: Option<String>,
    pub closed_on: Option<String>,
}

/// 供应商销号后再次低于考核线（T207）：同一家已经因低分被整改过、现在又掉回去。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierRelapse {
    pub supplier_name: String,
    pub score: i32,
    pub closed_actions: u32,
    pub open_actions: u32,
    pub last_closed_on: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurrenceBoard {
    pub as_of: String,
    pub action_count: u32,
    pub token_count: u32,
    pub recurring_count: u32,
    pub closed_count: u32,
    pub closed_without_note: u32,
    pub severity: String,
    pub hint: String,
    pub tokens: Vec<RecurrenceToken>,
    pub no_note_list: Vec<ClosedWithoutNote>,
    /// T207：销号后再次低于考核线的供应商。
    pub supplier_relapses: Vec<SupplierRelapse>,
    /// T226：定级已到期仍未复评的供应商数与名单（按逾期最久排序）。
    pub supplier_review_expired: u32,
    pub supplier_review_expired_names: Vec<String>,
    pub supplier_review_expired_max_days: Option<i64>,
    pub supplier_relapse_count: u32,
}

fn today_cst() -> NaiveDate {
    let now = chrono::Utc::now();
    (now + chrono::Duration::hours(8)).date_naive()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-recurrence",
    operation_id = "scm_po_health_recurrence_get",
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
) -> ApiResponse<RecurrenceBoard> {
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
               COALESCE(flags, '') AS flags,
               COALESCE(note, '') AS note,
               CASE WHEN status = 'closed'
                    THEN (updated_at AT TIME ZONE 'Asia/Shanghai')::date
               END AS closed_on
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        ORDER BY updated_at DESC, po_no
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
            return ApiResponse::from(TopemsError::internal("读取整改命中项失败", e));
        }
    };

    let relapse_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(supplier_name, '(未命名供应商)') AS supplier_name,
               COUNT(*)::bigint AS closed_n,
               MAX((updated_at AT TIME ZONE 'Asia/Shanghai')::date) AS last_closed
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid
          AND flags = 'supplier_scorecard'
          AND status = 'closed'
          AND deleted_at IS NULL
        GROUP BY 1
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let relapse_rows = match relapse_rows {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取供应商整改闭环失败", e));
        }
    };
    let scores = match load_scores(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取供应商考核数据失败", e));
        }
    };

    let mut supplier_relapses: Vec<SupplierRelapse> = Vec::new();
    for s in &scores {
        if s.score >= WATCH_SCORE || s.actions_closed == 0 {
            continue;
        }
        let closed_n = relapse_rows
            .iter()
            .find(|r| {
                let name: String = r.try_get("supplier_name").unwrap_or_default();
                name == s.supplier_name
            })
            .map_or(0, |r| r.try_get::<i64, _>("closed_n").unwrap_or(0));
        let last_closed: Option<NaiveDate> = relapse_rows
            .iter()
            .find(|r| {
                let name: String = r.try_get("supplier_name").unwrap_or_default();
                name == s.supplier_name
            })
            .and_then(|r| r.try_get("last_closed").ok().flatten());
        supplier_relapses.push(SupplierRelapse {
            supplier_name: s.supplier_name.clone(),
            score: s.score,
            closed_actions: u32::try_from(closed_n).unwrap_or(0),
            open_actions: u32::try_from(s.actions_open).unwrap_or(0),
            last_closed_on: last_closed.map(|d| d.to_string()),
        });
    }
    let supplier_relapse_count = u32::try_from(supplier_relapses.len()).unwrap_or(0);

    // T226：定级到期未复评，和复发一样是「表面闭环、风险还在」的信号。
    let review_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH latest AS (
            SELECT DISTINCT ON (supplier_name) supplier_name, valid_until
            FROM scm.po_health_supplier_reviews
            WHERE tenant_id = $1::uuid
            ORDER BY supplier_name, created_at DESC
        )
        SELECT supplier_name,
               ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - valid_until)::bigint AS days
        FROM latest
        WHERE valid_until IS NOT NULL
          AND valid_until < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
        ORDER BY days DESC, supplier_name
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let review_rows = match review_rows {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取供应商定级到期数据失败", e));
        }
    };
    let supplier_review_expired_names: Vec<String> = review_rows
        .iter()
        .take(5)
        .map(|r| r.try_get::<String, _>("supplier_name").unwrap_or_default())
        .collect();
    let supplier_review_expired = u32::try_from(review_rows.len()).unwrap_or(0);
    let supplier_review_expired_max_days: Option<i64> = review_rows
        .first()
        .and_then(|r| r.try_get::<i64, _>("days").ok());

    let mut tokens: BTreeMap<String, RecurrenceToken> = BTreeMap::new();
    let mut closed_count = 0u32;
    let mut no_note_list: Vec<ClosedWithoutNote> = Vec::new();

    for r in &rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let raw_owner: String = r.try_get("owner_name").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_default();
        let flags: String = r.try_get("flags").unwrap_or_default();
        let note: String = r.try_get("note").unwrap_or_default();
        let closed_on: Option<NaiveDate> = r.try_get("closed_on").ok().flatten();
        let closed = status == "closed";
        if closed {
            closed_count += 1;
            if note.trim().is_empty() {
                let owner = {
                    let t = raw_owner.trim();
                    if t.is_empty() { None } else { Some(t.to_string()) }
                };
                no_note_list.push(ClosedWithoutNote {
                    po_no: po_no.clone(),
                    owner_name: owner,
                    closed_on: closed_on.map(|d| d.to_string()),
                });
            }
        }

        for flag in normalize_flags(&flags) {
            let label = flag_label(&flag).to_string();
            let entry = tokens.entry(flag.clone()).or_insert(RecurrenceToken {
                flag: flag.clone(),
                label,
                closed_count: 0,
                open_count: 0,
                recurring: false,
                open_pos: Vec::new(),
                closed_pos: Vec::new(),
                last_closed_po: None,
                last_closed_on: None,
            });
            if closed {
                entry.closed_count += 1;
                if entry.closed_pos.len() < 5 {
                    entry.closed_pos.push(po_no.clone());
                }
                // 行按 updated_at 倒序来，第一条 closed 就是最近闭环的单。
                if entry.last_closed_po.is_none() {
                    entry.last_closed_po = Some(po_no.clone());
                    entry.last_closed_on = closed_on.map(|d| d.to_string());
                }
            } else {
                entry.open_count += 1;
                if entry.open_pos.len() < 5 {
                    entry.open_pos.push(po_no.clone());
                }
            }
        }
    }

    let mut list: Vec<RecurrenceToken> = tokens
        .into_values()
        .map(|mut t| {
            t.recurring = is_recurring(t.closed_count, t.open_count);
            t
        })
        .collect();
    list.sort_by(|a, b| {
        b.recurring
            .cmp(&a.recurring)
            .then(b.open_count.cmp(&a.open_count))
            .then(b.closed_count.cmp(&a.closed_count))
            .then(b.open_count.cmp(&a.open_count))
            .then(a.flag.cmp(&b.flag))
    });
    list.truncate(TOKEN_LIMIT);

    let recurring_count = list.iter().filter(|t| t.recurring).count() as u32;
    let token_count = list.len() as u32;
    let severity =
        if recurring_count > 0 || supplier_relapse_count > 0 || supplier_review_expired > 0 {
            "alert"
        } else if closed_count > 0 && no_note_list.is_empty() {
            "ok"
        } else if !no_note_list.is_empty() {
            "watch"
        } else {
            "ok"
        };
    let mut hint = build_hint(
        rows.len() as u32,
        recurring_count,
        closed_count,
        no_note_list.len() as u32,
    );
    if supplier_relapse_count > 0 {
        hint.push_str(&format!(
            " 另外 {supplier_relapse_count} 家供应商整改销号后再次低于考核线。"
        ));
    }
    if supplier_review_expired > 0 {
        match supplier_review_expired_max_days {
            Some(d) => hint.push_str(&format!(
                " 另有 {supplier_review_expired} 家供应商定级已到期未复评（最久已逾期 {d} 天），降级/备选结论仍在下单生效。"
            )),
            None => hint.push_str(&format!(
                " 另有 {supplier_review_expired} 家供应商定级已到期未复评。"
            )),
        }
    }

    let as_of = today_cst().to_string();
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        RecurrenceBoard {
            as_of,
            action_count: rows.len() as u32,
            token_count,
            recurring_count,
            closed_count,
            closed_without_note: no_note_list.len() as u32,
            severity: severity.to_string(),
            hint,
            tokens: list,
            no_note_list,
            supplier_relapses,
            supplier_relapse_count,
            supplier_review_expired,
            supplier_review_expired_names,
            supplier_review_expired_max_days,
        },
        "ok",
    )
}

fn build_hint(action_count: u32, recurring: u32, closed: u32, no_note: u32) -> String {
    if action_count == 0 {
        return "还没有整改记录，先在整改跟踪里登记处置，命中项会自动留快照。".to_string();
    }
    if recurring > 0 {
        let mut s = format!(
            "{recurring} 类问题销号后又在在办单上出现——退单不是根治，建议把这些命中项拉进复盘会。"
        );
        if no_note > 0 {
            s.push_str(&format!("另有 {no_note} 张已闭环单没留复盘备注。"));
        }
        return s;
    }
    if closed == 0 {
        return "还没有闭环记录，暂时判断不了复发；先把手上的单走完再回看。".to_string();
    }
    if no_note > 0 {
        return format!("已闭环 {closed} 张，未发现同类问题复发；但有 {no_note} 张没留复盘备注。");
    }
    "已闭环的单没有同类问题再次出现，复盘备注也都留了。".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_split_and_dedup() {
        assert_eq!(
            normalize_flags(" No_Contract | no_contract|no_requisition| "),
            vec!["no_contract".to_string(), "no_requisition".to_string()]
        );
        assert!(normalize_flags("").is_empty());
    }

    #[test]
    fn recurrence_needs_both_sides() {
        assert!(is_recurring(1, 1));
        assert!(!is_recurring(0, 3));
        assert!(!is_recurring(2, 0));
    }

    #[test]
    fn labels_fall_back_to_code() {
        assert_eq!(flag_label("no_contract"), "无合同");
        assert_eq!(flag_label("price_above_contract"), "高于合同价");
        assert_eq!(flag_label("supplier_scorecard"), "供应商考核低分");
        assert_eq!(flag_label("custom_flag"), "custom_flag");
    }

    #[test]
    fn hint_mentions_recurrence_first() {
        let h = build_hint(7, 3, 1, 2);
        assert!(h.contains("3 类问题"));
        assert!(h.contains("2 张已闭环单没留复盘备注"));
    }
}
