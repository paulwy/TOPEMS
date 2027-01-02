//! SCM 询价单（`scm.purchase_inquiries` + `scm.purchase_inquiry_items`）。
//!
//! 背景：比价模块（`price_comparison`）把 `inquiry_id` 挂在这两张表上，但此前
//! 整个服务没有任何询价单读写端点，前端只能选「供应商 + 评分」，询价 → 报价 →
//! 比价的链路在第一步就断了。本模块补齐询价单的完整 CRUD 与状态流转。
//!
//! 状态机：draft → active（发布）→ completed（截止）；draft/active → cancelled。
//! 只有 draft 可改内容/删除，发布后内容冻结（报价已按明细行挂载）。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::models::purchase_inquiry::{
    CreatePurchaseInquiryRequest, InquiryItemInput, PurchaseInquiryItemRow,
    PurchaseInquiryQueryParams, PurchaseInquiryRow, UpdatePurchaseInquiryRequest,
};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/inquiries", get(list_inquiries).post(create_inquiry))
        .route(
            "/inquiries/{id}",
            get(get_inquiry).put(update_inquiry).delete(delete_inquiry),
        )
        .route("/inquiries/{id}/publish", post(publish_inquiry))
        .route("/inquiries/{id}/close", post(close_inquiry))
        .route("/inquiries/{id}/cancel", post(cancel_inquiry))
}

// ─────────────────────────── 工具函数 ───────────────────────────

fn parse_deadline(raw: &str) -> Result<Option<DateTime<Utc>>, TopemsError> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Ok(Some(dt.with_timezone(&Utc)));
    }
    // 纯日期按业务本地时区（UTC+8）当日 23:59:59 解释，避免前端显示成次日
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        if let Some(naive) = date.and_hms_opt(23, 59, 59) {
            if let Some(offset) = FixedOffset::east_opt(8 * 3600) {
                if let Some(local) = offset.from_local_datetime(&naive).single() {
                    return Ok(Some(local.with_timezone(&Utc)));
                }
            }
        }
    }
    if let Ok(dt) = DateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S") {
        return Ok(Some(dt.with_timezone(&Utc)));
    }
    Err(TopemsError::ValidationFailed(format!(
        "无效的截止日期：{text}"
    )))
}

fn to_decimal(value: Option<f64>) -> Option<Decimal> {
    value.and_then(|v| Decimal::try_from(v).ok())
}

fn item_json(row: &PurchaseInquiryItemRow) -> serde_json::Value {
    let quantity = row.quantity.to_string().parse::<f64>().unwrap_or(0.0);
    let target_price = row
        .target_price
        .and_then(|v| v.to_string().parse::<f64>().ok());
    serde_json::json!({
        "id": row.id,
        "inquiryId": row.inquiry_id,
        "inquiry_id": row.inquiry_id,
        "itemName": row.item_name,
        "item_name": row.item_name,
        "specification": row.specification,
        "unit": row.unit,
        "quantity": quantity,
        "targetPrice": target_price,
        "target_price": target_price,
        "remarks": row.remarks,
        "createdAt": row.created_at,
        "created_at": row.created_at,
    })
}

fn inquiry_json(
    row: &PurchaseInquiryRow,
    items: &[&PurchaseInquiryItemRow],
    quote_count: i64,
    supplier_count: i64,
) -> serde_json::Value {
    serde_json::json!({
        "id": row.id,
        "inquiryId": row.id,
        "inquiryNo": row.inquiry_no,
        "inquiry_no": row.inquiry_no,
        "title": row.title,
        "description": row.description,
        "inquiryDate": row.inquiry_date,
        "inquiry_date": row.inquiry_date,
        "deadline": row.deadline,
        "status": row.status,
        "createdBy": row.created_by,
        "createdAt": row.created_at,
        "created_at": row.created_at,
        "updatedAt": row.updated_at,
        "updated_at": row.updated_at,
        "itemCount": items.len(),
        "item_count": items.len(),
        "quoteCount": quote_count,
        "quote_count": quote_count,
        "supplierCount": supplier_count,
        "supplier_count": supplier_count,
        "items": items.iter().map(|i| item_json(i)).collect::<Vec<_>>(),
    })
}

