//! 配额分单批次核对（T83）。
//!
//! T82 把配额拆成了订单，但"拆完之后没人盯着"：订单可能被终止、明细被改、甚至整张被删，
//! 而批次上的计划量不会自己变。这里把批次与每行计划量落成实体（T83 迁移），
//! 并提供三个只读/轻写动作：
//! - 列表：每个批次一行，带计划量、订单实下量与差异行数
//! - 明细：每行供应商的计划量 vs 订单实下量、订单状态
//! - 核对：把批次状态刷成 verified（一致）或 mismatch（有差异），把差异留在台账上
//!
//! 判定口径：实下量与计划量差 > 0.0005 视为差异；订单不存在或已删除视为缺单。
//! 订单状态（草稿/已终止等）只做展示，不参与是否一致 —— 终止的订单数量没变，
//! 但"少下了"才是要人处理的事，靠数量比。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::{count_i64, count_usize};
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 数量容差：numeric(15,3) 下 0.0005 以内算相等。
const QTY_EPSILON: f64 = 0.0005;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/allocation-batches", get(list_batches))
        .route("/allocation-batches/{id}", get(batch_detail))
        .route("/allocation-batches/{id}/verify", post(verify_batch))
}

/// 单行结论：一致 / 少下 / 多下 / 缺单。
#[must_use]
pub fn line_state(planned: f64, actual: Option<f64>, order_missing: bool) -> &'static str {
    if order_missing {
        return "missing";
    }
    let Some(actual) = actual else {
        return "missing";
    };
    let diff = actual - planned;
    if diff.abs() <= QTY_EPSILON {
        "ok"
    } else if diff < 0.0 {
        "short"
    } else {
        "over"
    }
}

#[must_use]
pub fn is_mismatch(state: &str) -> bool {
    state != "ok"
}

/// 批次结论：有差异就是 mismatch，否则 verified。
#[must_use]
pub fn batch_verdict(mismatch_count: usize) -> &'static str {
    if mismatch_count == 0 {
        "verified"
    } else {
        "mismatch"
    }
}

