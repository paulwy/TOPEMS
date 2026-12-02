//! 定标前体检（T138）
//!
//! 询价收到报价之后到「定标」这一步，系统里只有一个定标按钮：选中一家就落库。
//! 但定标是有后果的——定完自动关单、未中标的受邀供应商全部置 declined，
//! 之后转采购单是按中标报价的明细逐行复制的。于是几种真实的坑没人挡：
//! 中标那家的报价少报了两行（转单就缺料）、报价有效期已经过了、供应商停用或还在冻结、
//! 只招到 1 家报价就定了（没有横向比较，也没有走 T65 的破例理由）。
//!
//! 这里把「能不能定标」先算出来：硬挡（blockers）写清楚原因，提醒（warnings）留给采购判断，
//! 体检通过的可以单份或批量定标，定标副作用与 `inquiry_award` 完全一致。
//!
//! - `GET  /sourcing/award-readiness?only=risk|all`
//! - `POST /sourcing/award-readiness/award {inquiryId?, quoteId?, dryRun?, overrideReason?}`

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Extension, Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

/// 一次最多批定这么多份，定标不可逆，手滑代价大。
const AWARD_LIMIT: usize = 20;
/// 最低价与次低价差小于这个百分比，就提示还有议价空间。
const NARROW_GAP_PCT: f64 = 3.0;
/// 交期超过这么多天，提示偏长。
const LONG_LEAD_DAYS: i32 = 30;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/sourcing/award-readiness", get(readiness))
        .route("/sourcing/award-readiness/award", post(award))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AwardAction {
    /// 可以定标
    Award,
    /// 能定，但先谈一轮
    Negotiate,
    /// 有硬挡，先修
    Fix,
    /// 还在等报价
    Wait,
    /// 已定标
    Done,
    /// 已关单又没报价，只能重新询价
    Dead,
}

