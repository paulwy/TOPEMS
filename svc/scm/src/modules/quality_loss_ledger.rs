//! 质量损失台账（T77）。
//!
//! 检验、处置、退货三件事都做了，但没有一个地方能回答老板最关心的两个问题：
//! 今年因为来料不合格，到底损失了多少？哪家供应商在拖后腿？
//!
//! 这里把 `incoming_inspections`（检验数量与结论）、`disposition_type`（退货/报废/让步）
//! 和 `incoming_return_orders`（真退回去的数量）按供应商、物料聚合成一张损失表：
//! - 质量损失率 = 不合格数量 / 检验数量
//! - 退货率 = 退货数量 / 检验数量
//! - 建议质量分 = 合格率打底，退货再扣运输与交期损失，让步扣隐性风险
//!
//! 建议质量分只是"可解释的建议值"，写不写进评估单由人决定，不自动覆盖历史评分。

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
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/quality-loss", get(quality_loss_overview))
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn ratio(numerator: f64, denominator: f64) -> Option<f64> {
    if denominator <= 0.0 {
        None
    } else {
        Some(numerator / denominator)
    }
}

/// 建议质量分：合格率打底，退货扣 20、让步扣 8（都是相对检验数量的比例）。
///
/// 说明：退货/让步本身就是不合格的一种去向，所以不再重复扣"不合格"的分，
/// 只扣它们带来的额外损失——退货有运输与交期成本，让步有隐性质量风险。
/// 没有检验样本时返回 `None`，不要用一个没有数据支撑的分数去误导评估。
#[must_use]
pub fn suggested_quality_score(
    inspected: f64,
    failed: f64,
    returned: f64,
    concession: f64,
) -> Option<f64> {
    if inspected <= 0.0 {
        return None;
    }
    let defect_rate = (failed / inspected).clamp(0.0, 1.0);
    let returned_rate = (returned / inspected).clamp(0.0, 1.0);
    let concession_rate = (concession / inspected).clamp(0.0, 1.0);
    let score = (1.0 - defect_rate) * 100.0 - returned_rate * 20.0 - concession_rate * 8.0;
    Some(round1(score.clamp(0.0, 100.0)))
}

/// 质量损失等级：给前端上色，等级口径与建议分一致。
pub fn loss_level(score: Option<f64>) -> &'static str {
    match score {
        None => "unknown",
        Some(v) if v >= 85.0 => "good",
        Some(v) if v >= 70.0 => "watch",
        Some(_) => "risk",
    }
}