#[must_use]
pub fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[derive(Debug, Deserialize)]
pub struct BatchListQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchRow {
    pub id: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub requested_quantity: f64,
    pub total_quota: Option<f64>,
    pub status: String,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub verified_at: Option<DateTime<Utc>>,
    pub line_count: i64,
    pub planned_quantity: f64,
    pub actual_quantity: f64,
    pub mismatch_count: i64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/allocation-batches",
    responses(
        (status = 200, description = "配额分单批次列表", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn list_batches(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<BatchListQuery>,
) -> ApiResponse<Vec<BatchRow>> {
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
    let limit = query.limit.unwrap_or(30).clamp(1, 200);

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT b.id,
               b.material_code,
               b.material_name,
               b.requested_quantity::float8 AS requested_quantity,
               b.total_quota::float8 AS total_quota,
               b.status,
               b.note,
               b.created_at,
               b.verified_at,
               COUNT(l.id)::bigint AS line_count,
               COALESCE(SUM(l.planned_quantity), 0)::float8 AS planned_quantity,
               COALESCE(SUM(
                   (SELECT COALESCE(SUM(i.quantity), 0)::float8
                      FROM scm.purchase_order_items i
                      JOIN scm.purchase_orders o
                        ON o.id = i.order_id AND o.deleted_at IS NULL
                     WHERE i.order_id = l.order_id AND i.deleted_at IS NULL)
               ), 0)::float8 AS actual_quantity,
               COUNT(l.id) FILTER (
                   WHERE l.order_id IS NULL
                      OR ABS(
                          (SELECT COALESCE(SUM(i2.quantity), 0)::float8
                             FROM scm.purchase_order_items i2
                             JOIN scm.purchase_orders o2
                               ON o2.id = i2.order_id AND o2.deleted_at IS NULL
                            WHERE i2.order_id = l.order_id AND i2.deleted_at IS NULL)
                          - l.planned_quantity
                      ) > 0.0005
               )::bigint AS mismatch_count
        FROM scm.quota_allocation_batches b
        LEFT JOIN scm.quota_allocation_lines l ON l.batch_id = b.id
        WHERE b.tenant_id = $1::uuid
        GROUP BY b.id, b.material_code, b.material_name, b.requested_quantity,
                 b.total_quota, b.status, b.note, b.created_at, b.verified_at
        ORDER BY b.created_at DESC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(limit)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取配额分单批次失败: {}", e);
            return ApiResponse::server_error("读取配额分单批次失败");
        }
    };

    let out = rows
        .into_iter()
        .map(|r| BatchRow {
            id: r.try_get("id").unwrap_or_else(|_| Uuid::nil()),
            material_code: r.try_get("material_code").unwrap_or_default(),
            material_name: r.try_get("material_name").unwrap_or_default(),
            requested_quantity: round3(r.try_get("requested_quantity").unwrap_or(0.0)),
            total_quota: r.try_get("total_quota").ok().flatten(),
            status: r.try_get("status").unwrap_or_else(|_| "draft".to_string()),
            note: r.try_get("note").ok().flatten(),
            created_at: r
                .try_get::<DateTime<Utc>, _>("created_at")
                .unwrap_or_else(|_| Utc::now()),
            verified_at: r.try_get("verified_at").ok().flatten(),
            line_count: r.try_get("line_count").unwrap_or(0),
            planned_quantity: round3(r.try_get("planned_quantity").unwrap_or(0.0)),
            actual_quantity: round3(r.try_get("actual_quantity").unwrap_or(0.0)),
            mismatch_count: r.try_get("mismatch_count").unwrap_or(0),
        })
        .collect();
    ApiResponse::success(out, "ok")
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchLine {
    pub id: Uuid,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: String,
    pub quota_percentage: Option<f64>,
    pub planned_quantity: f64,
    pub order_id: Option<Uuid>,
    pub order_number: Option<String>,
    pub order_status: Option<String>,
    pub actual_quantity: Option<f64>,
    pub delta: Option<f64>,
    pub state: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDetail {
    pub batch: BatchRow,
    pub lines: Vec<BatchLine>,
}

async fn load_batch(
    conn: &mut sqlx::PgConnection,
    id: Uuid,
    tenant: Uuid,
) -> Result<Option<BatchDetail>, TopemsError> {
    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT b.id,
               b.material_code,
               b.material_name,
               b.requested_quantity::float8 AS requested_quantity,
               b.total_quota::float8 AS total_quota,
               b.status,
               b.note,
               b.created_at,
               b.verified_at
        FROM scm.quota_allocation_batches b
        WHERE b.id = $1 AND b.tenant_id = $2::uuid
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| TopemsError::internal("读取配额分单批次失败", e))?;

    let Some(head) = head else {
        return Ok(None);
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT l.id,
               l.supplier_id,
               COALESCE(NULLIF(l.supplier_name, ''), '未知供应商') AS supplier_name,
               l.quota_percentage::float8 AS quota_percentage,
               l.planned_quantity::float8 AS planned_quantity,
               l.order_id,
               COALESCE(l.order_number, o.po_no) AS order_number,
               o.status AS order_status,
               (SELECT COALESCE(SUM(i.quantity), 0)::float8
                  FROM scm.purchase_order_items i
                 WHERE i.order_id = o.id AND i.deleted_at IS NULL) AS actual_quantity,
               (o.id IS NULL) AS order_missing
        FROM scm.quota_allocation_lines l
        LEFT JOIN scm.purchase_orders o ON o.id = l.order_id AND o.deleted_at IS NULL
        WHERE l.batch_id = $1
        ORDER BY l.quota_percentage DESC NULLS LAST, l.created_at
        "#
    ))
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| TopemsError::internal("读取配额分单明细失败", e))?;

    let mut lines = Vec::with_capacity(rows.len());
    let mut mismatch_count = 0i64;
    let mut planned_total = 0.0;
    let mut actual_total = 0.0;
    for r in rows {
        let planned: f64 = r.try_get("planned_quantity").unwrap_or(0.0);
        let missing: bool = r.try_get("order_missing").unwrap_or(true);
        let actual: Option<f64> = r.try_get("actual_quantity").ok().flatten();
        let state = line_state(planned, actual, missing).to_string();
        if is_mismatch(&state) {
            mismatch_count += 1;
        }
        planned_total += planned;
        actual_total += actual.unwrap_or(0.0);
        lines.push(BatchLine {
            id: r.try_get("id").unwrap_or_else(|_| Uuid::nil()),
            supplier_id: r.try_get("supplier_id").ok().flatten(),
            supplier_name: r.try_get("supplier_name").unwrap_or_default(),
            quota_percentage: r.try_get("quota_percentage").ok().flatten(),
            planned_quantity: round3(planned),
            order_id: r.try_get("order_id").ok().flatten(),
            order_number: r.try_get("order_number").ok().flatten(),
            order_status: r.try_get("order_status").ok().flatten(),
            actual_quantity: actual.map(round3),
            delta: actual.map(|a| round3(a - planned)),
            state,
        });
    }

