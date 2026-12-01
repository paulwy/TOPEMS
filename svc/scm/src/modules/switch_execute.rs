//! 换供执行（T94）。
//!
//! T93 只是把「换成谁」锁下来，订单和配额还挂在原来那家名下。这里把它做到底：
//!
//! - 在途订单批量转给接管方（只动 draft/pending/approved/confirmed，已收尾的不碰）；
//! - 配额跟着交接：原供应商在该物料上的配额清零，加到接管方头上，避免订单转了、配额还挂着；
//! - 一次执行落一条记录，包含转了几张单、金额、交接了几个物料，可回溯。
//!
//! 转单和配额交接在同一个事务里，任一失败整体回滚，不会出现「订单转了配额没转」。

// 计数/长度转换（Vec::len() → i64/f64、序号 → i32 等）：来源都是内存集合长度或行数，
// 量级远小于 2^53 且非负，不存在截断与符号风险；沿用 delivery_receipt.rs 的既有约定。
#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use axum::{
    extract::{Extension, Path, State},
    routing::get,
    Json, Router,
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
    Router::new()
        .route("/suppliers/{id}/switch-plan/{target}", get(plan))
        .route("/suppliers/{id}/switch-check/{target}", get(check))
        .route("/suppliers/{id}/switch-executions", get(list).post(execute))
}

// ===================== 纯判定 =====================

/// 只有还没收尾的订单能转，已收尾/已取消的不动。
#[must_use]
pub fn transferable_status(status: Option<&str>) -> bool {
    matches!(
        status.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("draft" | "pending" | "approved" | "confirmed")
    )
}

/// 按当前配额算交接：源清零，接管方累加。
#[must_use]
pub fn handover(from_quota: Option<f64>, to_quota: Option<f64>) -> (f64, f64) {
    let from = from_quota.unwrap_or(0.0).max(0.0);
    let to = to_quota.unwrap_or(0.0).max(0.0);
    (0.0, ((to + from) * 100.0).round() / 100.0)
}

/// 体检结论：有阻断项就不能执行，只有提醒项还是可以走。
#[must_use]
pub fn check_ready(blockers: &[String]) -> bool {
    blockers.is_empty()
}

/// 候选自己最近也被拦过：转过去很可能同样卡住，先提醒一句。
#[must_use]
pub fn blocked_candidate_warning(blocked_last30: i64) -> Option<String> {
    if blocked_last30 <= 0 {
        return None;
    }
    Some(format!(
        "这候选近 30 天也被拦了 {blocked_last30} 次，转过去可能同样卡住，先确认它自己的冻结状态"
    ))
}

/// 候选不供的物料：转单能转，但这些物料换完没人接，得另想办法。
#[must_use]
pub fn gap_warning(count: i64, codes: &[String]) -> Option<String> {
    if count <= 0 {
        return None;
    }
    let shown = codes.iter().take(5).cloned().collect::<Vec<_>>().join("、");
    Some(format!(
        "{count} 个物料候选不供（{shown}）：单可以转，这些物料换完没人接，需要另找来源"
    ))
}

/// 配额会跟着交接，得让人知道原供应商在这几个物料上会被清零。
#[must_use]
pub fn quota_warning(pair_count: i64) -> Option<String> {
    if pair_count <= 0 {
        return None;
    }
    Some(format!(
        "{pair_count} 个物料的配额会一起交接：原供应商在该物料上的配额清零，接管方累加"
    ))
}

/// 体检一句话结论：先说阻断，再挑一条提醒。
#[must_use]
pub fn check_hint(ready: bool, blockers: &[String], warnings: &[String]) -> String {
    if !ready {
        return blockers
            .first()
            .cloned()
            .unwrap_or_else(|| "体检未通过".to_string());
    }
    match warnings.first() {
        Some(w) => format!("可以执行，但有提醒：{w}"),
        None => "体检通过：候选可用、在途单都在可转状态".to_string(),
    }
}

