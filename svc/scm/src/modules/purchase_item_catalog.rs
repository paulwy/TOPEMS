//! 物料采购台账（T117）。
//!
//! 「采购明细」页是按订单行铺开的：同一颗料买过几回，散在几十张单里，
//! 想知道「这料历史什么价、几家在供、还有多少在路上」，只能一页页翻。
//!
//! 这里按物料编码把订单行卷起来，给一行一个采购画像：
//! 买过几单、累计多少、均价与价区间、价差多大、几家在供、还有多少在途。
//! 价差大说明这家料每次谈得不一样，值得回头谈；只有一单的料先别急着下结论。
//!
//! 口径：
//! - 只统计挂了订单的行（`purchase_items` 的 order_id 是外键，已删订单不计）；
//! - 行金额优先取 `amount`，没有则取 `total_price`；
//! - 价区间与价差只看有单价的采购行，没收价的草稿行不参与；
//! - 在途 = 订单状态为 approved / confirmed / pending 的行数量合计。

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
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use super::switch_supplier::money_cn;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-items/catalog", get(catalog))
        .route(
            "/purchase-items/catalog/{code}/suppliers",
            get(material_suppliers),
        )
}

// ===================== 纯判定 =====================

/// 价差百分比：最高价相对最低价高出的部分，以最高价为基数。
/// 单次采购没有区间，返回 0。
#[must_use]
pub fn price_spread(min_price: f64, max_price: f64) -> f64 {
    if max_price <= 0.0 || max_price <= min_price {
        return 0.0;
    }
    (((max_price - min_price) / max_price) * 100.0 * 100.0).round() / 100.0
}

/// 价差分级：单次采购看不出价差，先不定性。
#[must_use]
pub fn price_state(order_count: i64, spread: f64) -> &'static str {
    if order_count < 2 {
        return "single";
    }
    if spread >= 20.0 {
        "wide"
    } else if spread >= 8.0 {
        "watch"
    } else {
        "stable"
    }
}

/// 一行一句人话：这颗料买得怎么样。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn catalog_hint(
    order_count: i64,
    total_qty: f64,
    total_amount: f64,
    min_price: f64,
    max_price: f64,
    spread: f64,
    supplier_count: i64,
    inflight_qty: f64,
) -> String {
    if order_count <= 0 {
        return "还没有采购记录".to_string();
    }
    let head = format!(
        "买过 {order_count} 单共 {}，{}",
        qty_cn(total_qty),
        money_cn(total_amount)
    );
    if order_count < 2 {
        let tail = if inflight_qty > 0.0 {
            format!("只有这一单，还有 {} 在路上", qty_cn(inflight_qty))
        } else {
            "只有这一单，价差还看不出来".to_string()
        };
        return format!("{head}：{tail}");
    }

    let price_part = if max_price > 0.0 && spread > 0.0 {
        format!(
            "价差 {spread:.0}%（¥{}~¥{}）",
            money_cn(min_price),
            money_cn(max_price)
        )
    } else {
        "单价一直没变".to_string()
    };
    let supplier_part = format!("{supplier_count} 家在供");
    let inflight_part = if inflight_qty > 0.0 {
        format!("，在途 {}", qty_cn(inflight_qty))
    } else {
        String::new()
    };
    let verdict = if spread >= 20.0 {
        "：同样一颗料差这么多，值得再谈一次"
    } else if supplier_count <= 1 {
        "：只有一家在供，议价空间有限，留意断供"
    } else {
        ""
    };
    format!("{head}，{price_part}；{supplier_part}{inflight_part}{verdict}")
}

/// 数量友好显示：整数量不带小数点，小数保留两位。
#[must_use]
pub fn qty_cn(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 0.005 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r:.2}")
    }
}

