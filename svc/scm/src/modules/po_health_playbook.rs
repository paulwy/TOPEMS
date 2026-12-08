//! 整改复盘知识库（T197）。
//!
//! 台账解决了「这单怎么改的」，但解决不了「这类问题下次别再犯」：
//! 靠人记、靠口口相传，新人接手还是从零查。这里把整改命中项沉淀成可复用的复盘卡：
//! 每类问题给出闭环/在办次数、平均闭环用时、已沉淀的处置备注样例，以及一条可执行的规避动作。
//!
//! 口径：
//! - 命中项归一复用 `po_health_recurrence::normalize_flags`，保证与复发雷达同口径；
//! - 闭环用时 = updated_at - created_at 的自然日；
//! - 备注样例只取已闭环且有备注的单，按最近闭环优先，最多 2 条；
//! - 规避动作按命中项类型给固定建议，未收录的命中项给兜底建议，不静默吞掉。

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

use super::po_health_recurrence::{flag_label, is_recurring, normalize_flags};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const TOKEN_LIMIT: usize = 20;
const SAMPLE_LIMIT: usize = 2;
const SAMPLE_CHARS: usize = 90;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-playbooks", get(board))
}

/// 每类问题的规避动作；未收录的走兜底，提示补充标准动作。
#[must_use]
pub fn playbook_tip(code: &str) -> &'static str {
    match code {
        "no_contract" => "下单前校验合同号：无合同不进审批，紧急场景走框架协议兜底。",
        "contract_invalid" => "把合同有效期做成下单前置校验，到期前 30 天提醒续签。",
        "no_requisition" => "请购单与采购单强制关联，无请购的订单在提交时直接拦截。",
        "over_quota" => "配额由主数据维护，超配额单必须走特批，审批记录留痕。",
        "price_above_contract" => "下单价格自动比对合同价，高于合同价自动升级议价或走变更。",
        "no_batch" => "入库验收要求填批次号，缺失批次不允许收货。",
        "late_delivery" => "交期承诺进供应商考核，延误累计触发供应商评分扣分。",
        "qty_mismatch" => "验收按订单数量三单匹配（订单/送货/发票），差异单走异常处理。",
        _ => "请补充这类问题的标准规避动作，下次复用时直接按此执行。",
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookSample {
    pub po_no: String,
    /// 责任人姓名；没有责任人时为 None。
    pub owner_name: Option<String>,
    pub note: String,
    pub closed_on: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookCard {
    pub flag: String,
    pub label: String,
    pub closed_count: u32,
    pub open_count: u32,
    pub recurring: bool,
    pub avg_close_days: Option<f64>,
    pub tip: String,
    pub samples: Vec<PlaybookSample>,
    pub last_closed_on: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybookBoard {
    pub as_of: String,
    pub action_count: u32,
    pub card_count: u32,
    pub recurring_count: u32,
    pub closed_count: u32,
    pub documented_count: u32,
    pub documented_rate: f64,
    pub severity: String,
    pub hint: String,
    pub cards: Vec<PlaybookCard>,
}

fn today_cst() -> NaiveDate {
    let now = chrono::Utc::now();
    (now + chrono::Duration::hours(8)).date_naive()
}

/// 闭环用时（自然日）；时间倒挂按 0 计，避免负数拉低均值。
#[must_use]
pub fn close_days(created: NaiveDate, closed: NaiveDate) -> u32 {
    let d = (closed - created).num_days();
    if d < 0 {
        return 0;
    }
    u32::try_from(d).unwrap_or(u32::MAX)
}

/// 样本备注做单行化与截断，防止把大段文字塞进卡片。
#[must_use]
pub fn trim_note(note: &str) -> String {
    let flat: String = note.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = flat.chars();
    let head: String = chars.by_ref().take(SAMPLE_CHARS).collect();
    if chars.next().is_some() {
        return format!("{head}…");
    }
    head
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-playbooks",
    operation_id = "scm_po_health_playbooks_get",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
// 理由（clippy::cast_*）：本函数只把统计计数 usize 转 u32 填看板字段，行数受 TOKEN_LIMIT 与查询上限约束，远小于 2^32；按既有「函数级 allow + 理由」口径放行。
#[allow(clippy::cast_possible_truncation, clippy::as_conversions)]
pub(crate) async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PlaybookBoard> {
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
               (created_at AT TIME ZONE 'Asia/Shanghai')::date AS created_day,
               (updated_at AT TIME ZONE 'Asia/Shanghai')::date AS updated_day,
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
            return ApiResponse::from(TopemsError::internal("读取复盘素材失败", e));
        }
    };

    struct Acc {
        closed_count: u32,
        open_count: u32,
        days_sum: u32,
        days_n: u32,
        last_closed_on: Option<NaiveDate>,
        samples: Vec<PlaybookSample>,
    }
    let mut acc: BTreeMap<String, Acc> = BTreeMap::new();
    let mut closed_count = 0u32;
    let mut documented_count = 0u32;

    for r in &rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let raw_owner: String = r.try_get("owner_name").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_default();
        let flags: String = r.try_get("flags").unwrap_or_default();
        let note: String = r.try_get("note").unwrap_or_default();
        let created: Option<NaiveDate> = r.try_get("created_day").ok().flatten();
        let updated: Option<NaiveDate> = r.try_get("updated_day").ok().flatten();
        let closed_on: Option<NaiveDate> = r.try_get("closed_on").ok().flatten();
        let closed = status == "closed";
        if closed {
            closed_count += 1;
            if !note.trim().is_empty() {
                documented_count += 1;
            }
        }
        let owner = {
            let t = raw_owner.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        };

        for flag in normalize_flags(&flags) {
            let entry = acc.entry(flag.clone()).or_insert(Acc {
                closed_count: 0,
                open_count: 0,
                days_sum: 0,
                days_n: 0,
                last_closed_on: None,
                samples: Vec::new(),
            });
            if closed {
                entry.closed_count += 1;
                if let (Some(c), Some(u)) = (created, updated) {
                    entry.days_sum = entry.days_sum.saturating_add(close_days(c, u));
                    entry.days_n += 1;
                }
                if entry.last_closed_on.is_none() {
                    entry.last_closed_on = closed_on;
                }
                if !note.trim().is_empty() && entry.samples.len() < SAMPLE_LIMIT {
                    entry.samples.push(PlaybookSample {
                        po_no: po_no.clone(),
                        owner_name: owner.clone(),
                        note: trim_note(&note),
                        closed_on: closed_on.map(|d| d.to_string()),
                    });
                }
            } else {
                entry.open_count += 1;
            }
        }
    }

    let mut cards: Vec<PlaybookCard> = acc
        .into_iter()
        .map(|(flag, e)| {
            let avg = if e.days_n > 0 {
                Some((f64::from(e.days_sum) / f64::from(e.days_n) * 10.0).round() / 10.0)
            } else {
                None
            };
            PlaybookCard {
                label: flag_label(&flag).to_string(),
                recurring: is_recurring(e.closed_count, e.open_count),
                closed_count: e.closed_count,
                open_count: e.open_count,
                avg_close_days: avg,
                tip: playbook_tip(&flag).to_string(),
                samples: e.samples,
                last_closed_on: e.last_closed_on.map(|d| d.to_string()),
                flag,
            }
        })
        .collect();
    cards.sort_by(|a, b| {
        b.recurring
            .cmp(&a.recurring)
            .then(b.closed_count.cmp(&a.closed_count))
            .then(b.open_count.cmp(&a.open_count))
            .then(a.flag.cmp(&b.flag))
    });
    cards.truncate(TOKEN_LIMIT);

    let card_count = cards.len() as u32;
    let recurring_count = cards.iter().filter(|c| c.recurring).count() as u32;
    let documented_rate = if closed_count > 0 {
        (f64::from(documented_count) / f64::from(closed_count) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    let severity = if recurring_count > 0 && documented_rate < 60.0 {
        "alert"
    } else if recurring_count > 0 || (closed_count > 0 && documented_rate < 80.0) {
        "watch"
    } else {
        "ok"
    };
    let hint = build_hint(rows.len() as u32, recurring_count, documented_rate);

    let as_of = today_cst().to_string();
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        PlaybookBoard {
            as_of,
            action_count: rows.len() as u32,
            card_count,
            recurring_count,
            closed_count,
            documented_count,
            documented_rate,
            severity: severity.to_string(),
            hint,
            cards,
        },
        "ok",
    )
}

fn build_hint(action_count: u32, recurring: u32, documented_rate: f64) -> String {
    if action_count == 0 {
        return "还没有整改记录，先在整改跟踪里登记处置，复盘卡会自动长出来。".to_string();
    }
    if recurring > 0 {
        return format!(
            "已沉淀 {documented_rate:.1}% 的闭环复盘，{recurring} 类问题仍在复发——先补这几类的标准规避动作。"
        );
    }
    if documented_rate < 80.0 {
        return format!(
            "闭环复盘率 {documented_rate:.1}%，低于 80%：闭环时把处置动作写清楚，下次直接照做。"
        );
    }
    "复盘素材齐全，复发项已收敛；新问题出现时按对应卡片执行规避动作。".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_days_guards_reverse() {
        let c = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let u = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        assert_eq!(close_days(c, u), 4);
        assert_eq!(close_days(u, c), 0);
    }

    #[test]
    fn trim_note_flattens_and_truncates() {
        assert_eq!(trim_note("  a\n b "), "a b");
        let long = "x".repeat(SAMPLE_CHARS + 5);
        let out = trim_note(&long);
        assert!(out.ends_with('…'));
        assert_eq!(out.chars().count(), SAMPLE_CHARS + 1);
    }

    #[test]
    fn tips_cover_known_flags() {
        for code in [
            "no_contract",
            "contract_invalid",
            "no_requisition",
            "over_quota",
            "price_above_contract",
            "no_batch",
            "late_delivery",
            "qty_mismatch",
        ] {
            assert!(!playbook_tip(code).is_empty());
            assert_ne!(flag_label(code), code);
        }
        assert_eq!(
            playbook_tip("unknown_flag"),
            "请补充这类问题的标准规避动作，下次复用时直接按此执行。"
        );
    }
}
