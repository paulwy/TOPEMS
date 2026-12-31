use axum::{
    extract::{Extension, Path, State},
    routing::post,
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::OutboundOrder;
use crate::modules::ApiState;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_event::event::{commit_retry, EventType, ShippingOrderRequestedPayload};

#[derive(Debug, Deserialize, Serialize)]
pub struct OutboundToShippingRequest {
    pub outbound_order_id: String,
    pub customer_id: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ShippingSyncResult {
    pub success: bool,
    pub message: String,
    pub outbound_order_id: Option<Uuid>,
    pub shipping_order_id: Option<Uuid>,
    pub shipping_order_number: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SyncLogsRequest {
    pub sync_type: Option<String>,
    pub status: Option<String>,
    pub source_module: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: axum::extract::FromRef<S>,
{
    Router::new()
        .route("/sync/outbound-to-shipping", post(outbound_to_shipping))
        .route(
            "/sync/outbound-order/{id}/to-shipping",
            post(create_shipping_from_outbound),
        )
        .route("/sync/inbound-from-scm", post(create_inbound_from_scm))
        .route("/sync/sync-logs", post(get_sync_logs))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/sync/outbound-to-shipping",
    tag = "data_sync",
    operation_id = "outbound_to_shipping",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn outbound_to_shipping(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<OutboundToShippingRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let outbound_order_id = match Uuid::parse_str(&req.outbound_order_id) {
        Ok(id) => id,
        // 原来是 200 + success:false：格式错误被伪装成业务成功，调用方无法按状态码分流。
        Err(_) => return ApiResponse::bad_request("出库单ID格式错误"),
    };

    let customer_id = req
        .customer_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok());

    let (_resp, opt_payload) = create_shipping_from_outbound_internal(
        &state,
        outbound_order_id,
        customer_id,
        req.remarks,
        &mut *txn,
    )
    .await;
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    publish_shipping_requested_after_commit(&state, opt_payload, outbound_order_id).await;
    _resp
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/sync/outbound-order/{id}/to-shipping",
    tag = "data_sync",
    operation_id = "create_shipping_from_outbound",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_shipping_from_outbound(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let (_resp, opt_payload) =
        create_shipping_from_outbound_internal(&state, id, None, None, &mut *txn).await;
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    publish_shipping_requested_after_commit(&state, opt_payload, id).await;
    _resp
}

pub async fn create_shipping_from_outbound_internal(
    state: &ApiState,
    outbound_order_id: Uuid,
    customer_id: Option<Uuid>,
    _remarks: Option<String>,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
) -> (
    ApiResponse<serde_json::Value>,
    Option<ShippingOrderRequestedPayload>,
) {
    let mut scope = match crate::shared::scope::wms_db(&state.db)
        .scope_with(txn)
        .await
    {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("创建发运单建立作用域失败: {}", e);
            return (
                ApiResponse::from(TopemsError::Internal("建立发运单作用域失败".to_string())),
                None,
            );
        }
    };
    let outbound_order = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, order_number, warehouse_id, customer_id, order_date,
               total_value AS total_amount, status, created_at, updated_at
        FROM wms.outbound_orders
        WHERE id = $1 AND status = 'confirmed'
        "#,
        "wms"
    ))
    .bind(outbound_order_id)
    .fetch_optional(&mut scope)
    .await;

    let outbound_order = match outbound_order {
        Ok(Some(oo)) => oo,
        Ok(None) => {
            // 原来是 200 + success:false：单据不存在被当成「业务处理完毕」，调用方据此认为同步成功。
            return (ApiResponse::not_found("出库单不存在或状态不是已确认"), None);
        }
        Err(e) => {
            tracing::error!("查询出库单失败: {}", e);
            return (
                ApiResponse::from(TopemsError::Internal("查询出库单失败".to_string())),
                None,
            );
        }
    };

    if outbound_order.sales_order_id.is_some() {
        // 重复同步按幂等成功返回既有单据（原来是 success:false，调用方会把「已同步」当失败重试）。
        return (
            ApiResponse::success(
                serde_json::json!({
                    "success": true,
                    "idempotent": true,
                    "message": "该出库单已同步销售订单，返回既有单据".to_string(),
                    "outbound_order_id": outbound_order_id,
                    "shipping_order_id": outbound_order.sales_order_id,
                    "shipping_order_number": outbound_order.sales_order_number,
                }),
                "该出库单已同步销售订单，未重复创建",
            ),
            None,
        );
    }

    let shipping_id = Uuid::new_v4();
    let now = Utc::now();
    let shipping_order_number = format!("SHP-{}", outbound_order.order_number);

    // 归属直接取出库单自身的 tenant_id：原来另查一次 current_setting，
    // 取不到时 payload 不带租户，且下面 UPDATE 的 WHERE tenant_id = NULL 会 0 行命中。
    let tenant_id = Some(outbound_order.tenant_id);
    let payload = ShippingOrderRequestedPayload {
        outbound_order_id,
        outbound_order_number: outbound_order.order_number.clone(),
        customer_id: customer_id.or(outbound_order.customer_id),
        order_date: outbound_order.order_date,
        // U6-2：持久化金额已是 Decimal，直接透传
        total_amount: outbound_order
            .total_amount
            .unwrap_or(rust_decimal::Decimal::ZERO),
        shipping_id,
        shipping_order_number: shipping_order_number.clone(),
        requested_at: now,
        tenant_id,
    };
    // D6：事件不在此发布——此时仍在事务内（UPDATE 未提交）。payload 交回外层，
    // 由外层 handler 在 guard.take().commit() 成功后发布，失败入 ZSET 重试。

    // 子写失败必须显式打断，父操作（外发 shipping 单）与本地状态不能只落一半。
    let status_updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders 
        SET status = 'shipped', sales_order_id = $2, 
            sales_order_number = $3, is_synced_to_crm = TRUE, updated_at = $4
        WHERE id = $1 AND tenant_id = $5 AND deleted_at IS NULL
        "#,
        "wms"
    ))
    .bind(outbound_order_id)
    .bind(shipping_id)
    .bind(&shipping_order_number)
    .bind(now)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    match status_updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            return (
                ApiResponse::from(TopemsError::BusinessLogic(
                    "同步出库单状态失败：0 行受影响".to_string(),
                )),
                None,
            )
        }
        Err(e) => {
            tracing::error!("同步出库单状态失败: {}", e);
            return (
                ApiResponse::from(TopemsError::Internal("同步出库单状态失败".to_string())),
                None,
            );
        }
    }

    drop(scope);

    if let Err(e) = record_sync_log(
        &state,
        "outbound_to_shipping",
        "wms",
        "crm",
        "outbound_order",
        outbound_order_id,
        &outbound_order.order_number,
        Some(shipping_id),
        &shipping_order_number,
        "create",
        "success",
        None,
        0,
        &mut *txn,
    )
    .await
    {
        tracing::warn!("同步日志写入失败: {}", e);
    }

    (
        ApiResponse::success(
            serde_json::json!({
                "success": true,
                "message": "出库单转销售订单事件已发布，CRM将异步创建销售订单".to_string(),
                "outbound_order_id": outbound_order_id,
                "shipping_order_id": shipping_id,
                "shipping_order_number": shipping_order_number,
            }),
            "出库单转销售订单事件发布成功",
        ),
        Some(payload),
    )
}

