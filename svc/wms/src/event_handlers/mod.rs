//! WMS 事件处理器模块
//!
//! 负责：
//! - 订阅上游服务（SCM/ERP 采购订单、销售订单）事件，触发 WMS 入出库准备
//! - 提供事件发布辅助方法，供 inbound_order/outbound_order/transfer_order/inventory_alert
//!   等业务模块在操作完成后发布 WMS 业务事件（通知 SCM/Finance/Portal）
//!
//! P3 事件驱动规范化：补齐 WMS 缺失的出库/入库/调拨/低库存事件，
//! 让仓储域能够通知 SCM（补货/履约）和 Finance（成本/应付）。

use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::sync::Arc;
use topems_shared_core::error::TopemsError;
use topems_shared_event::event::{
    commit_retry, require_event_tenant, Event, EventPublisher, EventResult, EventSubscriber,
    EventType, InboundOrderRequestedPayload, PurchaseOrderApprovedPayload,
    PurchaseOrderCreatedPayload, WmsInventoryItemReceivedPayload, WmsInventoryItemShippedPayload,
    WmsInventoryLowStockPayload, WmsWarehouseTransferCompletedPayload,
};
use uuid::Uuid;

type HandlerResult = std::result::Result<(), TopemsError>;

/// WMS 事件处理器
///
/// 持有数据库连接与事件发布者引用，既可作为事件订阅器消费上游事件，
/// 也提供发布辅助方法供业务模块调用。
#[derive(Clone)]
pub struct WmsEventHandlers {
    pub db: PgPool,
    pub event_publisher: Option<Arc<EventPublisher>>,
}

impl WmsEventHandlers {
    pub fn new(db: PgPool, event_publisher: Option<Arc<EventPublisher>>) -> Self {
        Self {
            db,
            event_publisher,
        }
    }

    /// 构建事件订阅者，订阅上游 SCM/ERP 业务事件
    ///
    /// 订阅：
    /// - PurchaseOrderCreated: 采购订单创建 → 本地快照存储
    /// - PurchaseOrderApproved: 采购订单审批通过 → 本地快照更新 + 自动创建入库单
    /// - InboundOrderRequested: SCM 请求创建入库单 → 创建入库单
    pub fn build_subscriber(&self) -> EventResult<EventSubscriber> {
        let subscriber = EventSubscriber::new("wms")?;
        let h1 = self.clone();
        let h2 = self.clone();
        let h3 = self.clone();

        Ok(subscriber
            .subscribe_handler(vec![EventType::PurchaseOrderCreated], move |event| {
                let h = h1.clone();
                Box::pin(async move { h.handle_po_created(event).await })
            })
            .subscribe_handler(vec![EventType::PurchaseOrderApproved], move |event| {
                let h = h2.clone();
                Box::pin(async move { h.handle_po_approved(event).await })
            })
            .subscribe_handler(vec![EventType::InboundOrderRequested], move |event| {
                let h = h3.clone();
                Box::pin(async move { h.handle_inbound_order_requested(event).await })
            }))
    }

    async fn handle_po_created(&self, event: Event) -> HandlerResult {
        let payload: PurchaseOrderCreatedPayload = event.parse_payload().map_err(|e| {
            TopemsError::ValidationFailed(format!("解析采购订单创建事件 payload 失败: {}", e))
        })?;
        tracing::debug!(
            "[wms] 收到 PurchaseOrderCreated 事件 - order_id={}, order_no={}",
            payload.order_id,
            payload.order_no
        );
        let tenant_id = require_event_tenant(&event)?.get();
        let db = topems_shared_db::scope::Db::new(self.db.clone(), "wms, public");
        store_po_snapshot(
            &db,
            payload.order_id,
            payload.order_no,
            payload.supplier_id,
            payload.supplier_name,
            payload.total_amount,
            None,
            "pending",
            None,
            None,
            tenant_id,
        )
        .await?;
        Ok(())
    }

