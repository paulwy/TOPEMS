//! MRP 建议「重复下单」体检与核销（T85）。
//!
//! MRP 是按净需求逐轮跑的：上一轮生成的建议还没转单，下一轮计划又算出同一个物料
//! 的缺口，于是同一物料堆成多条建议；采购员挨条下单，就买重了。更糟的是这些建议
//! 转出来的申请金额合计远超真实缺口，而系统里没有任何地方提示"这批已经覆盖过了"。
//!
//! 这里做三件事：
//! 1. 体检：把未完成建议（draft / pending / confirmed）按物料聚合，算出在办采购订单
//!    已覆盖多少，按「建议生成时间」先后顺序消耗供应，逐条给出 全部覆盖 / 部分覆盖 /
//!    需采购 的结论与结余缺口；
//! 2. 落表：结论写回 `coverage_state` / `covered_quantity` / `coverage_checked_at`，
//!    列表与其他页面可以直接读，不必每次现算；
//! 3. 核销：完全被覆盖的建议可以一键核销（置 rejected 并在备注留痕），
//!    部分覆盖的只能提示，不能核销 —— 缺口还在，仍要买。
//!
//! 供应口径（近似）：未关闭（非 cancelled / rejected / closed / completed）采购订单
//! 的明细数量，按「订单物料号 = 建议物料号」或「明细名称 = 建议物料名」匹配。
//! 订单明细没有物料号字段，混装订单会按名称计入同物料供应，这是已知的近似。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 数量容差：numeric(18,4) 下 0.00005 以内算相等。
const QTY_EPSILON: f64 = 0.00005;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/mrp-suggestions/coverage", get(coverage_overview))
        .route("/mrp-suggestions/coverage/refresh", post(coverage_refresh))
        .route(
            "/mrp-suggestions/{id}/write-off",
            post(write_off_suggestion),
        )
}

// ===================== 纯判定 =====================

#[must_use]
pub fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 10_000.0).round() / 10_000.0
}

/// 一条建议被覆盖后的结论。
///
/// `covered`：建议量已被在办采购全部覆盖，再下单就是重复采购；
/// `partial`：只覆盖了一部分，缺口还要买；
/// `open`：一点没覆盖，正常采购。
#[must_use]
pub fn coverage_state(covered: f64, suggested: f64) -> &'static str {
    if suggested <= QTY_EPSILON {
        return "open";
    }
    let covered = round4(covered);
    if covered >= suggested - QTY_EPSILON {
        "covered"
    } else if covered > QTY_EPSILON {
        "partial"
    } else {
        "open"
    }
}

/// 按顺序消耗供应，返回每条需求被覆盖的数量。
///
/// 顺序即建议生成时间升序：先来的先被覆盖，后来的才轮到剩下的供应 ——
/// 这样"最新那条建议"最能反映真实缺口，符合计划员的直觉。
#[must_use]
pub fn allocate_supply(supply: f64, demands: &[(Uuid, f64)]) -> Vec<(Uuid, f64)> {
    let mut left = if supply.is_finite() && supply > 0.0 {
        supply
    } else {
        0.0
    };
    let mut out = Vec::with_capacity(demands.len());
    for (id, need) in demands {
        let need = if need.is_finite() && *need > 0.0 {
            *need
        } else {
            0.0
        };
        let take = need.min(left);
        left = round4(left - take);
        out.push((*id, round4(take)));
    }
    out
}

/// 一条建议的结余缺口 = 建议量 - 被覆盖量。
#[must_use]
pub fn remaining_gap(suggested: f64, covered: f64) -> f64 {
    let gap = suggested - covered;
    if gap <= QTY_EPSILON {
        0.0
    } else {
        round4(gap)
    }
}

