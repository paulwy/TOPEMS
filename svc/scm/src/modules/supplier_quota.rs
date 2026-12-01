#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::as_conversions
)]
//! 供应商物料配额（T63）。
//!
//! 配额模板页（`/scm/setting/quota-template`）此前只有三个参数：默认分配方式、
//! 最低配额比例、自动平衡开关；但 `scm.supplier_products` 上没有配额字段，
//! 这三个参数改了没有任何业务能消费，页面等于摆设。
//!
//! 本模块把配额落到供应商物料关系上：
//! - `GET  /api/scm/supplier-quota/materials`               按物料聚合的配额现状
//! - `PUT  /api/scm/supplier-quota/materials/{code}`        保存某物料的配额分配
//! - `POST /api/scm/supplier-quota/materials/{code}/auto-balance` 按单价/优先级自动平衡
//!
//! 口径：
//! - 同一物料同一供应商可能有多条报价记录，聚合时按「优先级最小 + 创建时间最早」
//!   去重，避免配额被重复计算；
//! - 配额以百分比表示，同一物料合计 100（允许 0.01 的浮点误差）；
//! - 只剩一家供应商的物料视为天然独占，不校验最低配额比例；
//! - 自动平衡只按 `quota.autoBalanceQuota` 开启时可用，权重=单价越低越重、
//!   优先级数值越小越重，结果按两位小数归一化，余量补给权重最大的一项。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post, put},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::settings_policy::{load_quota_policy, QuotaPolicy};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/supplier-quota/materials", get(list_materials))
        .route("/supplier-quota/materials/{code}", put(save_allocations))
        .route(
            "/supplier-quota/materials/{code}/auto-balance",
            post(auto_balance),
        )
}

// ---------------------------------------------------------------------------
// 纯计算：配额校验与自动平衡（可单测）
// ---------------------------------------------------------------------------

/// 百分比保留两位小数。
fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r.abs() < 1e-9 {
        0.0
    } else {
        r
    }
}

/// 把一组配额规范到「合计 100」。
///
/// 返回 `(新配额, 是否发生补齐)`：
/// - 合计已在 100±0.01 内：原样返回，`false`；
/// - 允许自动平衡：按比例归一化到 100，`true`；
/// - 不允许自动平衡：`Err`，由调用方转成 400。
pub fn normalize_allocations(
    items: &[(Uuid, f64)],
    auto_balance: bool,
) -> Result<(Vec<(Uuid, f64)>, bool), String> {
    if items.is_empty() {
        return Err("没有需要保存的供应商".to_string());
    }
    for (_, pct) in items {
        if !pct.is_finite() || *pct < 0.0 || *pct > 100.0 {
            return Err("配额比例需在 0–100 之间".to_string());
        }
    }
    let total: f64 = items.iter().map(|(_, p)| p).sum();
    if total <= 0.0 {
        return Err("同一物料的配额合计必须大于 0".to_string());
    }
    if (total - 100.0).abs() <= 0.01 {
        return Ok((items.to_vec(), false));
    }
    if !auto_balance {
        return Err(format!("配额合计必须为 100%，当前为 {:.2}%", total));
    }
    // 归一化到 100，两位小数；误差由最后一项吸收，保证合计严格 100。
    let mut scaled: Vec<(Uuid, f64)> = items
        .iter()
        .map(|(id, p)| (*id, round2(p / total * 100.0)))
        .collect();
    let sum: f64 = scaled.iter().map(|(_, p)| p).sum();
    let diff = round2(100.0 - sum);
    if let Some(last) = scaled.last_mut() {
        last.1 = round2(last.1 + diff);
    }
    Ok((scaled, true))
}

/// 非零配额是否都达到最低比例。
///
/// 只有一家供应商时不校验（独占物料 100% 一定低于不了下限）；配额为 0 的供应商
/// 表示本物料不向其采购，不参与判断。
#[must_use]
pub fn meets_min_quota(items: &[(Uuid, f64)], min_percentage: f64) -> bool {
    let positive: Vec<f64> = items.iter().map(|(_, p)| *p).filter(|p| *p > 0.0).collect();
    if positive.len() <= 1 {
        return true;
    }
    positive.iter().all(|p| *p + 1e-6 >= min_percentage)
}

