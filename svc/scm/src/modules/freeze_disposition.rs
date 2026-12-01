//! 供应商冻结后的在途订单处置（T91）。
//!
//! T90 把「新单」拦住了，但冻结那一刻手里已经跑着的单子没人管：继续收、转给别人、
//! 还是直接停掉？停产线上等的是这批货，不处置就是留一个没人负责的缺口。
//!
//! 这批给每张在途单一个明确的处置结论，并且动作是真落到订单上的：
//!
//! 1. plan：把该供应商当前所有在途单登记成 pending（待处置），幂等，已有记录不重复建；
//! 2. keep：保留转收，货照收，只是这家不再接新单；
//! 3. transfer：转给另一家供应商，直接把订单的 supplier_id 改过去（目标不能是
//!    已停用或正处于拦单冻结状态的供应商）；
//! 4. cancel：停掉订单，把状态置 cancelled（已收尾/已取消的订单不允许再停）。
//!
//! 处置完留在台账里，谁在什么时候做的决定都能查。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::supplier_freeze::INFLIGHT_STATUSES;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/suppliers/{id}/freeze-dispositions",
            get(list_dispositions),
        )
        .route(
            "/suppliers/{id}/freeze-dispositions/plan",
            post(plan_dispositions),
        )
        .route(
            "/freeze-dispositions/{id}/resolve",
            post(resolve_disposition),
        )
}

// ===================== 纯判定 =====================

/// 处置归一：非法值按 pending（还没定）处理，避免脏数据被当成已处置。
#[must_use]
pub fn normalize_disposition(raw: Option<&str>) -> &'static str {
    match raw.map(|v| v.trim().to_ascii_lowercase()) {
        Some(ref v) if v == "keep" => "keep",
        Some(ref v) if v == "transfer" => "transfer",
        Some(ref v) if v == "cancel" => "cancel",
        _ => "pending",
    }
}

/// 是否还没定处置。
#[must_use]
pub fn is_open(disposition: &str) -> bool {
    normalize_disposition(Some(disposition)) == "pending"
}

/// 订单状态是否允许被停掉：草稿到已确认都能停，已收尾/已取消的不再动。
#[must_use]
pub fn can_abort_order(status: Option<&str>) -> bool {
    matches!(
        status.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("draft" | "pending" | "approved" | "confirmed")
    )
}

/// 转单前置校验。返回 Err 时给的是可以直接展示给业务的原话。
// `Result` 本身带 `#[must_use]`，这里不再重复标注（clippy::double_must_use）。
pub fn transfer_allowed(
    current_supplier: Uuid,
    target_supplier: Uuid,
    target_status: Option<&str>,
    target_level: Option<&str>,
) -> Result<(), &'static str> {
    if target_supplier == current_supplier {
        return Err("不能转给原供应商，换一家");
    }
    match target_status
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("active") => {}
        Some(_) => return Err("目标供应商当前不是正常合作状态，不能接单"),
        None => return Err("目标供应商不存在"),
    }
    if let Some(level) = target_level {
        if super::supplier_freeze::blocks_order(level) {
            return Err("目标供应商也在冻结中，换一家");
        }
    }
    Ok(())
}

/// 处置排序：待处置的排最前，业务先看没人管的。
#[must_use]
pub fn disposition_rank(disposition: &str) -> i32 {
    match normalize_disposition(Some(disposition)) {
        "pending" => 0,
        "keep" => 1,
        "cancel" => 2,
        "transfer" => 3,
        _ => 4,
    }
}