/// D6：commit 成功后发布 ShippingOrderRequested；失败入 ZSET 重试队列。
async fn publish_shipping_requested_after_commit(
    state: &ApiState,
    opt_payload: Option<ShippingOrderRequestedPayload>,
    outbound_order_id: Uuid,
) {
    let Some(payload) = opt_payload else { return };
    if let Some(publisher) = &state.event_publisher {
        match publisher
            .publish_shipping_order_requested(payload.clone())
            .await
        {
            Ok(_) => tracing::info!(
                "[wms] 发布 ShippingOrderRequested 成功 outbound_order_id={}",
                outbound_order_id
            ),
            Err(e) => {
                tracing::warn!("[wms] 发布 ShippingOrderRequested 失败: {}，入重试队列", e);
                commit_retry::push_retry_typed("wms", EventType::ShippingOrderRequested, &payload)
                    .await;
            }
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct InboundFromScmRequest {
    pub purchase_order_id: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/sync/inbound-from-scm",
    tag = "data_sync",
    operation_id = "create_inbound_from_scm",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_inbound_from_scm(
    State(state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<InboundFromScmRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let purchase_order_id = match Uuid::parse_str(&req.purchase_order_id) {
        Ok(id) => id,
        Err(_) => {
            return ApiResponse::success(
                serde_json::json!({
                    "success": false,
                    "message": "采购订单ID格式错误".to_string(),
                }),
                "采购订单ID格式错误",
            );
        }
    };

    // 入库单 tenant_id 归当前租户：RLS 策略是 `tenant_id = app.tenant_id`（或 rls_system=on），
    // 原来绑 SQL NULL 会被 WITH CHECK 直接拒掉（500）；即便放行也是所有租户都看不到的单据。
    let tenant: Option<Uuid> =
        sqlx::query_scalar("SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid")
            .fetch_one(&mut **txn)
            .await
            .unwrap_or_else(|e| {
                tracing::error!(error = %e, "读取当前租户失败");
                None
            });
    let Some(tenant) = tenant else {
        return ApiResponse::bad_request("缺少租户上下文：无法从 SCM 创建入库单");
    };

    let purchase_order = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, order_number, supplier_id, total_amount, status
        FROM wms.purchase_order_snapshots
        WHERE id = $1 AND status = 'approved' AND tenant_id = $2
        "#,
        "wms"
    ))
    .bind(purchase_order_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let (_po_id, po_number, po_supplier_id) = match purchase_order {
        Ok(Some(row)) => (
            row.get::<Uuid, _>("id"),
            row.try_get::<Option<String>, _>("order_number")
                .ok()
                .flatten()
                .unwrap_or_default(),
            row.get::<Option<Uuid>, _>("supplier_id"),
        ),
        Ok(None) => {
            return ApiResponse::success(
                serde_json::json!({
                    "success": false,
                    "message": "采购订单不存在或状态不是已批准".to_string(),
                }),
                "采购订单不存在或状态不是已批准",
            );
        }
        Err(e) => {
            tracing::error!("查询采购订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询采购订单失败".to_string()));
        }
    };

    // 幂等：同一采购单重复同步时返回既有入库单，不再每次追加一张新单。
    let existing = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, order_number FROM wms.inbound_orders
        WHERE purchase_order_id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT 1
        "#,
        "wms"
    ))
    .bind(purchase_order_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    match existing {
        Ok(Some(row)) => {
            let existing_id: Uuid = row.get("id");
            let existing_number: String = row.get("order_number");
            return ApiResponse::success(
                serde_json::json!({
                    "success": true,
                    "idempotent": true,
                    "message": "该采购订单已生成入库单，返回既有单据".to_string(),
                    "purchase_order_id": purchase_order_id,
                    "inbound_order_id": existing_id,
                    "inbound_order_number": existing_number,
                }),
                "该采购订单已有入库单，未重复创建",
            );
        }
        Ok(None) => {}
        Err(e) => {
            tracing::error!("查询既有入库单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询既有入库单失败".to_string()));
        }
    }

    let inbound_id = Uuid::new_v4();
    let now = Utc::now();
    let inbound_order_number = format!("WMS-INB-{}", po_number);

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inbound_orders (id, order_number, supplier_id, purchase_order_id, purchase_order_number,
                                              order_type, status, order_date, created_at, updated_at, tenant_id, org_id)
        VALUES ($1, $2, $3, $4, $5, 'purchase', 'created', $6, $6, $7, $8, $8)
        "#,
        "wms"
    ))
    .bind(inbound_id)
    .bind(&inbound_order_number)
    .bind(po_supplier_id)
    .bind(purchase_order_id)
    .bind(&po_number)
    .bind(now)
    .bind(now)
    // org_id 与 tenant_id 同值（现行不变式：org_id 逐行等于 tenant_id，见
    // 20261121235900_w5c_wms_audit_inbound_drop_organization_id.sql）。
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(_) => {
            if let Err(e) = record_sync_log(
                &state,
                "purchase_to_inbound",
                "scm",
                "wms",
                "purchase_order",
                purchase_order_id,
                &po_number,
                Some(inbound_id),
                &inbound_order_number,
                "create",
                "success",
                None,
                0,
                &mut *txn,
            )
            .await
            {
                tracing::warn!("同步日志写入失败: {}", e);
            }

            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({
                    "success": true,
                    "message": "入库单创建成功".to_string(),
                    "purchase_order_id": purchase_order_id,
                    "inbound_order_id": inbound_id,
                    "inbound_order_number": inbound_order_number,
                }),
                "从SCM同步采购订单创建入库单成功",
            )
        }
        Err(e) => {
            tracing::error!("创建入库单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建入库单失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/sync/sync-logs",
    tag = "data_sync",
    operation_id = "get_sync_logs",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_sync_logs(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<SyncLogsRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    // 同步日志表 tenant_id NOT NULL，且 RLS 只按当前租户放行；查询侧原来完全不带租户条件，
    // 只能靠 RLS 兜底，显式过滤后口径与其余模块一致。
    let tenant: Option<Uuid> =
        sqlx::query_scalar("SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid")
            .fetch_one(&mut **txn)
            .await
            .unwrap_or_else(|e| {
                tracing::error!(error = %e, "读取当前租户失败");
                None
            });
    let Some(tenant) = tenant else {
        return ApiResponse::bad_request("缺少租户上下文：无法查询同步日志");
    };
    let page = req.page.unwrap_or(1).max(1);
    // page_size 原来只做 .min(100)：0 会退化成 LIMIT 0，负数被 PG 直接拒绝成 500。
    let page_size = req.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    // 空串等价于不筛选，否则前端清空输入框会变成「查 sync_type = ''」恒空。
    let sync_type = req
        .sync_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let status = req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let source_module = req
        .source_module
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let rows = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, sync_type, source_module, target_module, source_entity,
               source_id, source_code, target_id, target_code, operation, status,
               error_message, retry_count, executed_at, created_at
        FROM unified_core.inter_module_sync
        WHERE tenant_id = $4
          AND ($1::text IS NULL OR sync_type = $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR source_module = $3)
        ORDER BY created_at DESC
        LIMIT $5 OFFSET $6
        "#
    ))
    .bind(sync_type)
    .bind(status)
    .bind(source_module)
    .bind(tenant)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match rows {
        Ok(rows) => {
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM unified_core.inter_module_sync
                WHERE tenant_id = $4
                  AND ($1::text IS NULL OR sync_type = $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR source_module = $3)
                "#
            ))
            .bind(sync_type)
            .bind(status)
            .bind(source_module)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计同步日志总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计同步日志总数失败".to_string(),
                    ));
                }
            };
            let logs: Vec<serde_json::Value> = rows
                .into_iter()
                .map(|row| {
                    serde_json::json!({
                        "id": row.get::<Uuid, _>("id"),
                        "tenant_id": row.get::<Uuid, _>("tenant_id"),
                        "sync_type": row.get::<String, _>("sync_type"),
                        "source_module": row.get::<String, _>("source_module"),
                        "target_module": row.get::<String, _>("target_module"),
                        "source_entity": row.get::<String, _>("source_entity"),
                        "source_id": row.get::<Option<Uuid>, _>("source_id"),
                        "source_code": row.get::<Option<String>, _>("source_code"),
                        "target_id": row.get::<Option<Uuid>, _>("target_id"),
                        "target_code": row.get::<Option<String>, _>("target_code"),
                        "operation": row.get::<String, _>("operation"),
                        "status": row.get::<Option<String>, _>("status"),
                        "error_message": row.get::<Option<String>, _>("error_message"),
                        "retry_count": row.get::<Option<i32>, _>("retry_count"),
                        "executed_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("executed_at"),
                        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                    })
                })
                .collect();
            ApiResponse::success(
                serde_json::json!({
                    "logs": logs,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                    "total_pages": topems_shared_core::response::total_pages_of(total, page_size),
                }),
                "同步日志查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询同步日志失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询同步日志失败".to_string()))
        }
    }
}

