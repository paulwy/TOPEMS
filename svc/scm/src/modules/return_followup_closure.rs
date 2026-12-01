//! 补发到货后的闭环（T80）。
//!
//! T79 把补发做成了带单号的到货通知，但处置单只能停在 pending：货到了、检验也
//! 合格了，没有人把它收口，"待到货"会一直挂着，补发到底有没有补齐说不清。
//!
//! 本模块给补发收尾：
//! - 检验合格 / 让步接收时自动闭环（写实收数量与差异，随检验同一事务提交）；
//! - 体检出所有还挂着的补发，按"待收货 / 待检验 / 检验中 / 可闭环 / 补发不合格"
//!   分类，可一键闭环；
//! - 补发不合格不能闭环，要另走退货或扣款，页面直接给出下一步。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::post,
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 补发挂着多久算异常（天）
pub const STALE_DAYS: i64 = 30;

pub fn state_label(state: &str) -> &'static str {
    match state {
        "waiting" => "待收货",
        "stale" => "久未到货",
        "arrived" => "待检验",
        "inspecting" => "检验中",
        "closable" => "可闭环",
        "rejected" => "补发不合格",
        _ => "待核对",
    }
}

pub fn state_action(state: &str) -> &'static str {
    match state {
        "waiting" => "等供应商发货",
        "stale" => "联系供应商确认补发进度",
        "arrived" => "去来料检验建单",
        "inspecting" => "等检验结果",
        "closable" => "点击闭环，回填实收数量",
        "rejected" => "补发不合格，改走退货或质量扣款",
        _ => "核对补发通知是否丢失",
    }
}

/// 补发处在哪一步：通知没到 / 到了没检 / 检了没结论 / 可以收口。
#[must_use]
pub fn closure_state(
    notice_status: Option<&str>,
    inspection_status: Option<&str>,
    disposition_type: Option<&str>,
    waiting_days: i64,
) -> &'static str {
    let Some(notice_status) = notice_status else {
        return "missing";
    };
    match notice_status {
        "pending" => {
            if waiting_days > STALE_DAYS {
                "stale"
            } else {
                "waiting"
            }
        }
        _ => match inspection_status {
            None => "arrived",
            Some("pending") => "inspecting",
            Some("passed") => "closable",
            // 不合格但让步收下，货其实已经补齐了
            Some(_) if disposition_type == Some("accept") => "closable",
            Some(_) if disposition_type == Some("return") => "rejected",
            Some(_) => "inspecting",
        },
    }
}

#[must_use]
pub fn can_close(state: &str) -> bool {
    state == "closable"
}

/// 差异 = 应补 - 实收，正数表示还欠货。
#[must_use]
pub fn variance(quantity: f64, received: f64) -> f64 {
    ((quantity - received) * 1000.0).round() / 1000.0
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/return-followups/closure-overview",
            axum::routing::get(overview),
        )
        .route("/return-followups/{id}/complete", post(complete_followup))
        .route("/return-followups/close-ready", post(close_ready))
}

// ---------------------------------------------------------------------------
// 自动闭环：检验合格 / 让步接收时调用，与检验同一事务
// ---------------------------------------------------------------------------

/// 检验合格 → 补发闭环。返回被闭环的处置单号（没命中返回 None）。
pub async fn close_by_notice(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
    notice_id: Uuid,
    received: f64,
    now: DateTime<Utc>,
) -> Option<String> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_return_followups \
         SET status = 'done', received_quantity = $3, \
             variance_quantity = quantity - $3, completed_at = $4, updated_at = $4 \
         WHERE tenant_id = $1::uuid AND notice_id = $2 AND status = 'pending' \
           AND followup_type = 'replacement' AND deleted_at IS NULL \
         RETURNING followup_number"
    ))
    .bind(tenant)
    .bind(notice_id)
    .bind(received)
    .bind(now)
    .fetch_optional(&mut *scope)
    .await;

    match row {
        Ok(row) => row.and_then(|r| r.try_get::<String, _>("followup_number").ok()),
        Err(e) => {
            tracing::warn!("检验合格后闭环补发失败: notice_id={}, err={}", notice_id, e);
            None
        }
    }
}

/// 同上，给还在用裸连接的检验入口用。
pub async fn close_by_notice_conn(
    conn: &mut PgConnection,
    tenant: Uuid,
    notice_id: Uuid,
    received: f64,
    now: DateTime<Utc>,
) -> Option<String> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_return_followups \
         SET status = 'done', received_quantity = $3, \
             variance_quantity = quantity - $3, completed_at = $4, updated_at = $4 \
         WHERE tenant_id = $1::uuid AND notice_id = $2 AND status = 'pending' \
           AND followup_type = 'replacement' AND deleted_at IS NULL \
         RETURNING followup_number"
    ))
    .bind(tenant)
    .bind(notice_id)
    .bind(received)
    .bind(now)
    .fetch_optional(&mut *conn)
    .await;

    match row {
        Ok(row) => row.and_then(|r| r.try_get::<String, _>("followup_number").ok()),
        Err(e) => {
            tracing::warn!("检验合格后闭环补发失败: notice_id={}, err={}", notice_id, e);
            None
        }
    }
}

