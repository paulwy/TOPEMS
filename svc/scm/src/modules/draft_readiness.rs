//! 草稿单能不能提交审批（T120）
//!
//! T119 让「算出该找谁 → 落草稿单」变成一步，草稿就开始攒了。但草稿不等于能提交：
//! 没有明细的、表头金额和明细对不上的、供应商刚被冻结的、单价明显高于历史均价的、
//! 交期比供应商约定的 lead time 还短的 —— 这些单点「提交审批」要么被后端拦，
//! 要么批下去就是一笔错的采购。这里在提交之前把每种拦截项说清楚。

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
use uuid::Uuid;

use super::material_order::block_reason;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/draft-readiness", get(draft_readiness))
}

/// 表头金额与明细合计的差额（两位小数）。差超过 1 分钱才算对不上。
#[must_use]
pub fn amount_drift(head: f64, item: f64) -> f64 {
    let d = (head - item).abs();
    let d = (d * 100.0).round() / 100.0;
    if d < 0.01 {
        0.0
    } else {
        d
    }
}

/// 计划交期（天）比供应商约定的 lead time 短多少天。短了才返回，够长返回 None。
#[must_use]
pub fn lead_shortfall(planned_days: i64, lead_days: Option<i64>) -> Option<i64> {
    let lead = lead_days?;
    if lead <= 0 {
        return None;
    }
    if planned_days < lead {
        Some(lead - planned_days)
    } else {
        None
    }
}

/// 单价高出历史均价多少百分比（一位小数）。不到 5% 不吭声，免得每单都吵。
#[must_use]
pub fn price_premium(unit_price: f64, history_avg: Option<f64>) -> Option<f64> {
    let avg = history_avg?;
    if avg <= 0.0 || unit_price <= 0.0 {
        return None;
    }
    let pct = ((unit_price / avg - 1.0) * 100.0 * 10.0).round() / 10.0;
    if pct >= 5.0 {
        Some(pct)
    } else {
        None
    }
}

/// 提交前的硬阻断：空壳、表头与明细不符、供应商不能下单。
///
/// 体检的红色项与提交门禁共用这一处判定，免得「这里说能提、提交又被拦」。
#[must_use]
pub fn blocking_reasons(
    item_count: i64,
    head_amount: f64,
    item_amount: f64,
    supplier_status: Option<&str>,
) -> Vec<String> {
    let mut reasons: Vec<String> = Vec::new();
    if item_count == 0 {
        reasons.push("一行明细都没有，提交了也是空壳单".to_string());
    } else if amount_drift(head_amount, item_amount) > 0.0 {
        reasons.push(format!(
            "表头 ¥{} 和明细合计 ¥{} 对不上",
            money_cn(head_amount),
            money_cn(item_amount)
        ));
    }
    if let Some(why) = block_reason(supplier_status) {
        reasons.push(why);
    }
    reasons
}

