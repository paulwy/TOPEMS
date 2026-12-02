//! 合同生效体检与一键推进（T136）
//!
//! T132–T135 把「单要挂合同」「合同要控额度」「缺口要起草框架」「供应商要评交期」都补上了，
//! 但合同本身从草稿走到生效这一段一直是裸状态机：金额空着、日期倒挂、供应商已经冻结，
//! 点一下 `submit`→`approve` 照样能变成 approved，然后额度面板上凭空多出一份 0 元合同，
//! 或者给一家正在冻结的供应商批了新框架。
//!
//! - `GET  /purchase-contracts/activation-board` 每份未生效合同卡在哪、下一步该谁动
//! - `POST /purchase-contracts/advance-activation` 把体检通过的一步推到底（提交 / 审批）
//!
//! 卡住的不硬批：返回具体原因，让人去补金额、改日期、先解冻。

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Extension, Json, Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

/// 还没生效就要到期了，批了也白批。
const EXPIRY_SOON_DAYS: i64 = 30;
/// 合同额相对近一年采购额的合理区间。
const AMOUNT_LOW_PCT: f64 = 50.0;
const AMOUNT_HIGH_PCT: f64 = 200.0;
/// 一次最多推这么多份，防止手滑全库推进。
const ADVANCE_LIMIT: usize = 50;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-contracts/activation-board",
            get(activation_board),
        )
        .route(
            "/purchase-contracts/advance-activation",
            post(advance_activation),
        )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NextAction {
    /// 草稿/被驳回 → 可提交审批
    Submit,
    /// 审批中 → 可审批生效
    Approve,
    /// 卡住了，先补资料
    Fix,
    /// 状态不在这条链上
    None,
}

#[must_use]
pub fn next_action(status: &str) -> NextAction {
    match status {
        "draft" | "rejected" => NextAction::Submit,
        "pending" => NextAction::Approve,
        _ => NextAction::None,
    }
}

/// 合同的身体状况。`supplier_status` 为 None 表示供应商查不到。
#[derive(Debug, Clone)]
pub struct ActivationInput<'a> {
    pub amount: f64,
    pub effective: Option<NaiveDate>,
    pub expiry: Option<NaiveDate>,
    pub supplier_status: Option<&'a str>,
    pub supplier_frozen: bool,
    /// 同供应商同类型已有生效且未过期的合同号
    pub duplicate_active: Option<&'a str>,
    pub today: NaiveDate,
}

/// 挡住生效的硬问题：有一条就不许推进。
#[must_use]
pub fn activation_blockers(input: &ActivationInput<'_>) -> Vec<String> {
    let mut out = Vec::new();
    if input.amount < 1.0 {
        out.push("合同额没填，批了也是份 0 元合同".to_string());
    }
    match (input.effective, input.expiry) {
        (None, _) | (_, None) => out.push("生效日或到期日没填".to_string()),
        (Some(eff), Some(exp)) => {
            if exp <= eff {
                out.push(format!("到期日 {exp} 不晚于生效日 {eff}"));
            }
            if exp < input.today {
                out.push(format!("合同 {exp} 已经过期，先改到期日或走续签"));
            } else if (exp - input.today).num_days() <= EXPIRY_SOON_DAYS {
                out.push(format!(
                    "还有 {} 天就到期，批下来也用不了几天，先改到期日",
                    (exp - input.today).num_days()
                ));
            }
        }
    }
    match input.supplier_status {
        None => out.push("合同上的供应商在供应商库里查不到".to_string()),
        Some(status) if status != "active" => {
            out.push(format!("供应商当前是 {status}，不是 active"));
        }
        _ => {}
    }
    if input.supplier_frozen {
        out.push("供应商还在冻结中，批了新合同也下不了单，先解冻".to_string());
    }
    if let Some(no) = input.duplicate_active {
        out.push(format!(
            "同供应商已有生效合同 {no}，两份同时生效额度会重复算"
        ));
    }
    out
}