// ---------------------------------------------------------------------------
// 体检
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct OverviewQuery {
    pub days: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosureRow {
    pub id: String,
    pub followup_number: String,
    pub return_number: String,
    pub return_order_id: String,
    pub supplier_name: Option<String>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub quantity: f64,
    pub notice_number: Option<String>,
    pub notice_status: Option<String>,
    pub arrival_date: Option<String>,
    pub inspection_number: Option<String>,
    pub inspection_status: Option<String>,
    pub disposition_type: Option<String>,
    pub received_quantity: Option<f64>,
    pub state: String,
    pub state_label: String,
    pub action: String,
    pub waiting_days: i64,
    pub can_close: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosureSummary {
    pub pending: i64,
    pub waiting: i64,
    pub arrived: i64,
    pub inspecting: i64,
    pub closable: i64,
    pub rejected: i64,
    pub stale: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosureOverview {
    pub days: i64,
    pub stale_days: i64,
    pub summary: ClosureSummary,
    pub items: Vec<ClosureRow>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/return-followups/closure-overview",
    responses(
        (status = 200, description = "补发到货闭环总览", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<OverviewQuery>,
) -> ApiResponse<ClosureOverview> {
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
    let days = query.days.unwrap_or(180).clamp(1, 730);
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立补发闭环作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT f.id::text AS id, f.followup_number, f.return_number, \
                f.return_order_id::text AS return_order_id, f.quantity::float8 AS quantity, \
                f.notice_number, f.created_at, \
                o.supplier_name, o.material_code, o.material_name, \
                n.status AS notice_status, n.actual_arrival_date::text AS arrival_date, \
                i.inspection_number, i.status AS inspection_status, i.disposition_type, \
                i.passed_quantity::float8 AS passed_quantity \
         FROM scm.incoming_return_followups f \
         LEFT JOIN scm.incoming_return_orders o ON o.id = f.return_order_id \
         LEFT JOIN scm.incoming_notices n ON n.id = f.notice_id \
         LEFT JOIN LATERAL ( \
             SELECT inspection_number, status, disposition_type, passed_quantity \
             FROM scm.incoming_inspections \
             WHERE notice_id = f.notice_id AND tenant_id = f.tenant_id AND deleted_at IS NULL \
             ORDER BY created_at DESC LIMIT 1 \
         ) i ON true \
         WHERE f.tenant_id = $1::uuid AND f.deleted_at IS NULL \
           AND f.status = 'pending' AND f.followup_type = 'replacement' \
           AND f.created_at >= now() - ($2::int || ' days')::interval \
         ORDER BY f.created_at"
    ))
    .bind(tenant)
    .bind(days)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询补发闭环体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询补发闭环体检失败", e));
        }
    };

    let now = Utc::now();
    let mut items = Vec::with_capacity(rows.len());
    let mut summary = ClosureSummary {
        pending: 0,
        waiting: 0,
        arrived: 0,
        inspecting: 0,
        closable: 0,
        rejected: 0,
        stale: 0,
    };

    for row in rows {
        let created_at: DateTime<Utc> = row.try_get("created_at").unwrap_or_else(|_| now);
        let waiting_days = (now - created_at).num_days().max(0);
        let notice_status: Option<String> = row.try_get("notice_status").ok().flatten();
        let inspection_status: Option<String> = row.try_get("inspection_status").ok().flatten();
        let disposition_type: Option<String> = row.try_get("disposition_type").ok().flatten();
        let closure = closure_state(
            notice_status.as_deref(),
            inspection_status.as_deref(),
            disposition_type.as_deref(),
            waiting_days,
        );

        match closure {
            "waiting" => summary.waiting += 1,
            "stale" => summary.stale += 1,
            "arrived" => summary.arrived += 1,
            "inspecting" => summary.inspecting += 1,
            "closable" => summary.closable += 1,
            "rejected" => summary.rejected += 1,
            _ => {}
        }
        summary.pending += 1;

        items.push(ClosureRow {
            id: row.try_get("id").unwrap_or_default(),
            followup_number: row.try_get("followup_number").unwrap_or_default(),
            return_number: row.try_get("return_number").unwrap_or_default(),
            return_order_id: row.try_get("return_order_id").unwrap_or_default(),
            supplier_name: row.try_get("supplier_name").ok().flatten(),
            material_code: row.try_get("material_code").ok().flatten(),
            material_name: row.try_get("material_name").ok().flatten(),
            quantity: row.try_get("quantity").unwrap_or(0.0),
            notice_number: row.try_get("notice_number").ok().flatten(),
            notice_status,
            arrival_date: row.try_get("arrival_date").ok().flatten(),
            inspection_number: row.try_get("inspection_number").ok().flatten(),
            inspection_status,
            disposition_type,
            received_quantity: row
                .try_get::<Option<f64>, _>("passed_quantity")
                .ok()
                .flatten(),
            state: closure.to_string(),
            state_label: state_label(closure).to_string(),
            action: state_action(closure).to_string(),
            waiting_days,
            can_close: can_close(closure),
        });
    }

    // 可闭环的排前面，其余按等待时间倒序
    items.sort_by(|a, b| {
        b.can_close
            .cmp(&a.can_close)
            .then(b.waiting_days.cmp(&a.waiting_days))
    });

    ApiResponse::success(
        ClosureOverview {
            days,
            stale_days: STALE_DAYS,
            summary,
            items,
        },
        "查询成功",
    )
}

// ---------------------------------------------------------------------------
// 手动闭环
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CompleteRequest {
    pub received_quantity: Option<f64>,
    pub remark: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompleteResult {
    pub id: String,
    pub followup_number: String,
    pub quantity: f64,
    pub received_quantity: f64,
    pub variance_quantity: f64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/return-followups/{id}/complete",
    params(("id" = String, Path, description = "处置 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "按实收数量手工闭环处置", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn complete_followup(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(followup_id): Path<String>,
    Json(req): Json<CompleteRequest>,
) -> ApiResponse<CompleteResult> {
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
    let fid = match Uuid::parse_str(&followup_id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("处置 ID 不合法".into())),
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立补发闭环作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT f.id::text AS id, f.followup_number, f.quantity::float8 AS quantity, \
                f.status, f.notice_id, n.status AS notice_status, \
                i.status AS inspection_status, i.disposition_type, \
                i.passed_quantity::float8 AS passed_quantity \
         FROM scm.incoming_return_followups f \
         LEFT JOIN scm.incoming_notices n ON n.id = f.notice_id \
         LEFT JOIN LATERAL ( \
             SELECT status, disposition_type, passed_quantity \
             FROM scm.incoming_inspections \
             WHERE notice_id = f.notice_id AND tenant_id = f.tenant_id AND deleted_at IS NULL \
             ORDER BY created_at DESC LIMIT 1 \
         ) i ON true \
         WHERE f.tenant_id = $1::uuid AND f.id = $2 AND f.deleted_at IS NULL"
    ))
    .bind(tenant)
    .bind(fid)
    .fetch_optional(&mut scope)
    .await;

    let row = match row {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("处置记录不存在".into()))
        }
        Err(e) => {
            tracing::error!("读取补发处置失败: {}", e);
            return ApiResponse::from(TopemsError::internal("读取补发处置失败", e));
        }
    };

    let status: String = row.try_get("status").unwrap_or_default();
    if status != "pending" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有待收货的补发才能闭环".into(),
        ));
    }

    let notice_status: Option<String> = row.try_get("notice_status").ok().flatten();
    let inspection_status: Option<String> = row.try_get("inspection_status").ok().flatten();
    let disposition_type: Option<String> = row.try_get("disposition_type").ok().flatten();
    let closure = closure_state(
        notice_status.as_deref(),
        inspection_status.as_deref(),
        disposition_type.as_deref(),
        0,
    );
    if !can_close(closure) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "当前状态是「{}」，{}",
            state_label(closure),
            state_action(closure)
        )));
    }

    let quantity: f64 = row.try_get("quantity").unwrap_or(0.0);
    let received = req
        .received_quantity
        .or_else(|| {
            row.try_get::<Option<f64>, _>("passed_quantity")
                .ok()
                .flatten()
        })
        .unwrap_or(quantity);
    if received < 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("实收数量不能为负".into()));
    }

    let now = Utc::now();
    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.incoming_return_followups \
         SET status = 'done', received_quantity = $3, variance_quantity = quantity - $3, \
             remark = COALESCE($4, remark), completed_at = $5, updated_at = $5 \
         WHERE tenant_id = $1::uuid AND id = $2 AND status = 'pending' AND deleted_at IS NULL \
         RETURNING id::text AS id, followup_number"
    ))
    .bind(tenant)
    .bind(fid)
    .bind(received)
    .bind(
        req.remark
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .bind(now)
    .fetch_optional(&mut scope)
    .await;

    match updated {
        Ok(Some(row)) => ApiResponse::success(
            CompleteResult {
                id: row.try_get("id").unwrap_or_default(),
                followup_number: row.try_get("followup_number").unwrap_or_default(),
                quantity,
                received_quantity: received,
                variance_quantity: variance(quantity, received),
            },
            "补发已闭环",
        ),
        Ok(None) => ApiResponse::from(TopemsError::ValidationFailed(
            "该补发已被处理，请刷新后重试".into(),
        )),
        Err(e) => {
            tracing::error!("闭环补发失败: {}", e);
            ApiResponse::from(TopemsError::internal("闭环补发失败", e))
        }
    }
}

