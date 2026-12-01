//! 退货结算台账（T127）
//!
//! 来料退货单只走到 shipped / completed 就停了：「货退回去了，钱呢」没人记。
//! 供应商退款、换货、折让扣款、还是核销认损，全靠聊天记录，月底对账只能凭记忆。
//! 这里给退货单补一个结算结论（迁移 20261202000070 加的 5 列），
//! 并把还没结算的退货按供应商摆出来，看清压着多少货、差多少钱。

use std::collections::BTreeMap;

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 结算方式：退款 / 换货 / 折让扣款 / 核销。
pub const SETTLE_MODES: [&str; 4] = ["refund", "replace", "deduct", "writeoff"];

/// 只有发出去或已完成的退货才能谈结算。
const SETTLEABLE_STATUSES: [&str; 2] = ["shipped", "completed"];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/incoming-returns/settlement-board", get(settlement_board))
        .route("/incoming-returns/{id}/settle", post(settle))
}

#[must_use]
pub fn mode_label(mode: &str) -> &'static str {
    match mode {
        "refund" => "退款",
        "replace" => "换货",
        "deduct" => "折让扣款",
        "writeoff" => "核销",
        _ => "未知方式",
    }
}

/// 退款和折让扣款是钱的事，金额必须填；换货和核销不用。
#[must_use]
pub fn mode_needs_amount(mode: &str) -> bool {
    matches!(mode, "refund" | "deduct")
}

/// 记一笔之前先看能不能记，能记返回 None。
#[must_use]
pub fn settle_error(
    mode: &str,
    amount: Option<f64>,
    status: &str,
    already_settled: bool,
) -> Option<String> {
    if !SETTLE_MODES.contains(&mode) {
        return Some(format!("结算方式只能是 {}", SETTLE_MODES.join(" / ")));
    }
    if already_settled {
        return Some("这张退货单已经结算过了，改不了就找财务走调整".to_string());
    }
    if !SETTLEABLE_STATUSES.contains(&status) {
        return Some(format!("退货单当前是 {status}，还没发出去，不能结算"));
    }
    if mode_needs_amount(mode) && !amount.is_some_and(|v| v > 0.0) {
        return Some(format!("{} 必须填大于 0 的金额", mode_label(mode)));
    }
    None
}