// ===================== 输入输出 =====================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogQuery {
    pub keyword: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSummary {
    pub materials: i64,
    pub orders: i64,
    pub total_amount: f64,
    /// 价差 ≥20% 的物料数
    pub wide_count: i64,
    /// 只有一家在供的物料数
    pub single_source_count: i64,
    /// 价差最大的一颗料
    pub widest_material: Option<String>,
    pub widest_spread: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRow {
    pub product_code: String,
    pub product_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub order_count: i64,
    pub total_qty: f64,
    pub total_amount: f64,
    pub avg_price: f64,
    pub min_price: f64,
    pub max_price: f64,
    pub last_price: f64,
    pub last_order_date: Option<String>,
    pub supplier_count: i64,
    pub inflight_qty: f64,
    pub price_spread: f64,
    pub price_state: String,
    pub hint: String,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogBoard {
    pub summary: CatalogSummary,
    pub items: Vec<CatalogRow>,
}

// ===================== handler =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-items/catalog",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/purchase-items/catalog"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn catalog(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<CatalogQuery>,
) -> ApiResponse<CatalogBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseItemRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let keyword = query.keyword.unwrap_or_default().trim().to_string();
    let like = format!("%{}%", keyword);

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT poi.product_code,
               COALESCE(MAX(poi.product_name), poi.product_code) AS product_name,
               MAX(poi.specification) AS specification,
               MAX(poi.unit) AS unit,
               COUNT(DISTINCT poi.order_id)::bigint AS order_count,
               COALESCE(SUM(poi.quantity), 0)::float8 AS total_qty,
               COALESCE(SUM(COALESCE(poi.amount, poi.total_price, 0)), 0)::float8 AS total_amount,
               COALESCE(AVG(poi.unit_price), 0)::float8 AS avg_price,
               COALESCE(MIN(poi.unit_price), 0)::float8 AS min_price,
               COALESCE(MAX(poi.unit_price), 0)::float8 AS max_price,
               COALESCE((array_agg(poi.unit_price ORDER BY poi.created_at DESC)
                         FILTER (WHERE poi.unit_price IS NOT NULL))[1], 0)::float8 AS last_price,
               to_char(MAX(poi.created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS last_order_date,
               COUNT(DISTINCT po.supplier_id)::bigint AS supplier_count,
               COALESCE(SUM(CASE WHEN po.status = ANY($2::text[]) THEN poi.quantity ELSE 0 END), 0)::float8
                   AS inflight_qty
        FROM scm.purchase_items poi
        JOIN scm.purchase_orders po ON po.id = poi.order_id AND po.deleted_at IS NULL
        WHERE poi.tenant_id = $1::uuid AND poi.deleted_at IS NULL
          AND poi.product_code IS NOT NULL AND poi.product_code <> ''
          AND ($3::text = '' OR poi.product_code ILIKE $4 OR COALESCE(poi.product_name, '') ILIKE $4)
        GROUP BY poi.product_code
        ORDER BY total_amount DESC, poi.product_code
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .bind(super::supplier_freeze::INFLIGHT_STATUSES.to_vec())
    .bind(&keyword)
    .bind(&like)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取物料采购台账失败: {}", e);
            return ApiResponse::server_error("读取物料采购台账失败");
        }
    };

    let mut board = CatalogBoard::default();
    for row in rows {
        let product_code: String = row.try_get("product_code").unwrap_or_default();
        let product_name: String = row
            .try_get("product_name")
            .unwrap_or_else(|_| product_code.clone());
        let specification: Option<String> = row.try_get("specification").ok().flatten();
        let unit: Option<String> = row.try_get("unit").ok().flatten();
        let order_count: i64 = row.try_get("order_count").unwrap_or(0);
        let total_qty: f64 = row.try_get("total_qty").unwrap_or(0.0);
        let total_amount: f64 = row.try_get("total_amount").unwrap_or(0.0);
        let avg_price: f64 = row.try_get("avg_price").unwrap_or(0.0);
        let min_price: f64 = row.try_get("min_price").unwrap_or(0.0);
        let max_price: f64 = row.try_get("max_price").unwrap_or(0.0);
        let last_price: f64 = row.try_get("last_price").unwrap_or(0.0);
        let last_order_date: Option<String> = row.try_get("last_order_date").ok().flatten();
        let supplier_count: i64 = row.try_get("supplier_count").unwrap_or(0);
        let inflight_qty: f64 = row.try_get("inflight_qty").unwrap_or(0.0);

        let spread = price_spread(min_price, max_price);
        let pstate = price_state(order_count, spread).to_string();

        board.summary.materials += 1;
        board.summary.orders += order_count;
        board.summary.total_amount += total_amount;
        if spread >= 20.0 {
            board.summary.wide_count += 1;
            if spread > board.summary.widest_spread {
                board.summary.widest_spread = spread;
                board.summary.widest_material = Some(product_name.clone());
            }
        }
        if supplier_count <= 1 {
            board.summary.single_source_count += 1;
        }

        board.items.push(CatalogRow {
            product_code,
            product_name,
            specification,
            unit,
            order_count,
            total_qty,
            total_amount,
            avg_price,
            min_price,
            max_price,
            last_price,
            last_order_date,
            supplier_count,
            inflight_qty,
            price_spread: spread,
            price_state: pstate,
            hint: catalog_hint(
                order_count,
                total_qty,
                total_amount,
                min_price,
                max_price,
                spread,
                supplier_count,
                inflight_qty,
            ),
        });
    }

    board.summary.total_amount = (board.summary.total_amount * 100.0).round() / 100.0;
    ApiResponse::success(board, "ok")
}