async fn next_inquiry_no(txn: &mut ScopedTxn<'_>, tenant_id: Uuid) -> Result<String, sqlx::Error> {
    let day = Utc::now().format("%Y%m%d").to_string();
    let prefix = format!("RFQ-{day}-");
    let existing: Vec<String> = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT inquiry_no FROM scm.purchase_inquiries \
         WHERE tenant_id = $1::uuid AND inquiry_no LIKE $2 ORDER BY inquiry_no DESC LIMIT 50"
    ))
    .bind(tenant_id)
    .bind(format!("{prefix}%"))
    .fetch_all(&mut *txn)
    .await?;

    let mut max_seq = 0i64;
    for no in existing {
        if let Some(tail) = no.rsplit('-').next() {
            if let Ok(seq) = tail.parse::<i64>() {
                max_seq = max_seq.max(seq);
            }
        }
    }
    Ok(format!("{prefix}{:03}", max_seq + 1))
}

/// 报价数量（只统计未删除的报价单）
async fn count_quotes(
    txn: &mut ScopedTxn<'_>,
    inquiry_id: Uuid,
    tenant_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.supplier_quotes \
         WHERE inquiry_id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(inquiry_id)
    .bind(tenant_id)
    .fetch_one(&mut *txn)
    .await
}

async fn load_items(
    txn: &mut ScopedTxn<'_>,
    inquiry_id: Uuid,
    tenant_id: Uuid,
) -> Result<Vec<PurchaseInquiryItemRow>, sqlx::Error> {
    sqlx::query_as::<_, PurchaseInquiryItemRow>(only_own_schema_query!(
        "scm",
        "SELECT id, inquiry_id, item_name, specification, unit, quantity, target_price, remarks, created_at \
         FROM scm.purchase_inquiry_items \
         WHERE inquiry_id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid \
         ORDER BY created_at ASC"
    ))
    .bind(inquiry_id)
    .bind(tenant_id)
    .fetch_all(&mut *txn)
    .await
}

/// 明细整体替换：软删旧行 + 插新行
async fn replace_items(
    txn: &mut ScopedTxn<'_>,
    inquiry_id: Uuid,
    tenant_id: Uuid,
    items: &[InquiryItemInput],
    now: DateTime<Utc>,
) -> Result<(), TopemsError> {
    sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiry_items SET deleted_at = $1 \
         WHERE inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(now)
    .bind(inquiry_id)
    .bind(tenant_id)
    .execute(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("清理旧询价明细失败", e))?;

    for item in items {
        let name = item.item_name.trim();
        if name.is_empty() {
            return Err(TopemsError::ValidationFailed(
                "询价明细的物料名称不能为空".to_string(),
            ));
        }
        if !(item.quantity.is_finite()) || item.quantity <= 0.0 {
            return Err(TopemsError::ValidationFailed(format!(
                "物料「{name}」的数量必须大于 0"
            )));
        }
        let quantity = Decimal::try_from(item.quantity)
            .map_err(|_| TopemsError::ValidationFailed("数量格式不正确".to_string()))?;
        sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_inquiry_items \
             (id, inquiry_id, item_name, specification, unit, quantity, target_price, remarks, created_at, tenant_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"
        ))
        .bind(Uuid::new_v4())
        .bind(inquiry_id)
        .bind(name)
        .bind(&item.specification)
        .bind(&item.unit)
        .bind(quantity)
        .bind(to_decimal(item.target_price))
        .bind(&item.remarks)
        .bind(now)
        .bind(tenant_id)
        .execute(&mut *txn)
        .await
        .map_err(|e| TopemsError::internal("写入询价明细失败", e))?;
    }
    Ok(())
}