#[must_use]
pub fn next_action(has_quote: bool, blockers: usize, warnings: usize) -> AwardAction {
    if !has_quote {
        AwardAction::Wait
    } else if blockers > 0 {
        AwardAction::Fix
    } else if warnings > 0 {
        AwardAction::Negotiate
    } else {
        AwardAction::Award
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessRow {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub title: String,
    pub status: String,
    pub deadline: Option<String>,
    pub days_left: Option<i64>,
    pub item_count: i64,
    pub target_amount: f64,
    pub submitted_quotes: i64,
    pub submitted_suppliers: i64,
    pub min_suppliers: i64,
    pub best_quote_id: Option<String>,
    pub best_quote_no: Option<String>,
    pub best_supplier_id: Option<String>,
    pub best_supplier_name: Option<String>,
    pub best_amount: Option<f64>,
    pub best_delivery_days: Option<i32>,
    pub best_valid_until: Option<String>,
    pub best_lines: i64,
    pub second_amount: Option<f64>,
    pub gap_pct: Option<f64>,
    pub over_target_pct: Option<f64>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_award: bool,
    /// 只差「报价家数不足」这一条，可凭破例理由定标
    pub overridable: bool,
    pub next_action: AwardAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessBoard {
    pub rows: Vec<ReadinessRow>,
    pub total: i64,
    pub ready: i64,
    pub negotiate: i64,
    pub blocked: i64,
    pub waiting: i64,
    pub dead: i64,
    pub ready_amount: f64,
    pub min_suppliers: i64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct ReadinessQuery {
    #[serde(default)]
    pub only: Option<String>,
}

#[derive(Debug, FromRow)]
struct InquiryRow {
    id: Uuid,
    inquiry_no: String,
    title: String,
    status: String,
    deadline: Option<DateTime<Utc>>,
    item_count: i64,
    target_amount: f64,
}

#[derive(Debug, FromRow)]
struct QuoteRow {
    inquiry_id: Uuid,
    quote_id: Uuid,
    quote_no: String,
    supplier_id: Uuid,
    supplier_name: Option<String>,
    supplier_status: Option<String>,
    frozen: bool,
    total_amount: Option<f64>,
    delivery_days: Option<i32>,
    valid_until: Option<DateTime<Utc>>,
    lines: i64,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

fn pct(part: f64, base: f64) -> Option<f64> {
    if base <= 0.0 || !base.is_finite() {
        return None;
    }
    Some(((part - base) / base * 100.0 * 10.0).round() / 10.0)
}

/// 拉出所有「已发布/已截止、还没定标」的询价，附带已提交报价与供应商体检信息。
async fn load_rows(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
    min_suppliers: i64,
) -> Result<Vec<ReadinessRow>, sqlx::Error> {
    let inquiries = sqlx::query_as::<_, InquiryRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.id, i.inquiry_no, i.title, i.status, i.deadline,
               COALESCE(it.cnt, 0)::bigint AS item_count,
               COALESCE(it.target_amount, 0)::float8 AS target_amount
        FROM scm.purchase_inquiries i
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt,
                   SUM(x.quantity * x.target_price)::float8 AS target_amount
            FROM scm.purchase_inquiry_items x
            WHERE x.inquiry_id = i.id AND x.deleted_at IS NULL
        ) it ON TRUE
        WHERE i.deleted_at IS NULL AND i.tenant_id = $1::uuid
          AND i.status IN ('active', 'completed')
          AND i.awarded_quote_id IS NULL
        ORDER BY i.deadline NULLS LAST, i.created_at DESC
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await?;

    if inquiries.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<Uuid> = inquiries.iter().map(|i| i.id).collect();
    let quotes = sqlx::query_as::<_, QuoteRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT q.inquiry_id, q.id AS quote_id, q.quote_no, q.supplier_id,
               s.name AS supplier_name, s.status AS supplier_status,
               EXISTS (
                   SELECT 1 FROM scm.supplier_freeze_records f
                   WHERE f.supplier_id = q.supplier_id AND f.deleted_at IS NULL
                     AND f.status <> 'released'
               ) AS frozen,
               q.total_amount::float8 AS total_amount,
               q.delivery_days, q.valid_until,
               COALESCE(l.cnt, 0)::bigint AS lines
        FROM scm.supplier_quotes q
        LEFT JOIN scm.suppliers s ON s.id = q.supplier_id
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt FROM scm.supplier_quote_items x
            WHERE x.quote_id = q.id AND x.deleted_at IS NULL
        ) l ON TRUE
        WHERE q.inquiry_id = ANY($1) AND q.tenant_id = $2::uuid
          AND q.deleted_at IS NULL AND q.status = 'submitted'
        ORDER BY q.total_amount NULLS LAST, q.created_at
        "#
    ))
    .bind(&ids)
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await?;

    let mut by_inquiry: HashMap<Uuid, Vec<QuoteRow>> = HashMap::new();
    for q in quotes {
        by_inquiry.entry(q.inquiry_id).or_default().push(q);
    }

    let today = Utc::now().date_naive();
    let mut out = Vec::with_capacity(inquiries.len());
    for i in &inquiries {
        let mut list = by_inquiry.remove(&i.id).unwrap_or_default();
        list.sort_by(|a, b| {
            a.total_amount
                .unwrap_or(f64::MAX)
                .partial_cmp(&b.total_amount.unwrap_or(f64::MAX))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let days_left = i.deadline.map(|d| (d.date_naive() - today).num_days());
        let best = list.first();
        let second = list.get(1);
        let suppliers: std::collections::HashSet<Uuid> =
            list.iter().map(|q| q.supplier_id).collect();

        let mut blockers: Vec<String> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        let mut overridable = false;

        match best {
            None if i.status == "completed" => {
                blockers.push("已关单且没有有效报价，只能重新询价".to_string())
            }
            None => blockers.push("还没有已提交的报价，定标无从谈起".to_string()),
            Some(b) => {
                let name = b
                    .supplier_name
                    .clone()
                    .unwrap_or_else(|| "该供应商".to_string());
                match b.supplier_status.as_deref() {
                    Some("active") => {}
                    Some(_) => blockers.push(format!("中标候选 {name} 已停用，定了也会卡在转单")),
                    None => blockers.push(format!("中标候选 {name} 在供应商主档里查不到")),
                }
                if b.frozen {
                    blockers.push(format!("中标候选 {name} 仍在冻结中，先解冻再定标"));
                }
                if let Some(until) = b.valid_until {
                    if until.date_naive() < today {
                        blockers.push(format!(
                            "报价有效期已过（{}），需供应商重新报价",
                            until.format("%Y-%m-%d")
                        ));
                    } else if (until.date_naive() - today).num_days() <= 3 {
                        warnings.push(format!(
                            "报价 {} 到期，别拖过有效期",
                            until.format("%Y-%m-%d")
                        ));
                    }
                }
                if b.lines < i.item_count {
                    blockers.push(format!(
                        "中标报价只覆盖 {} / {} 行，转单会缺料",
                        b.lines, i.item_count
                    ));
                }
                if count_i64(suppliers.len()) < min_suppliers {
                    overridable = true;
                    blockers.push(format!(
                        "只有 {} 家提交报价，低于最低 {} 家（可凭破例理由定标）",
                        suppliers.len(),
                        min_suppliers
                    ));
                }
                if let Some(t) = pct(b.total_amount.unwrap_or(0.0), i.target_amount) {
                    if t > 0.0 {
                        warnings.push(format!("最低价超目标价 {t:.1}%"));
                    }
                }
                if let (Some(b2), Some(g)) = (second, b2_gap(b, second)) {
                    if g > 100.0 {
                        warnings.push(format!(
                            "次低价是最低价的 {:.1} 倍，先核实报价是否填错",
                            g / 100.0 + 1.0
                        ));
                    }
                    if g < NARROW_GAP_PCT {
                        warnings.push(format!(
                            "最低与次低只差 {g:.1}%（差 {:.2} 元），还能再压一轮",
                            b2.total_amount.unwrap_or(0.0) - b.total_amount.unwrap_or(0.0)
                        ));
                    }
                }
                if list.len() == 1 && min_suppliers > 1 {
                    warnings.push("只有 1 份有效报价，没有横向比较".to_string());
                }
                if let Some(d) = b.delivery_days {
                    if d > LONG_LEAD_DAYS {
                        warnings.push(format!("中标交期 {d} 天偏长"));
                    }
                }
            }
        }
        if let Some(d) = days_left {
            if d < 0 && i.status == "active" {
                warnings.push(format!("截止日已过 {} 天，还没定标", -d));
            }
        }

        let action = if best.is_none() && i.status == "completed" {
            AwardAction::Dead
        } else {
            next_action(best.is_some(), blockers.len(), warnings.len())
        };
        let can_award = matches!(action, AwardAction::Award | AwardAction::Negotiate);
        let hint = hint_for(action, best, second, &blockers, &warnings);

        out.push(ReadinessRow {
            inquiry_id: i.id.to_string(),
            inquiry_no: i.inquiry_no.clone(),
            title: i.title.clone(),
            status: i.status.clone(),
            deadline: i.deadline.map(|d| d.format("%Y-%m-%d").to_string()),
            days_left,
            item_count: i.item_count,
            target_amount: round2(i.target_amount),
            submitted_quotes: count_i64(list.len()),
            submitted_suppliers: count_i64(suppliers.len()),
            min_suppliers,
            best_quote_id: best.map(|b| b.quote_id.to_string()),
            best_quote_no: best.map(|b| b.quote_no.clone()),
            best_supplier_id: best.map(|b| b.supplier_id.to_string()),
            best_supplier_name: best.and_then(|b| b.supplier_name.clone()),
            best_amount: best.and_then(|b| b.total_amount).map(round2),
            best_delivery_days: best.and_then(|b| b.delivery_days),
            best_valid_until: best
                .and_then(|b| b.valid_until)
                .map(|d| d.format("%Y-%m-%d").to_string()),
            best_lines: best.map(|b| b.lines).unwrap_or(0),
            second_amount: second.and_then(|b| b.total_amount).map(round2),
            gap_pct: best.and_then(|b| second_gap(b, second?)),
            over_target_pct: best.and_then(|b| pct(b.total_amount.unwrap_or(0.0), i.target_amount)),
            blockers,
            warnings,
            can_award,
            overridable,
            next_action: action,
            hint,
        });
    }

    Ok(out)
}

fn b2_gap(best: &QuoteRow, second: Option<&QuoteRow>) -> Option<f64> {
    second.and_then(|s| second_gap(best, s))
}

fn second_gap(best: &QuoteRow, second: &QuoteRow) -> Option<f64> {
    let b = best.total_amount?;
    let s = second.total_amount?;
    if b <= 0.0 {
        return None;
    }
    Some((((s - b) / b) * 100.0 * 10.0).round() / 10.0)
}

fn hint_for(
    action: AwardAction,
    best: Option<&QuoteRow>,
    _second: Option<&QuoteRow>,
    blockers: &[String],
    warnings: &[String],
) -> String {
    match action {
        AwardAction::Wait => "报价还没到，先催报价".to_string(),
        AwardAction::Fix => blockers
            .first()
            .cloned()
            .unwrap_or_else(|| "有硬挡，先修".to_string()),
        AwardAction::Negotiate => format!(
            "{}；可以先谈一轮再定",
            warnings.first().cloned().unwrap_or_default()
        ),
        AwardAction::Award => match best {
            Some(b) => format!(
                "{} 报 {:.2}，{}，可以定标",
                b.supplier_name
                    .clone()
                    .unwrap_or_else(|| "最低价供应商".to_string()),
                b.total_amount.unwrap_or(0.0),
                b.quote_no
            ),
            None => "可以定标".to_string(),
        },
        AwardAction::Done => "已定标".to_string(),
        AwardAction::Dead => "已关单且没有有效报价，只能重新询价".to_string(),
    }
}

fn board_hint(
    total: i64,
    ready: i64,
    negotiate: i64,
    blocked: i64,
    waiting: i64,
    dead: i64,
) -> String {
    if total == 0 {
        return "没有待定标的询价".to_string();
    }
    let mut parts = vec![format!("{total} 份待定标")];
    if ready > 0 {
        parts.push(format!("{ready} 份可直接定"));
    }
    if negotiate > 0 {
        parts.push(format!("{negotiate} 份建议先谈"));
    }
    if blocked > 0 {
        parts.push(format!("{blocked} 份被挡"));
    }
    if waiting > 0 {
        parts.push(format!("{waiting} 份还在等报价"));
    }
    if dead > 0 {
        parts.push(format!("{dead} 份关了没报价"));
    }
    parts.join("，")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:price-comparison:read"])),
    path = "/sourcing/award-readiness",
    responses(
        (status = 200, description = "授标就绪检查（可授标/待补料）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_award_readiness_readiness",
    tag = "SCM/sourcing"
)]
pub async fn readiness(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ReadinessQuery>,
) -> ApiResponse<ReadinessBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:price-comparison:read",
        &ModulePermission::PriceComparisonRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立定标体检作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let min_suppliers =
        crate::modules::sourcing_rules::load_min_suppliers_for_rfq(&mut scope, tenant).await;

    let mut rows = match load_rows(&mut scope, tenant, min_suppliers).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询定标体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询定标体检失败", e));
        }
    };

    let total = count_i64(rows.len());
    let ready = count_i64(
        rows.iter()
            .filter(|r| r.next_action == AwardAction::Award)
            .count(),
    );
    let negotiate = count_i64(
        rows.iter()
            .filter(|r| r.next_action == AwardAction::Negotiate)
            .count(),
    );
    let dead = count_i64(
        rows.iter()
            .filter(|r| r.next_action == AwardAction::Dead)
            .count(),
    );
    let blocked = count_i64(
        rows.iter()
            .filter(|r| r.next_action == AwardAction::Fix)
            .count(),
    );
    let waiting = count_i64(
        rows.iter()
            .filter(|r| r.next_action == AwardAction::Wait)
            .count(),
    );
    // 只统计「可直接定」的金额，建议先谈的不算进这个数
    let ready_amount = round2(
        rows.iter()
            .filter(|r| r.next_action == AwardAction::Award)
            .filter_map(|r| r.best_amount)
            .sum(),
    );
    let hint = board_hint(total, ready, negotiate, blocked, waiting, dead);

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| r.next_action != AwardAction::Award);
    }

    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        ReadinessBoard {
            total,
            ready,
            negotiate,
            blocked,
            waiting,
            dead,
            ready_amount,
            min_suppliers,
            rows,
            hint,
        },
        "定标体检",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AwardRequest {
    #[serde(default)]
    pub inquiry_id: Option<String>,
    #[serde(default)]
    pub quote_id: Option<String>,
    #[serde(default)]
    pub dry_run: Option<bool>,
    /// 报价家数不足时的破例理由（不少于 4 个字）
    #[serde(default)]
    pub override_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwardResult {
    pub inquiry_id: String,
    pub inquiry_no: String,
    pub ok: bool,
    pub quote_id: Option<String>,
    pub quote_no: Option<String>,
    pub supplier_name: Option<String>,
    pub amount: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwardSummary {
    pub requested: i64,
    pub awarded: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub results: Vec<AwardResult>,
    pub hint: String,
}

#[derive(Debug, FromRow)]
struct QuoteDetail {
    quote_no: String,
    supplier_id: Uuid,
    supplier_name: Option<String>,
    supplier_status: Option<String>,
    frozen: bool,
    status: String,
    total_amount: Option<f64>,
    lines: i64,
}

async fn award_one(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
    row: &ReadinessRow,
    quote_id: Option<Uuid>,
    dry_run: bool,
    override_reason: Option<&str>,
) -> Result<AwardResult, AwardResult> {
    let inquiry_id = match Uuid::parse_str(&row.inquiry_id) {
        Ok(v) => v,
        Err(_) => {
            return Err(fail(&row.inquiry_no, "", None, "询价单 id 不合法"));
        }
    };
    let quote_id = match quote_id.or_else(|| {
        row.best_quote_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok())
    }) {
        Some(v) => v,
        None => return Err(fail(&row.inquiry_no, "", None, "没有可定标的报价")),
    };

    let detail = sqlx::query_as::<_, QuoteDetail>(only_own_schema_query!(
        "scm",
        r#"
        SELECT q.quote_no, q.supplier_id, s.name AS supplier_name, s.status AS supplier_status,
               EXISTS (
                   SELECT 1 FROM scm.supplier_freeze_records f
                   WHERE f.supplier_id = q.supplier_id AND f.deleted_at IS NULL
                     AND f.status <> 'released'
               ) AS frozen,
               q.status, q.total_amount::float8 AS total_amount,
               COALESCE(l.cnt, 0)::bigint AS lines
        FROM scm.supplier_quotes q
        LEFT JOIN scm.suppliers s ON s.id = q.supplier_id
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt FROM scm.supplier_quote_items x
            WHERE x.quote_id = q.id AND x.deleted_at IS NULL
        ) l ON TRUE
        WHERE q.id = $1 AND q.inquiry_id = $2 AND q.tenant_id = $3::uuid AND q.deleted_at IS NULL
        "#
    ))
    .bind(quote_id)
    .bind(inquiry_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    .unwrap_or(None);

    let detail = match detail {
        Some(d) => d,
        None => {
            return Err(fail(
                &row.inquiry_no,
                "",
                None,
                "报价单不存在或不属于该询价",
            ))
        }
    };
    let name = detail.supplier_name.clone().unwrap_or_default();
    let amount = round2(detail.total_amount.unwrap_or(0.0));

    if detail.status != "submitted" {
        return Err(fail(
            &row.inquiry_no,
            &detail.quote_no,
            Some(name),
            "只有已提交的报价可以定标",
        ));
    }
    if detail.supplier_status.as_deref() != Some("active") {
        return Err(fail(
            &row.inquiry_no,
            &detail.quote_no,
            Some(name),
            "中标供应商不是启用状态",
        ));
    }
    if detail.frozen {
        return Err(fail(
            &row.inquiry_no,
            &detail.quote_no,
            Some(name),
            "中标供应商仍在冻结中",
        ));
    }
    if detail.lines < row.item_count {
        return Err(fail(
            &row.inquiry_no,
            &detail.quote_no,
            Some(name),
            "中标报价行数少于询价行，转单会缺料",
        ));
    }
    if row.submitted_suppliers < row.min_suppliers {
        match override_reason {
            Some(r) if r.chars().count() >= 4 => {}
            _ => {
                return Err(fail(
                    &row.inquiry_no,
                    &detail.quote_no,
                    Some(name),
                    &format!(
                        "只有 {} 家报价，低于最低 {} 家，需填写不少于 4 个字的破例理由",
                        row.submitted_suppliers, row.min_suppliers
                    ),
                ))
            }
        }
    }

    if dry_run {
        return Ok(AwardResult {
            inquiry_id: row.inquiry_id.clone(),
            inquiry_no: row.inquiry_no.clone(),
            ok: true,
            quote_id: Some(quote_id.to_string()),
            quote_no: Some(detail.quote_no),
            supplier_name: Some(name),
            amount,
            reason: "可定标（试算未落库）".to_string(),
        });
    }

    let now = Utc::now();
    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiries \
         SET awarded_quote_id = $1, awarded_supplier_id = $2, awarded_at = $3, \
             status = 'completed', updated_at = $3 \
         WHERE id = $4 AND tenant_id = $5::uuid AND deleted_at IS NULL \
           AND awarded_quote_id IS NULL AND status IN ('active', 'completed')"
    ))
    .bind(quote_id)
    .bind(detail.supplier_id)
    .bind(now)
    .bind(inquiry_id)
    .bind(tenant)
    .execute(&mut *scope)
    .await;

    match updated {
        Ok(r) if r.rows_affected() == 0 => {
            return Err(fail(
                &row.inquiry_no,
                &detail.quote_no,
                Some(name),
                "询价状态已变化（可能刚被别人定标），刷新后再试",
            ))
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("写入定标结果失败: {}", e);
            return Err(fail(
                &row.inquiry_no,
                &detail.quote_no,
                Some(name),
                "写入定标结果失败",
            ));
        }
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiry_suppliers SET status = 'quoted', updated_at = $1 \
         WHERE inquiry_id = $2 AND supplier_id = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL"
    ))
    .bind(now)
    .bind(inquiry_id)
    .bind(detail.supplier_id)
    .bind(tenant)
    .execute(&mut *scope)
    .await
    {
        tracing::warn!("更新中标供应商名单失败: {}", e);
    }
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiry_suppliers SET status = 'declined', updated_at = $1 \
         WHERE inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL \
           AND supplier_id <> $4 AND status = 'invited'"
    ))
    .bind(now)
    .bind(inquiry_id)
    .bind(tenant)
    .bind(detail.supplier_id)
    .execute(&mut *scope)
    .await
    {
        tracing::warn!("更新未中标供应商名单失败: {}", e);
    }

    Ok(AwardResult {
        inquiry_id: row.inquiry_id.clone(),
        inquiry_no: row.inquiry_no.clone(),
        ok: true,
        quote_id: Some(quote_id.to_string()),
        quote_no: Some(detail.quote_no),
        supplier_name: Some(name),
        amount,
        reason: "已定标".to_string(),
    })
}