/// 回执一句话：转了几单、多少钱、配额动没动、给了谁。
#[must_use]
pub fn receipt_hint(orders: i64, amount: f64, quota: i64, target: Option<&str>) -> String {
    let who = target.unwrap_or("接管方");
    if orders <= 0 && quota <= 0 {
        return format!("这次只给 {who} 留了记录，没有转单也没有交接配额");
    }
    let mut parts: Vec<String> = Vec::new();
    if orders > 0 {
        parts.push(format!(
            "转出 {orders} 单（¥{}）给 {who}",
            super::switch_supplier::money_cn(amount)
        ));
    }
    if quota > 0 {
        parts.push(format!("交接 {quota} 个物料的配额"));
    }
    parts.join("，")
}

/// 一次执行至少要转一张单或交接一个物料，否则没有意义。
#[must_use]
pub fn execution_meaningful(order_count: usize, handover: bool, material_count: usize) -> bool {
    order_count > 0 || (handover && material_count > 0)
}

// ===================== 数据 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanOrder {
    pub id: String,
    pub po_no: String,
    pub amount: f64,
    pub status: String,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanQuota {
    pub material_code: String,
    pub material_name: Option<String>,
    pub from_quota: f64,
    pub to_quota: f64,
    pub after_from: f64,
    pub after_to: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchPlan {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub target_supplier_id: String,
    pub target_supplier_name: Option<String>,
    pub shortlisted: bool,
    pub orders: Vec<PlanOrder>,
    pub open_amount: f64,
    pub quotas: Vec<PlanQuota>,
    pub blocked_reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionRow {
    pub id: String,
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub target_supplier_id: String,
    pub target_supplier_name: Option<String>,
    pub transferred_orders: i64,
    pub transferred_amount: f64,
    pub quota_materials: i64,
    pub handover_quota: bool,
    pub note: Option<String>,
    pub owner: Option<String>,
    pub status: String,
    pub created_at: Option<String>,
    /// detail 里记下的采购单号，复盘时能直接对上是哪几张
    pub order_nos: Vec<String>,
    /// 回执说明
    pub receipt: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionBoard {
    pub supplier_id: String,
    pub items: Vec<ExecutionRow>,
    pub total_orders: i64,
    pub total_amount: f64,
    pub last_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchCheck {
    pub supplier_id: String,
    pub target_supplier_id: String,
    pub ready: bool,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteRequest {
    pub target_supplier_id: String,
    #[serde(default)]
    pub order_ids: Vec<String>,
    #[serde(default)]
    pub handover_quota: bool,
    pub note: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteResult {
    pub execution_id: String,
    pub transferred_orders: i64,
    pub transferred_amount: f64,
    pub quota_materials: i64,
    pub skipped_orders: Vec<String>,
}

// ===================== 端点 =====================

/// 换供执行记录：冻结台账和复盘都要看到「单转给谁了」。
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/switch-executions",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "get /suppliers/{id}/switch-executions"), (status = 500, description = "服务内部错误")),
)]
pub async fn list(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<ExecutionBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let source = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_name,
               target_supplier_id::text AS target_supplier_id, target_supplier_name,
               transferred_orders::bigint AS transferred_orders,
               transferred_amount::float8 AS transferred_amount,
               quota_materials::bigint AS quota_materials,
               handover_quota, note, owner, status,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at,
               COALESCE((SELECT array_agg(o->>'poNo')
                         FROM jsonb_array_elements(COALESCE(detail->'orders', '[]'::jsonb)) o), '{}')
                 AS order_nos
        FROM scm.supplier_switch_executions
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT 20
        "#
    ))
    .bind(source)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("load executions", e)),
    };

    let items: Vec<ExecutionRow> = rows
        .iter()
        .map(|r| {
            let orders: i64 = r.try_get("transferred_orders").unwrap_or(0);
            let amount: f64 = r.try_get("transferred_amount").unwrap_or(0.0);
            let quota: i64 = r.try_get("quota_materials").unwrap_or(0);
            let target: Option<String> = r.try_get("target_supplier_name").ok().flatten();
            ExecutionRow {
                id: r.try_get("id").unwrap_or_default(),
                supplier_id: r.try_get("supplier_id").unwrap_or_default(),
                supplier_name: r.try_get("supplier_name").ok().flatten(),
                target_supplier_id: r.try_get("target_supplier_id").unwrap_or_default(),
                target_supplier_name: target.clone(),
                transferred_orders: orders,
                transferred_amount: amount,
                quota_materials: quota,
                handover_quota: r.try_get("handover_quota").unwrap_or(false),
                note: r.try_get("note").ok().flatten(),
                owner: r.try_get("owner").ok().flatten(),
                status: r.try_get("status").unwrap_or_else(|_| "done".to_string()),
                created_at: r.try_get("created_at").ok(),
                order_nos: r.try_get("order_nos").ok().unwrap_or_default(),
                receipt: receipt_hint(orders, amount, quota, target.as_deref()),
            }
        })
        .collect();

    let total_orders = items.iter().map(|i| i.transferred_orders).sum();
    let total_amount = items.iter().map(|i| i.transferred_amount).sum();
    let last_at = items.first().and_then(|i| i.created_at.clone());
    ApiResponse::success(
        ExecutionBoard {
            supplier_id: source.to_string(),
            items,
            total_orders,
            total_amount,
            last_at,
        },
        "ok",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/switch-check/{target}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
        ("target" = String, Path, description = "target"),
    ),
    responses((status = 200, description = "get /suppliers/{id}/switch-check/{target}"), (status = 500, description = "服务内部错误")),
)]
pub async fn check(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, target)): Path<(String, String)>,
) -> ApiResponse<SwitchCheck> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let source = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };
    let dest = match Uuid::parse_str(&target) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("接管供应商 id 非法".into()))
        }
    };
    match build_check(txn, source, dest).await {
        Ok(v) => ApiResponse::success(v, "ok"),
        Err(e) => ApiResponse::from(e),
    }
}