async fn fetch_inquiry(
    txn: &mut ScopedTxn<'_>,
    id: Uuid,
    tenant_id: Uuid,
) -> Result<PurchaseInquiryRow, TopemsError> {
    sqlx::query_as::<_, PurchaseInquiryRow>(only_own_schema_query!(
        "scm",
        "SELECT id, inquiry_no, title, description, inquiry_date, deadline, status, created_by, created_at, updated_at \
         FROM scm.purchase_inquiries \
         WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("查询询价单失败", e))?
    .ok_or_else(|| TopemsError::ResourceNotFound("询价单不存在".to_string()))
}

/// 状态流转（publish / close / cancel 共用）
fn transition_target(action: &str, current: &str) -> Result<&'static str, TopemsError> {
    match (action, current) {
        ("publish", "draft") => Ok("active"),
        ("close", "active") => Ok("completed"),
        ("cancel", "draft") | ("cancel", "active") => Ok("cancelled"),
        ("publish", _) => Err(TopemsError::ValidationFailed(
            "只有草稿状态的询价单可以发布".to_string(),
        )),
        ("close", _) => Err(TopemsError::ValidationFailed(
            "只有已发布的询价单可以截止".to_string(),
        )),
        _ => Err(TopemsError::ValidationFailed(
            "当前状态不允许取消询价单".to_string(),
        )),
    }
}

async fn run_transition(
    state: &ApiState,
    claims: &Claims,
    txn_arc: RlsTxnCell,
    id: Uuid,
    action: &str,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 询价单租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("询价单租户作用域创建失败", e));
        }
    };

    let current = match fetch_inquiry(&mut scope, id, tenant_bind).await {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(e),
    };
    let target = match transition_target(action, &current.status) {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    // 发布前必须至少有一条明细，否则供应商拿不到可报价的行
    if action == "publish" {
        let items = match load_items(&mut scope, id, tenant_bind).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("查询询价明细失败", e)),
        };
        if items.is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "询价单还没有明细行，不能发布".to_string(),
            ));
        }
        // 没有受邀供应商，发布出去也没人能报价
        let invited =
            match super::inquiry_supplier::count_invited_suppliers(&mut scope, id, tenant_bind)
                .await
            {
                Ok(v) => v,
                Err(e) => return ApiResponse::from(TopemsError::internal("统计受邀供应商失败", e)),
            };
        if invited == 0 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "询价单还没有邀请任何供应商，不能发布".to_string(),
            ));
        }
    }

    let now = Utc::now();
    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiries SET status = $1, updated_at = $2 \
         WHERE id = $3 AND status = $4 AND tenant_id = $5::uuid AND deleted_at IS NULL"
    ))
    .bind(target)
    .bind(now)
    .bind(id)
    .bind(&current.status)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            drop(scope);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({"id": id, "status": target}),
                "询价单状态已更新",
            )
        }
        Ok(_) => ApiResponse::from(TopemsError::ValidationFailed(
            "询价单状态已变化，请刷新后重试".to_string(),
        )),
        Err(e) => ApiResponse::from(TopemsError::internal("更新询价单状态失败", e)),
    }
}