    async fn handle_po_approved(&self, event: Event) -> HandlerResult {
        let payload: PurchaseOrderApprovedPayload = event.parse_payload().map_err(|e| {
            TopemsError::ValidationFailed(format!("解析采购订单审批事件 payload 失败: {}", e))
        })?;
        tracing::info!(
            "[wms] 收到 PurchaseOrderApproved 事件 - order_id={}, order_no={}",
            payload.order_id,
            payload.order_no
        );
        let tenant_id = require_event_tenant(&event)?.get();
        let db = topems_shared_db::scope::Db::new(self.db.clone(), "wms, public");
        store_po_snapshot(
            &db,
            payload.order_id,
            payload.order_no,
            payload.supplier_id,
            payload.supplier_name,
            payload.total_amount,
            payload.payable_amount,
            "approved",
            // approved_by 在 wms 快照表是 uuid 列；两种生产方口径不同：
            // ERP 投的是 claims.sub（uuid 串），SCM 投的是审批人姓名（非 uuid）。
            // 解析不出 uuid 时存 NULL，不因一个展示字段把整条事件打成永久重试。
            payload
                .approved_by
                .as_deref()
                .and_then(|v| uuid::Uuid::parse_str(v).ok()),
            payload.approved_at,
            tenant_id,
        )
        .await?;
        Ok(())
    }

