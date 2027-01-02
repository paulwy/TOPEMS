//! SCM 询价单「报价对比 + 定标」（`scm.purchase_inquiries.awarded_*`）。
//!
//! 链路：询价单（purchase_inquiry）→ 受邀供应商（inquiry_supplier）→ 供应商报价
//! （price_comparison 的 `/quotes`）→ **横向比价并选定中标方（本模块）**。
//! 此前比价只存在于 `price_comparisons` 表里，靠人工填一家报价单去和评分凑，
//! 询价单本身没有「选了谁」的落点，报价与后续采购订单之间断链。
//!
//! 口径：
//! - 只有 `submitted` 状态的报价单参与对比与最低价判定（`draft` 只列在报价清单里
//!   并标注未提交，避免用半成品价格误导采购决策）。
//! - 最低价按询价明细行逐行比较，允许并列；目标价来自询价行 `target_price`。
//! - 定标前置：询价单已发布（active）或已截止（completed），且尚未定标；中标报价
//!   必须属于本询价单、未删除、已提交。
//! - 定标副作用：询价单置 `completed` 并写 awarded_*；中标供应商名单置 `quoted`，
//!   其余仍为 `invited` 的置 `declined`（未中标退出）。
//! - 撤销定标：清 awarded_*、状态回 `active`；此前因定标被置 `declined` 的名单
//!   按「有无报价单」恢复为 `quoted` / `invited`。

use std::collections::HashMap;

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::supplier_quote_status::SupplierQuoteStatus;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/inquiries/{id}/quote-comparison",
            get(get_quote_comparison),
        )
        .route(
            "/inquiries/{id}/award",
            post(award_inquiry_quote).delete(revoke_inquiry_award),
        )
}