/// 抬头一句话。
#[must_use]
pub fn settle_hint(open_returns: i64, open_quantity: f64) -> String {
    if open_returns == 0 {
        return "没有待结算的退货，都记过账了".to_string();
    }
    format!("{open_returns} 张退货单还没说清钱怎么回来，压着 {open_quantity:.2} 件货")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleBoardItem {
    pub id: String,
    pub return_number: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub unit: Option<String>,
    pub return_quantity: f64,
    pub reason: Option<String>,
    pub status: String,
    pub shipped_at: Option<String>,
    pub settlement_mode: Option<String>,
    pub settlement_amount: Option<f64>,
    pub settlement_note: Option<String>,
    pub settled_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleBySupplier {
    pub supplier_id: Option<String>,
    pub supplier_name: String,
    pub returns: i64,
    pub quantity: f64,
    pub settled_amount: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleSummary {
    pub open_returns: i64,
    pub open_quantity: f64,
    pub settled_returns: i64,
    pub settled_amount: f64,
    pub by_supplier: Vec<SettleBySupplier>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleBoard {
    pub summary: SettleSummary,
    pub items: Vec<SettleBoardItem>,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/incoming-returns/settlement-board",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/incoming-returns/settlement-board"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn settlement_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SettleBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id, r.return_number,
               COALESCE(r.supplier_id, n.supplier_id) AS supplier_id,
               COALESCE(NULLIF(btrim(r.supplier_name), ''), n.supplier_name) AS supplier_name,
               r.material_code, r.material_name,
               r.unit, r.return_quantity::float8 AS qty, r.reason, r.status,
               to_char(r.shipped_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS shipped_at,
               r.settlement_mode, r.settlement_amount::float8 AS settlement_amount,
               r.settlement_note,
               to_char(r.settled_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS settled_at
        FROM scm.incoming_return_orders r
        LEFT JOIN scm.incoming_notices n ON n.id = r.notice_id AND n.deleted_at IS NULL
        WHERE r.tenant_id = $1::uuid AND r.deleted_at IS NULL
          AND lower(r.status) = ANY($2)
        ORDER BY (r.settlement_mode IS NULL) DESC, r.shipped_at DESC NULLS LAST, r.created_at DESC
        LIMIT 300
        "#
    ))
    .bind(tenant)
    .bind(&SETTLEABLE_STATUSES[..])
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("退货结算台账查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("退货结算台账查询失败", e));
        }
    };

    let mut items: Vec<SettleBoardItem> = Vec::new();
    let mut open_returns = 0_i64;
    let mut open_quantity = 0.0_f64;
    let mut settled_returns = 0_i64;
    let mut settled_amount = 0.0_f64;
    let mut by_supplier: BTreeMap<String, SettleBySupplier> = BTreeMap::new();

    for r in rows {
        let qty: f64 = r.try_get("qty").unwrap_or(0.0);
        let mode: Option<String> = r.try_get("settlement_mode").ok().flatten();
        let amount: Option<f64> = r.try_get("settlement_amount").ok().flatten();
        let supplier_name: Option<String> = r.try_get("supplier_name").ok().flatten();
        let key = supplier_name
            .clone()
            .unwrap_or_else(|| "未指定供应商".to_string());
        let entry = by_supplier.entry(key).or_insert_with(|| SettleBySupplier {
            supplier_id: r
                .try_get::<Option<Uuid>, _>("supplier_id")
                .ok()
                .flatten()
                .map(|v| v.to_string()),
            supplier_name: supplier_name
                .clone()
                .unwrap_or_else(|| "未指定供应商".to_string()),
            returns: 0,
            quantity: 0.0,
            settled_amount: 0.0,
        });
        if mode.is_none() {
            open_returns += 1;
            open_quantity += qty;
            entry.returns += 1;
            entry.quantity += qty;
        } else {
            settled_returns += 1;
            settled_amount += amount.unwrap_or(0.0);
            entry.settled_amount += amount.unwrap_or(0.0);
        }
        items.push(SettleBoardItem {
            id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            return_number: r.try_get("return_number").unwrap_or_default(),
            supplier_id: r
                .try_get::<Option<Uuid>, _>("supplier_id")
                .ok()
                .flatten()
                .map(|v| v.to_string()),
            supplier_name,
            material_code: r.try_get("material_code").ok().flatten(),
            material_name: r.try_get("material_name").ok().flatten(),
            unit: r.try_get("unit").ok().flatten(),
            return_quantity: qty,
            reason: r.try_get("reason").ok().flatten(),
            status: r.try_get("status").unwrap_or_default(),
            shipped_at: r.try_get("shipped_at").ok().flatten(),
            settlement_mode: mode,
            settlement_amount: amount,
            settlement_note: r.try_get("settlement_note").ok().flatten(),
            settled_at: r.try_get("settled_at").ok().flatten(),
        });
    }

    let mut by: Vec<SettleBySupplier> = by_supplier.into_values().collect();
    by.sort_by(|a, b| {
        b.returns
            .cmp(&a.returns)
            .then(b.quantity.total_cmp(&a.quantity))
    });
    let hint = settle_hint(open_returns, open_quantity);
    let summary = SettleSummary {
        open_returns,
        open_quantity: (open_quantity * 100.0).round() / 100.0,
        settled_returns,
        settled_amount: (settled_amount * 100.0).round() / 100.0,
        by_supplier: by,
    };

    ApiResponse::success(
        SettleBoard {
            summary,
            items,
            hint,
        },
        "退货结算台账加载完成",
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleRequest {
    pub mode: String,
    pub amount: Option<f64>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleReceipt {
    pub return_id: String,
    pub return_number: String,
    pub mode: String,
    pub mode_label: String,
    pub amount: Option<f64>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/incoming-returns/{id}/settle",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/scm/incoming-returns/{id}/settle"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn settle(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<SettleRequest>,
) -> ApiResponse<SettleReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT return_number, status, settlement_mode
        FROM scm.incoming_return_orders
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let row = match existing {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("退货单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询退货单失败", e)),
    };
    let status: String = row.try_get::<String, _>("status").unwrap_or_default();
    let already: bool = row
        .try_get::<Option<String>, _>("settlement_mode")
        .ok()
        .flatten()
        .is_some();
    let mode = req.mode.trim().to_ascii_lowercase();
    if let Some(msg) = settle_error(&mode, req.amount, &status, already) {
        return ApiResponse::from(TopemsError::ValidationFailed(msg));
    }

    let now = Utc::now();
    let note = req.note.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let amount = req.amount.map(|v| Decimal::try_from(v).unwrap_or_default());
    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.incoming_return_orders
           SET settlement_mode = $3,
               settlement_amount = $4,
               settlement_note = $5,
               settled_at = $6,
               settled_by = $7::uuid,
               updated_at = $6
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
           AND settlement_mode IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(&mode)
    .bind(amount)
    .bind(note)
    .bind(now)
    .bind(claims.sub)
    .execute(&mut **txn)
    .await;
    match updated {
        Ok(r) if r.rows_affected() == 0 => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "这张退货单刚被别人结算了，刷新看看".to_string(),
            ))
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("退货结算写库失败: {}", e);
            return ApiResponse::from(TopemsError::internal("退货结算写库失败", e));
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("退货结算提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("退货结算提交失败", e));
        }
    }

    let return_number: String = row.try_get("return_number").unwrap_or_default();
    let label = mode_label(&mode).to_string();
    let hint = match (mode.as_str(), req.amount) {
        ("refund", Some(a)) => format!("{return_number} 记为退款 ¥{a:.2}"),
        ("deduct", Some(a)) => format!("{return_number} 记为折让扣款 ¥{a:.2}"),
        _ => format!("{return_number} 记为{label}"),
    };
    ApiResponse::success(
        SettleReceipt {
            return_id: id.to_string(),
            return_number,
            mode,
            mode_label: label,
            amount: req.amount.and_then(|v| v.to_f64()),
            hint,
        },
        "结算已记账",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_cover_all_modes() {
        for m in SETTLE_MODES {
            assert_ne!(mode_label(m), "未知方式");
        }
        assert_eq!(mode_label("xxx"), "未知方式");
    }

    #[test]
    fn only_money_modes_need_amount() {
        assert!(mode_needs_amount("refund"));
        assert!(mode_needs_amount("deduct"));
        assert!(!mode_needs_amount("replace"));
        assert!(!mode_needs_amount("writeoff"));
    }

    #[test]
    fn amount_is_required_for_refund() {
        let e = settle_error("refund", None, "shipped", false).unwrap();
        assert!(e.contains("金额"));
        assert!(settle_error("refund", Some(120.0), "shipped", false).is_none());
    }

    #[test]
    fn unsigned_return_cannot_settle() {
        let e = settle_error("writeoff", None, "pending", false).unwrap();
        assert!(e.contains("还没发出去"));
    }

    #[test]
    fn double_settle_is_refused() {
        let e = settle_error("refund", Some(1.0), "completed", true).unwrap();
        assert!(e.contains("已经结算"));
    }

    #[test]
    fn unknown_mode_is_refused() {
        assert!(settle_error("gift", None, "shipped", false).is_some());
    }

    #[test]
    fn hint_reads_naturally() {
        assert!(settle_hint(0, 0.0).contains("没有待结算"));
        let h = settle_hint(3, 22.0);
        assert!(h.contains('3') && h.contains("22.00"));
    }
}