    async fn handle_inbound_order_requested(&self, event: Event) -> HandlerResult {
        let payload: InboundOrderRequestedPayload = event.parse_payload().map_err(|e| {
            TopemsError::ValidationFailed(format!("解析入库单请求事件 payload 失败: {}", e))
        })?;
        tracing::info!(
            "[wms] 收到 InboundOrderRequested 事件 - inbound_id={}, purchase_order_id={}",
            payload.inbound_order_id,
            payload.purchase_order_id
        );

        let now = chrono::Utc::now();

        // 事件不带租户上下文时直接失败，禁止写 nil 租户行（RLS fail-closed 也会拒写）。
        let tenant_id = payload.tenant_id.ok_or_else(|| {
            TopemsError::ValidationFailed(format!(
                "入库单事件缺少租户 - inbound_id={}",
                payload.inbound_order_id
            ))
        })?;
        let scope_db = topems_shared_db::scope::Db::new(self.db.clone(), "wms, public");
        // wms-bg-event: B-01 后台事件消费（不经请求中间件、无请求事务；按事件 payload 租户开独立短事务，tenant_of 缺失即失败）
        let mut scope = scope_db
            .scope_for_tenant(tenant_id) // scope-exempt: bg-event
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("开启入库单事务失败: {}", e)))?;

        let total_items = i32::try_from(payload.items.len()).unwrap_or(i32::MAX);
        let total_quantity: Decimal = payload.items.iter().map(|i| i.quantity).sum();
        let total_value: Decimal = payload
            .items
            .iter()
            .map(|i| i.quantity * i.unit_price.unwrap_or(Decimal::ZERO))
            .sum();

        // 事件未携带仓库时回落到租户首个可用仓库；无仓库则显式失败，
        // 避免写入 warehouse_id=NULL 的单头导致收货阶段才 500。
        let warehouse = match payload.warehouse_id {
            Some(id) => sqlx::query_as::<_, (Uuid, String)>(
                "SELECT id, COALESCE(warehouse_name, name) FROM wms.warehouses
                 WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            )
            .bind(tenant_id)
            .bind(id)
            .fetch_optional(&mut scope)
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("查询入库仓库失败: {}", e)))?,
            None => sqlx::query_as::<_, (Uuid, String)>(
                "SELECT id, COALESCE(warehouse_name, name) FROM wms.warehouses
                 WHERE tenant_id = $1 AND deleted_at IS NULL
                 ORDER BY created_at ASC LIMIT 1",
            )
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("查询默认仓库失败: {}", e)))?,
        }
        .ok_or_else(|| {
            TopemsError::ValidationFailed(format!(
                "租户无可用仓库，无法创建入库单 - inbound_id={}",
                payload.inbound_order_id
            ))
        })?;
        let warehouse_id = warehouse.0;
        let warehouse_name = warehouse.1;

        sqlx::query(
            r#"INSERT INTO wms.inbound_orders
                (id, org_id, order_number, warehouse_id, warehouse_name, supplier_id,
                 purchase_order_id, purchase_order_number,
                 order_type, status, order_date, received_date, total_items, total_quantity, total_value,
                 created_at, updated_at, tenant_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'purchase', 'created', $9, NULL, $10, $11, $12, $13, $13, $14)
            ON CONFLICT (id) DO NOTHING"#,
        )

        .bind(payload.inbound_order_id)
        .bind(tenant_id)
        .bind(&payload.inbound_order_number)
        .bind(warehouse_id)
        .bind(&warehouse_name)
        .bind(payload.supplier_id)
        .bind(payload.purchase_order_id)
        .bind(&payload.purchase_order_number)
        .bind(now)
        .bind(total_items)
        .bind(total_quantity)
        .bind(total_value)
        .bind(now)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::DatabaseQuery(format!("创建入库单失败: {}", e)))?;

        // 单头与明细同一事务：明细写失败整单回滚，避免“有单头无行”无法收货。
        for item in &payload.items {
            let item_id = uuid::Uuid::new_v4();
            let item_total = item.quantity * item.unit_price.unwrap_or(Decimal::ZERO);
            sqlx::query(
                r#"INSERT INTO wms.inbound_order_items
                    (id, organization_id, org_id, order_id, line_number,
                     material_code, material_name, material_type, specification,
                     expected_quantity, unit, quality_status, unit_price, total_value,
                     notes, created_at, updated_at, tenant_id)
                VALUES ($1, $2, $2, $3, $4, $5, $6, NULL, $7, $8, $9, 'pending', $10, $11, NULL, $12, $12, $13)
                ON CONFLICT (id) DO NOTHING"#,
            )

            .bind(item_id)
            .bind(tenant_id)
            .bind(payload.inbound_order_id)
            .bind(item.line_no)
            .bind(format!("PO-{:03}", item.line_no))
            .bind(&item.item_name)
            .bind(&item.specification)
            .bind(item.quantity)
            .bind(&item.unit)
            .bind(item.unit_price)
            .bind(item_total)
            .bind(now)
            .bind(tenant_id)
            .execute(&mut scope)
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("创建入库单明细失败: {}", e)))?;
        }
        scope
            .commit()
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("提交入库单失败: {}", e)))?;

        tracing::info!(
            "[wms] 入库单创建成功 - inbound_id={}, order_number={}",
            payload.inbound_order_id,
            payload.inbound_order_number
        );
        Ok(())
    }

    /// 发布库存出库事件
    ///
    /// 在 `outbound_order::ship_outbound_order` 完成后调用，
    /// 通知 SCM（销售履约）/Finance（成本结转）。
    pub async fn publish_inventory_shipped(
        &self,
        payload: WmsInventoryItemShippedPayload,
    ) -> HandlerResult {
        let publisher = self
            .event_publisher
            .as_ref()
            .ok_or_else(|| "event_publisher 未配置".to_string())?
            .clone();
        publisher
            .publish_inventory_shipped(payload)
            .await
            .map_err(Into::into)
    }

    /// 发布库存入库事件
    ///
    /// 在 `inbound_order::receive_inbound_order` 完成后调用，
    /// 通知 SCM（采购履约）/Finance（应付确认）。
    pub async fn publish_inventory_received(
        &self,
        payload: WmsInventoryItemReceivedPayload,
    ) -> HandlerResult {
        let publisher = self
            .event_publisher
            .as_ref()
            .ok_or_else(|| "event_publisher 未配置".to_string())?
            .clone();
        publisher
            .publish_inventory_received(payload)
            .await
            .map_err(Into::into)
    }

    /// 发布仓库间调拨完成事件
    ///
    /// 在 `transfer_order::complete_transfer` 完成后调用，
    /// 通知 SCM（库存可见性）/Finance（仓间成本结转）。
    pub async fn publish_warehouse_transfer_completed(
        &self,
        payload: WmsWarehouseTransferCompletedPayload,
    ) -> HandlerResult {
        let publisher = self
            .event_publisher
            .as_ref()
            .ok_or_else(|| "event_publisher 未配置".to_string())?
            .clone();
        publisher
            .publish_warehouse_transfer_completed(payload)
            .await
            .map_err(Into::into)
    }

    /// 发布库存不足预警事件
    ///
    /// 在库存查询/入库出库后检测到低于阈值时调用，
    /// 通知 SCM（补货计划）/Portal（用户提醒）。
    pub async fn publish_inventory_low_stock(
        &self,
        payload: WmsInventoryLowStockPayload,
    ) -> HandlerResult {
        let publisher = self
            .event_publisher
            .as_ref()
            .ok_or_else(|| "event_publisher 未配置".to_string())?
            .clone();
        publisher
            .publish_inventory_low_stock(payload)
            .await
            .map_err(Into::into)
    }
}

