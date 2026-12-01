//! 供应商数据一致性体检（T125）
//!
//! 供应商相关的表有好几张：主档 `suppliers`、冻结台账 `supplier_freeze_records`、
//! 资质 `supplier_certificates`、订单 `purchase_orders`。它们各自被不同入口写过，
//! 时间一长就会互相打架 —— 台账上写着「在途还有单」但供应商已经冻结、
//! 冻结记录还挂着没释放但主档是活跃、资质早过期了主档还写着活跃。
//!
//! 这些矛盾单看任何一张表都看不出来，只有摆在一起才现形。这个模块只做只读核对，
//! 逐条给出去哪张表里看，不改任何数据。

// 计数/长度转换（Vec::len() → i64/f64、序号 → i32 等）：来源都是内存集合长度或行数，
// 量级远小于 2^53 且非负，不存在截断与符号风险；沿用 delivery_receipt.rs 的既有约定。
#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use std::collections::BTreeMap;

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
use topems_shared_core::TopemsError;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/suppliers/consistency", get(consistency))
}

/// 三类矛盾的中文名，前端按 code 取标题用得上。
#[must_use]
pub fn check_label(code: &str) -> &'static str {
    match code {
        "blocked_with_inflight" => "已冻结但还有在途单",
        "frozen_but_active" => "冻结记录还挂着但主档是活跃",
        "active_with_expired_cert" => "主档活跃但资质已全部过期",
        _ => "其它",
    }
}

/// 体检结论一句话。
#[must_use]
pub fn consistency_hint(failing: i64, total: i64) -> String {
    if total == 0 {
        return "库里还没有可核对的供应商".to_string();
    }
    if failing == 0 {
        return format!("{total} 家供应商三类矛盾都没有，数据是一致的");
    }
    format!("{total} 家供应商里有 {failing} 家存在矛盾，按下面三类逐条看")
}

