//! 采购申请「能不能转单」体检与补价（T84）。
//!
//! MRP 建议转出来的采购申请，钱常常是 0：转单那一刻 `supplier_products` 里还没有这条
//! 物料的价，单价落空，明细金额 0、表头金额 0；再点「转采购订单」，订单照生成 ——
//! 明细在、金额 0，收货入库、对账、成本全按 0 走，等于白送。库里现存两单就是这种
//! 「有明细、无价、无供应商」的状态，卡在已审批但没人敢转。
//!
//! 这里做三件事：
//! 1. 体检：把 draft / pending / approved 的申请按「缺明细 / 缺供应商 / 零金额 /
//!    有行没价」四类问题列出来，每单给出可修复性判断；
//! 2. 补价：按 供应商报价 → 同物料任意报价 → 最近一次采购成交价 三级回退补单价，
//!    重算每行金额与表头金额，并记录价格来源（`price_source`）便于日后追账；
//! 3. 补供应商：申请没选供应商时，按同物料配额最高（再按优先级）回填一家，
//!    否则转单环节必然被拦。
//!
//! 只补「没有价」的行，已经有人工价的绝不覆盖 —— 人工价是采购员的决定。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-requisitions/integrity", get(integrity_scan))
        .route("/purchase-requisitions/{id}/backfill", post(backfill_one))
        .route(
            "/purchase-requisitions/backfill-batch",
            post(backfill_batch),
        )
}

// ===================== 纯判定 =====================