/// 启动 WMS 事件订阅者
///
/// 在服务启动时调用，订阅上游服务事件。当前预留，后续按需扩展。
pub async fn start_event_subscribers(
    db: PgPool,
    event_publisher: Option<Arc<EventPublisher>>,
) -> Result<(), TopemsError> {
    let handlers = WmsEventHandlers::new(db, event_publisher);
    let subscriber = handlers.build_subscriber()?;

    tracing::info!("[wms] 启动事件订阅者，注册 PurchaseOrderCreated + PurchaseOrderApproved + InboundOrderRequested 事件 handler");
    tokio::spawn(async move {
        if let Err(e) = subscriber.start_listening().await {
            tracing::error!("[wms] 事件订阅者异常退出: {}", e);
        }
    });
    Ok(())
}

/// 批量发布库存低库存预警事件（供 inventory_alert 模块调用）
///
/// 从数据库查询当前所有低于阈值的库存项，并逐一发布 `WmsInventoryLowStock` 事件。
/// 调用方应在合适时机（如定时任务或入库/出库后）触发。
pub async fn emit_low_stock_alerts(
    db: &PgPool,
    event_publisher: &Option<Arc<EventPublisher>>,
) -> Result<u64, TopemsError> {
    let publisher = match event_publisher {
        Some(p) => p.clone(),
        None => return Ok(0),
    };

    // 该任务按设计跨租户扫描全部低库存项；没有请求租户上下文，
    // fail-closed 后必须走系统只读通道，否则会静默读到 0 行。
    let scope_db = topems_shared_db::scope::Db::new(db.clone(), "wms, public");
    let mut scope = scope_db
        // tenant-system: 低库存事件按设计跨租户扫描全部租户，无请求租户上下文
        .scope_read_system()
        .await
        .map_err(|e| TopemsError::DatabaseQuery(format!("开启低库存扫描系统作用域失败: {}", e)))?;

    let rows = sqlx::query(
        r#"
        SELECT
            i.id AS inventory_id,
            i.warehouse_id,
            w.warehouse_name,
            i.material_code,
            i.material_name,
            i.quantity::float8 AS current_quantity,
            COALESCE(i.min_quantity, i.reorder_point)::float8 AS threshold_quantity,
            CASE
                WHEN i.quantity <= 0 THEN 'out_of_stock'
                WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'below_min'
                WHEN i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point THEN 'reorder_needed'
                ELSE NULL
            END AS alert_type,
            CASE
                WHEN i.quantity <= 0 THEN 'critical'
                WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity * 0.5 THEN 'critical'
                WHEN i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity THEN 'warning'
                ELSE 'info'
            END AS severity
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON i.warehouse_id = w.id
        WHERE i.deleted_at IS NULL
          AND (
            (i.min_quantity IS NOT NULL AND i.quantity < i.min_quantity)
            OR (i.reorder_point IS NOT NULL AND i.quantity <= i.reorder_point)
            OR i.quantity <= 0
          )
        "#,
    )
    .fetch_all(&mut scope)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("查询低库存项失败: {}", e)))?;

    let mut count: u64 = 0;
    for row in rows {
        let inventory_id: uuid::Uuid = row
            .try_get("inventory_id")
            .map_err(|e| TopemsError::ValidationFailed(format!("解析 inventory_id 失败: {}", e)))?;
        let warehouse_id: Option<uuid::Uuid> = row
            .try_get("warehouse_id")
            .map_err(|e| TopemsError::ValidationFailed(format!("解析 warehouse_id 失败: {}", e)))?;
        let warehouse_name: Option<String> = row.try_get("warehouse_name").map_err(|e| {
            TopemsError::ValidationFailed(format!("解析 warehouse_name 失败: {}", e))
        })?;
        let material_code: String = row.try_get("material_code").map_err(|e| {
            TopemsError::ValidationFailed(format!("解析 material_code 失败: {}", e))
        })?;
        let material_name: String = row.try_get("material_name").map_err(|e| {
            TopemsError::ValidationFailed(format!("解析 material_name 失败: {}", e))
        })?;
        let current_quantity: f64 = row.try_get("current_quantity").map_err(|e| {
            TopemsError::ValidationFailed(format!("解析 current_quantity 失败: {}", e))
        })?;
        let threshold_quantity: f64 = row.try_get("threshold_quantity").map_err(|e| {
            TopemsError::ValidationFailed(format!("解析 threshold_quantity 失败: {}", e))
        })?;
        let alert_type: String = row
            .try_get("alert_type")
            .map_err(|e| TopemsError::ValidationFailed(format!("解析 alert_type 失败: {}", e)))?;
        let severity: String = row
            .try_get("severity")
            .map_err(|e| TopemsError::ValidationFailed(format!("解析 severity 失败: {}", e)))?;

        let payload = WmsInventoryLowStockPayload {
            inventory_id,
            warehouse_id,
            warehouse_name,
            material_code,
            material_name,
            current_quantity,
            threshold_quantity,
            alert_type,
            severity,
            detected_at: Some(chrono::Utc::now()),
        };

        let publisher_clone = publisher.clone();
        match publisher_clone
            .publish_inventory_low_stock(payload.clone())
            .await
        {
            Ok(_) => count += 1,
            Err(e) => {
                tracing::warn!("[wms] WmsInventoryLowStock 事件发布失败: {}，入重试队列", e);
                commit_retry::push_retry_typed("wms", EventType::WmsInventoryLowStock, &payload)
                    .await;
            }
        }
    }

    if count > 0 {
        tracing::info!("[wms] 共发布 {} 条 WmsInventoryLowStock 事件", count);
    }
    Ok(count)
}

