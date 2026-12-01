//! 供应商「能不能下单」体检（T129）
//!
//! 准入审批、建档、挂料三步各自都有入口，但没有一个地方回答采购最关心的那句话：
//! **这家现在到底能不能下单，不能的话卡在哪。**
//! 状态停用了、一颗料没挂、挂了料没填价、还在冻结期、资质全过期 ——
//! 每条都在不同表里，页面上分散着看，只有真去下单被拒了才知道。
//!
//! 这里把六件事摆到一起，逐家给结论：
//! - `GET /suppliers/readiness-board?only=blocked|all&limit=` 全量扫描
//! - `GET /suppliers/{idOrNo}/readiness` 单家明细
//!
//! 全是只读判断，不改任何数据；拦的原因写清楚，能顺手修的就给出修的方向。

// 计数/长度转换（Vec::len() → i64/f64 等）：来源都是内存集合长度，量级远小于 2^53 且非负，
// 不存在截断与符号风险；沿用 delivery_receipt.rs 的既有约定。
#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use axum::{
    extract::{Extension, Path, Query, State},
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
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/readiness-board", get(readiness_board))
        .route("/suppliers/{idOrNo}/readiness", get(readiness_one))
}

/// 主档状态能不能下单。
#[must_use]
pub fn status_usable(status: &str) -> bool {
    matches!(status, "active" | "approved" | "pending")
}

/// 结论档位：能下单 / 能下单但要留意 / 现在下不了。
#[must_use]
pub fn readiness_level(blockers: usize, warnings: usize) -> &'static str {
    if blockers > 0 {
        "blocked"
    } else if warnings > 0 {
        "watch"
    } else {
        "ready"
    }
}