/// 执行前置体检：候选还可用吗、缺口物料有没有人接、配额会不会一起动。
async fn build_check(
    txn: &mut sqlx::PgConnection,
    source: Uuid,
    dest: Uuid,
) -> Result<SwitchCheck, TopemsError> {
    let dest_row = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(dest)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return Err(TopemsError::ResourceNotFound("接管供应商不存在".into())),
        Err(e) => return Err(TopemsError::internal("load target failed", e)),
    };
    let dest_status: Option<String> = dest_row.try_get("status").ok();
    let dest_level = super::supplier_freeze::active_block(&mut *txn, dest)
        .await
        .ok()
        .flatten()
        .map(|l| l.level);

    let mut blockers: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    if !is_shortlisted(txn, source, dest).await.unwrap_or(false) {
        blockers.push("候选还没在换供候选里锁定：先锁定再执行，别换到一半换个人".into());
    }
    if !super::switch_supplier::eligible(dest_status.as_deref(), dest_level.as_deref()) {
        blockers.push("接管方当前不可用（已停用或处于拦单冻结），先把它的冻结处理掉".into());
    }

    let dest_blocked = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS c FROM scm.supplier_block_events
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND occurred_at >= now() - interval '30 days'
        "#
    ))
    .bind(dest)
    .fetch_one(&mut *txn)
    .await
    {
        Ok(r) => r.try_get::<i64, _>("c").unwrap_or(0),
        Err(e) => return Err(TopemsError::internal("load target block events", e)),
    };
    if let Some(w) = blocked_candidate_warning(dest_blocked) {
        warnings.push(w);
    }

    let gap_row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(array_agg(sp.material_code ORDER BY sp.material_code), '{}') AS codes
        FROM scm.supplier_products sp
        WHERE sp.supplier_id = $1::uuid AND sp.deleted_at IS NULL
          AND sp.material_code IS NOT NULL AND btrim(sp.material_code) <> ''
          AND NOT EXISTS (
            SELECT 1 FROM scm.supplier_products d
            WHERE d.supplier_id = $2::uuid AND d.deleted_at IS NULL
              AND d.material_code = sp.material_code
          )
        "#
    ))
    .bind(source)
    .bind(dest)
    .fetch_one(&mut *txn)
    .await
    {
        Ok(r) => r,
        Err(e) => return Err(TopemsError::internal("load gap materials", e)),
    };
    let gap_codes: Vec<String> = gap_row.try_get("codes").ok().unwrap_or_default();
    if let Some(w) = gap_warning(gap_codes.len() as i64, &gap_codes) {
        warnings.push(w);
    }

    let pairs = load_quota_pairs(txn, source, dest)
        .await
        .unwrap_or_default();
    if let Some(w) = quota_warning(pairs.len() as i64) {
        warnings.push(w);
    }

    let ready = check_ready(&blockers);
    let hint = check_hint(ready, &blockers, &warnings);
    Ok(SwitchCheck {
        supplier_id: source.to_string(),
        target_supplier_id: dest.to_string(),
        ready,
        blockers,
        warnings,
        hint,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/switch-plan/{target}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
        ("target" = String, Path, description = "target"),
    ),
    responses((status = 200, description = "get /suppliers/{id}/switch-plan/{target}"), (status = 500, description = "服务内部错误")),
)]
pub async fn plan(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, target)): Path<(String, String)>,
) -> ApiResponse<SwitchPlan> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let source = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };
    let dest = match Uuid::parse_str(&target) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("接管供应商 id 非法".into()))
        }
    };

    let board = match build_plan(txn, source, dest).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    ApiResponse::success(board, "ok")
}

