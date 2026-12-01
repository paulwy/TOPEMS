//! 配额分单（T82）。
//!
//! `scm.supplier_products.quota_percentage` 早就存着"这家供应商占这个物料多少份额"，
//! 但一直只是数字：采购员下采购订单仍然是手工一张一张建，按 22.3 / 39.6 / 38.1
//! 的比例把需求数量拆开是纯人肉算账，算错就是配额失控。
//!
//! 这里把配额变成一次可执行的动作：
//! - `candidates` 列出"有配额、能分单"的物料（至少一家 active 供应商配额 > 0）
//! - `preview` 按配额比例把需求数量拆到各家，算参考单价与金额，标出低于起订量的行
//! - `commit` 在同一事务里为每家公司建一张草稿采购订单（带明细），共享 `allocation_group`，
//!   将来按组回查这一批拆分、核对"应下多少/实下多少"
//!
//! 拆分规则：`qty_i = round3(total * pct_i / sum_pct)`，尾差补给配额最大的那家，
//! 保证各行数量之和严格等于需求数量。配额合计不是 100% 时按现有比例归一，并在响应里说明，
//! 不猜测、不补零，避免静默改掉业务口径。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{Datelike, Timelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 数量保留 3 位小数，与 `numeric(15,3)` 对齐，避免拆完比原数多出尾差。
const QTY_SCALE: f64 = 1000.0;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/quota-allocation/candidates", get(list_candidates))
        .route("/quota-allocation/preview", get(preview))
        .route("/quota-allocation/commit", post(commit))
}

fn round3(v: f64) -> f64 {
    (v * QTY_SCALE).round() / QTY_SCALE
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// 按权重拆分总量：四舍五入到 3 位，尾差补给权重最大的一行，保证合计严格相等。
#[must_use]
pub fn split_quantities(total: f64, weights: &[f64]) -> Vec<f64> {
    if weights.is_empty() || total <= 0.0 {
        return Vec::new();
    }
    let sum: f64 = weights.iter().filter(|w| **w > 0.0).sum();
    if sum <= 0.0 {
        return Vec::new();
    }
    let mut out: Vec<f64> = weights
        .iter()
        .map(|w| {
            if *w <= 0.0 {
                0.0
            } else {
                round3(total * *w / sum)
            }
        })
        .collect();
    let allocated: f64 = out.iter().sum();
    let diff = round3(round3(total) - round3(allocated));
    if diff.abs() > f64::EPSILON {
        let mut idx = 0usize;
        let mut best = f64::MIN;
        for (i, w) in weights.iter().enumerate() {
            if *w > best {
                best = *w;
                idx = i;
            }
        }
        out[idx] = round3(out[idx] + diff);
    }
    out
}

/// 起订量下限：低于 MOQ 的下单量供应商不会接，抬到 MOQ 只影响这一行。
#[must_use]
pub fn apply_min_order(qty: f64, min_order_qty: Option<f64>) -> (f64, bool) {
    match min_order_qty {
        Some(moq) if moq > 0.0 && qty < moq => (round3(moq), true),
        _ => (qty, false),
    }
}

/// 配额合计偏离 100% 时的口径说明；正常返回 None，不打扰用户。
#[must_use]
pub fn quota_note(total_pct: f64) -> Option<String> {
    if (total_pct - 100.0).abs() <= 0.01 {
        None
    } else {
        Some(format!(
            "供应商配额合计 {total_pct:.2}%，已按现有比例归一拆分，请复核配额维护"
        ))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateRow {
    pub material_code: String,
    pub material_name: String,
    pub supplier_count: i64,
    pub total_quota: f64,
}

/// 可分单物料：至少一家 active 供应商配额 > 0。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/quota-allocation/candidates",
    responses(
        (status = 200, description = "可分单物料（有 active 供应商配额）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn list_candidates(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<CandidateRow>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 quota_allocation 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.material_code,
               MAX(sp.name) AS material_name,
               COUNT(*)::bigint AS supplier_count,
               COALESCE(SUM(sp.quota_percentage), 0)::float8 AS total_quota
        FROM scm.supplier_products sp
        WHERE sp.deleted_at IS NULL
          AND sp.supplier_id IS NOT NULL
          AND sp.material_code IS NOT NULL
          AND sp.material_code <> ''
          AND sp.status = 'active'
          AND COALESCE(sp.quota_percentage, 0) > 0
        GROUP BY sp.material_code
        ORDER BY sp.material_code
        "#
    ))
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取配额分单物料失败: {}", e);
            return ApiResponse::server_error("读取配额分单物料失败");
        }
    };
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let code: String = r.try_get("material_code").unwrap_or_default();
        // 名称优先用物料主数据（供应商侧填的往往是自己的供应名），取不到才回退
        let master_name = match load_material(&mut *scope, &code, tenant).await {
            Some(m) if !m.material_name.trim().is_empty() => Some(m.material_name),
            _ => None,
        };
        out.push(CandidateRow {
            material_code: code,
            material_name: master_name
                .unwrap_or_else(|| r.try_get("material_name").unwrap_or_default()),
            supplier_count: r.try_get("supplier_count").unwrap_or(0),
            total_quota: round2(r.try_get("total_quota").unwrap_or(0.0)),
        });
    }
    ApiResponse::success(out, "ok")
}