/// 抬头一句话：先说要紧的（多少家现在下不了）。
#[must_use]
pub fn readiness_hint(total: i64, ready: i64, blocked: i64) -> String {
    if total == 0 {
        return "还没有供应商档案".to_string();
    }
    if blocked == 0 {
        return format!("{total} 家里 {ready} 家现在就能下单，没有卡住的");
    }
    format!("{total} 家里 {blocked} 家现在下不了单，逐家看卡在哪")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessIssue {
    pub key: String,
    pub label: String,
    /// block 会挡住下单，warn 只是提醒
    pub severity: String,
    pub detail: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessRow {
    pub supplier_id: String,
    pub supplier_no: String,
    pub supplier_name: String,
    pub status: String,
    pub level: String,
    pub ready: bool,
    pub material_count: i64,
    pub priced_count: i64,
    pub valid_cert_count: i64,
    pub frozen_count: i64,
    pub order_count: i64,
    pub from_admission: bool,
    pub issues: Vec<ReadinessIssue>,
    /// 只有「挂料」这一类问题能就地修
    pub fixable_by_seed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessSummary {
    pub total: i64,
    pub ready: i64,
    pub watch: i64,
    pub blocked: i64,
    /// 没有任何业务动作的空档案（不挂料、没成交、不是准入建出来的）
    pub dormant: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessBoard {
    pub summary: ReadinessSummary,
    pub rows: Vec<ReadinessRow>,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardQuery {
    /// blocked 只看卡住的；默认 all
    pub only: Option<String>,
    /// active（默认，只看有业务动作的）/ all（含空档案）
    pub scope: Option<String>,
}

/// 六项指标的公共投影（只在内联 SQL 里重复，宏要求字面量）
fn row_issues(
    status: &str,
    material_count: i64,
    priced_count: i64,
    valid_cert_count: i64,
    frozen_count: i64,
    order_count: i64,
) -> Vec<ReadinessIssue> {
    let mut issues: Vec<ReadinessIssue> = Vec::new();
    if !status_usable(status) {
        issues.push(ReadinessIssue {
            key: "status".to_string(),
            label: "主档状态".to_string(),
            severity: "block".to_string(),
            detail: format!("状态是 {status}，下单会被拦；先去解冻/启用"),
        });
    }
    // 下单拦截只看主档 status（material_order::block_reason），
    // 所以未释放的冻结记录如果主档还是 active，是「状态不自洽」，提醒但不判死
    if frozen_count > 0 && status_usable(status) {
        issues.push(ReadinessIssue {
            key: "frozen".to_string(),
            label: "冻结记录".to_string(),
            severity: "warn".to_string(),
            detail: format!(
                "有 {frozen_count} 条未释放的冻结记录，主档却是 {status}，两处状态不一致"
            ),
        });
    }
    if material_count == 0 {
        issues.push(ReadinessIssue {
            key: "materials".to_string(),
            label: "物料关系".to_string(),
            severity: "block".to_string(),
            detail: "一颗料都没挂，采购下单选不到这家".to_string(),
        });
    } else if priced_count == 0 {
        issues.push(ReadinessIssue {
            key: "price".to_string(),
            label: "物料价格".to_string(),
            severity: "block".to_string(),
            detail: format!("挂了 {material_count} 颗料但都没填单价"),
        });
    }
    if valid_cert_count == 0 {
        issues.push(ReadinessIssue {
            key: "certificate".to_string(),
            label: "有效资质".to_string(),
            severity: "warn".to_string(),
            detail: "没有一张在有效期内的资质".to_string(),
        });
    }
    if order_count == 0 {
        issues.push(ReadinessIssue {
            key: "orders".to_string(),
            label: "成交记录".to_string(),
            severity: "warn".to_string(),
            detail: "还没在这家下过单".to_string(),
        });
    }
    issues
}

fn build_row(r: &sqlx::postgres::PgRow) -> ReadinessRow {
    let status: String = r.try_get("status").unwrap_or_default();
    let material_count: i64 = r.try_get("material_count").unwrap_or(0);
    let priced_count: i64 = r.try_get("priced_count").unwrap_or(0);
    let valid_cert_count: i64 = r.try_get("valid_cert_count").unwrap_or(0);
    let frozen_count: i64 = r.try_get("frozen_count").unwrap_or(0);
    let order_count: i64 = r.try_get("order_count").unwrap_or(0);
    let issues = row_issues(
        &status,
        material_count,
        priced_count,
        valid_cert_count,
        frozen_count,
        order_count,
    );
    let blockers = issues.iter().filter(|i| i.severity == "block").count();
    let warnings = issues.len() - blockers;
    let fixable_by_seed = issues
        .iter()
        .any(|i| i.severity == "block" && (i.key == "materials" || i.key == "price"));
    ReadinessRow {
        supplier_id: r
            .try_get::<Uuid, _>("id")
            .map(|v| v.to_string())
            .unwrap_or_default(),
        supplier_no: r.try_get("supplier_no").unwrap_or_default(),
        supplier_name: r.try_get("name").unwrap_or_default(),
        status,
        level: readiness_level(blockers, warnings).to_string(),
        ready: blockers == 0,
        material_count,
        priced_count,
        valid_cert_count,
        frozen_count,
        order_count,
        from_admission: r.try_get::<bool, _>("from_admission").unwrap_or(false),
        issues,
        fixable_by_seed,
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/readiness-board",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/suppliers/readiness-board"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn readiness_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ReadinessBoard> {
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

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id,
               COALESCE(s.supplier_no, s.code, '') AS supplier_no,
               s.name,
               s.status,
               (SELECT COUNT(*)::bigint FROM scm.supplier_products sp
                 WHERE sp.supplier_id = s.id AND sp.deleted_at IS NULL
                   AND COALESCE(sp.status, 'active') = 'active') AS material_count,
               (SELECT COUNT(*)::bigint FROM scm.supplier_products sp
                 WHERE sp.supplier_id = s.id AND sp.deleted_at IS NULL
                   AND COALESCE(sp.status, 'active') = 'active'
                   AND COALESCE(sp.unit_price, 0) > 0) AS priced_count,
               (SELECT COUNT(*)::bigint FROM scm.supplier_certificates c
                 WHERE c.supplier_id = s.id AND c.deleted_at IS NULL
                   AND (c.valid_to IS NULL OR c.valid_to >= CURRENT_DATE)) AS valid_cert_count,
               (SELECT COUNT(*)::bigint FROM scm.supplier_freeze_records f
                 WHERE f.supplier_id = s.id AND f.deleted_at IS NULL
                   AND f.status = 'frozen') AS frozen_count,
               (SELECT COUNT(*)::bigint FROM scm.purchase_orders po
                 WHERE po.supplier_id = s.id AND po.deleted_at IS NULL) AS order_count,
               (COALESCE(s.remarks, '') LIKE '%[准入建档]%') AS from_admission
        FROM scm.suppliers s
        WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
        ORDER BY s.name
        LIMIT 300
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("供应商可用性扫描失败: {}", e);
            return ApiResponse::from(TopemsError::internal("供应商可用性扫描失败", e));
        }
    };

    let mut all: Vec<ReadinessRow> = rows.iter().map(build_row).collect();
    let total = all.len() as i64;
    let dormant = all
        .iter()
        .filter(|r| r.material_count == 0 && r.order_count == 0 && !r.from_admission)
        .count() as i64;

    // 默认只看有业务动作的：测试库里一堆空档案会把 201 家「下不了单」摆一屏，
    // 真采购要看的不是它们
    if q.scope.as_deref() != Some("all") {
        all.retain(|r| r.material_count > 0 || r.order_count > 0 || r.from_admission);
    }

    let ready = all.iter().filter(|r| r.level == "ready").count() as i64;
    let watch = all.iter().filter(|r| r.level == "watch").count() as i64;
    let blocked = all.iter().filter(|r| r.level == "blocked").count() as i64;

    if q.only.as_deref() == Some("blocked") {
        all.retain(|r| !r.ready);
    }
    all.sort_by_key(|r| (r.level != "blocked", r.supplier_name.clone()));

    let hint = if q.scope.as_deref() == Some("all") {
        readiness_hint(total, ready, blocked)
    } else {
        readiness_hint(total - dormant, ready, blocked)
    };
    ApiResponse::success(
        ReadinessBoard {
            summary: ReadinessSummary {
                total,
                ready,
                watch,
                blocked,
                dormant,
            },
            rows: all,
            hint,
        },
        "可用性扫描完成",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{idOrNo}/readiness",
    tag = "Auto-Backfill",
    params(
        ("idOrNo" = String, Path, description = "idOrNo"),
    ),
    responses((status = 200, description = "get /api/scm/suppliers/{idOrNo}/readiness"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn readiness_one(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id_or_no): Path<String>,
) -> ApiResponse<ReadinessRow> {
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

    let uuid = Uuid::parse_str(&id_or_no).ok();
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id,
               COALESCE(s.supplier_no, s.code, '') AS supplier_no,
               s.name,
               s.status,
               (SELECT COUNT(*)::bigint FROM scm.supplier_products sp
                 WHERE sp.supplier_id = s.id AND sp.deleted_at IS NULL
                   AND COALESCE(sp.status, 'active') = 'active') AS material_count,
               (SELECT COUNT(*)::bigint FROM scm.supplier_products sp
                 WHERE sp.supplier_id = s.id AND sp.deleted_at IS NULL
                   AND COALESCE(sp.status, 'active') = 'active'
                   AND COALESCE(sp.unit_price, 0) > 0) AS priced_count,
               (SELECT COUNT(*)::bigint FROM scm.supplier_certificates c
                 WHERE c.supplier_id = s.id AND c.deleted_at IS NULL
                   AND (c.valid_to IS NULL OR c.valid_to >= CURRENT_DATE)) AS valid_cert_count,
               (SELECT COUNT(*)::bigint FROM scm.supplier_freeze_records f
                 WHERE f.supplier_id = s.id AND f.deleted_at IS NULL
                   AND f.status = 'frozen') AS frozen_count,
               (SELECT COUNT(*)::bigint FROM scm.purchase_orders po
                 WHERE po.supplier_id = s.id AND po.deleted_at IS NULL) AS order_count,
               (COALESCE(s.remarks, '') LIKE '%[准入建档]%') AS from_admission
        FROM scm.suppliers s
        WHERE s.deleted_at IS NULL AND s.tenant_id = $1::uuid
          AND (s.id = $2::uuid OR s.supplier_no = $3 OR s.code = $3)
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .bind(uuid)
    .bind(&id_or_no)
    .fetch_optional(&mut **txn)
    .await;
    match row {
        Ok(Some(r)) => ApiResponse::success(build_row(&r), "查询成功"),
        Ok(None) => ApiResponse::from(TopemsError::NotFound("供应商不存在".to_string())),
        Err(e) => {
            tracing::error!("供应商可用性查询失败: {}", e);
            ApiResponse::from(TopemsError::internal("供应商可用性查询失败", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_cannot_order() {
        assert!(!status_usable("inactive"));
        assert!(status_usable("active"));
    }

    #[test]
    fn level_follows_blockers_first() {
        assert_eq!(readiness_level(1, 3), "blocked");
        assert_eq!(readiness_level(0, 2), "watch");
        assert_eq!(readiness_level(0, 0), "ready");
    }

    #[test]
    fn empty_supplier_is_blocked_by_materials() {
        let issues = row_issues("active", 0, 0, 2, 0, 4);
        assert!(issues
            .iter()
            .any(|i| i.key == "materials" && i.severity == "block"));
    }

    #[test]
    fn priced_materials_pass_but_no_cert_warns() {
        let issues = row_issues("active", 3, 3, 0, 0, 1);
        assert!(issues.iter().all(|i| i.severity == "warn"));
        assert!(issues.iter().any(|i| i.key == "certificate"));
    }

    #[test]
    fn stale_freeze_is_only_a_warning() {
        // 下单拦截只看主档 status（material_order::block_reason），
        // 冻结记录没释放但主档 active 是状态不自洽，不是死路
        let issues = row_issues("active", 3, 3, 1, 1, 0);
        assert!(issues
            .iter()
            .any(|i| i.key == "frozen" && i.severity == "warn"));
        assert!(issues.iter().all(|i| i.severity == "warn"));
    }

    #[test]
    fn inactive_does_not_repeat_freeze_noise() {
        let issues = row_issues("inactive", 3, 3, 1, 1, 2);
        assert!(issues
            .iter()
            .any(|i| i.key == "status" && i.severity == "block"));
        assert!(!issues.iter().any(|i| i.key == "frozen"));
    }

    #[test]
    fn hint_leads_with_blocked() {
        assert!(readiness_hint(10, 7, 3).contains('3'));
        assert!(readiness_hint(10, 10, 0).contains("没有卡住"));
        assert!(readiness_hint(0, 0, 0).contains("还没有"));
    }
}