async fn build_plan(
    txn: &mut sqlx::PgConnection,
    source: Uuid,
    dest: Uuid,
) -> Result<SwitchPlan, TopemsError> {
    let s = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(source)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return Err(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return Err(TopemsError::internal("load supplier failed", e)),
    };
    let t = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name, status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(dest)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return Err(TopemsError::ResourceNotFound("接管供应商不存在".into())),
        Err(e) => return Err(TopemsError::internal("load target failed", e)),
    };

    let shortlisted = is_shortlisted(txn, source, dest).await.unwrap_or(false);
    let dest_level = super::supplier_freeze::active_block(&mut *txn, dest)
        .await
        .ok()
        .flatten()
        .map(|l| l.level);
    let dest_status: Option<String> = t.try_get("status").ok();
    let blocked_reason = if !shortlisted {
        Some("这家候选还没在换供候选里锁定，先锁定再执行".to_string())
    } else if !super::switch_supplier::eligible(dest_status.as_deref(), dest_level.as_deref()) {
        Some("接管方当前不可用（已停用或处于拦单冻结）".to_string())
    } else {
        None
    };

    let order_rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, po_no, COALESCE(total_amount, 0)::float8 AS amount, status,
               to_char(order_date, 'YYYY-MM-DD') AS order_date,
               to_char(expected_date, 'YYYY-MM-DD') AS expected_date
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND status IN ('draft', 'pending', 'approved', 'confirmed')
        ORDER BY order_date DESC NULLS LAST
        "#
    ))
    .bind(source)
    .fetch_all(&mut *txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return Err(TopemsError::internal("load open orders", e)),
    };
    let orders: Vec<PlanOrder> = order_rows
        .iter()
        .map(|r| PlanOrder {
            id: r.try_get("id").unwrap_or_default(),
            po_no: r.try_get("po_no").unwrap_or_default(),
            amount: r.try_get("amount").unwrap_or(0.0),
            status: r.try_get("status").unwrap_or_default(),
            order_date: r.try_get("order_date").ok(),
            expected_date: r.try_get("expected_date").ok(),
        })
        .collect();
    let open_amount = orders.iter().map(|o| o.amount).sum();

    let quotas = load_quota_pairs(txn, source, dest)
        .await
        .unwrap_or_default();

    Ok(SwitchPlan {
        supplier_id: source.to_string(),
        supplier_name: s.try_get("name").ok(),
        target_supplier_id: dest.to_string(),
        target_supplier_name: t.try_get("name").ok(),
        shortlisted,
        orders,
        open_amount,
        quotas,
        blocked_reason,
    })
}

async fn is_shortlisted(
    txn: &mut sqlx::PgConnection,
    source: Uuid,
    dest: Uuid,
) -> Result<bool, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 1 AS ok FROM scm.supplier_switch_shortlists
        WHERE supplier_id = $1::uuid AND target_supplier_id = $2::uuid
          AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(source)
    .bind(dest)
    .fetch_optional(&mut *txn)
    .await?;
    Ok(row.is_some())
}

