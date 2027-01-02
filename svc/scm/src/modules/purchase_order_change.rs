//! 采购订单变更与剩余终止（T70）。
//!
//! 订单一旦审批，数量、单价、交期就全部锁死：业务要顺延交期、供应商只能供一半，
//! 都只能在系统外口头确认，系统里查不到任何痕迹。这里补两块：
//! 定标后的**变更**（带逐行前后值与变更序号）与**剩余终止**（不再要剩下的货）。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/{id}/change/preview", get(change_preview))
        .route("/purchase-orders/{id}/change", post(apply_change))
        .route("/purchase-orders/{id}/terminate", post(terminate_order))
}

/// 允许变更/终止的订单状态：已进入执行阶段、尚未收尾。
const CHANGEABLE_STATUSES: [&str; 2] = ["approved", "confirmed"];

/// 订单是否还能改：执行中且没有已收货的入库单。
#[must_use]
pub fn is_changeable(status: &str, received_inbounds: i64) -> bool {
    CHANGEABLE_STATUSES.contains(&status) && received_inbounds == 0
}

/// 变更/终止不能做的原因（空表示可以）。
#[must_use]
pub fn change_block_reason(status: &str, received_inbounds: i64) -> Option<String> {
    if !CHANGEABLE_STATUSES.contains(&status) {
        return Some(format!(
            "订单当前状态为 {status}，只有已审批/已确认的订单可以变更"
        ));
    }
    if received_inbounds > 0 {
        return Some(format!(
            "订单已有 {received_inbounds} 张入库单收货，变更会影响已入库数量，请改用终止剩余或创建新订单"
        ));
    }
    None
}

