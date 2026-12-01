//! 询价单内快速录入报价（T68）。
//!
//! T67 让缺口可以补邀，但补完还得绕到「供应商报价」页手工挑供应商建单，
//! 链路没接上。这里给受邀但未报价的供应商一条直达路径：按询价行预填、填单价、
//! 一次提交，直接生成 `submitted` 的报价单，回到比价弹窗就能定标。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/sourcing/inquiry-quotes/{id}/lines", get(list_quote_lines))
        .route(
            "/sourcing/inquiry-quotes/{id}/quick-quote",
            post(create_quick_quote),
        )
}

/// 单价 × 数量，保留两位。
#[must_use]
pub fn line_total(unit_price: f64, quantity: f64) -> f64 {
    if !unit_price.is_finite() || !quantity.is_finite() || unit_price < 0.0 || quantity < 0.0 {
        return 0.0;
    }
    (unit_price * quantity * 100.0).round() / 100.0
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteLine {
    pub inquiry_item_id: String,
    pub item_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub target_price: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickQuoteLineInput {
    #[serde(alias = "inquiry_item_id")]
    pub inquiry_item_id: Uuid,
    #[serde(alias = "unit_price")]
    pub unit_price: f64,
    #[serde(default, alias = "lead_time_days")]
    pub lead_time_days: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickQuoteRequest {
    #[serde(alias = "supplier_id")]
    pub supplier_id: Uuid,
    pub items: Vec<QuickQuoteLineInput>,
    #[serde(default, alias = "delivery_days")]
    pub delivery_days: Option<i32>,
    #[serde(default, alias = "payment_terms")]
    pub payment_terms: Option<String>,
    #[serde(default)]
    pub remarks: Option<String>,
    /// 默认 true：录入即提交，省掉「再点一次提交」
    #[serde(default = "default_submit")]
    pub submit: bool,
}

fn default_submit() -> bool {
    true
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickQuoteResult {
    pub quote_id: String,
    pub quote_no: String,
    pub status: String,
    pub total_amount: f64,
    pub line_count: usize,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:quote:read"])),
    path = "/sourcing/inquiry-quotes/{id}/lines",
    params(("id" = uuid::Uuid, Path, description = "询价单 ID")),
    responses(
        (status = 200, description = "报价明细行", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn list_quote_lines(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<QuoteLine>> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:quote:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:comparison:read",
        &ModulePermission::PriceComparisonRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, item_name, specification, unit,
               quantity::float8 AS quantity, target_price::float8 AS target_price
        FROM scm.purchase_inquiry_items
        WHERE inquiry_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY created_at
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match rows {
        Ok(rows) => {
            let lines = rows
                .into_iter()
                .map(|row| QuoteLine {
                    inquiry_item_id: row.try_get("id").unwrap_or_default(),
                    item_name: row.try_get("item_name").unwrap_or_default(),
                    specification: row.try_get("specification").ok(),
                    unit: row.try_get("unit").ok(),
                    quantity: row.try_get("quantity").unwrap_or(0.0),
                    target_price: row.try_get("target_price").ok(),
                })
                .collect();
            ApiResponse::success(lines, "询价明细行")
        }
        Err(e) => {
            tracing::error!("读取询价明细行失败: {}", e);
            ApiResponse::server_error("读取询价明细行失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:quote:write"])),
    path = "/sourcing/inquiry-quotes/{id}/quick-quote",
    params(("id" = uuid::Uuid, Path, description = "询价单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "快速报价结果", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn create_quick_quote(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<QuickQuoteRequest>,
) -> ApiResponse<QuickQuoteResult> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:quote:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:comparison:write",
        &ModulePermission::PriceComparisonWrite,
    ) {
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
            tracing::error!("建立快速报价作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    // 1. 询价单必须处于可报价状态
    let head = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT status, inquiry_no FROM scm.purchase_inquiries \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let (status, inquiry_no) = match head {
        Ok(Some(row)) => (
            row.try_get::<String, _>("status").unwrap_or_default(),
            row.try_get::<String, _>("inquiry_no").unwrap_or_default(),
        ),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("询价单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询询价单失败", e)),
    };
    if status != "active" && status != "completed" {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "询价单 {inquiry_no} 当前状态为 {status}，只有已发布的询价单可以录入报价"
        )));
    }

    // 2. 只有受邀供应商能报价（受邀名单存在时）
    let invited = sqlx::query_scalar::<_, bool>(only_own_schema_query!(
        "scm",
        r#"
        SELECT EXISTS (
            SELECT 1 FROM scm.purchase_inquiry_suppliers
            WHERE inquiry_id = $1 AND supplier_id = $2 AND tenant_id = $3::uuid
              AND deleted_at IS NULL
        )
        "#
    ))
    .bind(id)
    .bind(req.supplier_id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(false);
    if !invited {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该供应商不在受邀名单中，请先在「受邀供应商」里补邀".to_string(),
        ));
    }

    // 3. 已提交过报价的不要重复录
    let already = sqlx::query_scalar::<_, bool>(only_own_schema_query!(
        "scm",
        r#"
        SELECT EXISTS (
            SELECT 1 FROM scm.supplier_quotes
            WHERE inquiry_id = $1 AND supplier_id = $2 AND tenant_id = $3::uuid
              AND deleted_at IS NULL AND status = 'submitted'
        )
        "#
    ))
    .bind(id)
    .bind(req.supplier_id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(false);
    if already {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该供应商已经提交过这张询价单的报价".to_string(),
        ));
    }

    if req.items.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请至少填写一行报价".to_string(),
        ));
    }

    // 4. 明细：询价行必须属于这张单，取数量算金额
    let mut total = 0.0_f64;
    let mut lines: Vec<(Uuid, f64, f64, Option<i32>)> = Vec::with_capacity(req.items.len());
    for item in &req.items {
        if item.unit_price < 0.0 {
            return ApiResponse::from(TopemsError::ValidationFailed("单价不能为负数".to_string()));
        }
        let qty = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
            "scm",
            "SELECT quantity::float8 FROM scm.purchase_inquiry_items \
             WHERE id = $1 AND inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
        ))
        .bind(item.inquiry_item_id)
        .bind(id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await;

        let qty = match qty {
            Ok(Some(v)) => v,
            Ok(None) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "报价行不属于该询价单".to_string(),
                ))
            }
            Err(e) => return ApiResponse::from(TopemsError::internal("查询询价行失败", e)),
        };
        let line_total = line_total(item.unit_price, qty);
        total += line_total;
        lines.push((
            item.inquiry_item_id,
            item.unit_price,
            line_total,
            item.lead_time_days,
        ));
    }
    let total = (total * 100.0).round() / 100.0;

    // 5. 写报价单头 + 明细
    let quote_id = Uuid::new_v4();
    let quote_no = match next_quote_no(&mut scope, tenant).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("生成报价单号失败", e)),
    };
    let now = Utc::now();
    let quote_status = if req.submit { "submitted" } else { "draft" };

    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_quotes
        (id, inquiry_id, supplier_id, quote_no, quote_date, total_amount, currency,
         delivery_days, payment_terms, status, remarks, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6::numeric, 'CNY', $7, $8, $9, $10, $11, $11, $12::uuid)
        "#
    ))
    .bind(quote_id)
    .bind(id)
    .bind(req.supplier_id)
    .bind(&quote_no)
    .bind(now)
    .bind(total)
    .bind(req.delivery_days)
    .bind(&req.payment_terms)
    .bind(quote_status)
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant)
    .execute(&mut scope)
    .await;

    if let Err(e) = inserted {
        tracing::error!("快速报价写入报价单失败: {}", e);
        return ApiResponse::from(TopemsError::internal("写入报价单失败", e));
    }

    for (inquiry_item_id, unit_price, line_total, lead_time_days) in &lines {
        let inserted = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.supplier_quote_items \
             (id, quote_id, inquiry_item_id, unit_price, total_price, lead_time_days, tenant_id) \
             VALUES (gen_random_uuid(), $1, $2, $3::numeric, $4::numeric, $5, $6::uuid)"
        ))
        .bind(quote_id)
        .bind(inquiry_item_id)
        .bind(unit_price)
        .bind(line_total)
        .bind(lead_time_days)
        .bind(tenant)
        .execute(&mut scope)
        .await;

        if let Err(e) = inserted {
            tracing::error!("快速报价写入明细失败: {}", e);
            return ApiResponse::from(TopemsError::internal("写入报价明细失败", e));
        }
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        QuickQuoteResult {
            quote_id: quote_id.to_string(),
            quote_no,
            status: quote_status.to_string(),
            total_amount: total,
            line_count: lines.len(),
        },
        "报价已录入",
    )
}

async fn next_quote_no(
    txn: &mut topems_shared_db::ScopedTxn<'_>,
    tenant: Uuid,
) -> Result<String, sqlx::Error> {
    let base = Utc::now().format("QT-%Y%m%d%H%M%S").to_string();
    let exists: Option<i32> = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT 1 FROM scm.supplier_quotes WHERE quote_no = $1 AND tenant_id = $2::uuid LIMIT 1"
    ))
    .bind(&base)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await?;

    if exists.is_none() {
        return Ok(base);
    }
    let millis = Utc::now().format("%3f").to_string();
    Ok(format!("{base}{millis}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_total_rounds_to_cents() {
        assert_eq!(line_total(12.345, 3.0), 37.04);
        assert_eq!(line_total(10.0, 2.5), 25.0);
    }

    #[test]
    fn invalid_inputs_yield_zero() {
        assert_eq!(line_total(-1.0, 2.0), 0.0);
        assert_eq!(line_total(f64::NAN, 1.0), 0.0);
    }
}