/// 这一批草稿的整体话术。
#[must_use]
pub fn board_hint(drafts: i64, blocked: i64) -> String {
    if drafts == 0 {
        return "当前没有草稿单，不用体检".to_string();
    }
    if blocked == 0 {
        return format!("{drafts} 张草稿都能提交审批，没有拦人的问题");
    }
    format!("{drafts} 张草稿里有 {blocked} 张现在提交会被拦，按红色项改完再提")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftIssue {
    /// block = 提交会被拦；warn = 能提交但要有人知道
    pub level: String,
    pub code: String,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftRow {
    pub order_id: String,
    pub order_no: String,
    pub supplier_name: String,
    pub supplier_status: Option<String>,
    pub head_amount: f64,
    pub item_amount: f64,
    pub item_count: i64,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub first_code: Option<String>,
    pub issues: Vec<DraftIssue>,
    pub ready: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSummary {
    pub drafts: i64,
    pub ready: i64,
    pub blocked: i64,
    pub warn_only: i64,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftBoard {
    pub summary: DraftSummary,
    pub hint: String,
    pub items: Vec<DraftRow>,
}

fn money_cn(v: f64) -> String {
    format!("{v:.2}")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-orders/draft-readiness",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/purchase-orders/draft-readiness"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn draft_readiness(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DraftBoard> {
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

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.id::text AS id,
               po.po_no,
               COALESCE(s.name, '') AS supplier_name,
               s.status AS supplier_status,
               COALESCE(po.total_amount, 0)::float8 AS head_amount,
               to_char(po.order_date, 'YYYY-MM-DD') AS order_date,
               to_char(po.expected_date, 'YYYY-MM-DD') AS expected_date,
               COUNT(pi.id)::bigint AS item_count,
               COALESCE(SUM(COALESCE(pi.amount, pi.total_price, 0)), 0)::float8 AS item_amount,
               (SELECT pi2.product_code FROM scm.purchase_items pi2
                 WHERE pi2.order_id = po.id AND pi2.deleted_at IS NULL
                 ORDER BY pi2.created_at, pi2.id LIMIT 1) AS first_code,
               (SELECT MAX(pi3.unit_price)::float8 FROM scm.purchase_items pi3
                 WHERE pi3.order_id = po.id AND pi3.deleted_at IS NULL) AS max_unit_price,
               (SELECT MAX(sp.lead_time_days)::bigint FROM scm.supplier_products sp
                 WHERE sp.supplier_id = po.supplier_id AND sp.deleted_at IS NULL
                   AND sp.material_code = (SELECT pi2.product_code FROM scm.purchase_items pi2
                     WHERE pi2.order_id = po.id AND pi2.deleted_at IS NULL
                     ORDER BY pi2.created_at, pi2.id LIMIT 1)) AS lead_days,
               CASE WHEN po.order_date IS NOT NULL AND po.expected_date IS NOT NULL
                    THEN (po.expected_date::date - po.order_date::date)::bigint ELSE NULL END AS planned_days
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
        LEFT JOIN scm.purchase_items pi ON pi.order_id = po.id AND pi.deleted_at IS NULL
        WHERE po.tenant_id = $1::uuid AND po.status = 'draft' AND po.deleted_at IS NULL
        GROUP BY po.id, s.name, s.status
        ORDER BY po.created_at DESC
        LIMIT 100
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取草稿体检失败: {}", e);
            return ApiResponse::server_error("读取草稿体检失败");
        }
    };

    // 历史均价：排除这一批草稿自身，否则一张单就把它自己拉平了
    let mut order_ids: Vec<Uuid> = Vec::new();
    let mut codes: Vec<String> = Vec::new();
    for row in &rows {
        if let Ok(id) = row.try_get::<String, _>("id") {
            if let Ok(u) = Uuid::parse_str(&id) {
                order_ids.push(u);
            }
        }
        if let Ok(Some(code)) = row.try_get::<Option<String>, _>("first_code") {
            if !code.trim().is_empty() && !codes.contains(&code) {
                codes.push(code);
            }
        }
    }
    let mut history_avg: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    if !codes.is_empty() && !order_ids.is_empty() {
        let avg_rows = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT product_code,
                   AVG(unit_price)::float8 AS avg_price
            FROM scm.purchase_items
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND unit_price IS NOT NULL
              AND product_code = ANY($2)
              AND order_id <> ALL($3)
            GROUP BY product_code
            "#
        ))
        .bind(tenant)
        .bind(&codes)
        .bind(&order_ids)
        .fetch_all(&mut **txn)
        .await;
        match avg_rows {
            Ok(list) => {
                for r in list {
                    if let (Ok(code), Ok(avg)) = (
                        r.try_get::<String, _>("product_code"),
                        r.try_get::<f64, _>("avg_price"),
                    ) {
                        history_avg.insert(code, avg);
                    }
                }
            }
            Err(e) => tracing::warn!("草稿体检历史均价查询失败，跳过单价对比: {}", e),
        }
    }

    let mut board = DraftBoard::default();
    for row in rows {
        let order_id: String = row.try_get("id").unwrap_or_default();
        let order_no: String = row.try_get("po_no").unwrap_or_default();
        let supplier_name: String = row.try_get("supplier_name").unwrap_or_default();
        let supplier_status: Option<String> = row.try_get("supplier_status").ok().flatten();
        let head_amount: f64 = row.try_get("head_amount").unwrap_or(0.0);
        let item_amount: f64 = row.try_get("item_amount").unwrap_or(0.0);
        let item_count: i64 = row.try_get("item_count").unwrap_or(0);
        let order_date: Option<String> = row.try_get("order_date").ok().flatten();
        let expected_date: Option<String> = row.try_get("expected_date").ok().flatten();
        let first_code: Option<String> = row.try_get("first_code").ok().flatten();
        let max_unit_price: f64 = row.try_get("max_unit_price").unwrap_or(0.0);
        let lead_days: Option<i64> = row.try_get("lead_days").ok().flatten();
        let planned_days: Option<i64> = row.try_get("planned_days").ok().flatten();

        let mut issues: Vec<DraftIssue> = Vec::new();

        if item_count == 0 {
            issues.push(DraftIssue {
                level: "block".to_string(),
                code: "no_items".to_string(),
                text: "一行明细都没有，提交了也是空壳单".to_string(),
            });
        } else {
            let drift = amount_drift(head_amount, item_amount);
            if drift > 0.0 {
                issues.push(DraftIssue {
                    level: "block".to_string(),
                    code: "amount_mismatch".to_string(),
                    text: format!(
                        "表头 ¥{} 和明细合计 ¥{} 差 ¥{}，审核对不上",
                        money_cn(head_amount),
                        money_cn(item_amount),
                        money_cn(drift)
                    ),
                });
            }
        }

        if let Some(reason) = block_reason(supplier_status.as_deref()) {
            issues.push(DraftIssue {
                level: "block".to_string(),
                code: "supplier_blocked".to_string(),
                text: reason,
            });
        }

        if expected_date.as_deref().unwrap_or("").is_empty() {
            issues.push(DraftIssue {
                level: "warn".to_string(),
                code: "no_expected_date".to_string(),
                text: "没填到货日，收货和交期预警都无从判断".to_string(),
            });
        } else if let (Some(planned), Some(short)) = (
            planned_days,
            lead_shortfall(planned_days.unwrap_or(0), lead_days),
        ) {
            issues.push(DraftIssue {
                level: "warn".to_string(),
                code: "lead_short".to_string(),
                text: format!("计划 {planned} 天，比这家供应商在这颗料上的约定交期还短 {short} 天"),
            });
        }

        if let Some(code) = &first_code {
            if let Some(premium) = price_premium(max_unit_price, history_avg.get(code).copied()) {
                issues.push(DraftIssue {
                    level: "warn".to_string(),
                    code: "price_high".to_string(),
                    text: format!(
                        "单价 ¥{} 比这颗料的历史均价高 {premium}%，提交前最好谈一次",
                        money_cn(max_unit_price)
                    ),
                });
            }
        }

        let ready = !issues.iter().any(|i| i.level == "block");
        board.summary.drafts += 1;
        if ready {
            board.summary.ready += 1;
        } else {
            board.summary.blocked += 1;
        }
        if ready && !issues.is_empty() {
            board.summary.warn_only += 1;
        }

        board.items.push(DraftRow {
            order_id,
            order_no,
            supplier_name,
            supplier_status,
            head_amount,
            item_amount,
            item_count,
            order_date,
            expected_date,
            first_code,
            issues,
            ready,
        });
    }

    board.hint = board_hint(board.summary.drafts, board.summary.blocked);

    ApiResponse::success(board, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn penny_level_drift_is_ignored() {
        assert_eq!(amount_drift(1000.0, 1000.0), 0.0);
        assert_eq!(amount_drift(1000.0, 1000.004), 0.0);
        assert_eq!(amount_drift(1140.0, 950.0), 190.0);
    }

    #[test]
    fn short_lead_is_flagged() {
        assert_eq!(lead_shortfall(5, Some(7)), Some(2));
        assert_eq!(lead_shortfall(7, Some(7)), None);
        assert_eq!(lead_shortfall(10, Some(7)), None);
        assert_eq!(lead_shortfall(3, None), None);
        assert_eq!(lead_shortfall(3, Some(0)), None);
    }

    #[test]
    fn price_premium_only_when_five_percent_up() {
        assert_eq!(price_premium(10.5, Some(10.0)), Some(5.0));
        assert_eq!(price_premium(10.4, Some(10.0)), None);
        assert_eq!(price_premium(9.0, Some(10.0)), None);
        assert_eq!(price_premium(10.0, None), None);
    }

    #[test]
    fn hint_reads_naturally() {
        assert!(board_hint(0, 0).contains("没有草稿"));
        assert!(board_hint(3, 0).contains("都能提交"));
        assert!(board_hint(5, 2).contains("有 2 张"));
    }

    #[test]
    fn frozen_reason_is_reused() {
        // 草稿体检与快速下单共用一套拦截话术，别两处各写一遍
        assert!(block_reason(Some("inactive")).unwrap().contains("冻结"));
        assert!(block_reason(Some("active")).is_none());
    }
}
