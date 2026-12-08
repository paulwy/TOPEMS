//! 草稿单的一键修（T121）
//!
//! T120 的体检把「为什么不能提交」说清楚了，但看完了还得自己动手：
//! 金额对不上要回明细页抄一遍合计再回表头改，缺到货日要自己算交期。
//! 这两件事后端本来就知道答案 —— 明细合计就在库里，交期在供应商料关系里。
//! 这里把它们一次修掉，并如实返回还剩哪些修不了（空壳、供应商冻结）。

use axum::{
    extract::{Extension, Path, State},
    routing::post,
    Router,
};
use chrono::{Duration, NaiveDate};
use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::draft_readiness::amount_drift;
use super::material_order::block_reason;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/{id}/fix-draft", post(fix_draft))
}

/// 表头金额要不要改：明细有值且与表头差 1 分以上时，返回明细合计。
#[must_use]
pub fn fixed_amount(head: f64, item: f64) -> Option<f64> {
    if item <= 0.0 {
        return None;
    }
    if amount_drift(head, item) > 0.0 {
        Some(item)
    } else {
        None
    }
}

/// 到货日要不要补：没填就按 下单日 + 交期（缺省 7 天，封顶 180 天）给出。
#[must_use]
pub fn fixed_expected(
    order_date: NaiveDate,
    has_expected: bool,
    lead_days: Option<i64>,
) -> Option<NaiveDate> {
    if has_expected {
        return None;
    }
    let days = lead_days.unwrap_or(7).clamp(0, 180);
    Some(order_date + Duration::days(days))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftFixReceipt {
    pub order_id: String,
    pub order_no: String,
    /// 这次实际改掉的项，人话
    pub fixed: Vec<String>,
    /// 修不了、还得人来的项
    pub remaining: Vec<String>,
    pub head_amount: f64,
    pub item_amount: f64,
    pub expected_date: Option<String>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/{id}/fix-draft",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn fix_draft(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<DraftFixReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no,
               po.status,
               COALESCE(po.total_amount, 0)::float8 AS head_amount,
               po.order_date::date AS order_date,
               po.expected_date::date AS expected_date,
               s.status AS supplier_status,
               (SELECT pi.product_code FROM scm.purchase_items pi
                 WHERE pi.order_id = po.id AND pi.deleted_at IS NULL
                 ORDER BY pi.created_at, pi.id LIMIT 1) AS first_code
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
        WHERE po.id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let row = match head {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("一键修查询订单失败: {}", e);
            return ApiResponse::server_error("查询采购订单失败");
        }
    };

    let order_no: String = row.try_get("po_no").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    if status != "draft" {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "只有草稿单能一键修，当前状态为 {status}"
        )));
    }
    let head_amount: f64 = row.try_get("head_amount").unwrap_or(0.0);
    let order_date: Option<NaiveDate> = row.try_get("order_date").ok().flatten();
    let expected_date: Option<NaiveDate> = row.try_get("expected_date").ok().flatten();
    let supplier_status: Option<String> = row.try_get("supplier_status").ok().flatten();
    let first_code: Option<String> = row.try_get("first_code").ok().flatten();

    let item_amount = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(COALESCE(amount, total_price, 0)), 0)::float8
        FROM scm.purchase_items
        WHERE order_id = $1 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        0.0
    });

    let item_count = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*)::bigint FROM scm.purchase_items WHERE order_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        0
    });

    let lead_days: Option<i64> = match &first_code {
        Some(code) => sqlx::query_scalar::<_, Option<i64>>(only_own_schema_query!(
            "scm",
            r#"
            SELECT MAX(lead_time_days)::bigint FROM scm.supplier_products
            WHERE supplier_id = (SELECT supplier_id FROM scm.purchase_orders WHERE id = $1)
              AND material_code = $2 AND deleted_at IS NULL
            "#
        ))
        .bind(id)
        .bind(code)
        .fetch_one(&mut **txn)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
            None
        }),
        None => None,
    };

    let mut fixed: Vec<String> = Vec::new();
    let mut remaining: Vec<String> = Vec::new();
    let mut new_head = head_amount;
    let mut new_expected = expected_date;

    if item_count == 0 {
        remaining.push("一行明细都没有，得先把明细补上".to_string());
    } else if let Some(v) = fixed_amount(head_amount, item_amount) {
        let updated = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.purchase_orders SET total_amount = $1, updated_at = now() WHERE id = $2"
        ))
        .bind(Decimal::try_from(v).unwrap_or_default())
        .bind(id)
        .execute(&mut **txn)
        .await;
        match updated {
            Ok(_) => {
                fixed.push(format!(
                    "表头金额从 ¥{head_amount:.2} 改成明细合计 ¥{item_amount:.2}"
                ));
                new_head = v;
            }
            Err(e) => {
                tracing::error!("一键修改金额失败: {}", e);
                remaining.push("表头金额没改成功，请手动核对".to_string());
            }
        }
    }

    if let Some(base) = order_date {
        if let Some(target) = fixed_expected(base, expected_date.is_some(), lead_days) {
            let updated = sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_orders SET expected_date = $1, updated_at = now() WHERE id = $2"
            ))
            .bind(target)
            .bind(id)
            .execute(&mut **txn)
            .await;
            match updated {
                Ok(_) => {
                    fixed.push(format!(
                        "到货日按{}交期补成 {}",
                        lead_days
                            .map(|d| format!("约定 {d} 天"))
                            .unwrap_or_else(|| "默认 7 天".to_string()),
                        target.format("%Y-%m-%d")
                    ));
                    new_expected = Some(target);
                }
                Err(e) => {
                    tracing::error!("一键修补到货日失败: {}", e);
                    remaining.push("到货日没补成功，请手动填".to_string());
                }
            }
        }
    } else {
        remaining.push("下单日本身为空，到货日无从推算".to_string());
    }

    if let Some(reason) = block_reason(supplier_status.as_deref()) {
        remaining.push(format!("{reason}（供应商问题无法自动修复）"));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("一键修事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    let hint = if remaining.is_empty() && fixed.is_empty() {
        format!("{order_no} 本来就没问题，不用修")
    } else if remaining.is_empty() {
        format!("{order_no} 已修好 {} 项，现在可以提交审批", fixed.len())
    } else if fixed.is_empty() {
        format!("{order_no} 没有能自动修的项，按提示手动处理")
    } else {
        format!(
            "{order_no} 修好 {} 项，还有 {} 项要人来处理",
            fixed.len(),
            remaining.len()
        )
    };

    ApiResponse::success(
        DraftFixReceipt {
            order_id: id.to_string(),
            order_no,
            fixed,
            remaining,
            head_amount: new_head,
            item_amount,
            expected_date: new_expected.map(|d| d.format("%Y-%m-%d").to_string()),
            hint,
        },
        "已尝试修正草稿",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn amount_only_fixed_when_lines_exist() {
        assert_eq!(fixed_amount(1500.0, 950.0), Some(950.0));
        assert_eq!(fixed_amount(950.0, 950.0), None);
        assert_eq!(fixed_amount(5000.0, 0.0), None);
    }

    #[test]
    fn expected_filled_only_when_missing() {
        let base = d(2026, 12, 2);
        assert_eq!(fixed_expected(base, false, Some(5)), Some(d(2026, 12, 7)));
        assert_eq!(fixed_expected(base, false, None), Some(d(2026, 12, 9)));
        assert_eq!(fixed_expected(base, true, Some(5)), None);
    }

    #[test]
    fn absurd_lead_is_clamped() {
        let base = d(2026, 12, 2);
        assert_eq!(
            fixed_expected(base, false, Some(9999)),
            Some(d(2027, 5, 31))
        );
        assert_eq!(fixed_expected(base, false, Some(-3)), Some(base));
    }

    #[test]
    fn frozen_supplier_survives_the_fix() {
        // 一键修不能把供应商问题"修没"：它必须留下来提醒人
        assert!(block_reason(Some("inactive")).is_some());
    }
}