/// 显式标记 EventType 在 WMS 模块中的使用，避免未使用 import 警告。
/// 这些变体在后续扩展订阅逻辑时会被引用。
#[allow(dead_code)]
fn _wms_event_type_markers() {
    let _ = EventType::WmsInventoryItemShipped;
    let _ = EventType::WmsInventoryItemReceived;
    let _ = EventType::WmsWarehouseTransferCompleted;
    let _ = EventType::WmsInventoryLowStock;
    let _ = EventType::PurchaseOrderCreated;
    let _ = EventType::PurchaseOrderApproved;
}

async fn store_po_snapshot(
    scope_db: &topems_shared_db::scope::Db,
    id: uuid::Uuid,
    order_number: String,
    supplier_id: Option<uuid::Uuid>,
    supplier_name: Option<String>,
    total_amount: Option<rust_decimal::Decimal>,
    payable_amount: Option<rust_decimal::Decimal>,
    status: &str,
    approved_by: Option<uuid::Uuid>,
    approved_at: Option<chrono::DateTime<chrono::Utc>>,
    tenant_id: uuid::Uuid,
) -> Result<(), TopemsError> {
    let now = chrono::Utc::now();
    // 事件消费不经过租户中间件，没有 `app.tenant_id`；M1 起策略 fail-closed，
    // 必须显式开租户作用域。租户由调用方 require_event_tenant 校验，缺失不会到达这里。
    // wms-bg-event: B-02 后台事件消费（不经请求中间件、无请求事务；按快照租户开独立短事务）
    let mut scope = scope_db.scope_for_tenant(tenant_id).await.map_err(|e| {
        // scope-exempt: bg-event
        TopemsError::DatabaseTransaction(format!(
            "开启采购订单快照事务失败 - tenant_id={tenant_id}, id={id}: {e}"
        ))
    })?;
    sqlx::query(
        r#"INSERT INTO wms.purchase_order_snapshots
           (id, order_number, supplier_id, supplier_name, total_amount, payable_amount,
            status, approved_by, approved_at, synced_at, created_at, updated_at, tenant_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
           ON CONFLICT (id) DO UPDATE
           SET order_number = EXCLUDED.order_number,
               supplier_id = EXCLUDED.supplier_id,
               supplier_name = EXCLUDED.supplier_name,
               total_amount = EXCLUDED.total_amount,
               payable_amount = EXCLUDED.payable_amount,
               status = EXCLUDED.status,
               approved_by = EXCLUDED.approved_by,
               approved_at = EXCLUDED.approved_at,
               synced_at = EXCLUDED.synced_at,
               updated_at = EXCLUDED.updated_at"#,
    )
    .bind(id)
    .bind(&order_number)
    .bind(supplier_id)
    .bind(supplier_name)
    .bind(total_amount)
    .bind(payable_amount)
    .bind(status)
    .bind(approved_by)
    .bind(approved_at)
    .bind(now)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .execute(&mut scope)
    .await
    .map_err(|e| {
        TopemsError::DatabaseQuery(format!(
            "存储采购订单快照失败 - tenant_id={tenant_id}, id={id}: {e}"
        ))
    })?;

    scope.commit().await.map_err(|e| {
        TopemsError::DatabaseTransaction(format!(
            "提交采购订单快照失败 - tenant_id={tenant_id}, id={id}: {e}"
        ))
    })?;

    tracing::debug!(
        "[wms] 采购订单快照已存储 - tenant_id={}, id={}, order_number={}",
        tenant_id,
        id,
        order_number
    );

    Ok(())
}