fn fail(no: &str, quote_no: &str, supplier: Option<String>, why: &str) -> AwardResult {
    AwardResult {
        inquiry_id: String::new(),
        inquiry_no: no.to_string(),
        ok: false,
        quote_id: None,
        quote_no: if quote_no.is_empty() {
            None
        } else {
            Some(quote_no.to_string())
        },
        supplier_name: supplier,
        amount: 0.0,
        reason: why.to_string(),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:price-comparison:write"])),
    path = "/sourcing/award-readiness/award",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "按就绪检查结果授标", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_award_readiness_award",
    tag = "SCM/sourcing"
)]
pub async fn award(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AwardRequest>,
) -> ApiResponse<AwardSummary> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:price-comparison:write",
        &ModulePermission::PriceComparisonWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立定标作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let min_suppliers =
        crate::modules::sourcing_rules::load_min_suppliers_for_rfq(&mut scope, tenant).await;
    let rows = match load_rows(&mut scope, tenant, min_suppliers).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询待定标询价失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询待定标询价失败", e));
        }
    };

    let dry_run = req.dry_run.unwrap_or(false);
    let override_reason = req
        .override_reason
        .as_deref()
        .map(str::trim)
        .filter(|v| v.chars().count() >= 4);

    let targets: Vec<&ReadinessRow> = match req.inquiry_id.as_deref() {
        Some(id) => rows
            .iter()
            .filter(|r| r.inquiry_id == id || r.inquiry_no == id)
            .collect(),
        None => rows
            .iter()
            .filter(|r| r.can_award)
            .take(AWARD_LIMIT)
            .collect(),
    };

    if let Some(id) = req.inquiry_id.as_deref() {
        if targets.is_empty() {
            return ApiResponse::bad_request(&format!(
                "询价 {id} 不在待定标列表里（已定标、已取消或还没报价）"
            ));
        }
    }

    let mut results = Vec::new();
    let mut awarded = 0_i64;
    let mut skipped = 0_i64;
    for row in targets {
        let quote_id = if req.inquiry_id.is_some() {
            req.quote_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s).ok())
        } else {
            None
        };
        match award_one(&mut scope, tenant, row, quote_id, dry_run, override_reason).await {
            Ok(mut r) => {
                r.inquiry_id = row.inquiry_id.clone();
                awarded += 1;
                results.push(r);
            }
            Err(mut r) => {
                r.inquiry_id = row.inquiry_id.clone();
                skipped += 1;
                results.push(r);
            }
        }
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let hint = if results.is_empty() {
        "没有可定标的询价".to_string()
    } else if dry_run {
        format!("试算：{awarded} 份可定标，{skipped} 份会被挡下")
    } else if awarded == 0 {
        format!("没有定成，{skipped} 份被挡下，先看原因")
    } else if skipped > 0 {
        format!("定标 {awarded} 份，{skipped} 份被挡下")
    } else {
        format!("定标 {awarded} 份")
    };

    ApiResponse::success(
        AwardSummary {
            requested: count_i64(results.len()),
            awarded,
            skipped,
            dry_run,
            results,
            hint,
        },
        "定标完成",
    )
}