// ===================== 体检 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageRow {
    pub id: String,
    pub suggestion_number: String,
    pub material_code: String,
    pub material_name: String,
    pub status: String,
    pub created_at: String,
    pub suggested_quantity: f64,
    /// 该物料在办采购订单的合计数量（整组共享）
    pub supply_quantity: f64,
    /// 本行实际被分配到的覆盖量
    pub covered_quantity: f64,
    pub remaining_gap: f64,
    /// covered / partial / open
    pub state: String,
    pub order_refs: Vec<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CoverageSummary {
    pub open_suggestions: i64,
    pub covered_suggestions: i64,
    pub partial_suggestions: i64,
    pub open_only_suggestions: i64,
    pub suggested_total: f64,
    pub covered_total: f64,
    pub gap_total: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageOverview {
    pub summary: CoverageSummary,
    pub items: Vec<CoverageRow>,
}

struct OpenSuggestion {
    id: Uuid,
    suggestion_number: String,
    material_code: String,
    material_name: String,
    status: String,
    created_at: String,
    suggested_quantity: f64,
}

async fn load_open_suggestions(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
) -> Result<Vec<OpenSuggestion>, String> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, suggestion_number, material_code, material_name, status,
               to_char(created_at, 'YYYY-MM-DD"T"HH24:MI:SSOF') AS created_at,
               suggested_quantity::float8 AS suggested_quantity
        FROM scm.mrp_suggestions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND status IN ('draft', 'pending', 'confirmed')
        ORDER BY material_code, created_at ASC
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| format!("读取未完成 MRP 建议失败: {e}"))?;

    Ok(rows
        .into_iter()
        .map(|row| OpenSuggestion {
            id: row.try_get("id").unwrap_or_default(),
            suggestion_number: row.try_get("suggestion_number").unwrap_or_default(),
            material_code: row.try_get("material_code").unwrap_or_default(),
            material_name: row.try_get("material_name").unwrap_or_default(),
            status: row.try_get("status").unwrap_or_default(),
            created_at: row.try_get("created_at").unwrap_or_default(),
            suggested_quantity: row.try_get("suggested_quantity").unwrap_or(0.0),
        })
        .collect())
}

/// 某物料的在办采购订单供应量（近似口径，见模块头注释）。
async fn supply_for_material(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
    material_code: &str,
    material_name: &str,
) -> Result<(f64, Vec<String>), String> {
    let supply = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(i.quantity), 0)::float8
        FROM scm.purchase_order_items i
        JOIN scm.purchase_orders o ON o.id = i.order_id
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL AND i.deleted_at IS NULL
          AND o.status NOT IN ('cancelled', 'rejected', 'closed', 'completed')
          AND (o.allocation_material_code = $2 OR i.item_name = $3)
        "#
    ))
    .bind(tenant)
    .bind(material_code)
    .bind(material_name)
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| format!("统计在办采购供应量失败: {e}"))?;

    let refs = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT o.po_no
        FROM scm.purchase_order_items i
        JOIN scm.purchase_orders o ON o.id = i.order_id
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL AND i.deleted_at IS NULL
          AND o.status NOT IN ('cancelled', 'rejected', 'closed', 'completed')
          AND (o.allocation_material_code = $2 OR i.item_name = $3)
        ORDER BY o.po_no
        LIMIT 5
        "#
    ))
    .bind(tenant)
    .bind(material_code)
    .bind(material_name)
    .fetch_all(&mut *conn)
    .await
    .unwrap_or_default();

    Ok((supply, refs))
}