/// 不挡生效但要说出来的事。
#[must_use]
pub fn activation_warnings(input: &ActivationInput<'_>, last_year_amount: f64) -> Vec<String> {
    let mut out = Vec::new();
    if last_year_amount <= 0.0 {
        out.push("这家近一年没下过单，先确认还要不要签".to_string());
    } else if input.amount > 0.0 {
        let ratio = input.amount / last_year_amount * 100.0;
        if ratio < AMOUNT_LOW_PCT {
            out.push(format!(
                "合同额只有近一年采购额的 {:.0}%，签完很快就不够用",
                ratio
            ));
        } else if ratio > AMOUNT_HIGH_PCT {
            out.push(format!(
                "合同额是近一年采购额的 {:.0}%，偏大，确认是不是要压货",
                ratio
            ));
        }
    }
    out
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivationRow {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub supplier_name: String,
    pub status: String,
    pub total_amount: f64,
    pub effective_date: Option<String>,
    pub expiry_date: Option<String>,
    pub days_left: Option<i64>,
    pub next_action: NextAction,
    pub can_advance: bool,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub attached_orders: i64,
    pub last_year_amount: f64,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivationBoard {
    pub rows: Vec<ActivationRow>,
    pub total: i64,
    pub submit_ready: i64,
    pub approve_ready: i64,
    pub blocked: i64,
    pub amount_blocked: f64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// risk = 只看卡住的；all = 全部未生效合同
    #[serde(default)]
    pub only: Option<String>,
}

#[must_use]
pub fn board_hint(total: i64, submit: i64, approve: i64, blocked: i64, amount: f64) -> String {
    if total == 0 {
        return "没有待生效的合同，草稿箱是空的".to_string();
    }
    let mut parts = vec![format!("{total} 份合同还没生效")];
    if submit > 0 {
        parts.push(format!("{submit} 份可提交"));
    }
    if approve > 0 {
        parts.push(format!("{approve} 份可审批"));
    }
    if blocked > 0 {
        parts.push(format!("{blocked} 份卡着，涉及 {amount:.0} 元额度"));
    }
    if blocked == 0 && submit == 0 && approve == 0 {
        parts.push("都停在终态，不需要动".to_string());
    }
    parts.join("，")
}

#[must_use]
pub fn row_hint(action: NextAction, blockers: &[String], warnings: &[String]) -> String {
    if let Some(first) = blockers.first() {
        return format!("先处理：{first}");
    }
    let head = match action {
        NextAction::Submit => "资料齐了，可以提交审批",
        NextAction::Approve => "审批中，可以批生效",
        NextAction::Fix => "状态不在生效链上",
        NextAction::None => "不用动",
    };
    match warnings.first() {
        Some(w) => format!("{head}；留意：{w}"),
        None => head.to_string(),
    }
}

struct Candidate {
    id: Uuid,
    contract_no: String,
    title: String,
    supplier_id: String,
    supplier_name: String,
    status: String,
    contract_type: String,
    amount: f64,
    effective: Option<NaiveDate>,
    expiry: Option<NaiveDate>,
    payment_terms: Option<String>,
    attached_orders: i64,
}

/// 把一份候选合同查成体检行。所有查询都在同一个 RLS 事务里。
async fn build_row(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    c: &Candidate,
    today: NaiveDate,
) -> Result<ActivationRow, sqlx::Error> {
    let supplier = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, status FROM scm.suppliers WHERE id::text = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid LIMIT 1"
    ))
    .bind(&c.supplier_id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await?;
    let supplier_status: Option<String> = supplier.as_ref().map(|r| r.get::<String, _>("status"));

    let frozen: bool = sqlx::query_scalar::<_, bool>(only_own_schema_query!(
        "scm",
        "SELECT EXISTS(SELECT 1 FROM scm.supplier_freeze_records f WHERE f.supplier_id::text = $1 AND f.status = 'frozen' AND f.deleted_at IS NULL AND f.tenant_id = $2::uuid)"
    ))
    .bind(&c.supplier_id)
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await?;

    let duplicate: Option<String> = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT contract_no FROM scm.purchase_contracts WHERE deleted_at IS NULL AND status = 'approved' AND expiry_date >= CURRENT_DATE AND supplier_id = $1 AND contract_type = $2 AND id <> $3 AND tenant_id = $4::uuid LIMIT 1"
    ))
    .bind(&c.supplier_id)
    .bind(&c.contract_type)
    .bind(c.id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await?;

    let last_year: f64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COALESCE(SUM(total_amount), 0)::float8 FROM scm.purchase_orders WHERE deleted_at IS NULL AND supplier_id::text = $1 AND status NOT IN ('cancelled', 'rejected') AND order_date >= NOW() - INTERVAL '365 days' AND tenant_id = $2::uuid"
    ))
    .bind(&c.supplier_id)
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await?;

    let input = ActivationInput {
        amount: c.amount,
        effective: c.effective,
        expiry: c.expiry,
        supplier_status: supplier_status.as_deref(),
        supplier_frozen: frozen,
        duplicate_active: duplicate.as_deref(),
        today,
    };
    let mut warnings = activation_warnings(&input, last_year);
    if c.payment_terms.as_deref().unwrap_or("").trim().is_empty() {
        warnings.push("付款条件没填，财务对账时会对不上".to_string());
    }
    let blockers = activation_blockers(&input);
    let action = next_action(&c.status);
    let can_advance =
        blockers.is_empty() && action != NextAction::None && action != NextAction::Fix;
    let hint = row_hint(action, &blockers, &warnings);

    Ok(ActivationRow {
        contract_id: c.id.to_string(),
        contract_no: c.contract_no.clone(),
        title: c.title.clone(),
        supplier_name: c.supplier_name.clone(),
        status: c.status.clone(),
        total_amount: c.amount,
        effective_date: c.effective.map(|d| d.format("%Y-%m-%d").to_string()),
        expiry_date: c.expiry.map(|d| d.format("%Y-%m-%d").to_string()),
        days_left: c.expiry.map(|d| (d - today).num_days()),
        next_action: action,
        can_advance,
        blockers,
        warnings,
        attached_orders: c.attached_orders,
        last_year_amount: last_year,
        hint,
    })
}