pub async fn record_sync_log(
    state: &ApiState,
    sync_type: &str,
    source_module: &str,
    target_module: &str,
    source_entity: &str,
    source_id: Uuid,
    source_code: &str,
    target_id: Option<Uuid>,
    target_code: &str,
    operation: &str,
    status: &str,
    error_message: Option<String>,
    retry_count: i32,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
) -> Result<(), sqlx::Error> {
    let mut scope = crate::shared::scope::wms_db(&state.db)
        .scope_with(txn)
        .await?;
    // 原来这里硬绑 Uuid::from_u128(1)（= 默认租户 ...0001）：所有租户的同步日志都被
    // 记到默认租户名下，别的租户在 RLS 下看不到自己的日志，默认租户反而看到别人的。
    // tenant_id 列 NOT NULL + 外键，取不到租户上下文时只能跳过日志，不能伪造归属。
    let tenant: Option<Uuid> =
        sqlx::query_scalar("SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid")
            .fetch_one(&mut scope)
            .await?;
    let Some(tenant) = tenant else {
        tracing::warn!(
            sync_type,
            source_entity,
            "无租户上下文，跳过同步日志写入（不伪造 tenant_id）"
        );
        return Ok(());
    };
    sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO unified_core.inter_module_sync 
            (tenant_id, sync_type, source_module, target_module, source_entity,
             source_id, source_code, target_id, target_code, operation, status,
             error_message, retry_count, max_retries, executed_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
        "#
    ))
    .bind(tenant)
    .bind(sync_type)
    .bind(source_module)
    .bind(target_module)
    .bind(source_entity)
    .bind(source_id)
    .bind(source_code)
    .bind(target_id)
    .bind(target_code)
    .bind(operation)
    .bind(status)
    .bind(error_message)
    .bind(retry_count)
    .bind(3)
    .bind(Utc::now())
    .bind(Utc::now())
    .execute(&mut scope)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_outbound_to_shipping_request_serialization() {
        let request = OutboundToShippingRequest {
            outbound_order_id: "OUT001".to_string(),
            customer_id: Some("CUST001".to_string()),
            remarks: Some("加急发货".to_string()),
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["outbound_order_id"], "OUT001");
        assert_eq!(json["customer_id"], "CUST001");
        assert_eq!(json["remarks"], "加急发货");
    }

    #[test]
    fn test_outbound_to_shipping_request_minimal() {
        let request = OutboundToShippingRequest {
            outbound_order_id: "OUT002".to_string(),
            customer_id: None,
            remarks: None,
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["outbound_order_id"], "OUT002");
        assert!(json["customer_id"].is_null());
        assert!(json["remarks"].is_null());
    }

    #[test]
    fn test_outbound_to_shipping_request_deserialize() {
        let json = r#"{
            "outbound_order_id": "OUT003",
            "customer_id": "CUST002",
            "remarks": "测试同步"
        }"#;
        let request: OutboundToShippingRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.outbound_order_id, "OUT003");
        assert_eq!(request.customer_id.as_deref(), Some("CUST002"));
        assert_eq!(request.remarks.as_deref(), Some("测试同步"));
    }

    #[test]
    fn test_shipping_sync_result_serialization() {
        let result = ShippingSyncResult {
            success: true,
            message: "同步成功".to_string(),
            outbound_order_id: Some(Uuid::nil()),
            shipping_order_id: Some(Uuid::nil()),
            shipping_order_number: Some("SHP001".to_string()),
        };
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["success"], true);
        assert_eq!(json["message"], "同步成功");
        assert_eq!(json["shipping_order_number"], "SHP001");
    }

    #[test]
    fn test_shipping_sync_result_failure() {
        let result = ShippingSyncResult {
            success: false,
            message: "同步失败".to_string(),
            outbound_order_id: None,
            shipping_order_id: None,
            shipping_order_number: None,
        };
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["success"], false);
        assert_eq!(json["message"], "同步失败");
        assert!(json["outbound_order_id"].is_null());
        assert!(json["shipping_order_id"].is_null());
        assert!(json["shipping_order_number"].is_null());
    }

    #[test]
    fn test_sync_logs_request_deserialize() {
        let query = "sync_type=outbound&status=success&source_module=wms";
        let params: SyncLogsRequest = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.sync_type.as_deref(), Some("outbound"));
        assert_eq!(params.status.as_deref(), Some("success"));
        assert_eq!(params.source_module.as_deref(), Some("wms"));
    }

    #[test]
    fn test_sync_logs_request_default() {
        let query = "";
        let params: SyncLogsRequest = serde_urlencoded::from_str(query).unwrap();
        assert!(params.sync_type.is_none());
        assert!(params.status.is_none());
        assert!(params.source_module.is_none());
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
    }

    #[test]
    fn test_inbound_from_scm_request_serialization() {
        let request = InboundFromScmRequest {
            purchase_order_id: "PO001".to_string(),
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["purchase_order_id"], "PO001");
    }

    #[test]
    fn test_inbound_from_scm_request_deserialize() {
        let json = r#"{"purchase_order_id": "PO002"}"#;
        let request: InboundFromScmRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.purchase_order_id, "PO002");
    }
}