/// 体检核心：算一遍覆盖，返回逐条结果与汇总。
async fn compute_coverage(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
) -> Result<CoverageOverview, String> {
    let open = load_open_suggestions(conn, tenant).await?;

    // 按物料分组（保持 created_at 升序），一次物料只消耗一次供应
    let mut order: Vec<String> = Vec::new();
    let mut groups: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    for (idx, item) in open.iter().enumerate() {
        groups
            .entry(item.material_code.clone())
            .or_default()
            .push(idx);
        if !order.contains(&item.material_code) {
            order.push(item.material_code.clone());
        }
    }

    let mut items = Vec::with_capacity(open.len());
    let mut summary = CoverageSummary::default();

    for code in order {
        let idxs = groups.get(&code).cloned().unwrap_or_default();
        let material_name = idxs
            .first()
            .map(|i| open[*i].material_name.clone())
            .unwrap_or_default();
        let (supply, refs) = supply_for_material(conn, tenant, &code, &material_name).await?;
        let demands: Vec<(Uuid, f64)> = idxs
            .iter()
            .map(|i| (open[*i].id, open[*i].suggested_quantity))
            .collect();
        let allocated = allocate_supply(supply, &demands);

        for (pos, idx) in idxs.iter().enumerate() {
            let row = &open[*idx];
            let covered = allocated.get(pos).map(|(_, c)| *c).unwrap_or(0.0);
            let state = coverage_state(covered, row.suggested_quantity);
            summary.open_suggestions += 1;
            summary.suggested_total += row.suggested_quantity;
            summary.covered_total += covered;
            summary.gap_total += remaining_gap(row.suggested_quantity, covered);
            match state {
                "covered" => summary.covered_suggestions += 1,
                "partial" => summary.partial_suggestions += 1,
                _ => summary.open_only_suggestions += 1,
            }
            items.push(CoverageRow {
                id: row.id.to_string(),
                suggestion_number: row.suggestion_number.clone(),
                material_code: row.material_code.clone(),
                material_name: row.material_name.clone(),
                status: row.status.clone(),
                created_at: row.created_at.clone(),
                suggested_quantity: row.suggested_quantity,
                supply_quantity: round4(supply),
                covered_quantity: covered,
                remaining_gap: remaining_gap(row.suggested_quantity, covered),
                state: state.to_string(),
                order_refs: refs.clone(),
            });
        }
    }

    summary.suggested_total = round4(summary.suggested_total);
    summary.covered_total = round4(summary.covered_total);
    summary.gap_total = round4(summary.gap_total);

    Ok(CoverageOverview { summary, items })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/mrp-suggestions/coverage",
    responses(
        (status = 200, description = "MRP 建议重复下单覆盖体检（现算）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn coverage_overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<CoverageOverview> {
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

    let overview = match compute_coverage(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(msg) => {
            tracing::error!("MRP 建议覆盖体检失败: {}", msg);
            return ApiResponse::from(TopemsError::Internal(msg));
        }
    };

    ApiResponse::success(overview, "MRP 建议覆盖体检完成")
}

/// 现算一遍并把结论写回建议行（列表可直接展示，不必每次现算）。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/mrp-suggestions/coverage/refresh",
    responses(
        (status = 200, description = "重算覆盖结论并写回建议行", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn coverage_refresh(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<CoverageOverview> {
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

    let overview = match compute_coverage(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(msg) => {
            tracing::error!("MRP 建议覆盖重算失败: {}", msg);
            return ApiResponse::from(TopemsError::Internal(msg));
        }
    };

    let now = Utc::now();
    for row in &overview.items {
        let Ok(id) = Uuid::parse_str(&row.id) else {
            continue;
        };
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.mrp_suggestions
            SET covered_quantity = $2::numeric, coverage_state = $3,
                coverage_checked_at = $4, updated_at = $4
            WHERE id = $1 AND tenant_id = $5::uuid AND deleted_at IS NULL
            "#
        ))
        .bind(id)
        .bind(row.covered_quantity)
        .bind(&row.state)
        .bind(now)
        .bind(tenant)
        .execute(&mut **txn)
        .await
        {
            tracing::error!("写回 MRP 建议覆盖结论失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "写回 MRP 建议覆盖结论失败".to_string(),
            ));
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(overview, "MRP 建议覆盖结论已刷新")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteOffResult {
    pub suggestion_id: String,
    pub suggestion_number: String,
    pub previous_status: String,
    pub status: String,
    pub covered_quantity: f64,
    pub suggested_quantity: f64,
    pub order_refs: Vec<String>,
}

/// 核销完全被覆盖的建议：置 rejected 并在备注留痕。
///
/// 只允许「完全覆盖」的单子核销 —— 部分覆盖说明缺口还在，核销了就会少买。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/mrp-suggestions/{id}/write-off",
    params(("id" = String, Path, description = "建议 ID")),
    responses(
        (status = 200, description = "核销已被完全覆盖的 MRP 建议", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn write_off_suggestion(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<WriteOffResult> {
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
    let suggestion_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "MRP 建议 ID 格式不正确".to_string(),
            ))
        }
    };

    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, suggestion_number, material_code, material_name, status,
               suggested_quantity::float8 AS suggested_quantity
        FROM scm.mrp_suggestions
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(suggestion_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("MRP 建议不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("读取 MRP 建议失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取 MRP 建议失败".to_string()));
        }
    };

    let status: String = row.try_get("status").unwrap_or_default();
    if !matches!(status.as_str(), "draft" | "pending" | "confirmed") {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有未完成（草稿/待确认/已确认）的 MRP 建议可以核销".to_string(),
        ));
    }
    let material_code: String = row.try_get("material_code").unwrap_or_default();
    let material_name: String = row.try_get("material_name").unwrap_or_default();
    let suggested_quantity: f64 = row.try_get("suggested_quantity").unwrap_or(0.0);

    let (supply, refs) =
        match supply_for_material(&mut **txn, tenant, &material_code, &material_name).await {
            Ok(v) => v,
            Err(msg) => {
                tracing::error!("核销前统计供应量失败: {}", msg);
                return ApiResponse::from(TopemsError::Internal(msg));
            }
        };
    // 单条核销按「本条建议量」与整物料供应比较：供应足够覆盖它才允许核销
    if supply + QTY_EPSILON < suggested_quantity {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "该物料在办采购仅 {:.3}，不足以覆盖本条建议 {:.3}，不能核销",
            supply, suggested_quantity
        )));
    }
    let covered = suggested_quantity.min(supply);
    let state = coverage_state(covered, suggested_quantity);
    if state != "covered" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该建议未被完全覆盖，缺口仍需采购，不能核销".to_string(),
        ));
    }

    let refs_text = if refs.is_empty() {
        "在办采购订单".to_string()
    } else {
        refs.join("、")
    };
    let note = format!(
        "[T85 覆盖核销] 已有在办采购 {} 覆盖 {:.3}，本条建议不再下单",
        refs_text, covered
    );
    let now = Utc::now();

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.mrp_suggestions
        SET status = 'rejected',
            covered_quantity = $2::numeric,
            coverage_state = 'covered',
            coverage_checked_at = $3,
            remarks = CASE WHEN remarks IS NOT NULL AND remarks <> ''
                           THEN remarks || ' | ' || $4 ELSE $4 END,
            updated_at = $3
        WHERE id = $1 AND tenant_id = $5::uuid
        "#
    ))
    .bind(suggestion_id)
    .bind(covered)
    .bind(now)
    .bind(&note)
    .bind(tenant)
    .execute(&mut **txn)
    .await
    {
        tracing::error!("核销 MRP 建议失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("核销 MRP 建议失败".to_string()));
    }

    let suggestion_number: String = row.try_get("suggestion_number").unwrap_or_default();

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        WriteOffResult {
            suggestion_id: suggestion_id.to_string(),
            suggestion_number,
            previous_status: status,
            status: "rejected".to_string(),
            covered_quantity: round4(covered),
            suggested_quantity: round4(suggested_quantity),
            order_refs: refs,
        },
        "MRP 建议已核销：在办采购已覆盖",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids() -> (Uuid, Uuid, Uuid) {
        (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4())
    }

    #[test]
    fn state_covered_when_supply_covers_all() {
        assert_eq!(coverage_state(300.0, 287.0), "covered");
        assert_eq!(coverage_state(287.0, 287.0), "covered");
    }

    #[test]
    fn state_partial_and_open() {
        assert_eq!(coverage_state(100.0, 287.0), "partial");
        assert_eq!(coverage_state(0.0, 287.0), "open");
        assert_eq!(coverage_state(0.0, 0.0), "open");
    }

    #[test]
    fn allocate_consumes_in_order() {
        let (a, b, c) = ids();
        let out = allocate_supply(400.0, &[(a, 287.0), (b, 287.0), (c, 100.0)]);
        assert_eq!(out[0], (a, 287.0));
        assert_eq!(out[1], (b, 113.0));
        assert_eq!(out[2], (c, 0.0));
    }

    #[test]
    fn allocate_with_zero_supply_covers_nothing() {
        let (a, b, _) = ids();
        let out = allocate_supply(0.0, &[(a, 10.0), (b, 5.0)]);
        assert_eq!(out[0].1, 0.0);
        assert_eq!(out[1].1, 0.0);
    }

    #[test]
    fn allocate_ignores_bad_inputs() {
        let (a, b, _) = ids();
        let out = allocate_supply(f64::NAN, &[(a, -5.0), (b, 8.0)]);
        assert_eq!(out[0].1, 0.0);
        assert_eq!(out[1].1, 0.0);
    }

    #[test]
    fn remaining_gap_floors_at_zero() {
        assert_eq!(remaining_gap(287.0, 300.0), 0.0);
        assert_eq!(remaining_gap(287.0, 100.0), 187.0);
        assert_eq!(remaining_gap(287.0, 287.0), 0.0);
    }

    #[test]
    fn round4_handles_noise() {
        assert_eq!(round4(1.00004), 1.0);
        assert_eq!(round4(2.00005), 2.0001);
        assert_eq!(round4(f64::INFINITY), 0.0);
    }
}