// ===================== 物料 × 供应商对照（T118）=====================

/// 供应商在这颗料上的供货分：价格为主，供过几单为辅，不可用直接压到地板。
///
/// - 价格分：以本料最低均价为基准，每贵 1% 扣 0.8 分，最多扣到 0；
/// - 经验分：供过越多单越稳，5 单封顶给 20 分；
/// - 可用分：仍在准入/观察期给 20 分，冻结或拉黑给 0（钱再便宜也不能选）。
#[must_use]
pub fn supplier_score(avg_price: f64, base_price: f64, orders: i64, selectable: bool) -> f64 {
    // 不可下单的供应商价格再低也不该排前面：只留一点供货经验分，封顶 10
    if !selectable {
        return ((orders.clamp(0, 5) as f64 * 4.0) * 0.5).round();
    }
    let price_score = if base_price <= 0.0 || avg_price <= 0.0 {
        30.0
    } else {
        let ratio = avg_price / base_price;
        (60.0 - (ratio - 1.0) * 100.0 * 0.8).clamp(0.0, 60.0)
    };
    let exp_score = orders.clamp(0, 5) as f64 * 4.0;
    ((price_score + exp_score + 20.0) * 10.0).round() / 10.0
}

/// 供应商状态是否还能下单：冻结/拉黑/停用都不行。
#[must_use]
pub fn selectable(status: Option<&str>) -> bool {
    match status
        .unwrap_or("active")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "active" | "caution" | "pending" | "approved" => true,
        _ => false,
    }
}

