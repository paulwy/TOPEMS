//! 来料检验数据一致性体检（T75）。
//!
//! T72 质检入库、T74 不合格处置都靠"检验单数量 → 生成入库单 → 写库存"这条链路，
//! 但 `update_inspection` 一直允许无条件改合格/不合格数量：一旦单据已经入库，
//! 再把不合格数量从 8 改成 5，检验单和库存、入库单就对不上了，而且没人发现。
//!
//! 这里做三件事：
//! 1. `detect_issues` 纯函数把一张检验单的所有矛盾列出来（数量溢出、状态与数量不符、
//!    让步接收没生成入库单、退货却又有入库单……）；
//! 2. `GET /incoming-inspections/consistency` 全量扫描，给前端一张体检表；
//! 3. `POST /incoming-inspections/{id}/consistency-fix` 只修能安全自愈的两类
//!    （数量溢出裁剪、状态按数量重算），其余标成需要人工处理，不擅自动库存。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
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
use crate::shared::permission::{
    check_permission, check_scm_code, require_tenant_bind, ModulePermission,
};

/// 体检能发现的矛盾类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsistencyIssue {
    /// 合格 + 不合格 > 检验数量
    QtyOverflow,
    /// 状态与数量互相矛盾（passed 却不合格数 > 0、failed 却不合格数 = 0 等）
    StatusQtyMismatch,
    /// 让步接收但没有生成入库单
    ConcessionWithoutInbound,
    /// 让步接收的入库数量 ≠ 不合格数量（库存已经落账，改不了，只能人工核）
    ConcessionQtyDrift,
    /// 退货 / 报废却挂着入库单
    DisposedWithInbound,
    /// 写了处置结论但状态不是 failed
    DisposedNotFailed,
    /// 不是合格单、也不是让步接收，却有入库单
    InboundOnNotPassed,
}