#[derive(Debug, Deserialize)]
pub struct ConsistencyQuery {
    /// 只看某类问题
    pub code: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencySummary {
    pub suppliers_total: i64,
    pub affected_suppliers: i64,
    pub issues_by_code: BTreeMap<String, i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyItem {
    pub code: String,
    pub label: String,
    pub supplier_id: String,
    pub supplier_no: String,
    pub supplier_name: String,
    pub detail: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyBoard {
    pub summary: ConsistencySummary,
    pub items: Vec<ConsistencyItem>,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/consistency",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/suppliers/consistency"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn consistency(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ConsistencyQuery>,
) -> ApiResponse<ConsistencyBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let limit = q.limit.unwrap_or(200).clamp(1, 500);
    let only = q.code.clone().unwrap_or_default();
    let want = |code: &str| only.is_empty() || only == code;

    let mut items: Vec<ConsistencyItem> = Vec::new();
    let mut by_code: BTreeMap<String, i64> = BTreeMap::new();

    // 1) 已冻结/拉黑，但手里还有 approved / confirmed / pending 的订单。
    if want("blocked_with_inflight") {
        let rows = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT s.id, s.supplier_no, s.name, lower(s.status) AS status,
                   COUNT(po.id)::bigint AS inflight
            FROM scm.suppliers s
            JOIN scm.purchase_orders po
              ON po.supplier_id = s.id AND po.deleted_at IS NULL
             AND po.status IN ('approved', 'confirmed', 'pending')
            WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
              AND lower(s.status) IN ('inactive', 'blocked', 'blacklist', 'blacklisted')
            GROUP BY s.id, s.supplier_no, s.name, s.status
            ORDER BY COUNT(po.id) DESC
            LIMIT $2
            "#
        ))
        .bind(tenant)
        .bind(limit)
        .fetch_all(&mut **txn)
        .await;
        match rows {
            Ok(rows) => {
                for r in rows {
                    let inflight: i64 = r.try_get("inflight").unwrap_or(0);
                    let status: String = r.try_get("status").unwrap_or_default();
                    items.push(ConsistencyItem {
                        code: "blocked_with_inflight".into(),
                        label: check_label("blocked_with_inflight").into(),
                        supplier_id: r
                            .try_get::<uuid::Uuid, _>("id")
                            .map(|v| v.to_string())
                            .unwrap_or_default(),
                        supplier_no: r.try_get("supplier_no").unwrap_or_default(),
                        supplier_name: r.try_get("name").unwrap_or_default(),
                        detail: format!(
                            "状态 {status}，名下有 {inflight} 张在途单没处置，要么转供要么取消"
                        ),
                    });
                }
                *by_code.entry("blocked_with_inflight".into()).or_insert(0) = items.len() as i64;
            }
            Err(e) => {
                tracing::error!("一致性体检(在途)失败: {}", e);
                return ApiResponse::from(TopemsError::internal("一致性体检失败", e));
            }
        }
    }

    // 2) 冻结台账上有没释放的记录，但主档不是冻结态 —— 多半是手工改回了状态。
    if want("frozen_but_active") {
        let rows = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT s.id, s.supplier_no, s.name, lower(s.status) AS status,
                   COUNT(fr.id)::bigint AS open_freeze,
                   to_char(MAX(fr.created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS last_at
            FROM scm.suppliers s
            JOIN scm.supplier_freeze_records fr
              ON fr.supplier_id = s.id AND fr.deleted_at IS NULL
             AND COALESCE(lower(fr.status), '') NOT IN ('released', 'closed', 'cancelled')
            WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
              AND COALESCE(lower(s.status), '') NOT IN ('inactive', 'blocked', 'blacklist', 'blacklisted')
            GROUP BY s.id, s.supplier_no, s.name, s.status
            ORDER BY COUNT(fr.id) DESC
            LIMIT $2
            "#
        ))
        .bind(tenant)
        .bind(limit)
        .fetch_all(&mut **txn)
        .await;
        match rows {
            Ok(rows) => {
                let start = items.len();
                for r in rows {
                    let open_freeze: i64 = r.try_get("open_freeze").unwrap_or(0);
                    let status: String = r.try_get("status").unwrap_or_default();
                    let last_at: Option<String> = r.try_get("last_at").ok().flatten();
                    items.push(ConsistencyItem {
                        code: "frozen_but_active".into(),
                        label: check_label("frozen_but_active").into(),
                        supplier_id: r.try_get::<uuid::Uuid, _>("id").map(|v| v.to_string()).unwrap_or_default(),
                        supplier_no: r.try_get("supplier_no").unwrap_or_default(),
                        supplier_name: r.try_get("name").unwrap_or_default(),
                        detail: format!(
                            "主档状态是 {status}，却还挂着 {open_freeze} 条没释放的冻结记录（最近 {}）",
                            last_at.unwrap_or_else(|| "时间不详".into())
                        ),
                    });
                }
                by_code.insert("frozen_but_active".into(), (items.len() - start) as i64);
            }
            Err(e) => {
                tracing::error!("一致性体检(冻结)失败: {}", e);
                return ApiResponse::from(TopemsError::internal("一致性体检失败", e));
            }
        }
    }

    // 3) 主档活跃，但这家有资质记录、且没有一条还在有效期内。
    if want("active_with_expired_cert") {
        let rows = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT s.id, s.supplier_no, s.name,
                   COUNT(c.id)::bigint AS certs,
                   MAX(c.valid_to)::text AS last_expiry
            FROM scm.suppliers s
            JOIN scm.supplier_certificates c
              ON c.supplier_id = s.id AND c.deleted_at IS NULL
            WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
              AND COALESCE(lower(s.status), '') IN ('active', 'enabled')
            GROUP BY s.id, s.supplier_no, s.name
            HAVING COUNT(c.id) > 0
               AND COUNT(c.id) FILTER (
                     WHERE COALESCE(lower(c.status), 'valid') IN ('valid', 'active', 'approved')
                       AND c.valid_to IS NOT NULL
                       AND c.valid_to >= CURRENT_DATE
                   ) = 0
            ORDER BY MAX(c.valid_to) NULLS LAST
            LIMIT $2
            "#
        ))
        .bind(tenant)
        .bind(limit)
        .fetch_all(&mut **txn)
        .await;
        match rows {
            Ok(rows) => {
                let start = items.len();
                for r in rows {
                    let certs: i64 = r.try_get("certs").unwrap_or(0);
                    let last_expiry: Option<String> = r.try_get("last_expiry").ok().flatten();
                    items.push(ConsistencyItem {
                        code: "active_with_expired_cert".into(),
                        label: check_label("active_with_expired_cert").into(),
                        supplier_id: r
                            .try_get::<uuid::Uuid, _>("id")
                            .map(|v| v.to_string())
                            .unwrap_or_default(),
                        supplier_no: r.try_get("supplier_no").unwrap_or_default(),
                        supplier_name: r.try_get("name").unwrap_or_default(),
                        detail: format!(
                            "{certs} 条资质没有一条在有效期内，最晚的到期日是 {}，主档还是活跃",
                            last_expiry.unwrap_or_else(|| "不详".into())
                        ),
                    });
                }
                by_code.insert(
                    "active_with_expired_cert".into(),
                    (items.len() - start) as i64,
                );
            }
            Err(e) => {
                tracing::error!("一致性体检(资质)失败: {}", e);
                return ApiResponse::from(TopemsError::internal("一致性体检失败", e));
            }
        }
    }

    let suppliers_total = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*)::bigint AS n FROM scm.suppliers WHERE deleted_at IS NULL AND tenant_id = $1::uuid"
    ))
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    .map(|r| r.try_get::<i64, _>("n").unwrap_or(0))
    .unwrap_or(0);

    let mut affected: Vec<String> = items.iter().map(|i| i.supplier_id.clone()).collect();
    affected.sort();
    affected.dedup();
    let summary = ConsistencySummary {
        suppliers_total,
        affected_suppliers: affected.len() as i64,
        issues_by_code: by_code,
    };
    let hint = consistency_hint(summary.affected_suppliers, suppliers_total);

    ApiResponse::success(
        ConsistencyBoard {
            summary,
            items,
            hint,
        },
        "一致性体检完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_not_empty() {
        for c in [
            "blocked_with_inflight",
            "frozen_but_active",
            "active_with_expired_cert",
        ] {
            assert!(!check_label(c).is_empty());
        }
        assert_eq!(check_label("whatever"), "其它");
    }

    #[test]
    fn hint_covers_three_states() {
        assert!(consistency_hint(0, 0).contains("还没有"));
        assert!(consistency_hint(0, 12).contains("一致"));
        let h = consistency_hint(3, 12);
        assert!(h.contains('3') && h.contains("12"));
    }
}