#[derive(Debug, Deserialize)]
pub struct PreviewQuery {
    pub material_code: String,
    pub quantity: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationLine {
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub quota_percentage: f64,
    pub quantity: f64,
    pub quantity_with_min_order: f64,
    pub raised_to_min_order: bool,
    pub unit_price: Option<f64>,
    pub min_order_qty: Option<f64>,
    pub lead_time_days: Option<i32>,
    pub amount: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationPreview {
    pub material_code: String,
    pub material_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub total_quota: f64,
    pub lines: Vec<AllocationLine>,
    pub adjusted_total: f64,
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MaterialInfo {
    pub material_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
}

/// 物料主数据（`scm.materials`）：编码是分单的入口，名称/单位/规格要按主数据落库，
/// 否则采购明细里会出现"供应商自己的供应名"，下游对不上账。
async fn load_material(
    conn: &mut sqlx::PgConnection,
    material_code: &str,
    tenant_bind: Uuid,
) -> Option<MaterialInfo> {
    let local = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT material_name, specification, unit
        FROM scm.materials
        WHERE material_code = $1 AND tenant_id = $2::uuid
        "#
    ))
    .bind(material_code)
    .bind(tenant_bind)
    .fetch_optional(&mut *conn)
    .await
    .ok()
    .flatten();

    let row = match local {
        Some(row) => Some(row),
        None => {
            // 物料主数据归 master-data 服务管，SCM 侧可能还没有镜像行；能读到就用，
            // 读不到（无权限/schema 未建）不报错，回退到供应商物料上的供应名称。
            sqlx::query(only_own_schema_query!(
                "master_data",
                r#"
                SELECT material_name, specification, unit
                FROM master_data.materials
                WHERE material_code = $1
                "#
            ))
            .bind(material_code)
            .fetch_optional(&mut *conn)
            .await
            .unwrap_or_else(|e| {
                tracing::debug!("读取物料主数据失败，回退供应名称: {}", e);
                None
            })
        }
    }?;

    Some(MaterialInfo {
        material_name: row.try_get("material_name").unwrap_or_default(),
        specification: row.try_get("specification").ok().flatten(),
        unit: row.try_get("unit").ok().flatten(),
    })
}

struct ProductRow {
    supplier_id: Uuid,
    supplier_name: String,
    quota: f64,
    unit_price: Option<f64>,
    min_order_qty: Option<f64>,
    lead_time_days: Option<i32>,
    product_name: String,
}

async fn load_products(
    conn: &mut sqlx::PgConnection,
    material_code: &str,
    tenant_bind: Uuid,
) -> Result<Vec<ProductRow>, TopemsError> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.supplier_id,
               COALESCE(NULLIF(s.name, ''), '未知供应商') AS supplier_name,
               COALESCE(sp.quota_percentage, 0)::float8 AS quota,
               sp.unit_price::float8 AS unit_price,
               sp.min_order_qty::float8 AS min_order_qty,
               sp.lead_time_days,
               sp.name AS product_name
        FROM scm.supplier_products sp
        LEFT JOIN scm.suppliers s ON s.id = sp.supplier_id AND s.deleted_at IS NULL
        WHERE sp.deleted_at IS NULL
          AND sp.supplier_id IS NOT NULL
          AND sp.material_code = $1
          AND sp.status = 'active'
          AND COALESCE(sp.quota_percentage, 0) > 0
          AND sp.tenant_id = $2::uuid
        ORDER BY sp.quota_percentage DESC, sp.priority, sp.created_at
        "#
    ))
    .bind(material_code)
    .bind(tenant_bind)
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| TopemsError::internal("读取供应商配额失败", e))?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            Some(ProductRow {
                supplier_id: r.try_get("supplier_id").ok()?,
                supplier_name: r.try_get("supplier_name").unwrap_or_default(),
                quota: r.try_get("quota").unwrap_or(0.0),
                unit_price: r.try_get("unit_price").ok().flatten(),
                min_order_qty: r.try_get("min_order_qty").ok().flatten(),
                lead_time_days: r.try_get("lead_time_days").ok().flatten(),
                product_name: r.try_get("product_name").unwrap_or_default(),
            })
        })
        .collect())
}