// ---------------------------------------------------------------------------
// 一键闭环
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CloseReadyRequest {
    pub days: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseReadyResult {
    pub closed: i64,
    pub numbers: Vec<String>,
    pub skipped: i64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/return-followups/close-ready",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "批量闭环已到货的补发处置", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn close_ready(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CloseReadyRequest>,
) -> ApiResponse<CloseReadyResult> {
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
    let days = req.days.unwrap_or(180).clamp(1, 730);
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立补发闭环作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    // 只收「检验合格」或「不合格但让步接收」的补发，其余状态不动
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT f.id::text AS id, f.followup_number, \
                COALESCE(i.passed_quantity::float8, f.quantity::float8) AS received \
         FROM scm.incoming_return_followups f \
         JOIN scm.incoming_notices n ON n.id = f.notice_id \
         JOIN LATERAL ( \
             SELECT status, disposition_type, passed_quantity \
             FROM scm.incoming_inspections \
             WHERE notice_id = f.notice_id AND tenant_id = f.tenant_id AND deleted_at IS NULL \
             ORDER BY created_at DESC LIMIT 1 \
         ) i ON true \
         WHERE f.tenant_id = $1::uuid AND f.deleted_at IS NULL \
           AND f.status = 'pending' AND f.followup_type = 'replacement' \
           AND n.status = 'arrived' \
           AND (i.status = 'passed' OR (i.status = 'failed' AND i.disposition_type = 'accept')) \
           AND f.created_at >= now() - ($2::int || ' days')::interval"
    ))
    .bind(tenant)
    .bind(days)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("查询可闭环补发失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询可闭环补发失败", e));
        }
    };

    let now = Utc::now();
    let mut numbers = Vec::new();
    let mut skipped = 0i64;
    for row in rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let number: String = row.try_get("followup_number").unwrap_or_default();
        let received: f64 = row.try_get("received").unwrap_or(0.0);
        let updated = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.incoming_return_followups \
             SET status = 'done', received_quantity = $3, variance_quantity = quantity - $3, \
                 completed_at = $4, updated_at = $4 \
             WHERE tenant_id = $1::uuid AND id = $2::uuid AND status = 'pending' AND deleted_at IS NULL"
        ))
        .bind(tenant)
        .bind(&id)
        .bind(received)
        .bind(now)
        .execute(&mut scope)
        .await;

        match updated {
            Ok(r) if r.rows_affected() > 0 => numbers.push(number),
            _ => skipped += 1,
        }
    }

    let closed = i64::try_from(numbers.len()).unwrap_or(i64::MAX);
    ApiResponse::success(
        CloseReadyResult {
            closed,
            numbers,
            skipped,
        },
        "批量闭环完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_notice_is_flagged() {
        assert_eq!(closure_state(None, None, None, 5), "missing");
    }

    #[test]
    fn waiting_turns_stale_after_threshold() {
        assert_eq!(closure_state(Some("pending"), None, None, 3), "waiting");
        assert_eq!(closure_state(Some("pending"), None, None, 31), "stale");
        assert_eq!(
            closure_state(Some("pending"), None, None, STALE_DAYS + 1),
            "stale"
        );
    }

    #[test]
    fn arrived_without_inspection_waits_for_qc() {
        assert_eq!(closure_state(Some("arrived"), None, None, 2), "arrived");
        assert_eq!(
            closure_state(Some("arrived"), Some("pending"), None, 2),
            "inspecting"
        );
    }

    #[test]
    fn passed_or_concession_can_close() {
        assert_eq!(
            closure_state(Some("arrived"), Some("passed"), None, 1),
            "closable"
        );
        assert!(can_close(&closure_state(
            Some("arrived"),
            Some("passed"),
            None,
            1
        )));
        assert_eq!(
            closure_state(Some("arrived"), Some("failed"), Some("accept"), 1),
            "closable"
        );
    }

    #[test]
    fn rejected_replacement_must_take_another_route() {
        let state = closure_state(Some("arrived"), Some("failed"), Some("return"), 1);
        assert_eq!(state, "rejected");
        assert!(!can_close(state));
        assert_eq!(state_action(state), "补发不合格，改走退货或质量扣款");
    }

    #[test]
    fn variance_keeps_three_decimals() {
        assert_eq!(variance(8.0, 6.5), 1.5);
        assert_eq!(variance(5.0, 5.0), 0.0);
        assert_eq!(variance(0.333, 0.111), 0.222);
    }
}