/// 自动平衡权重：单价越低、优先级越靠前，分到的配额越多。
///
/// 权重 = (1 / max(单价, 0.01)) * (1 + 1/优先级)，再按比例换算成百分比。
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 优先级/条数→权重，量级极小
pub fn balance_by_price_and_priority(rows: &[(Uuid, Option<f64>, i32)]) -> Vec<(Uuid, f64)> {
    let mut weights: Vec<(Uuid, f64)> = rows
        .iter()
        .map(|(id, price, priority)| {
            let p = price.unwrap_or(0.0).max(0.01);
            let prio = (*priority).max(1) as f64;
            (*id, (1.0 / p) * (1.0 + 1.0 / prio))
        })
        .collect();
    let total: f64 = weights.iter().map(|(_, w)| *w).sum();
    if total <= 0.0 {
        // 全部异常时退化为等分，保证页面仍可用
        let n = rows.len().max(1) as f64;
        return rows.iter().map(|(id, _, _)| (*id, 100.0 / n)).collect();
    }
    for (_, w) in weights.iter_mut() {
        *w = round2(*w / total * 100.0);
    }
    let sum: f64 = weights.iter().map(|(_, w)| *w).sum();
    let diff = round2(100.0 - sum);
    if let Some(last) = weights.last_mut() {
        last.1 = round2(last.1 + diff);
    }
    weights
}