    let batch = BatchRow {
        id: head.try_get("id").unwrap_or_else(|_| id),
        material_code: head.try_get("material_code").unwrap_or_default(),
        material_name: head.try_get("material_name").unwrap_or_default(),
        requested_quantity: round3(head.try_get("requested_quantity").unwrap_or(0.0)),
        total_quota: head.try_get("total_quota").ok().flatten(),
        status: head
            .try_get("status")
            .unwrap_or_else(|_| "draft".to_string()),
        note: head.try_get("note").ok().flatten(),
        created_at: head
            .try_get::<DateTime<Utc>, _>("created_at")
            .unwrap_or_else(|_| Utc::now()),
        verified_at: head.try_get("verified_at").ok().flatten(),
        line_count: count_i64(lines.len()),
        planned_quantity: round3(planned_total),
        actual_quantity: round3(actual_total),
        mismatch_count,
    };
    Ok(Some(BatchDetail { batch, lines }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/allocation-batches/{id}",
    params(("id" = uuid::Uuid, Path, description = "批次 ID")),
    responses(
        (status = 200, description = "配额分单批次明细", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn batch_detail(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<BatchDetail> {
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
    match load_batch(&mut **txn, id, tenant).await {
        Ok(Some(detail)) => ApiResponse::success(detail, "ok"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "配额分单批次不存在".to_string(),
        )),
        Err(e) => ApiResponse::from(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/allocation-batches/{id}/verify",
    params(("id" = uuid::Uuid, Path, description = "批次 ID")),
    responses(
        (status = 200, description = "按计划量核对实下量", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn verify_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<BatchDetail> {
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

    let detail = match load_batch(&mut **txn, id, tenant).await {
        Ok(Some(detail)) => detail,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "配额分单批次不存在".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(e),
    };

    let verdict = batch_verdict(count_usize(detail.batch.mismatch_count));
    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.quota_allocation_batches
           SET status = $2,
               verified_at = $3,
               updated_at = $3
         WHERE id = $1 AND tenant_id = $4::uuid
        "#
    ))
    .bind(id)
    .bind(verdict)
    .bind(Utc::now())
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    if let Err(e) = updated {
        tracing::error!("刷新配额分单批次状态失败: id={}, err={}", id, e);
        return ApiResponse::from(TopemsError::internal("刷新配额分单批次状态失败", e));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("配额分单核对事务提交失败: {}", e);
            return ApiResponse::server_error("配额分单核对事务提交失败");
        }
    }

    let mut detail = detail;
    detail.batch.status = verdict.to_string();

    let message = if verdict == "verified" {
        "核对通过：各供应商实下数量与计划一致"
    } else {
        "核对发现差异：数量不一致或缺单，差异已标记"
    };
    ApiResponse::success(detail, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_state_classifies_short_over_and_ok() {
        assert_eq!(line_state(100.0, Some(100.0), false), "ok");
        assert_eq!(line_state(100.0, Some(99.9996), false), "ok");
        assert_eq!(line_state(100.0, Some(80.0), false), "short");
        assert_eq!(line_state(100.0, Some(120.0), false), "over");
    }

    #[test]
    fn missing_order_beats_quantity_comparison() {
        assert_eq!(line_state(100.0, Some(100.0), true), "missing");
        assert_eq!(line_state(100.0, None, false), "missing");
        assert!(is_mismatch("missing"));
        assert!(!is_mismatch("ok"));
    }

    #[test]
    fn verdict_follows_mismatch_count() {
        assert_eq!(batch_verdict(0), "verified");
        assert_eq!(batch_verdict(2), "mismatch");
    }

    #[test]
    fn round3_trims_float_noise() {
        assert!((round3(1000.0000001) - 1000.0).abs() < 1e-9);
        assert!((round3(396.3999999) - 396.4).abs() < 1e-9);
    }
}