#[derive(Debug, Clone, FromRow)]
struct InquiryHeadRow {
    inquiry_no: String,
    title: String,
    status: String,
    deadline: Option<DateTime<Utc>>,
    awarded_quote_id: Option<Uuid>,
    awarded_supplier_id: Option<Uuid>,
    awarded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
struct ComparisonItemRow {
    id: Uuid,
    item_name: String,
    specification: Option<String>,
    unit: Option<String>,
    quantity: f64,
    target_price: Option<f64>,
}

#[derive(Debug, Clone, FromRow)]
struct QuoteHeadRow {
    id: Uuid,
    quote_no: String,
    supplier_id: Uuid,
    supplier_name: Option<String>,
    status: String,
    total_amount: Option<f64>,
    delivery_days: Option<i32>,
    valid_until: Option<DateTime<Utc>>,
    payment_terms: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
struct QuoteLineRow {
    quote_id: Uuid,
    inquiry_item_id: Uuid,
    unit_price: f64,
    total_price: f64,
    lead_time_days: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AwardInquiryRequest {
    #[serde(alias = "quoteId", alias = "quote_id")]
    pub quote_id: Uuid,
    /// 报价供应商不足最低要求时的破例理由（T65）。
    #[serde(default, alias = "overrideReason", alias = "override_reason")]
    pub override_reason: Option<String>,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

/// 读询价单头（含定标信息），不存在直接 404。
async fn load_head(
    scope: &mut ScopedTxn<'_>,
    inquiry_id: Uuid,
    tenant_id: Uuid,
) -> Result<InquiryHeadRow, TopemsError> {
    sqlx::query_as::<_, InquiryHeadRow>(only_own_schema_query!(
        "scm",
        "SELECT inquiry_no, title, status, deadline, \
                awarded_quote_id, awarded_supplier_id, awarded_at \
         FROM scm.purchase_inquiries \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(inquiry_id)
    .bind(tenant_id)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| TopemsError::internal("查询询价单失败", e))?
    .ok_or_else(|| TopemsError::ResourceNotFound("询价单不存在".to_string()))
}

/// 组装报价对比视图（列表 + 明细矩阵 + 各家汇总 + 当前定标）。
async fn build_comparison(
    scope: &mut ScopedTxn<'_>,
    inquiry_id: Uuid,
    tenant_id: Uuid,
) -> Result<Value, TopemsError> {
    let head = load_head(scope, inquiry_id, tenant_id).await?;

    let items = sqlx::query_as::<_, ComparisonItemRow>(only_own_schema_query!(
        "scm",
        "SELECT id, item_name, specification, unit, quantity::float8 AS quantity, \
                target_price::float8 AS target_price \
         FROM scm.purchase_inquiry_items \
         WHERE inquiry_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
         ORDER BY created_at, id"
    ))
    .bind(inquiry_id)
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
    .map_err(|e| TopemsError::internal("查询询价明细失败", e))?;

    let quotes = sqlx::query_as::<_, QuoteHeadRow>(only_own_schema_query!(
        "scm",
        "SELECT q.id, q.quote_no, q.supplier_id, s.name AS supplier_name, q.status, \
                q.total_amount::float8 AS total_amount, q.delivery_days, q.valid_until, \
                q.payment_terms, q.created_at \
         FROM scm.supplier_quotes q \
         LEFT JOIN scm.suppliers s ON s.id = q.supplier_id \
         WHERE q.inquiry_id = $1 AND q.tenant_id = $2::uuid AND q.deleted_at IS NULL \
         ORDER BY q.created_at, q.quote_no"
    ))
    .bind(inquiry_id)
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await
    .map_err(|e| TopemsError::internal("查询报价单失败", e))?;

    let quote_ids: Vec<Uuid> = quotes.iter().map(|q| q.id).collect();
    let lines = if quote_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as::<_, QuoteLineRow>(only_own_schema_query!(
            "scm",
            "SELECT quote_id, inquiry_item_id, unit_price::float8 AS unit_price, \
                    total_price::float8 AS total_price, lead_time_days \
             FROM scm.supplier_quote_items \
             WHERE quote_id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ))
        .bind(&quote_ids)
        .bind(tenant_id)
        .fetch_all(&mut *scope)
        .await
        .map_err(|e| TopemsError::internal("查询报价明细失败", e))?
    };

    let mut lines_by_quote: HashMap<Uuid, HashMap<Uuid, &QuoteLineRow>> = HashMap::new();
    for line in &lines {
        lines_by_quote
            .entry(line.quote_id)
            .or_default()
            .insert(line.inquiry_item_id, line);
    }

    // 只有已提交的报价参与比价
    let submitted: Vec<&QuoteHeadRow> = quotes
        .iter()
        .filter(|q| {
            SupplierQuoteStatus::normalize(&q.status) == SupplierQuoteStatus::Submitted.as_db_str()
        })
        .collect();

    // 1) 明细行 × 供应商 矩阵
    let mut min_by_item: HashMap<Uuid, f64> = HashMap::new();
    for item in &items {
        for q in &submitted {
            if let Some(line) = lines_by_quote.get(&q.id).and_then(|m| m.get(&item.id)) {
                min_by_item
                    .entry(item.id)
                    .and_modify(|cur| {
                        if line.unit_price < *cur {
                            *cur = line.unit_price;
                        }
                    })
                    .or_insert(line.unit_price);
            }
        }
    }

    let mut item_views: Vec<Value> = Vec::with_capacity(items.len());
    for item in &items {
        let min_unit = min_by_item.get(&item.id).copied();
        let mut cells: Vec<Value> = Vec::new();
        for q in &submitted {
            let Some(line) = lines_by_quote.get(&q.id).and_then(|m| m.get(&item.id)) else {
                continue;
            };
            let lowest = min_unit
                .map(|m| (line.unit_price - m).abs() < 0.005)
                .unwrap_or(false);
            let save_vs_target = item
                .target_price
                .map(|t| round2((t - line.unit_price) * item.quantity));
            cells.push(json!({
                "quoteId": q.id,
                "supplierId": q.supplier_id,
                "supplierName": q.supplier_name,
                "unitPrice": round2(line.unit_price),
                "totalPrice": round2(line.total_price),
                "leadTimeDays": line.lead_time_days,
                "lowest": lowest,
                "savingVsTarget": save_vs_target,
            }));
        }
        item_views.push(json!({
            "inquiryItemId": item.id,
            "itemName": item.item_name,
            "specification": item.specification,
            "unit": item.unit,
            "quantity": round2(item.quantity),
            "targetPrice": item.target_price.map(round2),
            "minUnitPrice": min_unit.map(round2),
            "quotedCount": cells.len(),
            "quotes": cells,
        }));
    }

    // 2) 各家报价汇总
    let lowest_total = submitted
        .iter()
        .filter_map(|q| q.total_amount.map(|t| (q.id, t)))
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(id, _)| id);

    let mut quote_views: Vec<Value> = Vec::with_capacity(quotes.len());
    for q in &quotes {
        let line_map = lines_by_quote.get(&q.id);
        let quoted_items = line_map.map_or(0, HashMap::len);
        let submitted_flag =
            SupplierQuoteStatus::normalize(&q.status) == SupplierQuoteStatus::Submitted.as_db_str();
        let lowest_items = if submitted_flag {
            line_map
                .map(|m| {
                    m.iter()
                        .filter(|(item_id, line)| {
                            min_by_item
                                .get(item_id)
                                .map(|m| (line.unit_price - m).abs() < 0.005)
                                .unwrap_or(false)
                        })
                        .count()
                })
                .unwrap_or(0)
        } else {
            0
        };
        let missing_items = items.len().saturating_sub(quoted_items);
        // 该家报价相对目标价的总差额（正数=低于目标价，省钱）
        let saving_vs_target = line_map.map(|m| {
            let mut sum = 0.0;
            for item in &items {
                if let (Some(line), Some(target)) = (m.get(&item.id), item.target_price) {
                    sum += (target - line.unit_price) * item.quantity;
                }
            }
            round2(sum)
        });

        quote_views.push(json!({
            "quoteId": q.id,
            "quoteNo": q.quote_no,
            "supplierId": q.supplier_id,
            "supplierName": q.supplier_name,
            "status": SupplierQuoteStatus::normalize(&q.status),
            "submitted": submitted_flag,
            "totalAmount": q.total_amount.map(round2),
            "deliveryDays": q.delivery_days,
            "validUntil": q.valid_until,
            "paymentTerms": q.payment_terms,
            "createdAt": q.created_at,
            "itemCount": quoted_items,
            "missingItemCount": missing_items,
            "lowestItemCount": lowest_items,
            "lowestTotal": lowest_total == Some(q.id),
            "savingVsTarget": saving_vs_target,
        }));
    }

    // 3) 当前定标
    let award = match (head.awarded_quote_id, head.awarded_supplier_id) {
        (Some(quote_id), Some(supplier_id)) => {
            let matched = quotes.iter().find(|q| q.id == quote_id);
            let supplier_name = match matched.and_then(|q| q.supplier_name.clone()) {
                Some(name) => Some(name),
                None => sqlx::query_scalar::<_, String>(only_own_schema_query!(
                    "scm",
                    "SELECT name FROM scm.suppliers WHERE id = $1 AND tenant_id = $2::uuid LIMIT 1"
                ))
                .bind(supplier_id)
                .bind(tenant_id)
                .fetch_optional(&mut *scope)
                .await
                .unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
                    None
                }),
            };
            Some(json!({
                "quoteId": quote_id,
                "quoteNo": matched.map(|q| q.quote_no.clone()),
                "supplierId": supplier_id,
                "supplierName": supplier_name,
                "totalAmount": matched.and_then(|q| q.total_amount).map(round2),
                "awardedAt": head.awarded_at,
            }))
        }
        _ => None,
    };

    let submitted_count = submitted.len();
    Ok(json!({
        "inquiryId": inquiry_id,
        "inquiryNo": head.inquiry_no,
        "title": head.title,
        "status": head.status,
        "deadline": head.deadline,
        "itemCount": items.len(),
        "quoteCount": quotes.len(),
        "submittedQuoteCount": submitted_count,
        "quotes": quote_views,
        "items": item_views,
        "award": award,
    }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:price-comparison:read"])),
    path = "/inquiries/{id}/quote-comparison",
    params(("id" = String, Path, description = "询价单 id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Inquiry not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn get_quote_comparison(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:price-comparison:read") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 报价对比作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    match build_comparison(&mut scope, id, tenant_bind).await {
        Ok(v) => ApiResponse::success(v, "获取报价对比成功"),
        Err(e) => ApiResponse::from(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:price-comparison:write"])),
    request_body = AwardInquiryRequest,
    path = "/inquiries/{id}/award",
    params(("id" = String, Path, description = "询价单 id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Inquiry or quote not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn award_inquiry_quote(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AwardInquiryRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:price-comparison:write") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 询价定标作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = match load_head(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    match head.status.as_str() {
        "draft" => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "询价单还没发布，先发布并收到报价后再定标".to_string(),
            ))
        }
        "cancelled" => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "已取消的询价单不能定标".to_string(),
            ))
        }
        _ => {}
    }
    if head.awarded_quote_id.is_some() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该询价单已定标，如需更换请先撤销定标".to_string(),
        ));
    }