#[derive(Debug, Deserialize)]
pub struct QualityLossQuery {
    /// 统计窗口（天），默认 90 天
    pub days: Option<i64>,
    pub supplier_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LossSummary {
    pub days: i64,
    pub batches: i64,
    pub failed_batches: i64,
    pub inspected_quantity: f64,
    pub failed_quantity: f64,
    pub returned_quantity: f64,
    pub scrapped_quantity: f64,
    pub concession_quantity: f64,
    /// 不合格数量 / 检验数量
    pub defect_rate: Option<f64>,
    /// 退货数量 / 检验数量
    pub return_rate: Option<f64>,
    pub return_orders: i64,
    pub suppliers_involved: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierLossRow {
    pub supplier_id: Option<String>,
    pub supplier_name: String,
    pub batches: i64,
    pub failed_batches: i64,
    pub inspected_quantity: f64,
    pub passed_quantity: f64,
    pub failed_quantity: f64,
    pub returned_quantity: f64,
    pub scrapped_quantity: f64,
    pub concession_quantity: f64,
    pub defect_rate: Option<f64>,
    pub return_rate: Option<f64>,
    pub suggested_quality_score: Option<f64>,
    pub level: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialLossRow {
    pub material_code: String,
    pub material_name: Option<String>,
    pub batches: i64,
    pub inspected_quantity: f64,
    pub failed_quantity: f64,
    pub returned_quantity: f64,
    pub scrapped_quantity: f64,
    pub concession_quantity: f64,
    pub defect_rate: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityLossOverview {
    pub summary: LossSummary,
    pub suppliers: Vec<SupplierLossRow>,
    pub materials: Vec<MaterialLossRow>,
}

pub async fn quality_loss_overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<QualityLossQuery>,
) -> ApiResponse<QualityLossOverview> {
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

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立质量损失作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let days = query.days.unwrap_or(90).clamp(1, 3650);
    let supplier_filter = query
        .supplier_id
        .as_deref()
        .and_then(|v| Uuid::parse_str(v).ok());

    let supplier_rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT n.supplier_id AS supplier_id, \
                COALESCE(n.supplier_name, '未关联供应商') AS supplier_name, \
                count(*)::bigint AS batches, \
                count(*) FILTER (WHERE i.status = 'failed')::bigint AS failed_batches, \
                COALESCE(sum(i.inspected_quantity), 0)::float8 AS inspected_quantity, \
                COALESCE(sum(i.passed_quantity), 0)::float8 AS passed_quantity, \
                COALESCE(sum(i.failed_quantity), 0)::float8 AS failed_quantity, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'return' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS returned_quantity, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'scrap' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS scrapped_quantity, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'accept' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS concession_quantity \
         FROM scm.incoming_inspections i \
         LEFT JOIN scm.incoming_notices n \
                ON n.id = i.notice_id AND n.deleted_at IS NULL \
         WHERE i.tenant_id = $1::uuid AND i.deleted_at IS NULL \
           AND i.created_at >= now() - ($2::int * interval '1 day') \
           AND ($3::uuid IS NULL OR n.supplier_id = $3) \
         GROUP BY n.supplier_id, n.supplier_name \
         ORDER BY COALESCE(sum(i.failed_quantity), 0) DESC"
    ))
    .bind(tenant)
    .bind(days as i32)
    .bind(supplier_filter)
    .fetch_all(&mut scope)
    .await;

    let supplier_rows = match supplier_rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("质量损失按供应商聚合失败: {}", e);
            return ApiResponse::from(TopemsError::internal("质量损失统计失败", e));
        }
    };

    let material_rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT COALESCE(i.material_code, '-') AS material_code, \
                max(i.material_name) AS material_name, \
                count(*)::bigint AS batches, \
                COALESCE(sum(i.inspected_quantity), 0)::float8 AS inspected_quantity, \
                COALESCE(sum(i.failed_quantity), 0)::float8 AS failed_quantity, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'return' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS returned_quantity, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'scrap' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS scrapped_quantity, \
                COALESCE(sum(CASE WHEN i.disposition_type = 'accept' THEN i.failed_quantity ELSE 0 END), 0)::float8 AS concession_quantity \
         FROM scm.incoming_inspections i \
         LEFT JOIN scm.incoming_notices n \
                ON n.id = i.notice_id AND n.deleted_at IS NULL \
         WHERE i.tenant_id = $1::uuid AND i.deleted_at IS NULL \
           AND i.created_at >= now() - ($2::int * interval '1 day') \
           AND ($3::uuid IS NULL OR n.supplier_id = $3) \
         GROUP BY i.material_code \
         ORDER BY COALESCE(sum(i.failed_quantity), 0) DESC \
         LIMIT 50"
    ))
    .bind(tenant)
    .bind(days as i32)
    .bind(supplier_filter)
    .fetch_all(&mut scope)
    .await;

    let material_rows = match material_rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("质量损失按物料聚合失败: {}", e);
            return ApiResponse::from(TopemsError::internal("质量损失统计失败", e));
        }
    };

    // 退货单数量（真退回去的）与工单数，按供应商口径单独统计
    let return_rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT supplier_id, count(*)::bigint AS orders, \
                COALESCE(sum(return_quantity), 0)::float8 AS quantity \
         FROM scm.incoming_return_orders \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
           AND created_at >= now() - ($2::int * interval '1 day') \
           AND ($3::uuid IS NULL OR supplier_id = $3) \
         GROUP BY supplier_id"
    ))
    .bind(tenant)
    .bind(days as i32)
    .bind(supplier_filter)
    .fetch_all(&mut scope)
    .await;

    let mut return_orders_total: i64 = 0;
    let mut return_quantity_total: f64 = 0.0;
    if let Ok(rows) = return_rows {
        for row in rows {
            return_orders_total += row.try_get::<i64, _>("orders").unwrap_or(0);
            return_quantity_total += row.try_get::<f64, _>("quantity").unwrap_or(0.0);
        }
    }

    let mut summary = LossSummary {
        days,
        batches: 0,
        failed_batches: 0,
        inspected_quantity: 0.0,
        failed_quantity: 0.0,
        returned_quantity: 0.0,
        scrapped_quantity: 0.0,
        concession_quantity: 0.0,
        defect_rate: None,
        return_rate: None,
        return_orders: return_orders_total,
        suppliers_involved: 0,
    };

    let mut suppliers = Vec::with_capacity(supplier_rows.len());
    for row in &supplier_rows {
        let inspected: f64 = row.try_get("inspected_quantity").unwrap_or(0.0);
        let passed: f64 = row.try_get("passed_quantity").unwrap_or(0.0);
        let failed: f64 = row.try_get("failed_quantity").unwrap_or(0.0);
        let returned: f64 = row.try_get("returned_quantity").unwrap_or(0.0);
        let scrapped: f64 = row.try_get("scrapped_quantity").unwrap_or(0.0);
        let concession: f64 = row.try_get("concession_quantity").unwrap_or(0.0);
        let batches: i64 = row.try_get("batches").unwrap_or(0);
        let failed_batches: i64 = row.try_get("failed_batches").unwrap_or(0);
        let score = suggested_quality_score(inspected, failed, returned, concession);

        summary.batches += batches;
        summary.failed_batches += failed_batches;
        summary.inspected_quantity += inspected;
        summary.failed_quantity += failed;
        summary.returned_quantity += returned;
        summary.scrapped_quantity += scrapped;
        summary.concession_quantity += concession;
        summary.suppliers_involved += 1;

        suppliers.push(SupplierLossRow {
            supplier_id: row
                .try_get::<Option<Uuid>, _>("supplier_id")
                .ok()
                .flatten()
                .map(|v| v.to_string()),
            supplier_name: row
                .try_get::<String, _>("supplier_name")
                .unwrap_or_else(|_| "未关联供应商".to_string()),
            batches,
            failed_batches,
            inspected_quantity: inspected,
            passed_quantity: passed,
            failed_quantity: failed,
            returned_quantity: returned,
            scrapped_quantity: scrapped,
            concession_quantity: concession,
            defect_rate: ratio(failed, inspected).map(round1),
            return_rate: ratio(returned, inspected).map(round1),
            suggested_quality_score: score,
            level: loss_level(score).to_string(),
        });
    }

    summary.defect_rate = ratio(summary.failed_quantity, summary.inspected_quantity).map(round1);
    summary.return_rate = ratio(summary.returned_quantity, summary.inspected_quantity).map(round1);

    let materials: Vec<MaterialLossRow> = material_rows
        .iter()
        .map(|row| {
            let inspected: f64 = row.try_get("inspected_quantity").unwrap_or(0.0);
            let failed: f64 = row.try_get("failed_quantity").unwrap_or(0.0);
            MaterialLossRow {
                material_code: row
                    .try_get::<String, _>("material_code")
                    .unwrap_or_else(|_| "-".to_string()),
                material_name: row.try_get("material_name").ok(),
                batches: row.try_get("batches").unwrap_or(0),
                inspected_quantity: inspected,
                failed_quantity: failed,
                returned_quantity: row.try_get("returned_quantity").unwrap_or(0.0),
                scrapped_quantity: row.try_get("scrapped_quantity").unwrap_or(0.0),
                concession_quantity: row.try_get("concession_quantity").unwrap_or(0.0),
                defect_rate: ratio(failed, inspected).map(round1),
            }
        })
        .collect();

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        QualityLossOverview {
            summary,
            suppliers,
            materials,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_samples_means_no_score() {
        assert_eq!(suggested_quality_score(0.0, 5.0, 1.0, 0.0), None);
        assert_eq!(loss_level(None), "unknown");
    }

    #[test]
    fn perfect_batch_scores_full() {
        assert_eq!(suggested_quality_score(100.0, 0.0, 0.0, 0.0), Some(100.0));
    }

    #[test]
    fn return_costs_more_than_concession() {
        let returned = suggested_quality_score(100.0, 20.0, 20.0, 0.0).unwrap();
        let conceded = suggested_quality_score(100.0, 20.0, 0.0, 20.0).unwrap();
        assert!(returned < conceded);
        // 合格率 80 → 80 分，退货 20% 再扣 4 分
        assert!((returned - 76.0).abs() < 0.01);
        // 让步 20% 扣 1.6 分
        assert!((conceded - 78.4).abs() < 0.01);
    }

    #[test]
    fn score_never_goes_below_zero() {
        let s = suggested_quality_score(10.0, 10.0, 10.0, 10.0).unwrap();
        assert_eq!(s, 0.0);
    }

    #[test]
    fn levels_follow_score() {
        assert_eq!(loss_level(Some(95.0)), "good");
        assert_eq!(loss_level(Some(75.0)), "watch");
        assert_eq!(loss_level(Some(40.0)), "risk");
    }
}