/// 金额取整到分。取整用远离零，与原 `(v * 100).round() / 100` 的 f64 口径一致
/// （`Decimal::round_dp()` 默认是银行家舍入，直接换会改判 1 分边界）。
#[must_use]
pub fn round2(v: Decimal) -> Decimal {
    v.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// 一行「有价」的判定：单价必须有值且大于 0。
#[must_use]
pub fn line_priced(unit_price: Option<Decimal>) -> bool {
    matches!(unit_price, Some(p) if p > Decimal::ZERO)
}

/// 按明细算出表头金额（无价行按 0 计）。
#[must_use]
pub fn compute_total(quantity: Decimal, unit_price: Option<Decimal>) -> Decimal {
    match unit_price {
        Some(p) if p > Decimal::ZERO => round2(quantity * p),
        _ => Decimal::ZERO,
    }
}

/// 体检结论：一单可以同时命中多个问题。
///
/// 顺序即修复顺序：先有明细，才谈得上补价；先有供应商，才谈得上按该供应商取价。
#[must_use]
pub fn issues_of(
    item_count: i64,
    priced_items: i64,
    has_supplier: bool,
    total_amount: Decimal,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    if item_count <= 0 {
        out.push("no_items");
    }
    if !has_supplier {
        out.push("no_supplier");
    }
    if item_count > 0 && priced_items < item_count {
        out.push("missing_price");
    }
    if item_count > 0 && round2(total_amount) <= Decimal::ZERO {
        out.push("zero_amount");
    }
    out
}

/// 三级回退取价：供应商报价 → 任意报价 → 最近成交价。第一个有效价胜出。
#[must_use]
pub fn pick_price(candidates: &[Option<Decimal>]) -> Option<Decimal> {
    candidates
        .iter()
        .flatten()
        .copied()
        .find(|p| *p > Decimal::ZERO)
}

fn advice_for(issues: &[&str]) -> String {
    if issues.contains(&"no_items") {
        return "先在明细里补行，补价救不了空单".to_string();
    }
    if issues.contains(&"no_supplier") && issues.contains(&"missing_price") {
        return "补价时按配额回填供应商，再按报价补单价".to_string();
    }
    if issues.contains(&"no_supplier") {
        return "不补供应商就转不了单，按配额自动回填".to_string();
    }
    if issues.contains(&"missing_price") {
        return "补价后表头金额自动重算".to_string();
    }
    if issues.contains(&"zero_amount") {
        return "多为明细没价，补价即可修复".to_string();
    }
    String::new()
}

// ===================== 扫描 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequisitionIntegrityItem {
    pub id: String,
    pub requisition_no: String,
    pub title: String,
    pub status: String,
    pub supplier_name: Option<String>,
    pub item_count: i64,
    pub priced_items: i64,
    pub total_amount: Decimal,
    pub issues: Vec<String>,
    pub advice: String,
    /// 补价 / 补供应商能修掉的（没有明细的修不了，要在明细里补）
    pub fixable: bool,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RequisitionIntegritySummary {
    pub open_requisitions: i64,
    pub problem_requisitions: i64,
    pub no_items: i64,
    pub no_supplier: i64,
    pub missing_price: i64,
    pub zero_amount: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequisitionIntegrityOverview {
    pub summary: RequisitionIntegritySummary,
    pub items: Vec<RequisitionIntegrityItem>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions/integrity",
    responses((status = 200, description = "OK")),
    tag = "SCM/purchase"
)]
pub async fn integrity_scan(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RequisitionIntegrityOverview> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-requisition:read") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let open_requisitions = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_requisitions \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
           AND status IN ('draft', 'pending', 'approved')"
    ))
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        0
    });

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id::text AS id,
               r.requisition_no,
               r.title,
               r.status,
               COALESCE(r.supplier_name,
                        (SELECT s.name FROM scm.suppliers s
                         WHERE s.id = r.supplier_id AND s.deleted_at IS NULL)) AS supplier_name,
               r.supplier_id IS NOT NULL AS has_supplier,
               COALESCE(r.total_amount, 0) AS total_amount,
               (SELECT COUNT(*) FROM scm.purchase_requisition_items i
                WHERE i.requisition_id = r.id AND i.deleted_at IS NULL) AS item_count,
               (SELECT COUNT(*) FROM scm.purchase_requisition_items i
                WHERE i.requisition_id = r.id AND i.deleted_at IS NULL
                  AND i.unit_price IS NOT NULL AND i.unit_price > 0) AS priced_items
        FROM scm.purchase_requisitions r
        WHERE r.tenant_id = $1::uuid AND r.deleted_at IS NULL
          AND r.status IN ('draft', 'pending', 'approved')
        ORDER BY r.created_at DESC
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取采购申请体检失败: {}", e);
            return ApiResponse::server_error("读取采购申请体检失败");
        }
    };

    let mut out = RequisitionIntegrityOverview {
        summary: RequisitionIntegritySummary {
            open_requisitions,
            ..Default::default()
        },
        items: Vec::new(),
    };
    for row in rows {
        let item_count: i64 = row.try_get("item_count").unwrap_or(0);
        let priced_items: i64 = row.try_get("priced_items").unwrap_or(0);
        let has_supplier: bool = row.try_get("has_supplier").unwrap_or(false);
        let total_amount: Decimal = row.try_get("total_amount").unwrap_or(Decimal::ZERO);
        let issues = issues_of(item_count, priced_items, has_supplier, total_amount);
        if issues.is_empty() {
            continue;
        }
        out.summary.problem_requisitions += 1;
        for issue in &issues {
            match *issue {
                "no_items" => out.summary.no_items += 1,
                "no_supplier" => out.summary.no_supplier += 1,
                "missing_price" => out.summary.missing_price += 1,
                "zero_amount" => out.summary.zero_amount += 1,
                _ => {}
            }
        }
        out.items.push(RequisitionIntegrityItem {
            id: row.try_get("id").unwrap_or_default(),
            requisition_no: row.try_get("requisition_no").unwrap_or_default(),
            title: row.try_get("title").unwrap_or_default(),
            status: row.try_get("status").unwrap_or_default(),
            supplier_name: row.try_get("supplier_name").ok().flatten(),
            item_count,
            priced_items,
            total_amount,
            advice: advice_for(&issues),
            fixable: item_count > 0,
            issues: issues.iter().map(|s| (*s).to_string()).collect(),
        });
    }

    ApiResponse::success(out, "采购申请体检完成")
}