    // T65：定标前校验寻源策略里的「询价最少供应商数」，不足即拒绝（可用 overrideReason 破例）
    let min_suppliers =
        crate::modules::sourcing_rules::load_min_suppliers_for_rfq(&mut scope, tenant_bind).await;
    let quote_suppliers = match crate::modules::sourcing_rules::count_submitted_suppliers(
        &mut scope,
        tenant_bind,
        id,
    )
    .await
    {
        Ok(n) => n,
        Err(e) => {
            tracing::error!("统计询价报价供应商数失败: {}", e);
            return ApiResponse::from(TopemsError::internal("统计询价报价供应商数失败", e));
        }
    };
    let override_reason = req
        .override_reason
        .as_deref()
        .map(str::trim)
        .filter(|v| v.chars().count() >= 4);
    if let Some(reason) =
        crate::modules::sourcing_rules::quote_shortfall(quote_suppliers, min_suppliers)
    {
        if override_reason.is_none() {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "{}；如确需破例定标，请在定标时填写不少于 4 个字的破例理由",
                reason
            )));
        }
        tracing::warn!(
            inquiry = %id, quote_suppliers, min_suppliers,
            reason = %override_reason.unwrap_or_default(),
            "询价报价供应商不足最低要求，按破例理由定标"
        );
    }

    let quote = sqlx::query_as::<_, (Uuid, String)>(only_own_schema_query!(
        "scm",
        "SELECT supplier_id, status FROM scm.supplier_quotes \
         WHERE id = $1 AND inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(req.quote_id)
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    let (supplier_id, quote_status) = match quote {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "报价单不存在或不属于该询价单".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询报价单失败", e)),
    };
    if SupplierQuoteStatus::normalize(&quote_status) != SupplierQuoteStatus::Submitted.as_db_str() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有已提交的报价单可以定标".to_string(),
        ));
    }

    // 供应商名在提交前取出，供响应回显（事务关闭后不再查库）
    let supplier_name = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1 AND tenant_id = $2::uuid LIMIT 1"
    ))
    .bind(supplier_id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
        None
    });

    let now = Utc::now();
    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiries \
         SET awarded_quote_id = $1, awarded_supplier_id = $2, awarded_at = $3, \
             status = 'completed', updated_at = $3 \
         WHERE id = $4 AND tenant_id = $5::uuid AND deleted_at IS NULL \
           AND awarded_quote_id IS NULL AND status IN ('active', 'completed')"
    ))
    .bind(req.quote_id)
    .bind(supplier_id)
    .bind(now)
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await;

    match updated {
        Ok(r) if r.rows_affected() == 0 => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "询价单状态已变化，请刷新后重试".to_string(),
            ))
        }
        Ok(_) => {}
        Err(e) => return ApiResponse::from(TopemsError::internal("写入定标结果失败", e)),
    }

    // 中标方在名单上体现为已报价；其余未报价的受邀方退出
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiry_suppliers SET status = 'quoted', updated_at = $1 \
         WHERE inquiry_id = $2 AND supplier_id = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL"
    ))
    .bind(now)
    .bind(id)
    .bind(supplier_id)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await
    {
        tracing::warn!("更新中标供应商名单状态失败: {}", e);
    };
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiry_suppliers SET status = 'declined', updated_at = $1 \
         WHERE inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL \
           AND supplier_id <> $4 AND status = 'invited'"
    ))
    .bind(now)
    .bind(id)
    .bind(tenant_bind)
    .bind(supplier_id)
    .execute(&mut scope)
    .await
    {
        tracing::warn!("更新未中标供应商名单状态失败: {}", e);
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        json!({
            "inquiryId": id,
            "status": "completed",
            "award": {
                "quoteId": req.quote_id,
                "supplierId": supplier_id,
                "supplierName": supplier_name,
                "awardedAt": now,
            }
        }),
        "定标成功",
    )
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:price-comparison:write"])),
    path = "/inquiries/{id}/award",
    params(("id" = String, Path, description = "询价单 id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Inquiry not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn revoke_inquiry_award(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:price-comparison:write") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 撤销定标作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = match load_head(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    if head.awarded_quote_id.is_none() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该询价单尚未定标".to_string(),
        ));
    }

    let now = Utc::now();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiries \
         SET awarded_quote_id = NULL, awarded_supplier_id = NULL, awarded_at = NULL, \
             status = 'active', updated_at = $1 \
         WHERE id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(now)
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("撤销定标失败", e));
    }

    // 恢复名单：有报价单的回到 quoted（已报价），没有的回到 invited
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiry_suppliers s \
         SET status = CASE WHEN EXISTS ( \
                 SELECT 1 FROM scm.supplier_quotes q \
                 WHERE q.inquiry_id = s.inquiry_id AND q.supplier_id = s.supplier_id \
                   AND q.tenant_id = s.tenant_id AND q.deleted_at IS NULL \
             ) THEN 'quoted' ELSE 'invited' END, \
             updated_at = $1 \
         WHERE s.inquiry_id = $2 AND s.tenant_id = $3::uuid AND s.deleted_at IS NULL \
           AND s.status = 'declined'"
    ))
    .bind(now)
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await
    {
        tracing::warn!("撤销定标后恢复受邀名单失败: {}", e);
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        json!({ "inquiryId": id, "status": "active", "award": null }),
        "已撤销定标",
    )
}