/// 行金额保留两位。
#[must_use]
pub fn line_amount(quantity: f64, unit_price: f64) -> f64 {
    if !quantity.is_finite() || !unit_price.is_finite() || quantity < 0.0 || unit_price < 0.0 {
        return 0.0;
    }
    (quantity * unit_price * 100.0).round() / 100.0
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePreviewItem {
    pub line_no: i32,
    pub item_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub unit_price: f64,
    pub total_price: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePreview {
    pub order_id: String,
    pub po_no: String,
    pub status: String,
    pub changeable: bool,
    pub block_reason: Option<String>,
    pub received_inbounds: i64,
    pub change_count: i64,
    pub expected_date: Option<String>,
    pub total_amount: f64,
    /// T154：订单挂着合同时，变更前把额度一并亮出来
    pub contract_id: Option<String>,
    pub contract_no: Option<String>,
    pub contract_status: Option<String>,
    pub contract_days_left: Option<i64>,
    pub contract_total_amount: Option<f64>,
    pub contract_remaining_amount: Option<f64>,
    pub items: Vec<ChangePreviewItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeItemInput {
    #[serde(alias = "line_no")]
    pub line_no: i32,
    #[serde(default)]
    pub quantity: Option<f64>,
    #[serde(default)]
    pub unit_price: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRequest {
    #[serde(default, alias = "expected_date")]
    pub expected_date: Option<String>,
    pub items: Vec<ChangeItemInput>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeResult {
    pub order_id: String,
    pub po_no: String,
    pub change_no: i32,
    pub before_total: f64,
    pub after_total: f64,
    pub changed_lines: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminateResult {
    pub order_id: String,
    pub po_no: String,
    pub status: String,
    pub cancelled_lines: usize,
    pub reason: String,
}

/// 业务日期按 Asia/Shanghai 解释。
///
/// `scm.purchase_orders.expected_date` 在库里是 timestamptz，直接读 UTC 再格式化会因
/// 本地午夜偏移而少一天（12-15 存成 12-14T16:00Z），所以读写两端都显式按业务时区折算。
fn parse_date(raw: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map_err(|_| format!("交期格式不正确（应为 YYYY-MM-DD）：{raw}"))
}

fn read_business_date(row: &sqlx::postgres::PgRow, key: &str) -> Option<NaiveDate> {
    let raw: Option<String> = row.try_get(key).ok().flatten();
    raw.and_then(|v| NaiveDate::parse_from_str(&v, "%Y-%m-%d").ok())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/{id}/change/preview",
    params(("id" = uuid::Uuid, Path, description = "采购订单 ID")),
    responses(
        (status = 200, description = "订单变更预检", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn change_preview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ChangePreview> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no, po.status, po.total_amount::float8 AS total_amount, po.contract_id,
               to_char(po.expected_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD')
                   AS expected_date_text,
               (SELECT COUNT(*) FROM scm.wms_inbound_order_snapshots s
                WHERE s.purchase_order_id = po.id AND s.tenant_id = po.tenant_id
                  AND s.status = 'received' AND s.deleted_at IS NULL) AS received_inbounds,
               (SELECT COUNT(*) FROM scm.po_change_logs l
                WHERE l.po_id = po.id AND l.tenant_id = po.tenant_id
                  AND l.deleted_at IS NULL) AS change_count,
               c.contract_no, c.status AS contract_status,
               (c.expiry_date - CURRENT_DATE)::int AS contract_days_left,
               COALESCE(c.total_amount, 0)::float8 AS contract_total_amount,
               COALESCE((
                   SELECT SUM(COALESCE(o.total_amount, 0))
                   FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL AND o.id <> po.id
               ), 0)::float8 AS contract_ordered_amount
        FROM scm.purchase_orders po
        LEFT JOIN scm.purchase_contracts c
               ON c.id = po.contract_id AND c.deleted_at IS NULL
        WHERE po.id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let head = match head {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询订单失败", e)),
    };

    let items = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT line_no, item_name, specification, unit,
               quantity::float8 AS quantity, unit_price::float8 AS unit_price,
               total_price::float8 AS total_price
        FROM scm.purchase_order_items
        WHERE order_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY line_no
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match items {
        Ok(rows) => {
            let items = rows
                .into_iter()
                .map(|row| ChangePreviewItem {
                    line_no: row.try_get("line_no").unwrap_or(0),
                    item_name: row.try_get("item_name").unwrap_or_default(),
                    specification: row.try_get("specification").ok(),
                    unit: row.try_get("unit").ok(),
                    quantity: row.try_get("quantity").unwrap_or(0.0),
                    unit_price: row.try_get("unit_price").unwrap_or(0.0),
                    total_price: row.try_get("total_price").unwrap_or(0.0),
                })
                .collect();

            let status: String = head.try_get("status").unwrap_or_default();
            let received: i64 = head.try_get("received_inbounds").unwrap_or(0);
            let expected = read_business_date(&head, "expected_date_text")
                .map(|v| v.format("%Y-%m-%d").to_string());
            let contract_total: Option<f64> = head
                .try_get::<Option<f64>, _>("contract_total_amount")
                .ok()
                .flatten();
            let contract_ordered: Option<f64> = head
                .try_get::<Option<f64>, _>("contract_ordered_amount")
                .ok()
                .flatten();

            ApiResponse::success(
                ChangePreview {
                    order_id: id.to_string(),
                    po_no: head.try_get("po_no").unwrap_or_default(),
                    status: status.clone(),
                    changeable: is_changeable(&status, received),
                    block_reason: change_block_reason(&status, received),
                    received_inbounds: received,
                    change_count: head.try_get("change_count").unwrap_or(0),
                    expected_date: expected,
                    total_amount: head.try_get("total_amount").unwrap_or(0.0),
                    contract_id: head
                        .try_get::<Option<Uuid>, _>("contract_id")
                        .ok()
                        .flatten()
                        .map(|v| v.to_string()),
                    contract_no: head.try_get("contract_no").ok().flatten(),
                    contract_status: head.try_get("contract_status").ok().flatten(),
                    contract_days_left: head
                        .try_get::<Option<i32>, _>("contract_days_left")
                        .ok()
                        .flatten()
                        .map(i64::from),
                    contract_total_amount: contract_total,
                    contract_remaining_amount: contract_total.map(|t| {
                        ((t - contract_ordered.unwrap_or(0.0)).max(0.0) * 100.0).round() / 100.0
                    }),
                    items,
                },
                "订单变更预检",
            )
        }
        Err(e) => {
            tracing::error!("读取订单明细失败: {}", e);
            ApiResponse::server_error("读取订单明细失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/{id}/change",
    params(("id" = uuid::Uuid, Path, description = "采购订单 ID")),
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "订单变更落库（留痕）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn apply_change(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ChangeRequest>,
) -> ApiResponse<ChangeResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立订单变更作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no, po.status, po.total_amount::float8 AS total_amount, po.contract_id,
               to_char(po.expected_date AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD')
                   AS expected_date_text,
               (SELECT COUNT(*) FROM scm.wms_inbound_order_snapshots s
                WHERE s.purchase_order_id = po.id AND s.tenant_id = po.tenant_id
                  AND s.status = 'received' AND s.deleted_at IS NULL) AS received_inbounds,
               (SELECT COUNT(*) FROM scm.po_change_logs l
                WHERE l.po_id = po.id AND l.tenant_id = po.tenant_id
                  AND l.deleted_at IS NULL) AS change_count,
               c.contract_no, c.status AS contract_status,
               (c.expiry_date - CURRENT_DATE)::int AS contract_days_left,
               COALESCE(c.total_amount, 0)::float8 AS contract_total_amount,
               COALESCE((
                   SELECT SUM(COALESCE(o.total_amount, 0))
                   FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL AND o.id <> po.id
               ), 0)::float8 AS contract_ordered_amount
        FROM scm.purchase_orders po
        LEFT JOIN scm.purchase_contracts c
               ON c.id = po.contract_id AND c.deleted_at IS NULL
        WHERE po.id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let head = match head {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询订单失败", e)),
    };

    let status: String = head.try_get("status").unwrap_or_default();
    let received: i64 = head.try_get("received_inbounds").unwrap_or(0);
    if let Some(reason) = change_block_reason(&status, received) {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    let before_total: f64 = head.try_get("total_amount").unwrap_or(0.0);
    let before_expected = read_business_date(&head, "expected_date_text");
    let change_count: i64 = head.try_get("change_count").unwrap_or(0);
    let po_no: String = head.try_get("po_no").unwrap_or_default();

    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|v| v.chars().count() >= 2)
        .map(ToString::to_string);
    if reason.is_none() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请填写变更原因（不少于 2 个字），变更需要留痕".to_string(),
        ));
    }
    let reason = reason.unwrap_or_default();

    // 读现有明细，逐行比对
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT line_no, item_name, quantity::float8 AS quantity, unit_price::float8 AS unit_price
        FROM scm.purchase_order_items
        WHERE order_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY line_no
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("读取订单明细失败", e)),
    };
    if rows.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该订单没有明细行，无法变更".to_string(),
        ));
    }

    let mut changes: Vec<serde_json::Value> = Vec::new();
    let mut new_total = 0.0_f64;

    for row in &rows {
        let line_no: i32 = row.try_get("line_no").unwrap_or(0);
        let item_name: String = row.try_get("item_name").unwrap_or_default();
        let old_qty: f64 = row.try_get("quantity").unwrap_or(0.0);
        let old_price: f64 = row
            .try_get::<Option<f64>, _>("unit_price")
            .ok()
            .flatten()
            .unwrap_or(0.0);

        let input = req.items.iter().find(|v| v.line_no == line_no);
        let qty = input.and_then(|v| v.quantity).unwrap_or(old_qty);
        let price = input.and_then(|v| v.unit_price).unwrap_or(old_price);

        if qty <= 0.0 {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "第 {line_no} 行数量必须大于 0"
            )));
        }
        if price < 0.0 {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "第 {line_no} 行单价不能为负数"
            )));
        }

        let amount = line_amount(qty, price);
        new_total += amount;

        let qty_changed = (qty - old_qty).abs() > 1e-9;
        let price_changed = (price - old_price).abs() > 1e-9;
        if qty_changed || price_changed {
            changes.push(serde_json::json!({
                "lineNo": line_no,
                "itemName": item_name,
                "beforeQuantity": old_qty,
                "afterQuantity": qty,
                "beforeUnitPrice": old_price,
                "afterUnitPrice": price,
            }));

            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                UPDATE scm.purchase_order_items
                SET quantity = $1::numeric, unit_price = $2::numeric, total_price = $3::numeric,
                    updated_at = $4
                WHERE order_id = $5 AND line_no = $6 AND tenant_id = $7::uuid
                  AND deleted_at IS NULL
                "#
            ))
            .bind(qty)
            .bind(price)
            .bind(amount)
            .bind(Utc::now())
            .bind(id)
            .bind(line_no)
            .bind(tenant)
            .execute(&mut scope)
            .await
            {
                tracing::error!("更新订单明细失败: {}", e);
                return ApiResponse::from(TopemsError::internal("更新订单明细失败", e));
            }
        }
    }

    let after_expected = match req.expected_date.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match parse_date(raw) {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
        },
        _ => before_expected,
    };
    let date_changed = match (before_expected, after_expected) {
        (Some(a), Some(b)) => a != b,
        (None, Some(_)) => true,
        _ => false,
    };

    if changes.is_empty() && !date_changed {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "没有任何变更：数量、单价与交期都和原来一致".to_string(),
        ));
    }

    let new_total = (new_total * 100.0).round() / 100.0;

    // T154：变更单不重新传 contract_id，也要按变更后的总额复核合同额度
    let contract_id: Option<Uuid> = head.try_get("contract_id").ok().flatten();
    if let Some(cid) = contract_id {
        let guard = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT c.contract_no, c.status,
                   (c.expiry_date - CURRENT_DATE)::int AS days_left,
                   COALESCE(c.total_amount, 0)::float8 AS total_amount,
                   COALESCE((
                       SELECT SUM(COALESCE(o.total_amount, 0))
                       FROM scm.purchase_orders o
                       WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                         AND o.deleted_at IS NULL AND o.id <> $3::uuid
                   ), 0)::float8 AS ordered_amount
            FROM scm.purchase_contracts c
            WHERE c.id = $1 AND c.tenant_id = $2::uuid AND c.deleted_at IS NULL
            "#
        ))
        .bind(cid)
        .bind(tenant)
        .bind(id)
        .fetch_optional(&mut scope)
        .await;

        match guard {
            Ok(Some(row)) => {
                let contract_no: String = row.try_get("contract_no").unwrap_or_default();
                let contract_status: String = row.try_get("status").unwrap_or_default();
                let days_left = row
                    .try_get::<Option<i32>, _>("days_left")
                    .ok()
                    .flatten()
                    .map(i64::from);
                let total: f64 = row.try_get("total_amount").unwrap_or(0.0);
                let ordered: f64 = row.try_get("ordered_amount").unwrap_or(0.0);
                if let Some(reason) = super::contract_orderability::order_block_reason(
                    &contract_no,
                    &contract_status,
                    days_left,
                    total,
                    ordered,
                    new_total,
                ) {
                    return ApiResponse::from(TopemsError::ValidationFailed(format!(
                        "变更后金额超出合同可用额度：{reason}"
                    )));
                }
            }
            Ok(None) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "关联的采购合同不存在或已删除".to_string(),
                ))
            }
            Err(e) => {
                tracing::error!("校验变更后合同额度失败: {}", e);
                return ApiResponse::from(TopemsError::internal("校验合同额度失败", e));
            }
        }
    }
    let change_no = i32::try_from(change_count + 1).unwrap_or(1);
    let changed_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET total_amount = $1::numeric,
            expected_date = ($2::date + time '00:00') AT TIME ZONE 'Asia/Shanghai',
            updated_at = $3
        WHERE id = $4 AND tenant_id = $5::uuid
        "#
    ))
    .bind(new_total)
    .bind(after_expected)
    .bind(Utc::now())
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await
    {
        tracing::error!("更新订单金额失败: {}", e);
        return ApiResponse::from(TopemsError::internal("更新订单金额失败", e));
    }

    let snapshot = serde_json::Value::Array(changes.clone());
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_change_logs
        (id, tenant_id, po_id, po_no, change_no, before_total, after_total,
         before_expected_date, after_expected_date, item_changes, reason, changed_by, created_at)
        VALUES (gen_random_uuid(), $1::uuid, $2, $3, $4, $5::numeric, $6::numeric,
                ($7::date + time '00:00') AT TIME ZONE 'Asia/Shanghai',
                ($8::date + time '00:00') AT TIME ZONE 'Asia/Shanghai',
                $9::jsonb, $10, $11, $12)
        "#
    ))
    .bind(tenant)
    .bind(id)
    .bind(&po_no)
    .bind(change_no)
    .bind(before_total)
    .bind(new_total)
    .bind(before_expected)
    .bind(after_expected)
    .bind(snapshot.to_string())
    .bind(&reason)
    .bind(changed_by)
    .bind(Utc::now())
    .execute(&mut scope)
    .await
    {
        tracing::error!("写入变更记录失败: {}", e);
        return ApiResponse::from(TopemsError::internal("写入变更记录失败", e));
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        ChangeResult {
            order_id: id.to_string(),
            po_no,
            change_no,
            before_total,
            after_total: new_total,
            changed_lines: changes.len(),
        },
        "订单已变更",
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminateRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    path = "/purchase-orders/{id}/terminate",
    params(("id" = uuid::Uuid, Path, description = "采购订单 ID")),
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "订单终止", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn terminate_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<TerminateRequest>,
) -> ApiResponse<TerminateResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:approve") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立订单终止作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT po_no, status FROM scm.purchase_orders \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let (po_no, status) = match head {
        Ok(Some(row)) => (
            row.try_get::<String, _>("po_no").unwrap_or_default(),
            row.try_get::<String, _>("status").unwrap_or_default(),
        ),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询订单失败", e)),
    };

    if !CHANGEABLE_STATUSES.contains(&status.as_str()) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "订单当前状态为 {status}，只有已审批/已确认的订单可以终止剩余"
        )));
    }

    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|v| v.chars().count() >= 2)
        .map(ToString::to_string);
    let reason = match reason {
        Some(v) => v,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "请填写终止原因（不少于 2 个字）".to_string(),
            ))
        }
    };

    let line_count: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_order_items \
         WHERE order_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计订单行数失败: {}", e);
            return ApiResponse::server_error("统计订单行数失败");
        }
    };

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET status = 'closed', closed_at = $1, closed_reason = $2, updated_at = $1
        WHERE id = $3 AND tenant_id = $4::uuid
        "#
    ))
    .bind(Utc::now())
    .bind(&reason)
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await
    {
        tracing::error!("终止订单失败: {}", e);
        return ApiResponse::from(TopemsError::internal("终止订单失败", e));
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        TerminateResult {
            order_id: id.to_string(),
            po_no,
            status: "closed".to_string(),
            cancelled_lines: usize::try_from(line_count).unwrap_or(0),
            reason,
        },
        "剩余已终止，订单关闭",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changeable_only_when_executing_and_untouched() {
        assert!(is_changeable("approved", 0));
        assert!(is_changeable("confirmed", 0));
        assert!(!is_changeable("approved", 1));
        assert!(!is_changeable("pending", 0));
        assert!(!is_changeable("closed", 0));
        assert!(change_block_reason("approved", 0).is_none());
        assert!(change_block_reason("approved", 2).is_some());
        assert!(change_block_reason("draft", 0).is_some());
    }

    #[test]
    fn line_amount_rounds_to_cents() {
        assert_eq!(line_amount(3.0, 12.345), 37.04);
        assert_eq!(line_amount(0.0, 100.0), 0.0);
        assert_eq!(line_amount(-1.0, 10.0), 0.0);
    }
}