// ===================== 补价 / 补供应商 =====================

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackfillLine {
    pub line_no: i32,
    pub item_name: String,
    pub quantity: Decimal,
    pub unit_price: Option<Decimal>,
    pub total_price: Option<Decimal>,
    /// supplier_product / any_quote / last_purchase / skipped
    pub source: String,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackfillResult {
    pub requisition_id: String,
    pub requisition_no: String,
    pub supplier_filled: bool,
    pub supplier_name: Option<String>,
    pub amount_before: Decimal,
    pub amount_after: Decimal,
    pub lines: Vec<BackfillLine>,
    pub changed: bool,
}

/// 给一单补供应商与单价。返回（供应商是否回填、是否改动、逐行结果、前后金额）。
#[allow(clippy::type_complexity)]
async fn backfill_inner(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
    requisition_id: Uuid,
) -> Result<
    (
        Option<(bool, Option<String>)>,
        Vec<BackfillLine>,
        Decimal,
        Decimal,
    ),
    String,
> {
    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id, r.requisition_no, r.supplier_id, r.supplier_name,
               COALESCE(r.total_amount, 0) AS total_amount,
               r.status
        FROM scm.purchase_requisitions r
        WHERE r.id = $1 AND r.tenant_id = $2::uuid AND r.deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(requisition_id)
    .bind(tenant)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| format!("读取采购申请失败: {e}"))?
    .ok_or_else(|| "采购申请不存在".to_string())?;

    let amount_before: Decimal = head.try_get("total_amount").unwrap_or(Decimal::ZERO);
    let mut supplier_id: Option<Uuid> = head.try_get("supplier_id").ok().flatten();
    let mut supplier_name: Option<String> = head.try_get("supplier_name").ok().flatten();
    let mut supplier_filled = false;

    let lines = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, line_no, product_code, item_name, quantity,
               unit_price, total_price
        FROM scm.purchase_requisition_items
        WHERE requisition_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY line_no
        "#
    ))
    .bind(requisition_id)
    .bind(tenant)
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| format!("读取采购申请明细失败: {e}"))?;

    // 没供应商：按同物料配额最高（再按优先级）回填一家，否则转单必被拦
    if supplier_id.is_none() {
        if let Some(first) = lines.first() {
            let code: Option<String> = first.try_get("product_code").ok().flatten();
            let name: String = first.try_get("item_name").unwrap_or_default();
            let candidate = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT sp.supplier_id, s.name
                FROM scm.supplier_products sp
                JOIN scm.suppliers s ON s.id = sp.supplier_id AND s.deleted_at IS NULL
                WHERE sp.tenant_id = $1::uuid AND sp.deleted_at IS NULL
                  AND sp.supplier_id IS NOT NULL
                  AND (($2::text IS NOT NULL AND sp.material_code = $2)
                       OR ($2::text IS NULL AND sp.name = $3))
                ORDER BY sp.quota_percentage DESC NULLS LAST, sp.priority ASC
                LIMIT 1
                "#
            ))
            .bind(tenant)
            .bind(code.as_deref())
            .bind(&name)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|e| format!("按物料查供应商失败: {e}"))?;
            if let Some(row) = candidate {
                supplier_id = row.try_get("supplier_id").ok();
                supplier_name = row.try_get("name").ok().flatten();
                supplier_filled = supplier_id.is_some();
            }
        }
        // 报价表里也没有：退回该物料最近一次实际成交的供应商
        if supplier_id.is_none() {
            if let Some(first) = lines.first() {
                let name: String = first.try_get("item_name").unwrap_or_default();
                let fallback = sqlx::query(only_own_schema_query!(
                    "scm",
                    r#"
                    SELECT o.supplier_id, s.name
                    FROM scm.purchase_order_items i
                    JOIN scm.purchase_orders o ON o.id = i.order_id
                    JOIN scm.suppliers s ON s.id = o.supplier_id AND s.deleted_at IS NULL
                    WHERE i.tenant_id = $1::uuid AND i.deleted_at IS NULL
                      AND o.deleted_at IS NULL AND o.supplier_id IS NOT NULL
                      AND i.item_name = $2
                    ORDER BY o.created_at DESC
                    LIMIT 1
                    "#
                ))
                .bind(tenant)
                .bind(&name)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|e| format!("按历史成交查供应商失败: {e}"))?;
                if let Some(row) = fallback {
                    supplier_id = row.try_get("supplier_id").ok();
                    supplier_name = row.try_get("name").ok().flatten();
                    supplier_filled = supplier_id.is_some();
                }
            }
        }
        if supplier_filled {
            sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_requisitions \
                 SET supplier_id = $2, supplier_name = $3, updated_at = $4 \
                 WHERE id = $1 AND tenant_id = $5::uuid"
            ))
            .bind(requisition_id)
            .bind(supplier_id)
            .bind(&supplier_name)
            .bind(Utc::now())
            .bind(tenant)
            .execute(&mut *conn)
            .await
            .map_err(|e| format!("回填采购申请供应商失败: {e}"))?;
        }
    }

    let mut out_lines = Vec::with_capacity(lines.len());
    for row in lines {
        let line_id: Uuid = row.try_get("id").map_err(|e| e.to_string())?;
        let line_no: i32 = row.try_get("line_no").unwrap_or(0);
        let code: Option<String> = row.try_get("product_code").ok().flatten();
        let item_name: String = row.try_get("item_name").unwrap_or_default();
        let quantity: Decimal = row.try_get("quantity").unwrap_or(Decimal::ZERO);
        let current_price: Option<Decimal> = row.try_get("unit_price").ok().flatten();

        if line_priced(current_price) {
            out_lines.push(BackfillLine {
                line_no,
                item_name,
                quantity,
                unit_price: current_price,
                total_price: row.try_get("total_price").ok().flatten(),
                source: "kept".to_string(),
            });
            continue;
        }

        // 一级：该供应商对这条物料的报价
        let mut price: Option<Decimal> = None;
        let mut source = "skipped";
        if let Some(sid) = supplier_id {
            price = match sqlx::query_scalar::<_, Decimal>(only_own_schema_query!(
                "scm",
                r#"
                -- unit_price 在库上是可空的：COALESCE 后解码点才是不可空 Decimal
                -- （否则 NULL 行落进 Decimal 会在运行期 500）。
                SELECT COALESCE(unit_price, 0) AS unit_price FROM scm.supplier_products
                WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND supplier_id = $2
                  AND COALESCE(unit_price, 0) > 0
                  AND (($3::text IS NOT NULL AND material_code = $3)
                       OR ($3::text IS NULL AND name = $4))
                ORDER BY priority ASC
                LIMIT 1
                "#
            ))
            .bind(tenant)
            .bind(sid)
            .bind(code.as_deref())
            .bind(&item_name)
            .fetch_optional(&mut *conn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(error = %e, item_name = %item_name, "读取报价失败，按无报价处理");
                    None
                }
            };
            if line_priced(price) {
                source = "supplier_product";
            }
        }
        // 二级：任意供应商对这条物料的报价（配额高的优先）
        if !line_priced(price) {
            price = match sqlx::query_scalar::<_, Decimal>(only_own_schema_query!(
                "scm",
                r#"
                -- unit_price 在库上是可空的：COALESCE 后解码点才是不可空 Decimal
                -- （否则 NULL 行落进 Decimal 会在运行期 500）。
                SELECT COALESCE(unit_price, 0) AS unit_price FROM scm.supplier_products
                WHERE tenant_id = $1::uuid AND deleted_at IS NULL
                  AND COALESCE(unit_price, 0) > 0
                  AND (($2::text IS NOT NULL AND material_code = $2)
                       OR ($2::text IS NULL AND name = $3))
                ORDER BY quota_percentage DESC NULLS LAST, priority ASC
                LIMIT 1
                "#
            ))
            .bind(tenant)
            .bind(code.as_deref())
            .bind(&item_name)
            .fetch_optional(&mut *conn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(error = %e, item_name = %item_name, "读取报价失败，按无报价处理");
                    None
                }
            };
            if line_priced(price) {
                source = "any_quote";
            }
        }
        // 三级：同名物料最近一次采购成交价（读失败不能当成「没有历史价」静默跳过）
        if !line_priced(price) {
            price = match sqlx::query_scalar::<_, Decimal>(only_own_schema_query!(
                "scm",
                r#"
                -- 同上：历史成交价的 unit_price 可空，SQL 侧收敛成 0 再解 Decimal。
                SELECT COALESCE(unit_price, 0) AS unit_price FROM scm.purchase_order_items
                WHERE tenant_id = $1::uuid AND deleted_at IS NULL
                  AND COALESCE(unit_price, 0) > 0 AND item_name = $2
                ORDER BY created_at DESC
                LIMIT 1
                "#
            ))
            .bind(tenant)
            .bind(&item_name)
            .fetch_optional(&mut *conn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(error = %e, item_name = %item_name, "读取同名物料最近成交价失败，按无历史价处理");
                    None
                }
            };
            if line_priced(price) {
                source = "last_purchase";
            }
        }

        if !line_priced(price) {
            out_lines.push(BackfillLine {
                line_no,
                item_name,
                quantity,
                unit_price: None,
                total_price: Some(Decimal::ZERO),
                source: source.to_string(),
            });
            continue;
        }

        let total_price = compute_total(quantity, price);
        sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.purchase_requisition_items
            SET unit_price = $2::numeric, total_price = $3::numeric,
                price_source = $4, updated_at = $5
            WHERE id = $1 AND tenant_id = $6::uuid
            "#
        ))
        .bind(line_id)
        .bind(price)
        .bind(total_price)
        .bind(source)
        .bind(Utc::now())
        .bind(tenant)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("回填明细单价失败: {e}"))?;

        out_lines.push(BackfillLine {
            line_no,
            item_name,
            quantity,
            unit_price: price,
            total_price: Some(total_price),
            source: source.to_string(),
        });
    }

    // 表头金额按明细重算
    let amount_after: Decimal = sqlx::query_scalar::<_, Decimal>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(COALESCE(total_price, 0)), 0)
        FROM scm.purchase_requisition_items
        WHERE requisition_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(requisition_id)
    .bind(tenant)
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| format!("重算采购申请金额失败: {e}"))?;
    let amount_after = round2(amount_after);

    sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_requisitions
        SET total_amount = $2::numeric, pricing_backfilled_at = $3, updated_at = $3
        WHERE id = $1 AND tenant_id = $4::uuid
        "#
    ))
    .bind(requisition_id)
    .bind(amount_after)
    .bind(Utc::now())
    .bind(tenant)
    .execute(&mut *conn)
    .await
    .map_err(|e| format!("回写采购申请金额失败: {e}"))?;

    Ok((
        Some((supplier_filled, supplier_name)),
        out_lines,
        amount_before,
        amount_after,
    ))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/backfill",
    params(("id" = String, Path, description = "id")),
    responses((status = 200, description = "OK")),
    tag = "SCM/purchase"
)]
pub async fn backfill_one(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<BackfillResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-requisition:write") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let requisition_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "采购申请 ID 格式不正确".to_string(),
            ))
        }
    };

    let result = match backfill_inner(&mut **txn, tenant, requisition_id).await {
        Ok(v) => v,
        Err(msg) if msg.contains("不存在") => {
            return ApiResponse::from(TopemsError::ResourceNotFound(msg))
        }
        Err(msg) => {
            tracing::error!("采购申请补价失败: {}", msg);
            return ApiResponse::from(TopemsError::Internal(msg));
        }
    };

    let requisition_no = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT requisition_no FROM scm.purchase_requisitions WHERE id = $1"
    ))
    .bind(requisition_id)
    .fetch_optional(&mut **txn)
    .await
    .ok()
    .flatten()
    .unwrap_or_default();

    let (supplier_info, lines, before, after) = result;
    let (supplier_filled, supplier_name) = supplier_info.unwrap_or((false, None));
    let changed = (before - after).abs() > Decimal::new(5, 3) || supplier_filled;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        BackfillResult {
            requisition_id: requisition_id.to_string(),
            requisition_no,
            supplier_filled,
            supplier_name,
            amount_before: before,
            amount_after: after,
            lines,
            changed,
        },
        "采购申请补价完成",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BackfillBatchRequest {
    /// 不传则处理当前所有有问题的申请（最多 50 单）
    pub ids: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackfillBatchResult {
    pub attempted: i64,
    pub changed: i64,
    pub amount_before: Decimal,
    pub amount_after: Decimal,
    pub results: Vec<BackfillResult>,
    pub failures: Vec<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    request_body = BackfillBatchRequest,
    path = "/purchase-requisitions/backfill-batch",
    responses((status = 200, description = "OK")),
    tag = "SCM/purchase"
)]
pub async fn backfill_batch(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<BackfillBatchRequest>,
) -> ApiResponse<BackfillBatchResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-requisition:write") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let ids: Vec<Uuid> = match &payload.ids {
        Some(list) if !list.is_empty() => {
            let mut out = Vec::with_capacity(list.len());
            for raw in list {
                match Uuid::parse_str(raw) {
                    Ok(v) => out.push(v),
                    Err(_) => {
                        return ApiResponse::from(TopemsError::ValidationFailed(format!(
                            "采购申请 ID 格式不正确：{raw}"
                        )))
                    }
                }
            }
            out
        }
        _ => {
            let rows = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT r.id
                FROM scm.purchase_requisitions r
                WHERE r.tenant_id = $1::uuid AND r.deleted_at IS NULL
                  AND r.status IN ('draft', 'pending', 'approved')
                  AND EXISTS (SELECT 1 FROM scm.purchase_requisition_items i
                              WHERE i.requisition_id = r.id AND i.deleted_at IS NULL)
                  AND (r.supplier_id IS NULL
                       OR COALESCE(r.total_amount, 0) <= 0
                       OR EXISTS (SELECT 1 FROM scm.purchase_requisition_items i
                                  WHERE i.requisition_id = r.id AND i.deleted_at IS NULL
                                    AND (i.unit_price IS NULL OR i.unit_price <= 0)))
                ORDER BY r.created_at DESC
                LIMIT 50
                "#
            ))
            .bind(tenant)
            .fetch_all(&mut **txn)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
                Default::default()
            });
            rows.iter()
                .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
                .collect()
        }
    };

    let mut out = BackfillBatchResult::default();
    for requisition_id in ids {
        out.attempted += 1;
        match backfill_inner(&mut **txn, tenant, requisition_id).await {
            Ok((supplier_info, lines, before, after)) => {
                let (supplier_filled, supplier_name) = supplier_info.unwrap_or((false, None));
                let changed = (before - after).abs() > Decimal::new(5, 3) || supplier_filled;
                if changed {
                    out.changed += 1;
                }
                out.amount_before += before;
                out.amount_after += after;
                out.results.push(BackfillResult {
                    requisition_id: requisition_id.to_string(),
                    requisition_no: String::new(),
                    supplier_filled,
                    supplier_name,
                    amount_before: before,
                    amount_after: after,
                    lines,
                    changed,
                });
            }
            Err(msg) => out.failures.push(format!("{requisition_id}: {msg}")),
        }
    }
    out.amount_before = round2(out.amount_before);
    out.amount_after = round2(out.amount_after);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(out, "采购申请批量补价完成")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(s: &str) -> Decimal {
        s.parse::<Decimal>().expect("数值字面量应可解析")
    }

    #[test]
    fn issues_flag_empty_requisition() {
        let issues = issues_of(0, 0, false, Decimal::ZERO);
        assert!(issues.contains(&"no_items"));
        assert!(issues.contains(&"no_supplier"));
        // 没有明细时不再重复报"没价 / 零金额"
        assert!(!issues.contains(&"missing_price"));
        assert!(!issues.contains(&"zero_amount"));
    }

    #[test]
    fn issues_flag_unpriced_lines() {
        let issues = issues_of(1, 0, true, Decimal::ZERO);
        assert_eq!(issues, vec!["missing_price", "zero_amount"]);
    }

    #[test]
    fn issues_empty_when_healthy() {
        assert!(issues_of(2, 2, true, dec("3587.5")).is_empty());
    }

    #[test]
    fn pick_price_skips_null_and_zero() {
        let none = pick_price(&[None, Some(Decimal::ZERO), None]);
        assert!(none.is_none());
        let picked = pick_price(&[
            None,
            Some(Decimal::ZERO),
            Some(dec("9.6")),
            Some(dec("12.8")),
        ]);
        assert_eq!(picked, Some(dec("9.6")));
    }

    #[test]
    fn compute_total_rounds_to_cents() {
        assert_eq!(compute_total(dec("287"), Some(dec("12.5"))), dec("3587.5"));
        assert_eq!(compute_total(dec("3"), Some(dec("3.333"))), dec("10"));
        assert_eq!(compute_total(dec("3"), None), Decimal::ZERO);
        assert_eq!(compute_total(dec("3"), Some(Decimal::ZERO)), Decimal::ZERO);
    }

    #[test]
    fn round2_rounds_half_away_from_zero() {
        // 1.005 在二进制浮点里是 1.00499…，旧实现因此给出 1.0；Decimal 走十进制，
        // 半分位远离零取整，得到 1.01 —— 这正是本次改造要修的那类误差。
        assert_eq!(round2(dec("1.005")), dec("1.01"));
        assert_eq!(round2(dec("2.68")), dec("2.68"));
        assert_eq!(round2(dec("-1.005")), dec("-1.01"));
    }
}