async fn load_quota_pairs(
    txn: &mut sqlx::PgConnection,
    source: Uuid,
    dest: Uuid,
) -> Result<Vec<PlanQuota>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT src.material_code,
               COALESCE(dst.name, src.name) AS material_name,
               src.quota_percentage::float8 AS from_quota,
               COALESCE(dst.quota_percentage, 0)::float8 AS to_quota
        FROM scm.supplier_products src
        LEFT JOIN scm.supplier_products dst
               ON dst.supplier_id = $2::uuid
              AND dst.material_code = src.material_code
              AND dst.deleted_at IS NULL
        WHERE src.supplier_id = $1::uuid AND src.deleted_at IS NULL
          AND src.material_code IS NOT NULL AND btrim(src.material_code) <> ''
          AND COALESCE(src.quota_percentage, 0) > 0
        ORDER BY src.material_code
        "#
    ))
    .bind(source)
    .bind(dest)
    .fetch_all(&mut *txn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let from: Option<f64> = r.try_get("from_quota").ok();
            let to: Option<f64> = r.try_get("to_quota").ok();
            let (after_from, after_to) = handover(from, to);
            PlanQuota {
                material_code: r.try_get("material_code").unwrap_or_default(),
                material_name: r.try_get("material_name").ok(),
                from_quota: from.unwrap_or(0.0),
                to_quota: to.unwrap_or(0.0),
                after_from,
                after_to,
            }
        })
        .collect())
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/{id}/switch-executions",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /suppliers/{id}/switch-executions"), (status = 500, description = "服务内部错误")),
)]
pub async fn execute(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<ExecuteRequest>,
) -> ApiResponse<ExecuteResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let source = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };
    let dest = match Uuid::parse_str(&req.target_supplier_id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("接管供应商 id 非法".into()))
        }
    };

    // 执行前先体检：候选不可用就别动单，提醒项只提示不拦
    let gate = match build_check(txn, source, dest).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    if !gate.ready {
        return ApiResponse::from(TopemsError::ValidationFailed(gate.hint));
    }

    let board = match build_plan(txn, source, dest).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    if let Some(reason) = board.blocked_reason {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    // 只处理请求里点选、且确实属于原供应商的在途单
    let mut targets: Vec<&PlanOrder> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for raw in &req.order_ids {
        match board.orders.iter().find(|o| &o.id == raw) {
            Some(o) if transferable_status(Some(&o.status)) => targets.push(o),
            _ => skipped.push(raw.clone()),
        }
    }

    let handover_count = if req.handover_quota {
        board.quotas.len()
    } else {
        0
    };
    if !execution_meaningful(targets.len(), req.handover_quota, handover_count) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "至少要转一张在途单，或者把配额一起交接，否则这次执行没有动作".into(),
        ));
    }

    let mut transferred_amount = 0.0;
    for o in &targets {
        let id = match Uuid::parse_str(&o.id) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.purchase_orders SET supplier_id = $2::uuid, updated_at = now() WHERE id = $1::uuid"
        ))
        .bind(id)
        .bind(dest)
        .execute(&mut **txn)
        .await
        {
            return ApiResponse::from(TopemsError::internal("transfer order failed", e));
        }
        transferred_amount += o.amount;
    }

    let mut quota_done = 0i64;
    if req.handover_quota {
        for q in &board.quotas {
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                UPDATE scm.supplier_products SET quota_percentage = $3, updated_at = now()
                WHERE supplier_id = $1::uuid AND material_code = $2 AND deleted_at IS NULL
                "#
            ))
            .bind(source)
            .bind(&q.material_code)
            .bind(q.after_from)
            .execute(&mut **txn)
            .await
            {
                return ApiResponse::from(TopemsError::internal("handover source quota", e));
            }
            let updated = match sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                UPDATE scm.supplier_products SET quota_percentage = $3, updated_at = now()
                WHERE supplier_id = $1::uuid AND material_code = $2 AND deleted_at IS NULL
                "#
            ))
            .bind(dest)
            .bind(&q.material_code)
            .bind(q.after_to)
            .execute(&mut **txn)
            .await
            {
                Ok(r) => r,
                Err(e) => {
                    return ApiResponse::from(TopemsError::internal("handover target quota", e))
                }
            };
            if updated.rows_affected() > 0 {
                quota_done += 1;
            }
        }
    }

    let execution_id = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    let detail = serde_json::json!({
        "orders": targets.iter().map(|o| serde_json::json!({
            "id": o.id, "poNo": o.po_no, "amount": o.amount, "status": o.status
        })).collect::<Vec<_>>(),
        "quotas": if req.handover_quota {
            board.quotas.iter().map(|q| serde_json::json!({
                "materialCode": q.material_code, "from": q.from_quota, "to": q.to_quota,
                "afterFrom": q.after_from, "afterTo": q.after_to
            })).collect::<Vec<_>>()
        } else { Vec::new() },
        "skipped": skipped,
    });
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_switch_executions
            (id, tenant_id, supplier_id, supplier_name, target_supplier_id, target_supplier_name,
             transferred_orders, transferred_amount, quota_materials, handover_quota,
             note, owner, status, detail, created_by, created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5::uuid, $6, $7, $8, $9, $10, $11, $12, 'done',
                $13, $14, now(), now())
        "#
    ))
    .bind(execution_id)
    .bind(tenant)
    .bind(source)
    .bind(&board.supplier_name)
    .bind(dest)
    .bind(&board.target_supplier_name)
    .bind(targets.len() as i32)
    .bind(transferred_amount)
    .bind(quota_done as i32)
    .bind(req.handover_quota)
    .bind(req.note.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    .bind(
        req.owner
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .bind(detail)
    .bind(created_by)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert execution", e));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_switch_shortlists SET status = 'converted', updated_at = now()
        WHERE supplier_id = $1::uuid AND target_supplier_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(source)
    .bind(dest)
    .execute(&mut **txn)
    .await
    {
        return ApiResponse::from(TopemsError::internal("mark shortlist converted", e));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        ExecuteResult {
            execution_id: execution_id.to_string(),
            transferred_orders: targets.len() as i64,
            transferred_amount,
            quota_materials: quota_done,
            skipped_orders: skipped,
        },
        "换供已执行",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_guard() {
        assert!(transferable_status(Some("draft")));
        assert!(transferable_status(Some("CONFIRMED")));
        assert!(!transferable_status(Some("completed")));
        assert!(!transferable_status(Some("cancelled")));
        assert!(!transferable_status(None));
    }

    #[test]
    fn handover_moves_quota() {
        assert_eq!(handover(Some(22.3), Some(25.0)), (0.0, 47.3));
        assert_eq!(handover(Some(10.0), None), (0.0, 10.0));
        assert_eq!(handover(None, None), (0.0, 0.0));
    }

    #[test]
    fn check_blocks_only_on_blockers() {
        assert!(check_ready(&[]));
        assert!(!check_ready(&["候选没锁定".to_string()]));
        // 只有提醒不算阻断
        assert!(blocked_candidate_warning(0).is_none());
        assert!(blocked_candidate_warning(3)
            .unwrap()
            .contains("也被拦了 3 次"));
        assert!(gap_warning(0, &[]).is_none());
        let gap = gap_warning(2, &["M-A".into(), "M-B".into()]).unwrap();
        assert!(gap.contains("2 个物料"));
        assert!(gap.contains("M-A、M-B"));
        assert!(quota_warning(0).is_none());
        assert!(quota_warning(2).unwrap().contains("清零"));
    }

    #[test]
    fn check_hint_prefers_blocker() {
        let blockers = vec!["接管方当前不可用".to_string()];
        let warnings = vec!["有提醒".to_string()];
        assert_eq!(check_hint(false, &blockers, &warnings), "接管方当前不可用");
        assert_eq!(
            check_hint(true, &[], &warnings),
            "可以执行，但有提醒：有提醒"
        );
        assert!(check_hint(true, &[], &[]).contains("体检通过"));
    }

    #[test]
    fn receipt_reads_like_a_handover() {
        let r = receipt_hint(3, 11871.6, 1, Some("T113体检验证供应商"));
        assert!(r.contains("转出 3 单"));
        assert!(r.contains("11,871.60"));
        assert!(r.contains("T113体检验证供应商"));
        assert!(r.contains("交接 1 个物料"));
        // 只交接配额、没转单
        let q = receipt_hint(0, 0.0, 2, Some("甲"));
        assert!(q.contains("交接 2 个物料"));
        assert!(!q.contains("转出"));
        // 什么都没动
        let empty = receipt_hint(0, 0.0, 0, None);
        assert!(empty.contains("没有转单"));
    }

    #[test]
    fn execution_needs_an_action() {
        assert!(!execution_meaningful(0, false, 0));
        assert!(execution_meaningful(1, false, 0));
        assert!(execution_meaningful(0, true, 1));
        assert!(!execution_meaningful(0, true, 0));
    }
}