/// 一句话说明为什么挑它 / 为什么不挑。
#[must_use]
pub fn pick_reason(
    is_best: bool,
    selectable: bool,
    avg_price: f64,
    base_price: f64,
    orders: i64,
) -> String {
    if !selectable {
        return "当前不可下单（冻结或拉黑），价格再低也不能选".to_string();
    }
    if is_best {
        return if avg_price <= base_price + 0.001 {
            format!(
                "本料报价最低（均价 ¥{}），供过 {orders} 单",
                money_cn(avg_price)
            )
        } else {
            format!(
                "综合得分最高：均价 ¥{}，供过 {orders} 单",
                money_cn(avg_price)
            )
        };
    }
    if base_price > 0.0 && avg_price > base_price {
        let pct = ((avg_price / base_price - 1.0) * 100.0 * 10.0).round() / 10.0;
        return format!(
            "比最低均价贵 {pct}%，可作备选（均价 ¥{}）",
            money_cn(avg_price)
        );
    }
    format!("备选：均价 ¥{}，供过 {orders} 单", money_cn(avg_price))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialSupplierRow {
    pub supplier_id: String,
    pub supplier_name: String,
    pub supplier_status: Option<String>,
    pub selectable: bool,
    pub orders: i64,
    pub qty: f64,
    pub avg_price: f64,
    pub min_price: f64,
    pub last_price: f64,
    pub last_date: Option<String>,
    pub lead_time_days: Option<i64>,
    pub score: f64,
    pub best: bool,
    pub reason: String,
    /// 只挂了料、还没下过单（crumbs: 新准入供应商）
    #[serde(default)]
    pub seeded: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialSupplierBoard {
    pub product_code: String,
    pub product_name: String,
    pub suppliers: i64,
    pub selectable_suppliers: i64,
    pub base_price: f64,
    pub items: Vec<MaterialSupplierRow>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-items/catalog/{code}/suppliers",
    tag = "Auto-Backfill",
    params(
        ("code" = String, Path, description = "code"),
    ),
    responses((status = 200, description = "get /api/scm/purchase-items/catalog/{code}/suppliers"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn material_suppliers(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(code): axum::extract::Path<String>,
) -> ApiResponse<MaterialSupplierBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseItemRead).await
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
        SELECT po.supplier_id::text AS supplier_id,
               COALESCE(s.name, po.supplier_id::text) AS supplier_name,
               s.status AS supplier_status,
               COUNT(DISTINCT po.id)::bigint AS orders,
               COALESCE(SUM(poi.quantity), 0)::float8 AS qty,
               COALESCE(AVG(poi.unit_price), 0)::float8 AS avg_price,
               COALESCE(MIN(poi.unit_price), 0)::float8 AS min_price,
               COALESCE((array_agg(poi.unit_price ORDER BY poi.created_at DESC)
                         FILTER (WHERE poi.unit_price IS NOT NULL))[1], 0)::float8 AS last_price,
               to_char(MAX(poi.created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS last_date,
               (SELECT MAX(sp.lead_time_days) FROM scm.supplier_products sp
                WHERE sp.supplier_id = po.supplier_id
                  AND sp.material_code = poi.product_code
                  AND sp.deleted_at IS NULL)::bigint AS lead_time_days,
               COALESCE(MAX(poi.product_name), poi.product_code) AS product_name
        FROM scm.purchase_items poi
        JOIN scm.purchase_orders po ON po.id = poi.order_id AND po.deleted_at IS NULL
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id
        WHERE poi.tenant_id = $1::uuid AND poi.deleted_at IS NULL
          AND poi.product_code = $2
        GROUP BY po.supplier_id, s.name, s.status, poi.product_code
        ORDER BY avg_price
        "#
    ))
    .bind(tenant)
    .bind(&code)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取物料供应商对照失败: {}", e);
            return ApiResponse::server_error("读取物料供应商对照失败");
        }
    };

    let mut board = MaterialSupplierBoard {
        product_code: code.clone(),
        ..Default::default()
    };
    for row in rows {
        let supplier_id: String = row.try_get("supplier_id").unwrap_or_default();
        let supplier_name: String = row.try_get("supplier_name").unwrap_or_default();
        let supplier_status: Option<String> = row.try_get("supplier_status").ok().flatten();
        let orders: i64 = row.try_get("orders").unwrap_or(0);
        let qty: f64 = row.try_get("qty").unwrap_or(0.0);
        let avg_price: f64 = row.try_get("avg_price").unwrap_or(0.0);
        let min_price: f64 = row.try_get("min_price").unwrap_or(0.0);
        let last_price: f64 = row.try_get("last_price").unwrap_or(0.0);
        let last_date: Option<String> = row.try_get("last_date").ok().flatten();
        let lead_time_days: Option<i64> = row.try_get("lead_time_days").ok().flatten();
        if board.product_name.is_empty() {
            board.product_name = row
                .try_get::<String, _>("product_name")
                .unwrap_or_else(|_| code.clone());
        }
        let can = selectable(supplier_status.as_deref());
        board.suppliers += 1;
        if can {
            board.selectable_suppliers += 1;
        }

        board.items.push(MaterialSupplierRow {
            supplier_id,
            supplier_name,
            supplier_status,
            selectable: can,
            orders,
            qty,
            avg_price,
            min_price,
            last_price,
            last_date,
            lead_time_days,
            score: 0.0,
            best: false,
            reason: String::new(),
            seeded: false,
        });
    }

    // 只挂料、还没下过单的供应商：`purchase_items` 里没有它，上面按历史成交聚合
    // 永远看不到它 —— 新准入的供应商挂完料也进不了「可下单」，等于白挂。
    // 这里把 supplier_products 里挂了这颗料、但一笔没下过的补进来，报价取挂牌价。
    let seeded = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.supplier_id::text AS supplier_id,
               COALESCE(s.name, sp.supplier_id::text) AS supplier_name,
               s.status AS supplier_status,
               COALESCE(sp.unit_price, 0)::float8 AS avg_price,
               COALESCE(sp.lead_time_days, 7)::bigint AS lead_time_days
        FROM scm.supplier_products sp
        LEFT JOIN scm.suppliers s ON s.id = sp.supplier_id AND s.deleted_at IS NULL
        WHERE sp.tenant_id = $1::uuid AND sp.deleted_at IS NULL
          AND sp.material_code = $2
          AND NOT EXISTS (
              SELECT 1 FROM scm.purchase_items poi
              JOIN scm.purchase_orders po ON po.id = poi.order_id AND po.deleted_at IS NULL
              WHERE poi.tenant_id = $1::uuid AND poi.deleted_at IS NULL
                AND poi.product_code = $2 AND po.supplier_id = sp.supplier_id
          )
        ORDER BY avg_price
        "#
    ))
    .bind(tenant)
    .bind(&code)
    .fetch_all(&mut **txn)
    .await
    .unwrap_or_default();
    for row in seeded {
        let supplier_id: String = row.try_get("supplier_id").unwrap_or_default();
        if board.items.iter().any(|i| i.supplier_id == supplier_id) {
            continue;
        }
        let supplier_name: String = row.try_get("supplier_name").unwrap_or_default();
        let supplier_status: Option<String> = row.try_get("supplier_status").ok().flatten();
        let price: f64 = row.try_get("avg_price").unwrap_or(0.0);
        let lead: Option<i64> = row.try_get("lead_time_days").ok().flatten();
        let can = selectable(supplier_status.as_deref());
        board.suppliers += 1;
        if can {
            board.selectable_suppliers += 1;
        }
        board.items.push(MaterialSupplierRow {
            supplier_id,
            supplier_name,
            supplier_status,
            selectable: can,
            orders: 0,
            qty: 0.0,
            avg_price: price,
            min_price: price,
            last_price: price,
            last_date: None,
            lead_time_days: lead,
            score: 0.0,
            best: false,
            reason: String::new(),
            seeded: true,
        });
    }

    // 基准价：可用供应商里的最低均价，没有可用供应商时才退回全场最低
    let base_price = board
        .items
        .iter()
        .filter(|i| i.selectable && i.avg_price > 0.0)
        .map(|i| i.avg_price)
        .fold(f64::INFINITY, f64::min);
    let base_price = if base_price.is_finite() {
        base_price
    } else {
        board
            .items
            .iter()
            .map(|i| i.avg_price)
            .filter(|v| *v > 0.0)
            .fold(f64::INFINITY, f64::min)
    };
    let base_price = if base_price.is_finite() {
        base_price
    } else {
        0.0
    };
    board.base_price = base_price;

    let mut best_idx: Option<usize> = None;
    let mut best_score = -1.0;
    for (idx, item) in board.items.iter_mut().enumerate() {
        item.score = supplier_score(item.avg_price, base_price, item.orders, item.selectable);
        if item.selectable && item.avg_price > 0.0 && item.score > best_score {
            best_score = item.score;
            best_idx = Some(idx);
        }
    }
    for (idx, item) in board.items.iter_mut().enumerate() {
        item.best = Some(idx) == best_idx;
        item.reason = if item.seeded && item.selectable {
            format!(
                "新挂上这颗料，还没下过单，挂牌价 ¥{}",
                money_cn(item.avg_price)
            )
        } else {
            pick_reason(
                item.best,
                item.selectable,
                item.avg_price,
                base_price,
                item.orders,
            )
        };
    }
    board.items.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    ApiResponse::success(board, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_counts_from_the_top_price() {
        assert_eq!(price_spread(80.0, 100.0), 20.0);
        assert_eq!(price_spread(55.0, 85.0), 35.29);
        assert_eq!(price_spread(10.0, 10.0), 0.0);
        assert_eq!(price_spread(0.0, 0.0), 0.0);
    }

    #[test]
    fn single_order_has_no_verdict() {
        assert_eq!(price_state(1, 50.0), "single");
        assert_eq!(price_state(0, 0.0), "single");
        assert_eq!(price_state(2, 19.99), "watch");
        assert_eq!(price_state(2, 20.0), "wide");
        assert_eq!(price_state(2, 7.9), "stable");
    }

    #[test]
    fn qty_trims_trailing_zeros() {
        assert_eq!(qty_cn(120.0), "120");
        assert_eq!(qty_cn(1.5), "1.50");
        assert_eq!(qty_cn(0.0), "0");
    }

    #[test]
    fn wide_spread_asks_for_a_new_talk() {
        let h = catalog_hint(6, 120.0, 8_400.0, 55.0, 85.0, 35.29, 3, 40.0);
        assert!(h.contains("买过 6 单共 120"), "{h}");
        assert!(h.contains("价差 35%"), "{h}");
        assert!(h.contains("3 家在供"), "{h}");
        assert!(h.contains("值得再谈一次"), "{h}");
    }

    #[test]
    fn single_source_is_a_risk_even_with_no_spread() {
        let h = catalog_hint(4, 10.0, 100.0, 10.0, 10.0, 0.0, 1, 0.0);
        assert!(h.contains("单价一直没变"), "{h}");
        assert!(h.contains("只有一家在供"), "{h}");
    }

    #[test]
    fn cheapest_selectable_wins() {
        let s_cheap = supplier_score(9.5, 9.5, 4, true);
        let s_pricey = supplier_score(14.0, 9.5, 2, true);
        assert!(s_cheap > s_pricey, "{s_cheap} vs {s_pricey}");
        assert_eq!(s_cheap, 96.0);
    }

    #[test]
    fn frozen_is_pushed_to_the_floor() {
        let frozen = supplier_score(9.5, 9.5, 5, false);
        let active_pricey = supplier_score(13.0, 9.5, 3, true);
        assert!(active_pricey > frozen, "{active_pricey} vs {frozen}");
    }

    #[test]
    fn selectable_reads_status() {
        assert!(selectable(Some("active")));
        assert!(selectable(Some("caution")));
        assert!(selectable(None));
        assert!(!selectable(Some("inactive")));
        assert!(!selectable(Some("blacklist")));
    }

    #[test]
    fn reason_explains_the_pick() {
        assert!(pick_reason(true, true, 9.5, 9.5, 4).contains("本料报价最低"));
        assert!(pick_reason(false, false, 9.5, 9.5, 4).contains("不能选"));
        assert!(pick_reason(false, true, 14.0, 9.5, 2).contains("贵 47.4%"));
    }

    #[test]
    fn first_order_says_so() {
        let h = catalog_hint(1, 5.0, 50.0, 10.0, 10.0, 0.0, 1, 5.0);
        assert!(h.contains("只有这一单"), "{h}");
        assert!(h.contains("还有 5 在路上"), "{h}");
        let h2 = catalog_hint(0, 0.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0);
        assert_eq!(h2, "还没有采购记录");
    }
}