async fn load_candidates(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
) -> Result<Vec<Candidate>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id, c.contract_no, COALESCE(NULLIF(c.title, ''), c.contract_no) AS title,
               c.supplier_id,
               COALESCE(NULLIF(c.supplier_name, ''), s.name, '未登记供应商') AS supplier_name,
               c.status, c.contract_type,
               COALESCE(c.total_amount, 0)::float8 AS amount,
               c.effective_date, c.expiry_date, c.payment_terms,
               COALESCE(a.cnt, 0)::bigint AS attached_orders
        FROM scm.purchase_contracts c
        LEFT JOIN scm.suppliers s ON s.id::text = c.supplier_id AND s.deleted_at IS NULL
        LEFT JOIN LATERAL (
            SELECT COUNT(*) AS cnt FROM scm.purchase_orders o
            WHERE o.contract_id = c.id AND o.deleted_at IS NULL
              AND o.status NOT IN ('cancelled', 'rejected')
        ) a ON TRUE
        WHERE c.deleted_at IS NULL AND c.tenant_id = $1::uuid
          AND c.status IN ('draft', 'rejected', 'pending')
        ORDER BY (c.expiry_date IS NULL), c.expiry_date, c.created_at
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| Candidate {
            id: r.get("id"),
            contract_no: r.get("contract_no"),
            title: r.get("title"),
            supplier_id: r.get("supplier_id"),
            supplier_name: r.get("supplier_name"),
            status: r.get("status"),
            contract_type: r.get("contract_type"),
            amount: r.get("amount"),
            effective: r.get("effective_date"),
            expiry: r.get("expiry_date"),
            payment_terms: r.get("payment_terms"),
            attached_orders: r.get("attached_orders"),
        })
        .collect())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-contracts/activation-board",
    responses(
        (status = 200, description = "采购合同生效看板", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_contract_activation_activation_board",
    tag = "SCM/purchase"
)]
pub async fn activation_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ActivationBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let candidates = match load_candidates(&mut *txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("加载待生效合同失败: {}", e);
            return ApiResponse::from(TopemsError::internal("加载待生效合同失败", e));
        }
    };

    let today = Utc::now().date_naive();
    let risk_only = q.only.as_deref() == Some("risk");
    let mut rows = Vec::with_capacity(candidates.len());
    for c in &candidates {
        match build_row(&mut **txn, tenant, c, today).await {
            Ok(row) => rows.push(row),
            Err(e) => {
                tracing::error!("合同 {} 体检失败: {}", c.contract_no, e);
                return ApiResponse::from(TopemsError::internal("合同生效体检失败", e));
            }
        }
    }

    let submit_ready = crate::shared::cast::count_i64(
        rows.iter()
            .filter(|r| r.can_advance && r.next_action == NextAction::Submit)
            .count(),
    );
    let approve_ready = crate::shared::cast::count_i64(
        rows.iter()
            .filter(|r| r.can_advance && r.next_action == NextAction::Approve)
            .count(),
    );
    let blocked_rows: Vec<&ActivationRow> =
        rows.iter().filter(|r| !r.blockers.is_empty()).collect();
    let blocked = crate::shared::cast::count_i64(blocked_rows.len());
    let amount_blocked: f64 = blocked_rows.iter().map(|r| r.total_amount).sum();
    let hint = board_hint(
        crate::shared::cast::count_i64(rows.len()),
        submit_ready,
        approve_ready,
        blocked,
        amount_blocked,
    );

    if risk_only {
        rows.retain(|r| !r.blockers.is_empty() || !r.warnings.is_empty());
    }

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        ActivationBoard {
            total: crate::shared::cast::count_i64(rows.len()),
            rows,
            submit_ready,
            approve_ready,
            blocked,
            amount_blocked,
            hint,
        },
        "合同生效体检",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AdvanceRequest {
    /// 不传 = 推进所有体检通过的
    #[serde(default)]
    pub contract_ids: Option<Vec<String>>,
    /// 只看不动，先把结果告诉我
    #[serde(default)]
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvanceResult {
    pub contract_id: String,
    pub contract_no: String,
    pub supplier_name: String,
    pub action: NextAction,
    pub from_status: String,
    pub to_status: Option<String>,
    pub ok: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvanceSummary {
    pub requested: i64,
    pub submitted: i64,
    pub approved: i64,
    pub skipped: i64,
    /// 试算模式下有多少份能推进（真跑时为 0）
    pub would_advance: i64,
    pub dry_run: bool,
    pub results: Vec<AdvanceResult>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    path = "/purchase-contracts/advance-activation",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "推进合同生效状态", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_contract_activation_advance_activation",
    tag = "SCM/purchase"
)]
pub async fn advance_activation(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AdvanceRequest>,
) -> ApiResponse<AdvanceSummary> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:approve",
        &ModulePermission::PurchaseOrderApprove,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let candidates = match load_candidates(&mut *txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("加载待生效合同失败: {}", e);
            return ApiResponse::from(TopemsError::internal("加载待生效合同失败", e));
        }
    };

    let wanted: Option<Vec<String>> = req
        .contract_ids
        .as_ref()
        .map(|v| v.iter().map(|s| s.trim().to_string()).collect());
    let dry_run = req.dry_run.unwrap_or(false);

    let today = Utc::now().date_naive();
    let mut results = Vec::new();
    let mut submitted = 0_i64;
    let mut approved = 0_i64;
    let mut skipped = 0_i64;
    let mut would_advance = 0_i64;

    for c in candidates.iter().take(ADVANCE_LIMIT) {
        let id_text = c.id.to_string();
        if let Some(list) = &wanted {
            if !list.contains(&id_text) && !list.contains(&c.contract_no) {
                continue;
            }
        }

        let row = match build_row(&mut **txn, tenant, c, today).await {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("合同 {} 体检失败: {}", c.contract_no, e);
                skipped += 1;
                results.push(AdvanceResult {
                    contract_id: id_text,
                    contract_no: c.contract_no.clone(),
                    supplier_name: c.supplier_name.clone(),
                    action: next_action(&c.status),
                    from_status: c.status.clone(),
                    to_status: None,
                    ok: false,
                    reason: "体检查询失败".to_string(),
                });
                continue;
            }
        };

        if !row.blockers.is_empty() {
            skipped += 1;
            results.push(AdvanceResult {
                contract_id: id_text,
                contract_no: c.contract_no.clone(),
                supplier_name: c.supplier_name.clone(),
                action: row.next_action,
                from_status: c.status.clone(),
                to_status: None,
                ok: false,
                reason: row.blockers.join("；"),
            });
            continue;
        }

        let action = row.next_action;
        let to_status = match action {
            NextAction::Submit => "pending",
            NextAction::Approve => "approved",
            _ => {
                skipped += 1;
                results.push(AdvanceResult {
                    contract_id: id_text,
                    contract_no: c.contract_no.clone(),
                    supplier_name: c.supplier_name.clone(),
                    action,
                    from_status: c.status.clone(),
                    to_status: None,
                    ok: false,
                    reason: "不在生效链上".to_string(),
                });
                continue;
            }
        };

        if dry_run {
            would_advance += 1;
            results.push(AdvanceResult {
                contract_id: id_text,
                contract_no: c.contract_no.clone(),
                supplier_name: c.supplier_name.clone(),
                action,
                from_status: c.status.clone(),
                to_status: Some(to_status.to_string()),
                ok: true,
                reason: "可推进（试算未落库）".to_string(),
            });
            continue;
        }

        let updated = if action == NextAction::Submit {
            sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_contracts SET status = 'pending', updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND status IN ('draft', 'rejected') AND tenant_id = $2::uuid"
            ))
            .bind(c.id)
            .bind(tenant)
            .execute(&mut **txn)
            .await
        } else {
            sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_contracts SET status = 'approved', approval_status = 'approved', approver = $3, approved_at = NOW(), updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND status = 'pending' AND tenant_id = $2::uuid"
            ))
            .bind(c.id)
            .bind(tenant)
            .bind(&claims.sub)
            .execute(&mut **txn)
            .await
        };

        match updated {
            Ok(done) if done.rows_affected() > 0 => {
                if action == NextAction::Submit {
                    submitted += 1;
                } else {
                    approved += 1;
                }
                results.push(AdvanceResult {
                    contract_id: id_text,
                    contract_no: c.contract_no.clone(),
                    supplier_name: c.supplier_name.clone(),
                    action,
                    from_status: c.status.clone(),
                    to_status: Some(to_status.to_string()),
                    ok: true,
                    reason: if action == NextAction::Submit {
                        "已提交审批".to_string()
                    } else {
                        "已审批生效".to_string()
                    },
                });
            }
            Ok(_) => {
                skipped += 1;
                results.push(AdvanceResult {
                    contract_id: id_text,
                    contract_no: c.contract_no.clone(),
                    supplier_name: c.supplier_name.clone(),
                    action,
                    from_status: c.status.clone(),
                    to_status: None,
                    ok: false,
                    reason: "状态已经变了，刷新再看".to_string(),
                });
            }
            Err(e) => {
                tracing::error!("推进合同 {} 失败: {}", c.contract_no, e);
                skipped += 1;
                results.push(AdvanceResult {
                    contract_id: id_text,
                    contract_no: c.contract_no.clone(),
                    supplier_name: c.supplier_name.clone(),
                    action,
                    from_status: c.status.clone(),
                    to_status: None,
                    ok: false,
                    reason: "写库失败".to_string(),
                });
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let hint = if dry_run {
        format!("试算：{would_advance} 份可推进，{skipped} 份会被挡下")
    } else if submitted + approved == 0 {
        format!("这次没推进成功，{skipped} 份被挡下，先看原因")
    } else {
        if skipped > 0 {
            format!("提交 {submitted} 份、审批生效 {approved} 份，{skipped} 份被挡下")
        } else {
            format!("提交 {submitted} 份、审批生效 {approved} 份")
        }
    };

    ApiResponse::success(
        AdvanceSummary {
            requested: crate::shared::cast::count_i64(results.len()),
            submitted,
            approved,
            skipped,
            would_advance,
            dry_run,
            results,
            hint,
        },
        "合同生效推进完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn base() -> ActivationInput<'static> {
        ActivationInput {
            amount: 84_700.0,
            effective: Some(d("2026-12-01")),
            expiry: Some(d("2027-11-30")),
            supplier_status: Some("active"),
            supplier_frozen: false,
            duplicate_active: None,
            today: d("2026-12-02"),
        }
    }

    #[test]
    fn healthy_draft_has_no_blocker() {
        assert!(activation_blockers(&base()).is_empty());
    }

    #[test]
    fn zero_amount_blocks() {
        let mut i = base();
        i.amount = 0.0;
        let b = activation_blockers(&i);
        assert_eq!(b.len(), 1);
        assert!(b[0].contains("0 元合同"));
    }

    #[test]
    fn reversed_dates_block() {
        let mut i = base();
        i.expiry = Some(d("2026-01-01"));
        let b = activation_blockers(&i);
        assert!(b.iter().any(|s| s.contains("不晚于生效日")));
    }

    #[test]
    fn frozen_supplier_blocks() {
        let mut i = base();
        i.supplier_frozen = true;
        let b = activation_blockers(&i);
        assert!(b.iter().any(|s| s.contains("冻结")));
    }

    #[test]
    fn duplicate_active_contract_blocks() {
        let mut i = base();
        i.duplicate_active = Some("HT-DEMO-T56");
        let b = activation_blockers(&i);
        assert!(b.iter().any(|s| s.contains("HT-DEMO-T56")));
    }

    #[test]
    fn missing_supplier_blocks() {
        let mut i = base();
        i.supplier_status = None;
        let b = activation_blockers(&i);
        assert!(b.iter().any(|s| s.contains("查不到")));
    }

    #[test]
    fn soon_expiry_blocks_before_it_wastes_the_approval() {
        let mut i = base();
        i.expiry = Some(d("2026-12-20"));
        let b = activation_blockers(&i);
        assert!(b.iter().any(|s| s.contains("就到期")));
    }

    #[test]
    fn stale_amount_is_only_a_warning() {
        let i = base();
        let w = activation_warnings(&i, 0.0);
        assert!(w.iter().any(|s| s.contains("没下过单")));

        // 合同额远大于近一年采购额 → 偏大；远小于 → 不够用
        let w2 = activation_warnings(&i, 20_000.0);
        assert!(w2.iter().any(|s| s.contains("偏大")));
        let w3 = activation_warnings(&i, 1_000_000.0);
        assert!(w3.iter().any(|s| s.contains("不够用")));
    }

    #[test]
    fn action_follows_status() {
        assert_eq!(next_action("draft"), NextAction::Submit);
        assert_eq!(next_action("rejected"), NextAction::Submit);
        assert_eq!(next_action("pending"), NextAction::Approve);
        assert_eq!(next_action("approved"), NextAction::None);
    }

    #[test]
    fn hint_leads_with_first_blocker() {
        let b = vec!["合同额没填".to_string()];
        assert!(row_hint(NextAction::Submit, &b, &[]).starts_with("先处理"));
        assert!(row_hint(NextAction::Approve, &[], &[]).contains("批生效"));
    }
}