// ---------------------------------------------------------------------------
// 视图结构
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaSupplierRow {
    pub id: String,
    pub supplier_id: String,
    pub supplier_name: String,
    pub supplier_code: Option<String>,
    pub product_no: Option<String>,
    pub unit_price: Option<f64>,
    pub priority: i32,
    pub quota_percentage: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialQuota {
    pub material_code: String,
    pub product_name: String,
    pub supplier_count: i64,
    pub suppliers: Vec<QuotaSupplierRow>,
    pub allocated_total: f64,
    /// 有配额且合计为 100
    pub balanced: bool,
    /// 非零配额都达到最低比例
    pub meets_min: bool,
    /// 是否所有供应商都还没分配
    pub unallocated: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct QuotaSummary {
    pub materials_total: i64,
    pub multi_supplier: i64,
    pub unallocated: i64,
    pub below_min: i64,
    pub balanced: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaOverview {
    pub materials: Vec<MaterialQuota>,
    pub summary: QuotaSummary,
    pub policy: QuotaPolicy,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    /// 只看有多家供应商的物料（配额才有意义），默认 true
    #[serde(default)]
    pub multi_supplier_only: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationInput {
    pub id: String,
    pub percentage: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAllocationsRequest {
    pub allocations: Vec<AllocationInput>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAllocationsResponse {
    pub material_code: String,
    pub saved: usize,
    /// 是否因为开启自动平衡而被归一化补齐
    pub rebalanced: bool,
    pub allocated_total: f64,
}

// ---------------------------------------------------------------------------
// 处理器
// ---------------------------------------------------------------------------

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/supplier-quota/materials",
    responses(
        (status = 200, description = "供应商物料配额现状", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn list_materials(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<ListQuery>,
) -> ApiResponse<QuotaOverview> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier-quota:read",
        &ModulePermission::SupplierRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let policy = load_quota_policy(txn, tenant).await;
    let multi_only = query.multi_supplier_only.unwrap_or(true);

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.id::text AS id,
               sp.material_code,
               sp.product_no,
               sp.name,
               sp.supplier_id::text AS supplier_id,
               sp.unit_price::float8 AS unit_price,
               sp.priority,
               sp.quota_percentage::float8 AS quota_percentage,
               s.name AS supplier_name,
               s.code AS supplier_code
        FROM scm.supplier_products sp
        LEFT JOIN scm.suppliers s ON s.id = sp.supplier_id AND s.deleted_at IS NULL
        WHERE sp.deleted_at IS NULL
          AND sp.material_code IS NOT NULL
          AND sp.material_code <> ''
        ORDER BY sp.material_code, sp.priority, sp.created_at
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取供应商物料配额失败: {}", e);
            return ApiResponse::server_error("读取供应商物料配额失败");
        }
    };

    // 同物料同供应商去重（保留排序最靠前的一条）
    let mut materials: Vec<MaterialQuota> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    for row in rows {
        let material_code: String = row.try_get("material_code").unwrap_or_default();
        let supplier_id: String = row.try_get("supplier_id").unwrap_or_default();
        if !seen.insert((material_code.clone(), supplier_id.clone())) {
            continue;
        }
        let item = QuotaSupplierRow {
            id: row.try_get("id").unwrap_or_default(),
            supplier_id,
            supplier_name: row
                .try_get::<Option<String>, _>("supplier_name")
                .ok()
                .flatten()
                .unwrap_or_else(|| "（供应商已删除）".to_string()),
            supplier_code: row.try_get("supplier_code").ok().flatten(),
            product_no: row.try_get("product_no").ok().flatten(),
            unit_price: row.try_get("unit_price").ok().flatten(),
            priority: row.try_get::<i32, _>("priority").unwrap_or(1),
            quota_percentage: row.try_get("quota_percentage").ok().flatten(),
        };

        match materials.last_mut() {
            Some(m) if m.material_code == material_code => {
                m.product_name = pick_product_name(&m.product_name, item.product_no.as_deref());
                m.suppliers.push(item);
            }
            _ => {
                materials.push(MaterialQuota {
                    material_code: material_code.clone(),
                    product_name: pick_product_name(&material_code, item.product_no.as_deref()),
                    supplier_count: 0,
                    suppliers: vec![item],
                    allocated_total: 0.0,
                    balanced: false,
                    meets_min: true,
                    unallocated: true,
                });
            }
        }
    }

    let mut summary = QuotaSummary::default();
    let mut result = Vec::new();
    for mut m in materials {
        m.supplier_count = i64::try_from(m.suppliers.len()).unwrap_or(i64::MAX);
        if multi_only && m.supplier_count < 2 {
            continue;
        }
        let pairs: Vec<(Uuid, f64)> = m
            .suppliers
            .iter()
            .filter_map(|s| {
                s.quota_percentage
                    .map(|p| (Uuid::parse_str(&s.id).unwrap_or_else(|_| Uuid::nil()), p))
            })
            .collect();
        m.allocated_total = round2(pairs.iter().map(|(_, p)| p).sum::<f64>());
        m.unallocated = pairs.is_empty();
        m.balanced = (m.allocated_total - 100.0).abs() <= 0.01;
        m.meets_min = meets_min_quota(&pairs, policy.min_quota_percentage);

        summary.materials_total += 1;
        if m.supplier_count >= 2 {
            summary.multi_supplier += 1;
        }
        if m.unallocated {
            summary.unallocated += 1;
        }
        if !m.meets_min {
            summary.below_min += 1;
        }
        if m.balanced {
            summary.balanced += 1;
        }
        result.push(m);
    }

    ApiResponse::success(
        QuotaOverview {
            materials: result,
            summary,
            policy,
        },
        "供应商物料配额",
    )
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-quota/materials/{code}",
    params(
        ("code" = String, Path, description = "物料编码"),
    ),
    responses(
        (status = 200, description = "保存物料配额分配", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn save_allocations(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(material_code): Path<String>,
    axum::Json(req): axum::Json<SaveAllocationsRequest>,
) -> ApiResponse<SaveAllocationsResponse> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier-quota:write",
        &ModulePermission::SupplierWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    if req.allocations.is_empty() {
        return ApiResponse::bad_request("没有需要保存的配额");
    }
    let policy = load_quota_policy(txn, tenant).await;

    // 只有属于该物料、该租户的记录才允许写
    let owned = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id FROM scm.supplier_products
        WHERE material_code = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(&material_code)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| r.try_get::<String, _>("id").ok())
            .collect::<std::collections::HashSet<_>>(),
        Err(e) => {
            tracing::error!("读取物料配额归属失败: {}", e);
            return ApiResponse::server_error("读取物料配额归属失败");
        }
    };
    if owned.is_empty() {
        return ApiResponse::not_found("物料不存在或没有供应商报价");
    }

    let mut items: Vec<(Uuid, f64)> = Vec::with_capacity(req.allocations.len());
    for a in &req.allocations {
        if !owned.contains(&a.id) {
            return ApiResponse::bad_request("存在不属于该物料的供应商记录");
        }
        match Uuid::parse_str(&a.id) {
            Ok(id) => items.push((id, a.percentage)),
            Err(_) => return ApiResponse::bad_request("供应商记录 ID 非法"),
        }
    }

    let (normalized, rebalanced) = match normalize_allocations(&items, policy.auto_balance_quota) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if !meets_min_quota(&normalized, policy.min_quota_percentage) {
        return ApiResponse::bad_request(&format!(
            "每个参与分配的供应商配额不得低于 {}%",
            policy.min_quota_percentage
        ));
    }

    let now = chrono::Utc::now().naive_utc();
    for (id, pct) in &normalized {
        let result = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.supplier_products
            SET quota_percentage = $1, updated_at = $2
            WHERE id = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL
            "#
        ))
        .bind(pct)
        .bind(now)
        .bind(id)
        .bind(tenant)
        .execute(&mut **txn)
        .await;
        if let Err(e) = result {
            tracing::error!("保存供应商配额失败 {}: {}", id, e);
            return ApiResponse::server_error("保存供应商配额失败");
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let total: f64 = round2(normalized.iter().map(|(_, p)| p).sum::<f64>());
    ApiResponse::success(
        SaveAllocationsResponse {
            material_code,
            saved: normalized.len(),
            rebalanced,
            allocated_total: total,
        },
        if rebalanced {
            "配额已保存，并按自动平衡补齐到 100%"
        } else {
            "配额已保存"
        },
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/supplier-quota/materials/{code}/auto-balance",
    params(
        ("code" = String, Path, description = "物料编码"),
    ),
    responses(
        (status = 200, description = "按单价/优先级自动平衡配额", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier"
)]
pub async fn auto_balance(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(material_code): Path<String>,
) -> ApiResponse<SaveAllocationsResponse> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:supplier-quota:write",
        &ModulePermission::SupplierWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let policy = load_quota_policy(txn, tenant).await;
    if !policy.auto_balance_quota {
        return ApiResponse::bad_request("配额自动平衡未开启，请先在配额模板中开启");
    }

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT ON (supplier_id)
               id::text AS id, unit_price::float8 AS unit_price, priority
        FROM scm.supplier_products
        WHERE material_code = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY supplier_id, priority, created_at
        "#
    ))
    .bind(&material_code)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取物料供应商失败: {}", e);
            return ApiResponse::server_error("读取物料供应商失败");
        }
    };
    if rows.is_empty() {
        return ApiResponse::not_found("物料不存在或没有供应商报价");
    }

    let input: Vec<(Uuid, Option<f64>, i32)> = rows
        .iter()
        .filter_map(|r| {
            let id = Uuid::parse_str(&r.try_get::<String, _>("id").ok()?).ok()?;
            Some((
                id,
                r.try_get::<Option<f64>, _>("unit_price").ok().flatten(),
                r.try_get::<i32, _>("priority").unwrap_or(1),
            ))
        })
        .collect();
    let weights = balance_by_price_and_priority(&input);
    if weights.len() < 2 {
        return ApiResponse::bad_request("该物料只有一家供应商，无需分配配额");
    }
    if !meets_min_quota(&weights, policy.min_quota_percentage) {
        return ApiResponse::bad_request(&format!(
            "按价格与优先级计算出的配额低于最低配额比例 {}%，请手工调整",
            policy.min_quota_percentage
        ));
    }

    let now = chrono::Utc::now().naive_utc();
    for (id, pct) in &weights {
        let result = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.supplier_products
            SET quota_percentage = $1, updated_at = $2
            WHERE id = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL
            "#
        ))
        .bind(pct)
        .bind(now)
        .bind(id)
        .bind(tenant)
        .execute(&mut **txn)
        .await;
        if let Err(e) = result {
            tracing::error!("自动平衡写入失败 {}: {}", id, e);
            return ApiResponse::server_error("自动平衡写入失败");
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let total: f64 = round2(weights.iter().map(|(_, p)| p).sum::<f64>());
    ApiResponse::success(
        SaveAllocationsResponse {
            material_code,
            saved: weights.len(),
            rebalanced: true,
            allocated_total: total,
        },
        "已按单价与优先级自动平衡配额",
    )
}

fn pick_product_name(material_code: &str, product_no: Option<&str>) -> String {
    product_no
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(material_code)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Uuid {
        Uuid::from_u128(u128::from(n))
    }

    #[test]
    fn allocations_summing_to_100_are_kept_as_is() {
        let items = vec![(id(1), 60.0), (id(2), 40.0)];
        let (out, rebalanced) = normalize_allocations(&items, false).unwrap();
        assert!(!rebalanced);
        assert_eq!(out, items);
    }

    #[test]
    fn allocations_are_rebalanced_only_when_switch_is_on() {
        let items = vec![(id(1), 45.0), (id(2), 45.0)];
        assert!(normalize_allocations(&items, false).is_err());
        let (out, rebalanced) = normalize_allocations(&items, true).unwrap();
        assert!(rebalanced);
        let total: f64 = out.iter().map(|(_, p)| p).sum();
        assert!(
            (total - 100.0).abs() < 0.02,
            "合计应补齐到 100，实际 {}",
            total
        );
    }

    #[test]
    fn out_of_range_or_empty_allocations_are_rejected() {
        assert!(normalize_allocations(&[], true).is_err());
        assert!(normalize_allocations(&[(id(1), 120.0)], true).is_err());
        assert!(normalize_allocations(&[(id(1), -5.0)], true).is_err());
    }

    #[test]
    fn min_quota_applies_only_when_more_than_one_supplier_participates() {
        let three = vec![(id(1), 50.0), (id(2), 45.0), (id(3), 5.0)];
        assert!(!meets_min_quota(&three, 10.0));
        // 单家独占不校验
        assert!(meets_min_quota(&[(id(1), 100.0)], 10.0));
        // 给出 0 的供应商不参与判断
        let with_zero = vec![(id(1), 60.0), (id(2), 40.0), (id(3), 0.0)];
        assert!(meets_min_quota(&with_zero, 10.0));
    }

    #[test]
    fn auto_balance_favours_cheaper_and_higher_priority_supplier() {
        let rows = vec![(id(1), Some(10.0), 1), (id(2), Some(30.0), 3)];
        let out = balance_by_price_and_priority(&rows);
        let total: f64 = out.iter().map(|(_, p)| p).sum();
        assert!((total - 100.0).abs() < 0.02);
        assert!(out[0].1 > out[1].1, "低价高优先应分到更多配额: {:?}", out);
    }
}