// ===================== 数据 =====================

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DispositionItem {
    pub disposition_id: Option<String>,
    pub order_id: String,
    pub po_no: Option<String>,
    pub order_status: Option<String>,
    pub order_amount: f64,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub disposition: String,
    pub target_supplier_id: Option<String>,
    pub target_supplier_name: Option<String>,
    pub remark: Option<String>,
    pub owner: Option<String>,
    pub resolved_at: Option<String>,
    pub can_abort: bool,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DispositionSummary {
    pub inflight_orders: i64,
    pub inflight_amount: f64,
    pub pending: i64,
    pub keep: i64,
    pub transfer: i64,
    pub cancel: i64,
    pub need_action: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DispositionBoard {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub summary: DispositionSummary,
    pub items: Vec<DispositionItem>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ResolveRequest {
    pub disposition: Option<String>,
    #[serde(alias = "target_supplier_id")]
    pub target_supplier_id: Option<String>,
    pub remark: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveResult {
    pub disposition_id: String,
    pub order_id: String,
    pub po_no: Option<String>,
    pub disposition: String,
    pub order_status: Option<String>,
    pub target_supplier_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlanResult {
    pub registered: i64,
    pub already: i64,
    pub inflight_orders: i64,
}

// ===================== 端点 =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/freeze-dispositions",
    params(("id" = String, Path, description = "主键 id")),
    responses(
        (status = 200, description = "冻结期在途订单处置台账"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-freeze"
)]
pub async fn list_dispositions(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<DispositionBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 freeze_disposition 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let supplier_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };

    let supplier_name: Option<String> = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r.try_get("name").ok(),
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };

    let orders = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS order_id, po_no, status AS order_status,
               COALESCE(total_amount, 0)::float8 AS order_amount,
               to_char(order_date, 'YYYY-MM-DD') AS order_date,
               to_char(expected_date, 'YYYY-MM-DD') AS expected_date
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND status = ANY($2::text[])
        ORDER BY order_date DESC, po_no DESC
        "#
    ))
    .bind(supplier_uuid)
    .bind(INFLIGHT_STATUSES.to_vec())
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取在途订单失败: {}", e);
            return ApiResponse::server_error("读取在途订单失败");
        }
    };

    let records = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, order_id::text AS order_id, disposition,
               target_supplier_id::text AS target_supplier_id,
               target_supplier_name, remark, owner,
               to_char(resolved_at, 'YYYY-MM-DD HH24:MI') AS resolved_at
        FROM scm.supplier_freeze_dispositions
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        "#
    ))
    .bind(supplier_uuid)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取处置记录失败: {}", e);
            return ApiResponse::server_error("读取处置记录失败");
        }
    };

    // 历史处置计数：转走/取消的订单会离开在途清单，但处置结果仍要算进汇总
    let mut resolved_counts = [0i64; 4];
    for r in &records {
        let raw: Option<String> = r.try_get("disposition").ok();
        match normalize_disposition(raw.as_deref()) {
            "keep" => resolved_counts[1] += 1,
            "transfer" => resolved_counts[2] += 1,
            "cancel" => resolved_counts[3] += 1,
            _ => {}
        }
    }

    let mut by_order: HashMap<String, sqlx::postgres::PgRow> = HashMap::new();
    for r in records {
        let order_id: String = r.try_get("order_id").unwrap_or_default();
        by_order.entry(order_id).or_insert(r);
    }

    let mut items = Vec::with_capacity(orders.len());
    let mut summary = DispositionSummary::default();
    for row in orders {
        let order_id: String = row.try_get("order_id").unwrap_or_default();
        let order_status: Option<String> = row.try_get("order_status").ok();
        let order_amount: f64 = row.try_get("order_amount").unwrap_or(0.0);
        let rec = by_order.get(&order_id);
        let disposition = normalize_disposition(
            rec.and_then(|r| r.try_get::<String, _>("disposition").ok())
                .as_deref(),
        )
        .to_string();
        if disposition == "pending" {
            summary.pending += 1;
        }
        summary.inflight_orders += 1;
        summary.inflight_amount += order_amount;
        let can_abort = can_abort_order(order_status.as_deref());
        items.push(DispositionItem {
            disposition_id: rec.and_then(|r| r.try_get::<String, _>("id").ok()),
            order_id,
            po_no: row.try_get("po_no").ok(),
            order_status,
            order_amount,
            order_date: row.try_get("order_date").ok(),
            expected_date: row.try_get("expected_date").ok(),
            disposition,
            target_supplier_id: rec.and_then(|r| {
                r.try_get::<Option<String>, _>("target_supplier_id")
                    .ok()
                    .flatten()
            }),
            target_supplier_name: rec.and_then(|r| {
                r.try_get::<Option<String>, _>("target_supplier_name")
                    .ok()
                    .flatten()
            }),
            remark: rec.and_then(|r| r.try_get::<Option<String>, _>("remark").ok().flatten()),
            owner: rec.and_then(|r| r.try_get::<Option<String>, _>("owner").ok().flatten()),
            resolved_at: rec
                .and_then(|r| r.try_get::<Option<String>, _>("resolved_at").ok().flatten()),
            can_abort,
        });
    }
    items.sort_by_key(|i| (disposition_rank(&i.disposition), i.po_no.clone()));
    summary.keep = resolved_counts[1];
    summary.transfer = resolved_counts[2];
    summary.cancel = resolved_counts[3];
    summary.need_action = summary.pending;

    ApiResponse::success(
        DispositionBoard {
            supplier_id: supplier_uuid.to_string(),
            supplier_name,
            summary,
            items,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{id}/freeze-dispositions/plan",
    params(("id" = String, Path, description = "主键 id")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "生成在途订单处置计划"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-freeze"
)]
pub async fn plan_dispositions(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<PlanResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 freeze_disposition 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let supplier_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into())),
    };

    let supplier_name: String = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r.try_get("name").unwrap_or_default(),
        Ok(None) => return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier failed", e)),
    };

    let orders = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS order_id, po_no, status AS order_status,
               COALESCE(total_amount, 0)::float8 AS order_amount
        FROM scm.purchase_orders
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL
          AND status = ANY($2::text[])
        ORDER BY order_date DESC
        "#
    ))
    .bind(supplier_uuid)
    .bind(INFLIGHT_STATUSES.to_vec())
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("load inflight orders", e)),
    };

    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    let mut registered = 0i64;
    let mut already = 0i64;
    for row in &orders {
        let order_id: String = row.try_get("order_id").unwrap_or_default();
        let order_uuid = match Uuid::parse_str(&order_id) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let exists: Option<i64> = match sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT 1 AS x FROM scm.supplier_freeze_dispositions WHERE order_id = $1::uuid AND deleted_at IS NULL LIMIT 1"
        ))
        .bind(order_uuid)
        .fetch_optional(&mut *scope)
        .await
        {
            Ok(Some(_)) => Some(1),
            Ok(None) => None,
            Err(e) => {
                return ApiResponse::from(TopemsError::internal("check disposition exists", e))
            }
        };
        if exists.is_some() {
            already += 1;
            continue;
        }
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.supplier_freeze_dispositions
                (id, tenant_id, supplier_id, supplier_name, order_id, po_no,
                 order_amount, order_status, disposition, created_by, created_at, updated_at)
            VALUES ($1, $2::uuid, $3::uuid, $4, $5::uuid, $6, $7, $8, 'pending', $9, now(), now())
            "#
        ))
        .bind(Uuid::new_v4())
        .bind(tenant)
        .bind(supplier_uuid)
        .bind(&supplier_name)
        .bind(order_uuid)
        .bind(row.try_get::<Option<String>, _>("po_no").ok().flatten())
        .bind(row.try_get::<f64, _>("order_amount").unwrap_or(0.0))
        .bind(
            row.try_get::<Option<String>, _>("order_status")
                .ok()
                .flatten(),
        )
        .bind(created_by)
        .execute(&mut *scope)
        .await
        {
            return ApiResponse::from(TopemsError::internal("insert disposition", e));
        }
        registered += 1;
    }

    let inflight_orders = i64::try_from(orders.len()).unwrap_or(i64::MAX);
    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        PlanResult {
            registered,
            already,
            inflight_orders,
        },
        "在途订单已登记待处置",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/freeze-dispositions/{id}/resolve",
    params(("id" = String, Path, description = "主键 id")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "处置单结案（转单/取消/保留）"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-freeze"
)]
pub async fn resolve_disposition(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<axum::Json<ResolveRequest>>,
) -> ApiResponse<ResolveResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 freeze_disposition 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let disposition_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("处置记录 id 非法".into()))
        }
    };
    let req = body.map(|b| b.0).unwrap_or_default();
    let disposition = normalize_disposition(req.disposition.as_deref()).to_string();
    if disposition == "pending" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请选择处置方式：保留、转单或取消".into(),
        ));
    }

    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_name,
               order_id::text AS order_id, po_no, disposition
        FROM scm.supplier_freeze_dispositions
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(disposition_uuid)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "处置记录不存在，先登记待处置清单".into(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load disposition", e)),
    };

    let order_uuid =
        match Uuid::parse_str(&row.try_get::<String, _>("order_id").unwrap_or_default()) {
            Ok(v) => v,
            Err(_) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "处置记录订单 id 非法".into(),
                ))
            }
        };
    let supplier_uuid =
        match Uuid::parse_str(&row.try_get::<String, _>("supplier_id").unwrap_or_default()) {
            Ok(v) => v,
            Err(_) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "处置记录供应商 id 非法".into(),
                ))
            }
        };
    let po_no: Option<String> = row.try_get("po_no").ok();

    // 订单当前状态（每次处置都重新读，避免拿旧状态做判断）
    let order = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status, COALESCE(total_amount, 0)::float8 AS total_amount
        FROM scm.purchase_orders
        WHERE id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(order_uuid)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "订单已不存在或已被删除".into(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load order", e)),
    };
    let order_status: Option<String> = order.try_get("status").ok();

    let mut target_supplier_id: Option<Uuid> = None;
    let mut target_supplier_name: Option<String> = None;
    let mut new_status = order_status.clone();

    match disposition.as_str() {
        "keep" => {}
        "cancel" => {
            if !can_abort_order(order_status.as_deref()) {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "订单 {} 当前是「{}」，已经收尾或已取消，不能再停",
                    po_no.clone().unwrap_or_default(),
                    order_status.clone().unwrap_or_default()
                )));
            }
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_orders SET status = 'cancelled', updated_at = now() WHERE id = $1::uuid"
            ))
            .bind(order_uuid)
            .execute(&mut *scope)
            .await
            {
                return ApiResponse::from(TopemsError::internal("cancel order", e));
            }
            new_status = Some("cancelled".to_string());
        }
        "transfer" => {
            let Some(raw_target) = req
                .target_supplier_id
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
            else {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "转单要指定接单的供应商".into(),
                ));
            };
            let target_uuid = match Uuid::parse_str(raw_target) {
                Ok(v) => v,
                Err(_) => {
                    return ApiResponse::from(TopemsError::ValidationFailed(
                        "目标供应商 id 非法".into(),
                    ))
                }
            };
            let target = match sqlx::query(only_own_schema_query!(
                "scm",
                "SELECT name, status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
            ))
            .bind(target_uuid)
            .fetch_optional(&mut *scope)
            .await
            {
                Ok(Some(r)) => r,
                Ok(None) => {
                    return ApiResponse::from(TopemsError::ResourceNotFound(
                        "目标供应商不存在".into(),
                    ))
                }
                Err(e) => return ApiResponse::from(TopemsError::internal("load target", e)),
            };
            let target_status: Option<String> = target.try_get("status").ok();
            let target_name: Option<String> = target.try_get("name").ok();
            let target_level =
                match super::supplier_freeze::active_block(&mut *scope, target_uuid).await {
                    Ok(v) => v.map(|b| b.level),
                    Err(e) => {
                        return ApiResponse::from(TopemsError::internal("check target freeze", e))
                    }
                };
            if let Err(msg) = transfer_allowed(
                supplier_uuid,
                target_uuid,
                target_status.as_deref(),
                target_level.as_deref(),
            ) {
                return ApiResponse::from(TopemsError::ValidationFailed(msg.to_string()));
            }
            if !can_abort_order(order_status.as_deref()) {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "订单 {} 当前是「{}」，已收尾，不能再转单",
                    po_no.clone().unwrap_or_default(),
                    order_status.clone().unwrap_or_default()
                )));
            }
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_orders SET supplier_id = $2::uuid, updated_at = now() WHERE id = $1::uuid"
            ))
            .bind(order_uuid)
            .bind(target_uuid)
            .execute(&mut *scope)
            .await
            {
                return ApiResponse::from(TopemsError::internal("transfer order", e));
            }
            target_supplier_id = Some(target_uuid);
            target_supplier_name = target_name;
        }
        _ => {}
    }

    let remark = req
        .remark
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_freeze_dispositions
        SET disposition = $2,
            order_status = COALESCE($3, order_status),
            target_supplier_id = $4::uuid,
            target_supplier_name = $5,
            remark = COALESCE($6, remark),
            owner = COALESCE($7, owner),
            resolved_at = now(),
            updated_at = now()
        WHERE id = $1::uuid
        "#
    ))
    .bind(disposition_uuid)
    .bind(&disposition)
    .bind(&new_status)
    .bind(target_supplier_id)
    .bind(&target_supplier_name)
    .bind(&remark)
    .bind(
        req.owner
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("update disposition", e));
    }

    let message = match disposition.as_str() {
        "keep" => format!(
            "{} 保留转收，货照收，这家不再接新单",
            po_no.clone().unwrap_or_default()
        ),
        "transfer" => format!(
            "{} 已转给 {}",
            po_no.clone().unwrap_or_default(),
            target_supplier_name.clone().unwrap_or_default()
        ),
        "cancel" => format!("{} 已取消", po_no.clone().unwrap_or_default()),
        _ => "处置已记录".to_string(),
    };

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        ResolveResult {
            disposition_id: disposition_uuid.to_string(),
            order_id: order_uuid.to_string(),
            po_no,
            disposition,
            order_status: new_status,
            target_supplier_name,
            message,
        },
        "处置已生效",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_disposition_falls_back_to_pending() {
        assert_eq!(normalize_disposition(Some("KEEP")), "keep");
        assert_eq!(normalize_disposition(Some(" transfer ")), "transfer");
        assert_eq!(normalize_disposition(Some("cancel")), "cancel");
        assert_eq!(normalize_disposition(Some("whatever")), "pending");
        assert_eq!(normalize_disposition(None), "pending");
    }

    #[test]
    fn open_only_for_pending() {
        assert!(is_open("pending"));
        assert!(!is_open("keep"));
        assert!(!is_open("transfer"));
        assert!(!is_open("cancel"));
    }

    #[test]
    fn abort_status_guard() {
        assert!(can_abort_order(Some("draft")));
        assert!(can_abort_order(Some("pending")));
        assert!(can_abort_order(Some("confirmed")));
        assert!(!can_abort_order(Some("completed")));
        assert!(!can_abort_order(Some("closed")));
        assert!(!can_abort_order(Some("cancelled")));
        assert!(!can_abort_order(None));
    }

    #[test]
    fn transfer_rules() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        assert!(transfer_allowed(a, b, Some("active"), None).is_ok());
        assert!(transfer_allowed(a, a, Some("active"), None).is_err());
        assert!(transfer_allowed(a, b, Some("inactive"), None).is_err());
        assert!(transfer_allowed(a, b, None, None).is_err());
        assert!(transfer_allowed(a, b, Some("active"), Some("blacklist")).is_err());
        assert!(transfer_allowed(a, b, Some("active"), Some("caution")).is_ok());
    }

    #[test]
    fn pending_sorts_first() {
        assert!(disposition_rank("pending") < disposition_rank("keep"));
        assert!(disposition_rank("keep") < disposition_rank("cancel"));
    }
}
