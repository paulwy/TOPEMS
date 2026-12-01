//! 草稿单换供应商（T122）
//!
//! 草稿被拦最常见的原因就是「这家冻了」。T121 的一键修已经当着人面承认
//! 「供应商问题无法自动修复」，但也不能只留一句抱歉 —— 人还得关掉弹窗、
//! 去找一家能下单的、再回订单页改供应商。
//! 这里就地给出候选（只列当前能下单的），选中即改，并把这笔变更写进备注留痕。

// 计数/长度转换（Vec::len() → i64/f64、序号 → i32 等）：来源都是内存集合长度或行数，
// 量级远小于 2^53 且非负，不存在截断与符号风险；沿用 delivery_receipt.rs 的既有约定。
#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::material_order::block_reason;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/{id}/supplier-options",
            get(supplier_options),
        )
        .route("/purchase-orders/{id}/swap-supplier", post(swap_supplier))
}

/// 候选排序：给这颗料报过价的排前面，其次交期短的，没报过价的垫底。
#[must_use]
pub fn option_order(quoted: bool, lead_days: Option<i64>) -> (i32, i64) {
    (if quoted { 0 } else { 1 }, lead_days.unwrap_or(999))
}

/// 变更留痕：写进订单备注，谁都能在订单详情里看到为什么换了这家。
#[must_use]
pub fn swap_note(from: &str, to: &str, reason: Option<&str>) -> String {
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => format!("[供应商变更] {from} → {to}（{r}）"),
        None => format!("[供应商变更] {from} → {to}（原供应商不能下单，改用可用供应商）"),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierOption {
    pub supplier_id: String,
    pub supplier_name: String,
    pub status: String,
    pub quoted: bool,
    pub lead_days: Option<i64>,
    pub unit_price: Option<f64>,
    /// 不能选的原因；为空表示可选
    pub block_reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierOptions {
    pub order_id: String,
    pub order_no: String,
    pub product_code: Option<String>,
    pub current_supplier_id: Option<String>,
    pub current_supplier_name: Option<String>,
    pub current_block_reason: Option<String>,
    /// 给这颗料供过价的（含已冻结的，用来解释为什么不能选）
    pub options: Vec<SupplierOption>,
    /// 其它能下单、但没给这颗料报过价的供应商总数（列表里只带前 20 家）
    pub others_total: i64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapSupplierRequest {
    pub supplier_id: Uuid,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapReceipt {
    pub order_id: String,
    pub order_no: String,
    pub from_supplier: String,
    pub to_supplier: String,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-orders/{id}/supplier-options",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /api/scm/purchase-orders/{id}/supplier-options"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn supplier_options(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<SupplierOptions> {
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

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no,
               po.supplier_id,
               s.name AS supplier_name,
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
            tracing::error!("换供应商候选查询订单失败: {}", e);
            return ApiResponse::server_error("查询采购订单失败");
        }
    };
    let order_no: String = row.try_get("po_no").unwrap_or_default();
    let current_id: Option<Uuid> = row.try_get("supplier_id").ok().flatten();
    let current_name: Option<String> = row.try_get("supplier_name").ok().flatten();
    let current_status: Option<String> = row.try_get("supplier_status").ok().flatten();
    let code: Option<String> = row.try_get("first_code").ok().flatten();

    let raw = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id, s.name, s.status,
               COUNT(sp.id)::bigint AS quote_count,
               MAX(sp.lead_time_days)::bigint AS lead_days,
               MIN(sp.unit_price)::float8 AS unit_price
        FROM scm.suppliers s
        LEFT JOIN scm.supplier_products sp
               ON sp.supplier_id = s.id
              AND sp.material_code = $2
              AND sp.deleted_at IS NULL
        WHERE s.tenant_id = $1::uuid AND s.deleted_at IS NULL
        GROUP BY s.id, s.name, s.status
        "#
    ))
    .bind(tenant)
    .bind(code.clone())
    .fetch_all(&mut **txn)
    .await;
    let rows = match raw {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("换供应商候选查询失败: {}", e);
            return ApiResponse::server_error("查询候选供应商失败");
        }
    };

    let mut options: Vec<SupplierOption> = rows
        .into_iter()
        .map(|r| {
            let sid: Uuid = r.try_get("id").unwrap_or_default();
            let name: String = r.try_get("name").unwrap_or_default();
            let status: String = r.try_get("status").unwrap_or_else(|_| "active".to_string());
            let quote_count: i64 = r.try_get("quote_count").unwrap_or(0);
            let lead_days: Option<i64> = r.try_get("lead_days").ok().flatten();
            let unit_price: Option<f64> = r.try_get("unit_price").ok().flatten();
            SupplierOption {
                supplier_id: sid.to_string(),
                supplier_name: name,
                block_reason: block_reason(Some(status.as_str())),
                status,
                quoted: quote_count > 0,
                lead_days,
                unit_price,
            }
        })
        .filter(|o| Some(o.supplier_id.as_str()) != current_id.map(|c| c.to_string()).as_deref())
        .collect();
    options.sort_by_key(|o| {
        let (rank, lead) = option_order(o.quoted, o.lead_days);
        let blocked = i32::from(o.block_reason.is_some());
        (rank, blocked, lead, o.supplier_name.clone())
    });

    // 库里挂着上百家没供过这颗料的历史供应商，全列出来只会淹没有用的两家。
    // 报过价的（含冻结的，好让人知道为什么不能选）全留，其余可用供应商只带前 20 家。
    let (mut quoted, others): (Vec<SupplierOption>, Vec<SupplierOption>) =
        options.into_iter().partition(|o| o.quoted);
    let others_total = others.iter().filter(|o| o.block_reason.is_none()).count() as i64;
    let mut others_kept: Vec<SupplierOption> = others
        .into_iter()
        .filter(|o| o.block_reason.is_none())
        .take(20)
        .collect();
    let mut options = std::mem::take(&mut quoted);
    options.append(&mut others_kept);
    // 供过这颗料的（哪怕现在冻着）都排在「其它可用」之前：前者是判断依据，后者只是备选。
    options.sort_by_key(|o| {
        let (rank, lead) = option_order(o.quoted, o.lead_days);
        let blocked = i32::from(o.block_reason.is_some());
        (rank, blocked, lead, o.supplier_name.clone())
    });

    let usable = options.iter().filter(|o| o.block_reason.is_none()).count();
    let current_block = block_reason(current_status.as_deref());
    let quoted_usable = options
        .iter()
        .filter(|o| o.quoted && o.block_reason.is_none())
        .count();
    let hint = if usable == 0 {
        "眼下没有能下单的供应商，得先把某一家解冻或拉进新供应商".to_string()
    } else {
        let base = format!(
            "供过这颗料、现在能下单的 {quoted_usable} 家，另有 {others_total} 家可用供应商"
        );
        if current_block.is_some() {
            format!("当前这家不能下单，{base}；挑一家换上就能提交")
        } else {
            format!("当前这家还能下单；{base}")
        }
    };

    ApiResponse::success(
        SupplierOptions {
            order_id: id.to_string(),
            order_no,
            product_code: code,
            current_supplier_id: current_id.map(|c| c.to_string()),
            current_supplier_name: current_name,
            current_block_reason: current_block,
            options,
            others_total,
            hint,
        },
        "换供应商候选已就绪",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-orders/{id}/swap-supplier",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/scm/purchase-orders/{id}/swap-supplier"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn swap_supplier(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<SwapSupplierRequest>,
) -> ApiResponse<SwapReceipt> {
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

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no, po.status, po.supplier_id, s.name AS supplier_name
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
            tracing::error!("换供应商查询订单失败: {}", e);
            return ApiResponse::server_error("查询采购订单失败");
        }
    };
    let order_no: String = row.try_get("po_no").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    if status != "draft" {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "只有草稿单能换供应商，当前状态为 {status}"
        )));
    }
    let current_id: Option<Uuid> = row.try_get("supplier_id").ok().flatten();
    let from_name: String = row
        .try_get::<Option<String>, _>("supplier_name")
        .ok()
        .flatten()
        .unwrap_or_else(|| "（未指定）".to_string());
    if current_id == Some(req.supplier_id) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "目标供应商和当前是同一家".to_string(),
        ));
    }

    let target = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, status FROM scm.suppliers
          WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(req.supplier_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let (to_name, to_status) = match target {
        Ok(Some(r)) => (
            r.try_get::<String, _>("name").unwrap_or_default(),
            r.try_get::<Option<String>, _>("status").ok().flatten(),
        ),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "目标供应商不存在".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("换供应商查目标失败: {}", e);
            return ApiResponse::server_error("查询目标供应商失败");
        }
    };
    if let Some(why) = block_reason(to_status.as_deref()) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "目标供应商也不能下单：{why}"
        )));
    }

    let note = swap_note(&from_name, &to_name, req.reason.as_deref());
    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET supplier_id = $1,
            remarks = CASE WHEN remarks IS NULL OR remarks = '' THEN $2
                           ELSE remarks || E'\n' || $2 END,
            updated_at = now()
        WHERE id = $3
        "#
    ))
    .bind(req.supplier_id)
    .bind(&note)
    .bind(id)
    .execute(&mut **txn)
    .await;
    if let Err(e) = updated {
        tracing::error!("换供应商写入失败: {}", e);
        return ApiResponse::server_error("换供应商失败");
    }
    // 金额不动：明细和单价还是原来那些，换的只是「谁来供」。

    ApiResponse::success(
        SwapReceipt {
            order_id: id.to_string(),
            order_no: order_no.clone(),
            from_supplier: from_name,
            to_supplier: to_name,
            hint: format!("{order_no} 已换供应商，可以重新体检再提交"),
        },
        "已换供应商",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_supplier_comes_first() {
        let quoted = option_order(true, Some(9));
        let unquoted = option_order(false, Some(2));
        assert!(quoted < unquoted, "报过价的即使交期长也应排前面");
    }

    #[test]
    fn shorter_lead_wins_among_quoted() {
        assert!(option_order(true, Some(3)) < option_order(true, Some(10)));
    }

    #[test]
    fn missing_lead_goes_last() {
        assert!(option_order(true, Some(30)) < option_order(true, None));
    }

    #[test]
    fn note_records_both_names_and_reason() {
        let n = swap_note("河北恒力", "优质原材料", Some("这家冻了"));
        assert!(n.contains("河北恒力"));
        assert!(n.contains("优质原材料"));
        assert!(n.contains("这家冻了"));
    }

    #[test]
    fn note_falls_back_to_default_reason() {
        let n = swap_note("A", "B", Some("   "));
        assert!(n.contains("原供应商不能下单"));
        assert!(!n.contains("（）"));
    }

    #[test]
    fn blocked_target_is_rejected_by_same_rule_as_order() {
        assert!(block_reason(Some("inactive")).is_some());
        assert!(block_reason(Some("active")).is_none());
    }
}
