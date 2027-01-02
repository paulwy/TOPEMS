//! MRP 建议直接转采购草稿单（T126）
//!
//! T125 巡检时把 MRP 整条链跑了一遍：录入预测 → 新建计划 → 运算，建议确实生成出来了
//! （pending），但建议页只有列表、没有去处 —— 后端有个 to-requisition 要求先 confirm，
//! 前端又没有 confirm 的入口，建议就烂在列表里。
//!
//! 这里补上真正的去处：把待转单的建议按物料聚成「一料一单」，直接生成草稿采购订单，
//! 接进 T120–T124 那条草稿体检 / 一键修 / 提交审批的链子。
//! 一条建议对不齐（没供应商、供应商冻结、同料挂了不同供应商）就先拦下来并说清为什么，
//! 不硬凑一张单出去。

use std::collections::BTreeMap;

use axum::{
    extract::{Extension, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{FixedOffset, NaiveDate, Utc};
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

use super::material_order::{block_reason, expected_date, quote_total};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 运算刚出来的建议是 pending，人工确认过的是 confirmed，两种都还能转单。
const OPEN_STATUSES: [&str; 2] = ["pending", "confirmed"];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/mrp-suggestions/order-board", get(order_board))
        .route("/mrp-suggestions/to-orders", post(to_orders))
}

/// 这颗料为什么不能直接转单。能转就 None。
#[must_use]
pub fn board_reason(
    supplier_id: Option<Uuid>,
    supplier_status: Option<&str>,
    mixed_supplier: bool,
) -> Option<String> {
    if supplier_id.is_none() {
        return Some("建议上没有挂供应商，先在建议里指定一家".to_string());
    }
    if mixed_supplier {
        return Some("同一颗料的建议挂了不同供应商，先合并成一家".to_string());
    }
    block_reason(supplier_status)
}

/// 到货日：建议给的日子还在未来就用它，已经过了就按交期从今天重新算。
#[must_use]
pub fn pick_delivery(
    today: NaiveDate,
    earliest: Option<NaiveDate>,
    lead_days: Option<i64>,
) -> NaiveDate {
    match earliest {
        Some(d) if d >= today => d,
        _ => expected_date(today, lead_days),
    }
}

/// 一料一单的备注，写清这单是几条建议凑出来的。
#[must_use]
pub fn merge_note(count: i64, quantity: f64) -> String {
    format!("[MRP 转单] 由 {count} 条建议合并，合计 {quantity:.2}")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardItem {
    pub material_code: String,
    pub material_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub total_quantity: f64,
    pub suggestion_count: i64,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    pub earliest_delivery: Option<String>,
    pub ready: bool,
    pub reason: Option<String>,
    pub suggestion_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSummary {
    pub materials: i64,
    pub ready: i64,
    pub blocked: i64,
    pub suggestions: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderBoard {
    pub summary: BoardSummary,
    pub items: Vec<BoardItem>,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/mrp-suggestions/order-board",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn order_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OrderBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id, s.material_code, s.material_name, s.specification, s.unit,
               s.suggested_quantity::float8 AS qty, s.supplier_id, s.supplier_name,
               s.lead_time_days, s.suggested_delivery_date,
               COALESCE(lower(sup.status), '') AS supplier_status
        FROM scm.mrp_suggestions s
        LEFT JOIN scm.suppliers sup ON sup.id = s.supplier_id AND sup.deleted_at IS NULL
        WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
          AND lower(s.status) = ANY($2)
        ORDER BY s.material_code, s.suggested_delivery_date NULLS LAST
        "#
    ))
    .bind(tenant)
    .bind(&OPEN_STATUSES[..])
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("MRP 转单板查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("MRP 建议查询失败", e));
        }
    };

    let mut groups: BTreeMap<String, Vec<sqlx::postgres::PgRow>> = BTreeMap::new();
    for r in rows {
        let code: String = r.try_get("material_code").unwrap_or_default();
        groups.entry(code).or_default().push(r);
    }

    let mut items: Vec<BoardItem> = Vec::new();
    let mut suggestion_total: i64 = 0;
    for (code, rows) in groups {
        let first = &rows[0];
        let mut qty = 0.0_f64;
        let mut supplier_ids: Vec<Uuid> = Vec::new();
        let mut earliest: Option<NaiveDate> = None;
        let mut ids: Vec<String> = Vec::new();
        for r in &rows {
            qty += r.try_get::<f64, _>("qty").unwrap_or(0.0);
            if let Ok(Some(sid)) = r.try_get::<Option<Uuid>, _>("supplier_id") {
                supplier_ids.push(sid);
            }
            if let Ok(Some(d)) = r.try_get::<Option<NaiveDate>, _>("suggested_delivery_date") {
                earliest = Some(match earliest {
                    Some(cur) => cur.min(d),
                    None => d,
                });
            }
            if let Ok(id) = r.try_get::<Uuid, _>("id") {
                ids.push(id.to_string());
            }
        }
        supplier_ids.sort();
        supplier_ids.dedup();
        let mixed = supplier_ids.len() > 1;
        let supplier_id = supplier_ids.first().copied();
        let supplier_name: Option<String> = first.try_get("supplier_name").ok().flatten();
        let supplier_status: Option<String> = first
            .try_get::<String, _>("supplier_status")
            .ok()
            .filter(|v| !v.is_empty());
        let reason = board_reason(supplier_id, supplier_status.as_deref(), mixed);
        suggestion_total += crate::shared::cast::count_i64(rows.len());
        items.push(BoardItem {
            material_code: code,
            material_name: first.try_get("material_name").unwrap_or_default(),
            specification: first.try_get("specification").ok().flatten(),
            unit: first.try_get("unit").ok().flatten(),
            total_quantity: (qty * 100.0).round() / 100.0,
            suggestion_count: crate::shared::cast::count_i64(rows.len()),
            supplier_id: supplier_id.map(|v| v.to_string()),
            supplier_name: supplier_name.filter(|v| !v.trim().is_empty()),
            supplier_status,
            earliest_delivery: earliest.map(|d| d.to_string()),
            ready: reason.is_none(),
            reason,
            suggestion_ids: ids,
        });
    }

    let ready = crate::shared::cast::count_i64(items.iter().filter(|i| i.ready).count());
    let summary = BoardSummary {
        materials: crate::shared::cast::count_i64(items.len()),
        ready,
        blocked: crate::shared::cast::count_i64(items.len()) - ready,
        suggestions: suggestion_total,
    };
    let hint = if items.is_empty() {
        "没有待转单的建议，先去计划里跑一次运算".to_string()
    } else if summary.blocked == 0 {
        format!("{} 颗料都能转单，一料一张草稿单", summary.materials)
    } else {
        format!(
            "{} 颗料里 {} 颗能转单、{} 颗先得处理（原因在行上）",
            summary.materials, summary.ready, summary.blocked
        )
    };

    ApiResponse::success(
        OrderBoard {
            summary,
            items,
            hint,
        },
        "MRP 转单池加载完成",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToOrdersRequest {
    /// 只转这几颗料；不传就转全部可转的
    pub material_codes: Option<Vec<String>>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedOrder {
    pub order_id: String,
    pub order_no: String,
    pub material_code: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub amount: f64,
    pub expected_date: String,
    pub suggestion_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedMaterial {
    pub material_code: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToOrdersReceipt {
    pub created: Vec<CreatedOrder>,
    pub skipped: Vec<SkippedMaterial>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = ToOrdersRequest,
    path = "/mrp-suggestions/to-orders",
    tag = "scm",
    responses((status = 500, description = "Internal server error"), (status = 200, description = "OK"))
)]
async fn to_orders(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ToOrdersRequest>,
) -> ApiResponse<ToOrdersReceipt> {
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

    let cst = FixedOffset::east_opt(8 * 3600).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    let now = Utc::now().with_timezone(&cst);
    let today = now.date_naive();
    let limit = req.limit.unwrap_or(20).clamp(1, 50);
    let wanted = req.material_codes.unwrap_or_default();

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id, s.material_code, s.material_name, s.specification, s.unit,
               s.suggested_quantity::float8 AS qty, s.supplier_id, s.supplier_name,
               s.lead_time_days, s.suggested_delivery_date,
               COALESCE(lower(sup.status), '') AS supplier_status
        FROM scm.mrp_suggestions s
        LEFT JOIN scm.suppliers sup ON sup.id = s.supplier_id AND sup.deleted_at IS NULL
        WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
          AND lower(s.status) = ANY($2)
        ORDER BY s.material_code, s.suggested_delivery_date NULLS LAST
        "#
    ))
    .bind(tenant)
    .bind(&OPEN_STATUSES[..])
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("MRP 转单查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("MRP 建议查询失败", e));
        }
    };

    struct Group {
        code: String,
        name: String,
        spec: Option<String>,
        unit: Option<String>,
        qty: f64,
        supplier_id: Option<Uuid>,
        supplier_status: Option<String>,
        lead: Option<i64>,
        earliest: Option<NaiveDate>,
        ids: Vec<Uuid>,
        mixed: bool,
    }
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for r in rows {
        let code: String = r.try_get("material_code").unwrap_or_default();
        if !wanted.is_empty() && !wanted.contains(&code) {
            continue;
        }
        let sid: Option<Uuid> = r.try_get("supplier_id").ok().flatten();
        let g = groups.entry(code.clone()).or_insert_with(|| Group {
            code,
            name: r.try_get("material_name").unwrap_or_default(),
            spec: r.try_get("specification").ok().flatten(),
            unit: r.try_get("unit").ok().flatten(),
            qty: 0.0,
            supplier_id: sid,
            supplier_status: r
                .try_get::<String, _>("supplier_status")
                .ok()
                .filter(|v| !v.is_empty()),
            lead: None,
            earliest: None,
            ids: Vec::new(),
            mixed: false,
        });
        g.qty += r.try_get::<f64, _>("qty").unwrap_or(0.0);
        if let Some(other) = sid {
            if let Some(cur) = g.supplier_id {
                if cur != other {
                    g.mixed = true;
                }
            } else {
                g.supplier_id = Some(other);
            }
        }
        if let Ok(Some(d)) = r.try_get::<Option<NaiveDate>, _>("suggested_delivery_date") {
            g.earliest = Some(match g.earliest {
                Some(cur) => cur.min(d),
                None => d,
            });
        }
        if let Ok(Some(l)) = r.try_get::<Option<i32>, _>("lead_time_days") {
            g.lead = Some(g.lead.map_or(i64::from(l), |cur| cur.max(i64::from(l))));
        }
        if let Ok(id) = r.try_get::<Uuid, _>("id") {
            g.ids.push(id);
        }
    }

    let mut created: Vec<CreatedOrder> = Vec::new();
    let mut skipped: Vec<SkippedMaterial> = Vec::new();
    for (_, g) in groups
        .into_iter()
        .take(usize::try_from(crate::shared::cast::clamp_i32(limit)).unwrap_or(0))
    {
        if let Some(reason) = board_reason(g.supplier_id, g.supplier_status.as_deref(), g.mixed) {
            skipped.push(SkippedMaterial {
                material_code: g.code,
                reason,
            });
            continue;
        }
        let Some(supplier_id) = g.supplier_id else {
            skipped.push(SkippedMaterial {
                material_code: g.code,
                reason: "建议上没有挂供应商".to_string(),
            });
            continue;
        };
        // 单价取这家供这颗料的约定价，没有就 0（草稿里还能补）
        let price = sqlx::query_scalar::<_, Option<Decimal>>(only_own_schema_query!(
            "scm",
            r#"
            SELECT unit_price FROM scm.supplier_products
            WHERE supplier_id = $1 AND material_code = $2 AND deleted_at IS NULL
            ORDER BY updated_at DESC NULLS LAST
            LIMIT 1
            "#
        ))
        .bind(supplier_id)
        .bind(&g.code)
        .fetch_optional(&mut **txn)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
            None
        })
        .flatten()
        .and_then(|d| d.to_f64())
        .filter(|v| *v > 0.0)
        .unwrap_or(0.0);

        let qty = (g.qty * 100.0).round() / 100.0;
        let amount = quote_total(qty, price);
        let delivery = pick_delivery(today, g.earliest, g.lead);

        // 单号：PO-MRP-{秒级时间戳}，撞了加序号
        let stamp = now.format("%Y%m%d%H%M%S").to_string();
        let mut order_no = String::new();
        for attempt in 0..5u32 {
            let candidate = if attempt == 0 {
                format!("PO-MRP-{stamp}")
            } else {
                format!("PO-MRP-{stamp}-{attempt}")
            };
            let exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "scm",
                "SELECT COUNT(*)::bigint FROM scm.purchase_orders WHERE po_no = $1 AND tenant_id = $2::uuid"
            ))
            .bind(&candidate)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await;
            match exists {
                Ok(0) => {
                    order_no = candidate;
                    break;
                }
                Ok(_) => continue,
                Err(e) => {
                    tracing::error!("MRP 转单校验单号失败: {}", e);
                    return ApiResponse::server_error("生成采购单号失败");
                }
            }
        }
        if order_no.is_empty() {
            skipped.push(SkippedMaterial {
                material_code: g.code,
                reason: "同一秒内单号冲突过多，稍后重试".to_string(),
            });
            continue;
        }

        let order_id = Uuid::new_v4();
        let item_id = Uuid::new_v4();
        let remarks = merge_note(crate::shared::cast::count_i64(g.ids.len()), qty);
        let insert_head = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.purchase_orders
                (id, po_no, supplier_id, order_date, expected_date, total_amount, status,
                 remarks, created_at, updated_at, tenant_id)
            VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, $8, $8, $9)
            "#
        ))
        .bind(order_id)
        .bind(&order_no)
        .bind(supplier_id)
        .bind(today)
        .bind(delivery)
        .bind(Decimal::try_from(amount).unwrap_or_default())
        .bind(&remarks)
        .bind(now)
        .bind(tenant)
        .execute(&mut **txn)
        .await;
        if let Err(e) = insert_head {
            tracing::error!("MRP 转单建单失败: {}", e);
            skipped.push(SkippedMaterial {
                material_code: g.code,
                reason: "建单写库失败".to_string(),
            });
            continue;
        }

        let insert_item = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.purchase_items
                (id, order_id, item_no, item_name, product_code, product_name,
                 specification, unit, quantity, unit_price, amount, total_price,
                 received_quantity, status, tenant_id, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $3, $4, $5, $6, $7, $8, $9::double precision, $9::numeric, 0, 'pending', $10::uuid, now(), now())
            "#
        ))
        .bind(item_id)
        .bind(order_id)
        .bind(&g.code)
        .bind(&g.name)
        .bind(&g.spec)
        .bind(g.unit.as_deref().unwrap_or("件"))
        .bind(Decimal::try_from(qty).unwrap_or_default())
        .bind(Decimal::try_from(price).unwrap_or_default())
        .bind(Decimal::try_from(amount).unwrap_or_default())
        .bind(tenant)
        .execute(&mut **txn)
        .await;
        if let Err(e) = insert_item {
            tracing::error!("MRP 转单写明细失败: {}", e);
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                "DELETE FROM scm.purchase_orders WHERE id = $1"
            ))
            .bind(order_id)
            .execute(&mut **txn)
            .await
            {
                tracing::warn!("写明细失败后回删采购单也失败（需人工清理）: {}", e);
            }
            skipped.push(SkippedMaterial {
                material_code: g.code,
                reason: "写明细失败，已回滚这张单".to_string(),
            });
            continue;
        }

        // 建议收口成 completed，备注里记下落到哪张单
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.mrp_suggestions
               SET status = 'completed',
                   remarks = COALESCE(remarks, '') || $2,
                   updated_at = now()
             WHERE id = ANY($1) AND tenant_id = $3::uuid
            "#
        ))
        .bind(&g.ids)
        .bind(format!("[转采购单 {order_no}]"))
        .bind(tenant)
        .execute(&mut **txn)
        .await
        {
            tracing::error!("MRP 建议状态回写失败: {}", e);
            return ApiResponse::from(TopemsError::internal("MRP 建议状态回写失败", e));
        }

        created.push(CreatedOrder {
            order_id: order_id.to_string(),
            order_no,
            material_code: g.code,
            quantity: qty,
            unit_price: price,
            amount,
            expected_date: delivery.to_string(),
            suggestion_count: crate::shared::cast::count_i64(g.ids.len()),
        });
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("MRP 转单提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("转单提交失败", e));
        }
    }

    let hint = if created.is_empty() {
        if skipped.is_empty() {
            "没有可转单的料".to_string()
        } else {
            format!("{} 颗料都没转成，原因见下", skipped.len())
        }
    } else {
        format!(
            "转出 {} 张草稿采购单{}",
            created.len(),
            if skipped.is_empty() {
                String::new()
            } else {
                format!("，{} 颗料被拦下", skipped.len())
            }
        )
    };

    ApiResponse::success(
        ToOrdersReceipt {
            created,
            skipped,
            hint,
        },
        "MRP 转单完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn missing_supplier_blocks() {
        let r = board_reason(None, Some("active"), false);
        assert!(r.unwrap().contains("没有挂供应商"));
    }

    #[test]
    fn frozen_supplier_blocks() {
        let reason = board_reason(Some(Uuid::nil()), Some("inactive"), false).unwrap_or_default();
        assert!(reason.contains("停") || reason.contains("冻"), "{reason}");
    }

    #[test]
    fn mixed_supplier_blocks() {
        let r = board_reason(Some(Uuid::nil()), Some("active"), true);
        assert!(r.unwrap().contains("不同供应商"));
    }

    #[test]
    fn active_supplier_passes() {
        assert!(board_reason(Some(Uuid::nil()), Some("active"), false).is_none());
    }

    #[test]
    fn future_delivery_is_kept() {
        assert_eq!(
            pick_delivery(d("2026-12-02"), Some(d("2026-12-20")), Some(3)),
            d("2026-12-20")
        );
    }

    #[test]
    fn past_delivery_is_recomputed() {
        assert_eq!(
            pick_delivery(d("2026-12-02"), Some(d("2026-12-01")), Some(5)),
            d("2026-12-07")
        );
        assert_eq!(pick_delivery(d("2026-12-02"), None, None), d("2026-12-09"));
    }

    #[test]
    fn note_mentions_count_and_qty() {
        let n = merge_note(2, 287.0);
        assert!(n.contains('2') && n.contains("287.00"));
    }
}
