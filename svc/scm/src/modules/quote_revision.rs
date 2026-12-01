//! 报价单改价与撤回（T69）。
//!
//! T68 让受邀方能在弹窗里直接录报价，但报价一落 `submitted` 就锁死了：
//! 供应商报错价、或业务要作废某家报价，都没有出口，只能把整张询价单取消。
//! 这里补两条异常路径——定标前的**改价重报**与**撤回**，并且只允许在未定标时走。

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

use super::inquiry_quick_quote::line_total;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/sourcing/inquiry-quotes/{id}/quotes/{quote_id}",
            get(get_quote_detail),
        )
        .route(
            "/sourcing/inquiry-quotes/{id}/quotes/{quote_id}/replace",
            post(replace_quote),
        )
        .route(
            "/sourcing/inquiry-quotes/{id}/quotes/{quote_id}/withdraw",
            post(withdraw_quote),
        )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteDetailLine {
    pub inquiry_item_id: String,
    pub unit_price: f64,
    pub lead_time_days: Option<i32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteDetail {
    pub quote_id: String,
    pub quote_no: String,
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub status: String,
    pub total_amount: f64,
    pub delivery_days: Option<i32>,
    pub payment_terms: Option<String>,
    pub remarks: Option<String>,
    pub items: Vec<QuoteDetailLine>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceLineInput {
    #[serde(alias = "inquiry_item_id")]
    pub inquiry_item_id: Uuid,
    #[serde(alias = "unit_price")]
    pub unit_price: f64,
    #[serde(default, alias = "lead_time_days")]
    pub lead_time_days: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceQuoteRequest {
    pub items: Vec<ReplaceLineInput>,
    #[serde(default, alias = "delivery_days")]
    pub delivery_days: Option<i32>,
    #[serde(default, alias = "payment_terms")]
    pub payment_terms: Option<String>,
    #[serde(default)]
    pub remarks: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteRevisionResult {
    pub quote_id: String,
    pub quote_no: String,
    pub status: String,
    pub total_amount: f64,
    pub line_count: usize,
}

/// 报价是否还能改：未定标、且询价单仍在进行中。
#[must_use]
pub fn is_revisable(inquiry_status: &str, awarded_quote_id: Option<Uuid>) -> bool {
    awarded_quote_id.is_none() && matches!(inquiry_status, "active" | "completed")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:quote:read"])),
    path = "/sourcing/inquiry-quotes/{id}/quotes/{quote_id}",
    params(("id" = uuid::Uuid, Path, description = "询价单 ID"), ("quote_id" = uuid::Uuid, Path, description = "报价 ID")),
    responses(
        (status = 200, description = "报价详情", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn get_quote_detail(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, quote_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QuoteDetail> {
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

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立报价详情作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT q.id::text AS id, q.quote_no, q.supplier_id::text AS supplier_id,
               s.name AS supplier_name, q.status, q.total_amount::float8 AS total_amount,
               q.delivery_days, q.payment_terms, q.remarks
        FROM scm.supplier_quotes q
        LEFT JOIN scm.suppliers s ON s.id = q.supplier_id AND s.tenant_id = q.tenant_id
        WHERE q.id = $1 AND q.inquiry_id = $2 AND q.tenant_id = $3::uuid
          AND q.deleted_at IS NULL
        "#
    ))
    .bind(quote_id)
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let head = match head {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("报价单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询报价单失败", e)),
    };

    let lines = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT inquiry_item_id::text AS inquiry_item_id,
               unit_price::float8 AS unit_price, lead_time_days
        FROM scm.supplier_quote_items
        WHERE quote_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY created_at
        "#
    ))
    .bind(quote_id)
    .bind(tenant)
    .fetch_all(&mut scope)
    .await;

    match lines {
        Ok(rows) => {
            let items = rows
                .into_iter()
                .map(|row| QuoteDetailLine {
                    inquiry_item_id: row.try_get("inquiry_item_id").unwrap_or_default(),
                    unit_price: row.try_get("unit_price").unwrap_or(0.0),
                    lead_time_days: row.try_get("lead_time_days").ok(),
                })
                .collect();
            ApiResponse::success(
                QuoteDetail {
                    quote_id: head.try_get("id").unwrap_or_default(),
                    quote_no: head.try_get("quote_no").unwrap_or_default(),
                    supplier_id: head.try_get("supplier_id").unwrap_or_default(),
                    supplier_name: head.try_get("supplier_name").ok(),
                    status: head.try_get("status").unwrap_or_default(),
                    total_amount: head.try_get("total_amount").unwrap_or(0.0),
                    delivery_days: head.try_get("delivery_days").ok(),
                    payment_terms: head.try_get("payment_terms").ok(),
                    remarks: head.try_get("remarks").ok(),
                    items,
                },
                "报价单明细",
            )
        }
        Err(e) => {
            tracing::error!("读取报价明细失败: {}", e);
            ApiResponse::server_error("读取报价明细失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:quote:write"])),
    path = "/sourcing/inquiry-quotes/{id}/quotes/{quote_id}/replace",
    params(("id" = uuid::Uuid, Path, description = "询价单 ID"), ("quote_id" = uuid::Uuid, Path, description = "报价 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "报价改价（留痕）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn replace_quote(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, quote_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ReplaceQuoteRequest>,
) -> ApiResponse<QuoteRevisionResult> {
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
            tracing::error!("建立报价改价作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT q.quote_no, i.status AS inquiry_status, i.awarded_quote_id
        FROM scm.supplier_quotes q
        JOIN scm.purchase_inquiries i ON i.id = q.inquiry_id AND i.tenant_id = q.tenant_id
        WHERE q.id = $1 AND q.inquiry_id = $2 AND q.tenant_id = $3::uuid
          AND q.deleted_at IS NULL AND i.deleted_at IS NULL
        "#
    ))
    .bind(quote_id)
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let (quote_no, inquiry_status, awarded) = match head {
        Ok(Some(row)) => (
            row.try_get::<String, _>("quote_no").unwrap_or_default(),
            row.try_get::<String, _>("inquiry_status")
                .unwrap_or_default(),
            row.try_get::<Option<Uuid>, _>("awarded_quote_id")
                .unwrap_or(None),
        ),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("报价单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询报价单失败", e)),
    };

    if !is_revisable(&inquiry_status, awarded) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该询价单已定标或已结束，报价不能再修改".to_string(),
        ));
    }
    if req.items.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请至少填写一行报价".to_string(),
        ));
    }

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
        let amount = line_total(item.unit_price, qty);
        total += amount;
        lines.push((
            item.inquiry_item_id,
            item.unit_price,
            amount,
            item.lead_time_days,
        ));
    }
    let total = (total * 100.0).round() / 100.0;

    // 旧明细整体替换：同一事务内先清后插，插失败整笔回滚，不会留下半份报价
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "DELETE FROM scm.supplier_quote_items WHERE quote_id = $1 AND tenant_id = $2::uuid"
    ))
    .bind(quote_id)
    .bind(tenant)
    .execute(&mut scope)
    .await
    {
        tracing::error!("清空旧报价明细失败: {}", e);
        return ApiResponse::from(TopemsError::internal("清空旧报价明细失败", e));
    }

    let now = Utc::now();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_quotes
        SET total_amount = $2::numeric, delivery_days = $3, payment_terms = $4,
            remarks = $5, status = 'submitted', updated_at = $6
        WHERE id = $1 AND tenant_id = $7::uuid
        "#
    ))
    .bind(quote_id)
    .bind(total)
    .bind(req.delivery_days)
    .bind(&req.payment_terms)
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant)
    .execute(&mut scope)
    .await
    {
        tracing::error!("更新报价单失败: {}", e);
        return ApiResponse::from(TopemsError::internal("更新报价单失败", e));
    }

    for (inquiry_item_id, unit_price, amount, lead_time_days) in &lines {
        let inserted = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.supplier_quote_items \
             (id, quote_id, inquiry_item_id, unit_price, total_price, lead_time_days, tenant_id) \
             VALUES (gen_random_uuid(), $1, $2, $3::numeric, $4::numeric, $5, $6::uuid)"
        ))
        .bind(quote_id)
        .bind(inquiry_item_id)
        .bind(unit_price)
        .bind(amount)
        .bind(lead_time_days)
        .bind(tenant)
        .execute(&mut scope)
        .await;

        if let Err(e) = inserted {
            tracing::error!("写入新报价明细失败: {}", e);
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
        QuoteRevisionResult {
            quote_id: quote_id.to_string(),
            quote_no,
            status: "submitted".to_string(),
            total_amount: total,
            line_count: lines.len(),
        },
        "报价已更新",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:quote:write"])),
    path = "/sourcing/inquiry-quotes/{id}/quotes/{quote_id}/withdraw",
    params(("id" = uuid::Uuid, Path, description = "询价单 ID"), ("quote_id" = uuid::Uuid, Path, description = "报价 ID")),
    responses(
        (status = 200, description = "报价撤回", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn withdraw_quote(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, quote_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<QuoteRevisionResult> {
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
            tracing::error!("建立撤回报价作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT q.quote_no, q.status, q.total_amount::float8 AS total_amount,
               i.status AS inquiry_status, i.awarded_quote_id
        FROM scm.supplier_quotes q
        JOIN scm.purchase_inquiries i ON i.id = q.inquiry_id AND i.tenant_id = q.tenant_id
        WHERE q.id = $1 AND q.inquiry_id = $2 AND q.tenant_id = $3::uuid
          AND q.deleted_at IS NULL AND i.deleted_at IS NULL
        "#
    ))
    .bind(quote_id)
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;

    let (quote_no, quote_status, total, inquiry_status, awarded) = match head {
        Ok(Some(row)) => (
            row.try_get::<String, _>("quote_no").unwrap_or_default(),
            row.try_get::<String, _>("status").unwrap_or_default(),
            row.try_get::<f64, _>("total_amount").unwrap_or(0.0),
            row.try_get::<String, _>("inquiry_status")
                .unwrap_or_default(),
            row.try_get::<Option<Uuid>, _>("awarded_quote_id")
                .unwrap_or(None),
        ),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("报价单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询报价单失败", e)),
    };

    if quote_status != "submitted" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "这份报价尚未提交，无需撤回".to_string(),
        ));
    }
    if !is_revisable(&inquiry_status, awarded) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该询价单已定标或已结束，报价不能撤回".to_string(),
        ));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.supplier_quotes SET status = 'draft', updated_at = $2 \
         WHERE id = $1 AND tenant_id = $3::uuid"
    ))
    .bind(quote_id)
    .bind(Utc::now())
    .bind(tenant)
    .execute(&mut scope)
    .await
    {
        tracing::error!("撤回报价失败: {}", e);
        return ApiResponse::from(TopemsError::internal("撤回报价失败", e));
    }

    let line_count: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.supplier_quote_items \
         WHERE quote_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(quote_id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        QuoteRevisionResult {
            quote_id: quote_id.to_string(),
            quote_no,
            status: "draft".to_string(),
            total_amount: total,
            line_count: usize::try_from(line_count).unwrap_or(0),
        },
        "报价已撤回，可修改后重新提交",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revisable_only_before_award() {
        assert!(is_revisable("active", None));
        assert!(is_revisable("completed", None));
        assert!(!is_revisable("active", Some(Uuid::nil())));
        assert!(!is_revisable("cancelled", None));
        assert!(!is_revisable("draft", None));
    }
}