impl ConsistencyIssue {
    pub fn code(self) -> &'static str {
        match self {
            Self::QtyOverflow => "qty_overflow",
            Self::StatusQtyMismatch => "status_qty_mismatch",
            Self::ConcessionWithoutInbound => "concession_without_inbound",
            Self::ConcessionQtyDrift => "concession_qty_drift",
            Self::DisposedWithInbound => "disposed_with_inbound",
            Self::DisposedNotFailed => "disposed_not_failed",
            Self::InboundOnNotPassed => "inbound_on_not_passed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::QtyOverflow => "合格数与不合格数之和超过检验数量",
            Self::StatusQtyMismatch => "检验状态与数量不一致",
            Self::ConcessionWithoutInbound => "让步接收未生成入库单",
            Self::ConcessionQtyDrift => "让步接收数量与入库数量不一致",
            Self::DisposedWithInbound => "退货/报废单据却挂着入库单",
            Self::DisposedNotFailed => "已处置但状态不是不合格",
            Self::InboundOnNotPassed => "未判合格的单据挂了入库单",
        }
    }

    pub fn severity(self) -> &'static str {
        match self {
            Self::QtyOverflow | Self::ConcessionQtyDrift => "high",
            Self::ConcessionWithoutInbound
            | Self::DisposedWithInbound
            | Self::InboundOnNotPassed => "high",
            Self::StatusQtyMismatch | Self::DisposedNotFailed => "medium",
        }
    }

    /// 能不能在不碰库存的前提下自愈。
    pub fn fixable(self) -> bool {
        matches!(self, Self::QtyOverflow | Self::StatusQtyMismatch)
    }

    pub fn fix_hint(self) -> Option<&'static str> {
        match self {
            Self::QtyOverflow => Some("按检验数量裁剪不合格数，多出的部分回补合格数"),
            Self::StatusQtyMismatch => Some("按合格/不合格数量重算检验状态"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InspectionSnapshot {
    pub status: String,
    pub inspected: f64,
    pub passed: f64,
    pub failed: f64,
    pub disposition: Option<String>,
    pub inbound_number: Option<String>,
    pub inbound_quantity: Option<f64>,
}

const EPSILON: f64 = 1e-6;

/// 一张检验单的全部矛盾点。口径与 `inspection_pass` / `inspection_fail` / 处置模块保持一致。
pub fn detect_issues(snapshot: &InspectionSnapshot) -> Vec<ConsistencyIssue> {
    let mut issues = Vec::new();
    let total = snapshot.passed + snapshot.failed;
    if total > snapshot.inspected + EPSILON {
        issues.push(ConsistencyIssue::QtyOverflow);
    }

    let status = snapshot.status.as_str();
    let mismatched = match status {
        "passed" => snapshot.failed > EPSILON,
        "failed" => snapshot.failed <= EPSILON,
        "pending" => snapshot.passed > EPSILON || snapshot.failed > EPSILON,
        _ => false,
    };
    if mismatched {
        issues.push(ConsistencyIssue::StatusQtyMismatch);
    }

    if let Some(disposition) = snapshot.disposition.as_deref() {
        if disposition == "accept" {
            if snapshot.inbound_number.is_none() {
                issues.push(ConsistencyIssue::ConcessionWithoutInbound);
            } else if let Some(qty) = snapshot.inbound_quantity {
                if (qty - snapshot.failed).abs() > EPSILON {
                    issues.push(ConsistencyIssue::ConcessionQtyDrift);
                }
            }
        } else if snapshot.inbound_number.is_some() {
            issues.push(ConsistencyIssue::DisposedWithInbound);
        }
        if status != "failed" {
            issues.push(ConsistencyIssue::DisposedNotFailed);
        }
    } else if snapshot.inbound_number.is_some() && status != "passed" {
        issues.push(ConsistencyIssue::InboundOnNotPassed);
    }

    issues
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/incoming-inspections/consistency",
            get(consistency_overview),
        )
        .route(
            "/incoming-inspections/{id}/consistency-fix",
            post(consistency_fix),
        )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencySummary {
    pub total_inspections: usize,
    pub issue_inspections: usize,
    pub issue_count: usize,
    pub high_severity: usize,
    pub fixable: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyItem {
    pub id: String,
    pub inspection_number: String,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub status: String,
    pub inspected_quantity: f64,
    pub passed_quantity: f64,
    pub failed_quantity: f64,
    pub disposition_type: Option<String>,
    pub inbound_order_number: Option<String>,
    pub inbound_quantity: Option<f64>,
    pub issue_code: String,
    pub issue_label: String,
    pub severity: String,
    pub fixable: bool,
    pub fix_hint: Option<String>,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyOverview {
    pub summary: ConsistencySummary,
    pub items: Vec<ConsistencyItem>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsistencyFixResult {
    pub inspection_id: String,
    pub inspection_number: String,
    pub before_status: String,
    pub after_status: String,
    pub before_passed: f64,
    pub after_passed: f64,
    pub before_failed: f64,
    pub after_failed: f64,
    pub fixed: Vec<String>,
    pub message: String,
}

fn issue_message(issue: ConsistencyIssue, snapshot: &InspectionSnapshot) -> String {
    match issue {
        ConsistencyIssue::QtyOverflow => format!(
            "检验 {} / 合格 {} / 不合格 {}，合格+不合格超出检验数 {}",
            snapshot.inspected,
            snapshot.passed,
            snapshot.failed,
            snapshot.passed + snapshot.failed - snapshot.inspected
        ),
        ConsistencyIssue::StatusQtyMismatch => format!(
            "状态 {} 但合格 {} / 不合格 {}",
            snapshot.status, snapshot.passed, snapshot.failed
        ),
        ConsistencyIssue::ConcessionWithoutInbound => {
            "处置是让步接收，但没有生成入库单，库存少记一笔".to_string()
        }
        ConsistencyIssue::ConcessionQtyDrift => format!(
            "让步接收不合格 {}，实际入库 {}",
            snapshot.failed,
            snapshot.inbound_quantity.unwrap_or(0.0)
        ),
        ConsistencyIssue::DisposedWithInbound => {
            "处置是退货/报废，货没退也没报废却已入库".to_string()
        }
        ConsistencyIssue::DisposedNotFailed => {
            format!("已处置 {} 但状态是 {}", snapshot.status, snapshot.status)
        }
        ConsistencyIssue::InboundOnNotPassed => {
            "单据没判合格，却已经有入库单，库存可能提前落账".to_string()
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/incoming-inspections/consistency",
    responses(
        (status = 200, description = "检验单一致性体检", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn consistency_overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ConsistencyOverview> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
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
            tracing::error!("建立检验体检作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    // 入库数量挂在入库单快照上（total_quantity），按单号左连
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT i.id, i.inspection_number, i.material_code, i.material_name, i.status, \
                i.inspected_quantity::float8 AS inspected_quantity, \
                i.passed_quantity::float8 AS passed_quantity, \
                i.failed_quantity::float8 AS failed_quantity, \
                i.disposition_type, i.inbound_order_number, \
                s.total_quantity::float8 AS inbound_quantity \
         FROM scm.incoming_inspections i \
         LEFT JOIN scm.wms_inbound_order_snapshots s \
                ON s.order_number = i.inbound_order_number \
               AND s.deleted_at IS NULL \
         WHERE i.tenant_id = $1::uuid AND i.deleted_at IS NULL \
         ORDER BY i.created_at DESC \
         LIMIT 1000"
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("检验一致性扫描失败: {}", e);
            return ApiResponse::from(TopemsError::internal("检验一致性扫描失败", e));
        }
    };

    let total = rows.len();
    let mut items = Vec::new();
    let mut high = 0usize;
    let mut fixable = 0usize;
    let mut issue_inspections = 0usize;

    for row in &rows {
        let snapshot = InspectionSnapshot {
            status: row.try_get::<String, _>("status").unwrap_or_default(),
            inspected: row.try_get("inspected_quantity").unwrap_or(0.0),
            passed: row.try_get("passed_quantity").unwrap_or(0.0),
            failed: row.try_get("failed_quantity").unwrap_or(0.0),
            disposition: row.try_get("disposition_type").ok(),
            inbound_number: row.try_get("inbound_order_number").ok(),
            inbound_quantity: row.try_get("inbound_quantity").ok().flatten(),
        };
        let issues = detect_issues(&snapshot);
        if issues.is_empty() {
            continue;
        }
        issue_inspections += 1;
        for issue in issues {
            if issue.severity() == "high" {
                high += 1;
            }
            // 已经生成入库单的，数量是库存凭证，自动修复会被后端拦下，不标成可修
            let auto_fixable = issue.fixable() && snapshot.inbound_number.is_none();
            if auto_fixable {
                fixable += 1;
            }
            items.push(ConsistencyItem {
                id: row
                    .try_get::<Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                inspection_number: row
                    .try_get::<String, _>("inspection_number")
                    .unwrap_or_default(),
                material_code: row.try_get("material_code").ok(),
                material_name: row.try_get("material_name").ok(),
                status: snapshot.status.clone(),
                inspected_quantity: snapshot.inspected,
                passed_quantity: snapshot.passed,
                failed_quantity: snapshot.failed,
                disposition_type: snapshot.disposition.clone(),
                inbound_order_number: snapshot.inbound_number.clone(),
                inbound_quantity: snapshot.inbound_quantity,
                issue_code: issue.code().to_string(),
                issue_label: issue.label().to_string(),
                severity: issue.severity().to_string(),
                fixable: auto_fixable,
                fix_hint: issue.fix_hint().map(str::to_string),
                message: issue_message(issue, &snapshot),
            });
        }
    }

    let issue_count = items.len();
    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        ConsistencyOverview {
            summary: ConsistencySummary {
                total_inspections: total,
                issue_inspections,
                issue_count,
                high_severity: high,
                fixable,
            },
            items,
        },
        "检验一致性体检完成",
    )
}

/// 按数量重算状态，和 `inspection_pass` / `inspection_fail` 的落库口径一致。
pub fn recalculate_status(passed: f64, failed: f64) -> &'static str {
    if failed > EPSILON {
        "failed"
    } else if passed > EPSILON {
        "passed"
    } else {
        "pending"
    }
}

/// 数量溢出时把不合格数裁到剩余可分配数量，多出来的记回合格数（不动库存）。
pub fn clamp_quantities(inspected: f64, passed: f64, failed: f64) -> (f64, f64) {
    let passed = passed.clamp(0.0, inspected.max(0.0));
    let remain = (inspected - passed).max(0.0);
    let failed = failed.clamp(0.0, remain);
    (passed, failed)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-inspections/{id}/consistency-fix",
    params(("id" = uuid::Uuid, Path, description = "检验单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "检验单不一致修复", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn consistency_fix(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_body): Json<serde_json::Value>,
) -> ApiResponse<ConsistencyFixResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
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

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立检验体检作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, inspection_number, status, \
                inspected_quantity::float8 AS inspected_quantity, \
                passed_quantity::float8 AS passed_quantity, \
                failed_quantity::float8 AS failed_quantity, \
                disposition_type, inbound_order_number \
         FROM scm.incoming_inspections \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("检验记录不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询检验记录失败", e)),
    };

    let before_status: String = row.try_get("status").unwrap_or_default();
    let inspected: f64 = row.try_get("inspected_quantity").unwrap_or(0.0);
    let before_passed: f64 = row.try_get("passed_quantity").unwrap_or(0.0);
    let before_failed: f64 = row.try_get("failed_quantity").unwrap_or(0.0);
    let disposition: Option<String> = row.try_get("disposition_type").ok();
    let inbound_number: Option<String> = row.try_get("inbound_order_number").ok();
    let inspection_number: String = row.try_get("inspection_number").unwrap_or_default();

    let snapshot = InspectionSnapshot {
        status: before_status.clone(),
        inspected,
        passed: before_passed,
        failed: before_failed,
        disposition: disposition.clone(),
        inbound_number: inbound_number.clone(),
        inbound_quantity: None,
    };
    let issues = detect_issues(&snapshot);
    let auto_issues: Vec<ConsistencyIssue> =
        issues.iter().copied().filter(|i| i.fixable()).collect();
    if auto_issues.is_empty() {
        let hint = if issues.is_empty() {
            "这张单据没有发现一致性问题".to_string()
        } else {
            "该单据的问题涉及库存，无法自动修复，需要人工核对".to_string()
        };
        drop(scope);
        if let Some(t) = guard.take() {
            let _ = t.commit().await;
        }
        return ApiResponse::success(
            ConsistencyFixResult {
                inspection_id: id.to_string(),
                inspection_number,
                before_status,
                after_status: snapshot.status.clone(),
                before_passed,
                after_passed: before_passed,
                before_failed,
                after_failed: before_failed,
                fixed: Vec::new(),
                message: hint,
            },
            "未执行自动修复",
        );
    }

    // 已经有入库单的，数量就是库存凭证，不允许改数
    if inbound_number.is_some() {
        drop(scope);
        if let Some(t) = guard.take() {
            let _ = t.commit().await;
        }
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该检验单已经生成入库单，数量已落账，不能自动改数；请按退货/让步流程处理".to_string(),
        ));
    }

    let (after_passed, after_failed) = clamp_quantities(inspected, before_passed, before_failed);
    let after_status = recalculate_status(after_passed, after_failed).to_string();
    let now = Utc::now().naive_utc();

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_inspections \
         SET passed_quantity = $2, failed_quantity = $3, status = $4, updated_at = $5 \
         WHERE id = $1 AND tenant_id = $6::uuid"
    ))
    .bind(id)
    .bind(after_passed)
    .bind(after_failed)
    .bind(&after_status)
    .bind(now)
    .bind(tenant)
    .execute(&mut scope)
    .await;

    if let Err(e) = updated {
        tracing::error!("检验一致性修复失败: {}", e);
        return ApiResponse::from(TopemsError::internal("检验一致性修复失败", e));
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        ConsistencyFixResult {
            inspection_id: id.to_string(),
            inspection_number,
            before_status,
            after_status,
            before_passed,
            after_passed,
            before_failed,
            after_failed,
            fixed: auto_issues.iter().map(|i| i.code().to_string()).collect(),
            message: "已按检验数量与合格/不合格数重算并落库".to_string(),
        },
        "检验单已修复",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(
        status: &str,
        inspected: f64,
        passed: f64,
        failed: f64,
        disposition: Option<&str>,
        inbound: Option<&str>,
        inbound_qty: Option<f64>,
    ) -> InspectionSnapshot {
        InspectionSnapshot {
            status: status.to_string(),
            inspected,
            passed,
            failed,
            disposition: disposition.map(str::to_string),
            inbound_number: inbound.map(str::to_string),
            inbound_quantity: inbound_qty,
        }
    }

    #[test]
    fn clean_single_passes_without_issue() {
        assert!(detect_issues(&snap("pending", 10.0, 0.0, 0.0, None, None, None)).is_empty());
        assert!(detect_issues(&snap(
            "passed",
            10.0,
            10.0,
            0.0,
            None,
            Some("INB-QC-1"),
            Some(10.0)
        ))
        .is_empty());
        assert!(
            detect_issues(&snap("failed", 10.0, 2.0, 8.0, Some("return"), None, None)).is_empty()
        );
        assert!(detect_issues(&snap(
            "failed",
            10.0,
            0.0,
            10.0,
            Some("accept"),
            Some("INB-NC-1"),
            Some(10.0)
        ))
        .is_empty());
    }

    #[test]
    fn quantity_overflow_is_fixable_high() {
        let issues = detect_issues(&snap("failed", 6.0, 4.0, 5.0, None, None, None));
        assert!(issues.contains(&ConsistencyIssue::QtyOverflow));
        assert!(ConsistencyIssue::QtyOverflow.fixable());
        assert_eq!(ConsistencyIssue::QtyOverflow.severity(), "high");
    }

    #[test]
    fn status_and_quantity_mismatch_detected() {
        let issues = detect_issues(&snap("passed", 10.0, 8.0, 2.0, None, None, None));
        assert!(issues.contains(&ConsistencyIssue::StatusQtyMismatch));
        assert!(
            detect_issues(&snap("failed", 10.0, 10.0, 0.0, None, None, None))
                .contains(&ConsistencyIssue::StatusQtyMismatch)
        );
        assert!(
            detect_issues(&snap("pending", 10.0, 3.0, 0.0, None, None, None))
                .contains(&ConsistencyIssue::StatusQtyMismatch)
        );
    }

    #[test]
    fn concession_gaps_are_flagged() {
        let no_inbound =
            detect_issues(&snap("failed", 10.0, 0.0, 10.0, Some("accept"), None, None));
        assert!(no_inbound.contains(&ConsistencyIssue::ConcessionWithoutInbound));
        assert!(!ConsistencyIssue::ConcessionWithoutInbound.fixable());

        let drift = detect_issues(&snap(
            "failed",
            10.0,
            0.0,
            10.0,
            Some("accept"),
            Some("INB-NC-1"),
            Some(7.0),
        ));
        assert!(drift.contains(&ConsistencyIssue::ConcessionQtyDrift));
        assert_eq!(ConsistencyIssue::ConcessionQtyDrift.severity(), "high");
    }

    #[test]
    fn contradictory_dispositions_are_flagged() {
        assert!(detect_issues(&snap(
            "failed",
            10.0,
            0.0,
            10.0,
            Some("return"),
            Some("INB-NC-1"),
            Some(10.0)
        ))
        .contains(&ConsistencyIssue::DisposedWithInbound));
        assert!(
            detect_issues(&snap("passed", 10.0, 10.0, 0.0, Some("scrap"), None, None))
                .contains(&ConsistencyIssue::DisposedNotFailed)
        );
        assert!(detect_issues(&snap(
            "failed",
            10.0,
            0.0,
            10.0,
            None,
            Some("INB-QC-1"),
            Some(10.0)
        ))
        .contains(&ConsistencyIssue::InboundOnNotPassed));
    }

    #[test]
    fn clamp_keeps_sums_within_inspected() {
        assert_eq!(clamp_quantities(6.0, 4.0, 5.0), (4.0, 2.0));
        assert_eq!(clamp_quantities(10.0, 12.0, 3.0), (10.0, 0.0));
        assert_eq!(clamp_quantities(10.0, 0.0, 8.0), (0.0, 8.0));
    }

    #[test]
    fn status_recalculation_follows_quantities() {
        assert_eq!(recalculate_status(0.0, 0.0), "pending");
        assert_eq!(recalculate_status(10.0, 0.0), "passed");
        assert_eq!(recalculate_status(0.0, 3.0), "failed");
        assert_eq!(recalculate_status(2.0, 8.0), "failed");
    }
}