// ─────────────────────────── 端点 ───────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/inquiries",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn list_inquiries(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PurchaseInquiryQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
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
            tracing::error!("建立 SCM 询价单租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("询价单租户作用域创建失败", e));
        }
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * page_size;
    let search_pattern = params
        .search
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => Some(raw.to_string()),
    };

    let rows = sqlx::query_as::<_, PurchaseInquiryRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, inquiry_no, title, description, inquiry_date, deadline, status, created_by, created_at, updated_at
        FROM scm.purchase_inquiries
        WHERE ($1::text IS NULL OR inquiry_no ILIKE $1 OR title ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND deleted_at IS NULL
          AND tenant_id = $5::uuid
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询询价单列表失败", e)),
    };

    let total: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FROM scm.purchase_inquiries
        WHERE ($1::text IS NULL OR inquiry_no ILIKE $1 OR title ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND deleted_at IS NULL
          AND tenant_id = $3::uuid
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        0
    });

    // 批量装载明细与报价数，避免 N+1
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut items_by_inquiry: HashMap<Uuid, Vec<PurchaseInquiryItemRow>> = HashMap::new();
    let mut quotes_by_inquiry: HashMap<Uuid, i64> = HashMap::new();
    let mut suppliers_by_inquiry: HashMap<Uuid, i64> = HashMap::new();

    if !ids.is_empty() {
        let items = sqlx::query_as::<_, PurchaseInquiryItemRow>(only_own_schema_query!(
            "scm",
            "SELECT id, inquiry_id, item_name, specification, unit, quantity, target_price, remarks, created_at \
             FROM scm.purchase_inquiry_items \
             WHERE inquiry_id = ANY($1) AND deleted_at IS NULL AND tenant_id = $2::uuid \
             ORDER BY created_at ASC"
        ))
        .bind(&ids)
        .bind(tenant_bind)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
            Default::default()
        });
        for item in items {
            items_by_inquiry
                .entry(item.inquiry_id)
                .or_default()
                .push(item);
        }

        let counts = sqlx::query_as::<_, (Uuid, i64)>(only_own_schema_query!(
            "scm",
            "SELECT inquiry_id, COUNT(*) FROM scm.supplier_quotes \
             WHERE inquiry_id = ANY($1) AND deleted_at IS NULL AND tenant_id = $2::uuid \
             GROUP BY inquiry_id"
        ))
        .bind(&ids)
        .bind(tenant_bind)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
            Default::default()
        });
        for (inquiry_id, count) in counts {
            quotes_by_inquiry.insert(inquiry_id, count);
        }

        if let Ok(counts) =
            super::inquiry_supplier::counts_by_inquiry(&mut scope, &ids, tenant_bind).await
        {
            for (inquiry_id, count) in counts {
                suppliers_by_inquiry.insert(inquiry_id, count);
            }
        }
    }

    let payload: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let owned = items_by_inquiry.get(&row.id);
            let refs: Vec<&PurchaseInquiryItemRow> = owned
                .map(|v| v.iter().collect::<Vec<_>>())
                .unwrap_or_default();
            inquiry_json(
                row,
                &refs,
                quotes_by_inquiry.get(&row.id).copied().unwrap_or(0),
                suppliers_by_inquiry.get(&row.id).copied().unwrap_or(0),
            )
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "items": payload,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "获取询价单列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/inquiries/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn get_inquiry(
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
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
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
            tracing::error!("建立 SCM 询价单租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("询价单租户作用域创建失败", e));
        }
    };

    let row = match fetch_inquiry(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(e);
        }
    };
    let items = match load_items(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("查询询价明细失败", e));
        }
    };
    let quote_count = match count_quotes(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("统计报价数量失败", e));
        }
    };

    let supplier_count =
        match super::inquiry_supplier::count_invited_suppliers(&mut scope, id, tenant_bind).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("统计受邀供应商失败", e)),
        };
    let refs: Vec<&PurchaseInquiryItemRow> = items.iter().collect();
    let mut payload = inquiry_json(&row, &refs, quote_count, supplier_count);

    // 定标结果（T32）：详情要能直接看出选中了哪家报价
    let award = match sqlx::query_as::<_, (Option<Uuid>, Option<Uuid>, Option<DateTime<Utc>>)>(
        only_own_schema_query!(
            "scm",
            "SELECT awarded_quote_id, awarded_supplier_id, awarded_at \
             FROM scm.purchase_inquiries \
             WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ),
    )
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some((Some(quote_id), Some(supplier_id), awarded_at))) => {
            let quote_no = sqlx::query_scalar::<_, String>(only_own_schema_query!(
                "scm",
                "SELECT quote_no FROM scm.supplier_quotes \
                 WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL LIMIT 1"
            ))
            .bind(quote_id)
            .bind(tenant_bind)
            .fetch_optional(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
                None
            });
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
            Some(serde_json::json!({
                "quoteId": quote_id,
                "quoteNo": quote_no,
                "supplierId": supplier_id,
                "supplierName": supplier_name,
                "awardedAt": awarded_at,
            }))
        }
        _ => None,
    };
    payload["award"] = award.unwrap_or(serde_json::Value::Null);

    ApiResponse::success(payload, "获取询价单成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = CreatePurchaseInquiryRequest,
    path = "/inquiries",
    responses(
        (status = 200, description = "Created", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn create_inquiry(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePurchaseInquiryRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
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
            tracing::error!("建立 SCM 询价单租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("询价单租户作用域创建失败", e));
        }
    };

    let title = req.title.trim().to_string();
    if title.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "询价标题不能为空".to_string(),
        ));
    }
    let deadline = match req.deadline.as_deref() {
        Some(raw) => match parse_deadline(raw) {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(e),
        },
        None => None,
    };

    let id = Uuid::new_v4();
    let inquiry_no = match next_inquiry_no(&mut scope, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("生成询价单号失败", e)),
    };
    let now = Utc::now();

    let insert = sqlx::query(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.purchase_inquiries \
         (id, inquiry_no, title, description, inquiry_date, deadline, status, created_by, created_at, updated_at, tenant_id) \
         VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, $8, $8, $9)"
    ))
    .bind(id)
    .bind(&inquiry_no)
    .bind(&title)
    .bind(&req.description)
    .bind(now)
    .bind(deadline)
    .bind(Uuid::parse_str(&claims.sub).ok())
    .bind(now)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await;

    if let Err(e) = insert {
        drop(scope);
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::from(TopemsError::internal("创建询价单失败", e));
    }

    if !req.items.is_empty() {
        if let Err(e) = replace_items(&mut scope, id, tenant_bind, &req.items, now).await {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(e);
        }
    }

    let row = match fetch_inquiry(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(e);
        }
    };
    let items = match load_items(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("查询询价明细失败", e));
        }
    };
    let payload = {
        let refs: Vec<&PurchaseInquiryItemRow> = items.iter().collect();
        inquiry_json(&row, &refs, 0, 0)
    };

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }
    ApiResponse::success(payload, "创建询价单成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = UpdatePurchaseInquiryRequest,
    path = "/inquiries/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn update_inquiry(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdatePurchaseInquiryRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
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
            tracing::error!("建立 SCM 询价单租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("询价单租户作用域创建失败", e));
        }
    };

    let current = match fetch_inquiry(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    if current.status != "draft" {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "询价单已{}，不能修改；如需调整请先复制一张新询价单",
            match current.status.as_str() {
                "active" => "发布",
                "completed" => "截止",
                "cancelled" => "取消",
                _ => "锁定",
            }
        )));
    }

    let title = match req.title.as_deref() {
        Some(raw) if !raw.trim().is_empty() => raw.trim().to_string(),
        Some(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "询价标题不能为空".to_string(),
            ))
        }
        None => current.title.clone(),
    };
    let deadline = match req.deadline.as_deref() {
        Some(raw) => match parse_deadline(raw) {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(e),
        },
        None => current.deadline,
    };
    let description = req.description.clone().or(current.description.clone());
    let now = Utc::now();

    let update = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiries \
         SET title = $1, description = $2, deadline = $3, updated_at = $4 \
         WHERE id = $5 AND status = 'draft' AND tenant_id = $6::uuid AND deleted_at IS NULL"
    ))
    .bind(&title)
    .bind(&description)
    .bind(deadline)
    .bind(now)
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await;

    match update {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::ValidationFailed(
                "询价单已发布，不能修改".to_string(),
            ));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("更新询价单失败", e)),
    }

    if let Some(items) = req.items.as_deref() {
        if let Err(e) = replace_items(&mut scope, id, tenant_bind, items, now).await {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(e);
        }
    }

    // 结果要在提交前取好：RlsTxnCell 取走事务后不能再借
    let row = match fetch_inquiry(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let items = match load_items(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询询价明细失败", e)),
    };
    let quote_count = match count_quotes(&mut scope, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("统计报价数量失败", e)),
    };
    let supplier_count =
        match super::inquiry_supplier::count_invited_suppliers(&mut scope, id, tenant_bind).await {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("统计受邀供应商失败", e)),
        };
    let payload = {
        let refs: Vec<&PurchaseInquiryItemRow> = items.iter().collect();
        inquiry_json(&row, &refs, quote_count, supplier_count)
    };

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }
    ApiResponse::success(payload, "更新询价单成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/inquiries/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn delete_inquiry(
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
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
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
            tracing::error!("建立 SCM 询价单租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("询价单租户作用域创建失败", e));
        }
    };

    let now = Utc::now();
    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_inquiries SET deleted_at = $1, updated_at = $1 \
         WHERE id = $2 AND status = 'draft' AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(now)
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "scm",
                "UPDATE scm.purchase_inquiry_items SET deleted_at = $1 \
                 WHERE inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
            ))
            .bind(now)
            .bind(id)
            .bind(tenant_bind)
            .execute(&mut scope)
            .await
            {
                tracing::error!("清空询价单明细失败: {}", e);
                return ApiResponse::server_error("清空询价单明细失败");
            }

            drop(scope);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(serde_json::json!({"id": id}), "删除询价单成功")
        }
        Ok(_) => ApiResponse::from(TopemsError::ValidationFailed(
            "只有草稿状态的询价单可以删除".to_string(),
        )),
        Err(e) => ApiResponse::from(TopemsError::internal("删除询价单失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/inquiries/{id}/publish",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn publish_inquiry(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    run_transition(&state, &claims, txn_arc, id, "publish").await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/inquiries/{id}/close",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn close_inquiry(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    run_transition(&state, &claims, txn_arc, id, "close").await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/inquiries/{id}/cancel",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inquiry"
)]
pub async fn cancel_inquiry(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    run_transition(&state, &claims, txn_arc, id, "cancel").await
}