/// 供单测使用的日期辅助：在给定「今天」下判断报价是否过期。
#[must_use]
pub fn expired_on(valid_until: Option<NaiveDate>, today: NaiveDate) -> bool {
    matches!(valid_until, Some(d) if d < today)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_walks_from_wait_to_award() {
        assert_eq!(next_action(false, 0, 0), AwardAction::Wait);
        assert_eq!(next_action(true, 1, 0), AwardAction::Fix);
        assert_eq!(next_action(true, 0, 1), AwardAction::Negotiate);
        assert_eq!(next_action(true, 0, 0), AwardAction::Award);
    }

    #[test]
    fn blockers_beat_warnings() {
        // 有硬挡时不论有多少提醒，都不该给「可以定标」
        assert_eq!(next_action(true, 2, 3), AwardAction::Fix);
    }

    #[test]
    fn over_target_is_a_warning_not_a_block() {
        assert_eq!(pct(110.0, 100.0), Some(10.0));
        assert_eq!(next_action(true, 0, 1), AwardAction::Negotiate);
    }

    #[test]
    fn gap_needs_both_quotes() {
        assert_eq!(pct(102.0, 100.0), Some(2.0));
        assert!(pct(100.0, 0.0).is_none());
    }

    #[test]
    fn expired_quote_is_detected() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        assert!(expired_on(NaiveDate::from_ymd_opt(2026, 12, 1), today));
        assert!(!expired_on(NaiveDate::from_ymd_opt(2026, 12, 2), today));
        assert!(!expired_on(None, today));
    }

    #[test]
    fn board_hint_lists_each_bucket() {
        let h = board_hint(4, 2, 1, 1, 0, 0);
        assert!(h.contains("可直接定"));
        assert!(h.contains("被挡"));
    }
}