fn build_preview(
    material_code: &str,
    quantity: f64,
    products: Vec<ProductRow>,
    material: Option<&MaterialInfo>,
) -> Result<AllocationPreview, TopemsError> {
    if quantity <= 0.0 {
        return Err(TopemsError::ValidationFailed(
            "需求数量必须大于 0".to_string(),
        ));
    }
    if products.is_empty() {
        return Err(TopemsError::ValidationFailed(format!(
            "物料 {material_code} 没有可用配额（需至少一家启用供应商且配额大于 0）"
        )));
    }
    let weights: Vec<f64> = products.iter().map(|p| p.quota).collect();
    let total_quota = weights.iter().sum();
    let parts = split_quantities(quantity, &weights);
    let material_name = material
        .map(|m| m.material_name.clone())
        .filter(|n| !n.trim().is_empty())
        .or_else(|| products.first().map(|p| p.product_name.clone()))
        .unwrap_or_default();
    let mut lines = Vec::with_capacity(products.len());
    let mut adjusted_total = 0.0;
    for (i, p) in products.iter().enumerate() {
        let qty = *parts.get(i).unwrap_or(&0.0);
        let (with_min, raised) = apply_min_order(qty, p.min_order_qty);
        adjusted_total += with_min;
        lines.push(AllocationLine {
            supplier_id: p.supplier_id,
            supplier_name: p.supplier_name.clone(),
            quota_percentage: round2(p.quota),
            quantity: qty,
            quantity_with_min_order: with_min,
            raised_to_min_order: raised,
            unit_price: p.unit_price,
            min_order_qty: p.min_order_qty,
            lead_time_days: p.lead_time_days,
            amount: p.unit_price.map(|u| round2(with_min * u)),
        });
    }
    Ok(AllocationPreview {
        material_code: material_code.to_string(),
        material_name,
        specification: material.and_then(|m| m.specification.clone()),
        unit: material.and_then(|m| m.unit.clone()),
        quantity: round3(quantity),
        total_quota: round2(total_quota),
        lines,
        adjusted_total: round3(adjusted_total),
        note: quota_note(total_quota),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/quota-allocation/preview",
    responses(
        (status = 200, description = "按配额拆分预览", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn preview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<PreviewQuery>,
) -> ApiResponse<AllocationPreview> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 quota_allocation 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let code = query.material_code.trim();
    if code.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed("请提供物料编码".to_string()));
    }
    let material = load_material(&mut *scope, code, tenant).await;
    let products = match load_products(&mut *scope, code, tenant).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    match build_preview(code, query.quantity, products, material.as_ref()) {
        Ok(p) => ApiResponse::success(p, "ok"),
        Err(e) => ApiResponse::from(e),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRequest {
    pub material_code: String,
    pub quantity: f64,
    /// 是否把低于起订量的行抬到 MOQ，默认 true（尊重供应商起订量）。
    pub respect_min_order: Option<bool>,
    pub expected_date: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedOrder {
    pub id: Uuid,
    pub order_number: String,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub quota_percentage: f64,
    pub quantity: f64,
    pub amount: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitResult {
    pub allocation_group: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub requested_quantity: f64,
    pub allocated_quantity: f64,
    pub orders: Vec<CreatedOrder>,
    pub note: Option<String>,
}

fn allocation_no(prefix: &str, at: &chrono::DateTime<Utc>, seq: usize) -> String {
    format!(
        "{prefix}-{:04}{:02}{:02}{:02}{:02}{:02}-{:02}",
        at.year(),
        at.month(),
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        seq
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/quota-allocation/commit",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "按配额拆分并生成采购订单", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn commit(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CommitRequest>,
) -> ApiResponse<CommitResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 quota_allocation 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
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
    let code = req.material_code.trim().to_string();
    if code.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请选择要分单的物料".to_string(),
        ));
    }
    let respect_min = req.respect_min_order.unwrap_or(true);

    let material = load_material(&mut *scope, &code, tenant).await;
    let products = match load_products(&mut *scope, &code, tenant).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let plan = match build_preview(&code, req.quantity, products, material.as_ref()) {
        Ok(p) => p,
        Err(e) => return ApiResponse::from(e),
    };
    if !respect_min && plan.lines.iter().any(|l| l.raised_to_min_order) {
        let names: Vec<String> = plan
            .lines
            .iter()
            .filter(|l| l.raised_to_min_order)
            .map(|l| format!("{}（起订 {}）", l.supplier_name, l.quantity_with_min_order))
            .collect();
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "以下供应商分到的量低于起订量，请勾选“按起订量补齐”或调整需求数量：{}",
            names.join("、")
        )));
    }

    let expected_date = match req.expected_date.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match chrono::NaiveDateTime::parse_from_str(
            &format!("{} 00:00:00", raw.trim()),
            "%Y-%m-%d %H:%M:%S",
        ) {
            Ok(v) => Some(v.and_utc()),
            Err(_) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "期望到货日期格式应为 YYYY-MM-DD".to_string(),
                ))
            }
        },
        _ => None,
    };

    let group = Uuid::new_v4();
    let now = Utc::now();
    let base_remark = req.remarks.clone().filter(|v| !v.trim().is_empty());
    let mut orders: Vec<CreatedOrder> = Vec::with_capacity(plan.lines.len());

    for (i, line) in plan.lines.iter().enumerate() {
        let qty = if respect_min {
            line.quantity_with_min_order
        } else {
            line.quantity
        };
        if qty <= 0.0 {
            continue;
        }
        let amount = line.unit_price.map(|u| round2(qty * u));
        let order_id = Uuid::new_v4();
        let po_no = allocation_no("PO-QA", &now, i + 1);
        let remark = format!(
            "[配额分单 {:>5.2}%] {} {} · 需求 {} · 批次 {}",
            line.quota_percentage,
            code,
            plan.material_name,
            plan.quantity,
            &group.to_string()[..8]
        );
        let remarks = match &base_remark {
            Some(extra) => format!("{remark} | {extra}"),
            None => remark,
        };

        let inserted = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.purchase_orders
                (id, po_no, supplier_id, order_date, expected_date, total_amount, currency, status,
                 remarks, created_at, updated_at, tenant_id, allocation_group, allocation_material_code)
            VALUES ($1, $2, $3, $4, $5, $6, 'CNY', 'draft', $7, $4, $4, $8::uuid, $9, $10)
            "#
        ))
        .bind(order_id)
        .bind(&po_no)
        .bind(line.supplier_id)
        .bind(now)
        .bind(expected_date)
        .bind(amount)
        .bind(&remarks)
        .bind(tenant)
        .bind(group)
        .bind(&code)
        .execute(&mut *scope)
        .await;

        if let Err(e) = inserted {
            tracing::error!(
                "配额分单创建采购订单失败: material={}, supplier={}, err={}",
                code,
                line.supplier_id,
                e
            );
            return ApiResponse::from(TopemsError::internal("配额分单创建采购订单失败", e));
        }

        let item = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.purchase_order_items
                (id, tenant_id, order_id, line_no, item_name, specification, unit,
                 quantity, unit_price, total_price, lead_time_days, remarks, created_at, updated_at)
            VALUES ($1, $2::uuid, $3, 1, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12)
            "#
        ))
        .bind(Uuid::new_v4())
        .bind(tenant)
        .bind(order_id)
        .bind(&plan.material_name)
        .bind(&plan.specification)
        .bind(&plan.unit)
        .bind(qty)
        .bind(line.unit_price)
        .bind(amount)
        .bind(line.lead_time_days)
        .bind(format!("[配额分单] 物料编码 {code}"))
        .bind(now)
        .execute(&mut *scope)
        .await;

        if let Err(e) = item {
            tracing::error!("配额分单创建采购明细失败: order={}, err={}", po_no, e);
            return ApiResponse::from(TopemsError::internal("配额分单创建采购明细失败", e));
        }

        orders.push(CreatedOrder {
            id: order_id,
            order_number: po_no,
            supplier_id: line.supplier_id,
            supplier_name: line.supplier_name.clone(),
            quota_percentage: line.quota_percentage,
            quantity: qty,
            amount,
        });
    }

    if orders.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "拆分结果为空，未生成采购订单".to_string(),
        ));
    }

    // T83：批次与每行计划量落库，供「配额分单批次」核对（计划 vs 实下）。
    let batch_insert = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.quota_allocation_batches
            (id, tenant_id, material_code, material_name, requested_quantity,
             total_quota, note, status, created_at, updated_at)
        VALUES ($1, $2::uuid, $3, $4, $5, $6, $7, 'draft', $8, $8)
        "#
    ))
    .bind(group)
    .bind(tenant)
    .bind(&code)
    .bind(&plan.material_name)
    .bind(plan.quantity)
    .bind(plan.total_quota)
    .bind(plan.note.clone())
    .bind(now)
    .execute(&mut *scope)
    .await;
    if let Err(e) = batch_insert {
        tracing::error!("配额分单批次落库失败: material={}, err={}", code, e);
        return ApiResponse::from(TopemsError::internal("配额分单批次落库失败", e));
    }

    for order in &orders {
        let line_insert = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.quota_allocation_lines
                (tenant_id, batch_id, supplier_id, supplier_name, quota_percentage,
                 planned_quantity, order_id, order_number, created_at)
            VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8, $9)
            "#
        ))
        .bind(tenant)
        .bind(group)
        .bind(order.supplier_id)
        .bind(&order.supplier_name)
        .bind(order.quota_percentage)
        .bind(order.quantity)
        .bind(order.id)
        .bind(&order.order_number)
        .bind(now)
        .execute(&mut *scope)
        .await;
        if let Err(e) = line_insert {
            tracing::error!(
                "配额分单明细落库失败: batch={}, order={}, err={}",
                group,
                order.order_number,
                e
            );
            return ApiResponse::from(TopemsError::internal("配额分单明细落库失败", e));
        }
    }

    drop(scope);
    let txn_owned = guard.take();
    if let Some(t) = txn_owned {
        if let Err(e) = t.commit().await {
            tracing::error!("配额分单事务提交失败: {}", e);
            return ApiResponse::server_error("配额分单事务提交失败");
        }
    }

    let allocated: f64 = orders.iter().map(|o| o.quantity).sum();
    let mut note = plan.note.clone();
    if !respect_min && plan.adjusted_total > 0.0 {
        note = Some(match note {
            Some(n) => format!("{n}；未按起订量补齐"),
            None => "未按起订量补齐".to_string(),
        });
    }
    ApiResponse::success(
        CommitResult {
            allocation_group: group,
            material_code: code,
            material_name: plan.material_name.clone(),
            requested_quantity: plan.quantity,
            allocated_quantity: round3(allocated),
            orders,
            note,
        },
        "已按配额生成采购订单",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_matches_quota_and_keeps_total() {
        let parts = split_quantities(1000.0, &[22.3, 39.64, 38.06]);
        assert_eq!(parts.len(), 3);
        assert!((parts[0] - 223.0).abs() < 0.001);
        assert!((parts[1] - 396.4).abs() < 0.001);
        assert!((parts[2] - 380.6).abs() < 0.001);
        assert!((parts.iter().sum::<f64>() - 1000.0).abs() < 0.001);
    }

    #[test]
    fn split_absorbs_rounding_diff_into_largest_quota() {
        let parts = split_quantities(10.0, &[33.33, 33.33, 33.34]);
        let sum: f64 = parts.iter().sum();
        assert!((sum - 10.0).abs() < 0.001, "拆分合计应等于需求: {parts:?}");
        assert!(parts[2] >= parts[0] && parts[2] >= parts[1]);
    }

    #[test]
    fn split_rejects_degenerate_input() {
        assert!(split_quantities(0.0, &[50.0, 50.0]).is_empty());
        assert!(split_quantities(100.0, &[]).is_empty());
        assert!(split_quantities(100.0, &[0.0, 0.0]).is_empty());
    }

    #[test]
    fn min_order_raises_only_below_threshold() {
        let (qty, raised) = apply_min_order(3.0, Some(10.0));
        assert!(raised);
        assert!((qty - 10.0).abs() < 0.001);
        let (qty2, raised2) = apply_min_order(30.0, Some(10.0));
        assert!(!raised2);
        assert!((qty2 - 30.0).abs() < 0.001);
        let (qty3, raised3) = apply_min_order(1.0, None);
        assert!(!raised3);
        assert!((qty3 - 1.0).abs() < 0.001);
    }

    #[test]
    fn quota_note_only_when_not_100() {
        assert!(quota_note(100.0).is_none());
        let note = quota_note(84.3).expect("应给出归一说明");
        assert!(note.contains("84.30"));
    }

    #[test]
    fn allocation_no_is_unique_per_sequence() {
        let at = chrono::DateTime::parse_from_rfc3339("2026-12-01T10:20:30Z")
            .unwrap()
            .with_timezone(&Utc);
        let a = allocation_no("PO-QA", &at, 1);
        let b = allocation_no("PO-QA", &at, 2);
        assert_ne!(a, b);
        assert!(a.starts_with("PO-QA-20261201102030-"));
    }
}
