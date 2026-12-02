use chrono::Utc;
use sqlx::PgPool;
use std::sync::Arc;
use topems_shared_core::cache::{
    CacheInvalidationEvent, CacheInvalidationListener, InvalidationLevel,
};
use topems_shared_core::error::TopemsError;
use topems_shared_core::l2_cache::{AsyncL2Cache, AsyncL2CacheInvalidationHandler};
use topems_shared_db::scope::Db;
use topems_shared_event::event::{
    require_event_tenant, CacheInvalidatedPayload, Event, EventPublisher, EventResult,
    EventSubscriber, EventType, PurchaseOrderCreatedPayload, ScmPurchasePlanCreatedPayload,
    ScmSupplierEvaluatedPayload, SupplierDataSyncRequestedPayload,
};

type HandlerResult = std::result::Result<(), TopemsError>;

#[derive(Clone)]
pub struct SrmEventHandlers {
    pub db: PgPool,
    pub event_publisher: Option<Arc<EventPublisher>>,
    pub supplier_cache: Arc<AsyncL2Cache<serde_json::Value>>,
}

impl SrmEventHandlers {
    pub fn new(
        db: PgPool,
        event_publisher: Option<Arc<EventPublisher>>,
        supplier_cache: Arc<AsyncL2Cache<serde_json::Value>>,
    ) -> Self {
        Self {
            db,
            event_publisher,
            supplier_cache,
        }
    }

    pub fn build_subscriber(&self) -> EventResult<EventSubscriber> {
        let subscriber = EventSubscriber::new("srm")?;

        let h1 = self.clone();
        let h2 = self.clone();
        let h3 = self.clone();
        let h4 = self.clone();

        Ok(subscriber
            .subscribe_handler(vec![EventType::ScmPurchasePlanCreated], move |event| {
                let h = h1.clone();
                Box::pin(async move { h.handle_purchase_plan_created(event).await })
            })
            .subscribe_handler(vec![EventType::ScmSupplierEvaluated], move |event| {
                let h = h2.clone();
                Box::pin(async move { h.handle_supplier_evaluated(event).await })
            })
            .subscribe_handler(vec![EventType::PurchaseOrderCreated], move |event| {
                let h = h3.clone();
                Box::pin(async move { h.handle_purchase_order_created(event).await })
            })
            .subscribe_handler(vec![EventType::SupplierDataSyncRequested], move |event| {
                let h = h4.clone();
                Box::pin(async move { h.handle_supplier_data_sync(event).await })
            }))
    }

    async fn handle_purchase_plan_created(&self, event: Event) -> HandlerResult {
        tracing::debug!(
            "[srm] 采购计划创建事件 - event_type={:?}, trace_id={:?}",
            event.event_type,
            event.trace_id
        );

        let payload: ScmPurchasePlanCreatedPayload = event.parse_payload().map_err(|e| {
            TopemsError::ValidationFailed(format!("解析采购计划创建事件 payload 失败: {}", e))
        })?;

        // 该表有租户维度且事件本应携带租户：缺失/nil 显式失败进入重试/DLQ，禁止静默 ACK。
        let tenant_id = require_event_tenant(&event)
            .map_err(|e| {
                TopemsError::ValidationFailed(format!(
                    "[srm] 采购计划→询价单联动缺少租户上下文 - plan_id={}: {e}",
                    payload.plan_id
                ))
            })?
            .get();

        tracing::debug!(
            "[srm] 采购计划创建: {} ({})，金额: {:?}，周期: {:?}",
            payload.plan_name,
            payload.plan_id,
            payload.total_amount,
            payload.period
        );

        let inquiry_no = format!(
            "RFQ-{}-{}",
            payload.plan_no,
            Utc::now().timestamp_subsec_millis()
        );
        let title = format!("询价单 - {}", payload.plan_name);
        let now = Utc::now();
        let db = Db::new(self.db.clone(), "srm, public, shared");
        let mut scope = db.scope_for_tenant(tenant_id).await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!("打开采购计划联动作用域失败: {e}"))
        })?;

        let result = sqlx::query_scalar::<_, uuid::Uuid>(
            "INSERT INTO srm.inquiries (inquiry_no, title, description, status, creator, tenant_id, created_at, updated_at)
             VALUES ($1, $2, $3, 'draft', $4::uuid, $7, $5, $6)
             RETURNING id",
        )
        .bind(&inquiry_no)
        .bind(&title)
        .bind(format!("来源于采购计划: {}", payload.plan_no))
        .bind(payload.created_by.unwrap_or_else(|| "system".to_string()))
        .bind(now)
        .bind(now)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| {
            TopemsError::DatabaseQuery(format!(
                "联动生成询价单失败 - tenant_id={tenant_id}, plan_id={}: {e}",
                payload.plan_id
            ))
        })?;

        tracing::debug!("[srm] 联动生成询价单成功: {} ({})", inquiry_no, result);

        scope.commit().await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!(
                "提交采购计划联动失败 - tenant_id={tenant_id}, plan_id={}: {e}",
                payload.plan_id
            ))
        })?;

        Ok(())
    }

    async fn handle_supplier_evaluated(&self, event: Event) -> HandlerResult {
        tracing::debug!(
            "[srm] 供应商考评事件 - event_type={:?}, trace_id={:?}",
            event.event_type,
            event.trace_id
        );

        let payload: ScmSupplierEvaluatedPayload = event.parse_payload().map_err(|e| {
            TopemsError::ValidationFailed(format!("解析供应商考评事件 payload 失败: {}", e))
        })?;

        tracing::debug!(
            "[srm] 供应商考评: {} ({})，得分: {:?}，等级: {:?}",
            payload.supplier_name,
            payload.supplier_id,
            payload.score,
            payload.grade
        );

        let grade_val = payload.grade.clone().unwrap_or_else(|| "B".to_string());
        let risk_level = match grade_val.as_str() {
            "A" | "优秀" => "low",
            "B" | "良好" => "low",
            "C" | "合格" => "medium",
            "D" | "不合格" => "high",
            _ => "medium",
        };

        // 供应商分级写入必须落在事件租户内；缺租户显式失败，DB 错误进入重试/DLQ。
        let tenant_id = require_event_tenant(&event)
            .map_err(|e| {
                TopemsError::ValidationFailed(format!(
                    "[srm] 供应商考评缺少租户上下文 - supplier_id={}: {e}",
                    payload.supplier_id
                ))
            })?
            .get();
        let db = Db::new(self.db.clone(), "srm, public, shared");
        let mut scope = db.scope_for_tenant(tenant_id).await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!("打开供应商考评作用域失败: {e}"))
        })?;

        let result = sqlx::query(
            "UPDATE srm.suppliers SET credit_rating = $1, risk_level = $2, updated_at = $3 WHERE id = $4 AND tenant_id = $5",
        )
        .bind(&grade_val)
        .bind(risk_level)
        .bind(Utc::now())
        .bind(payload.supplier_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| {
            TopemsError::DatabaseQuery(format!(
                "供应商分级更新失败 - tenant_id={tenant_id}, supplier_id={}: {e}",
                payload.supplier_id
            ))
        })?;

        if result.rows_affected() > 0 {
            tracing::info!(
                "[srm] 供应商分级更新成功: supplier={}, credit_rating={}, risk_level={}",
                payload.supplier_name,
                grade_val,
                risk_level
            );
        } else {
            tracing::warn!(
                "[srm] 供应商未找到，跳过分级更新: supplier_id={}",
                payload.supplier_id
            );
        }

        scope.commit().await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!(
                "提交供应商考评失败 - tenant_id={tenant_id}, supplier_id={}: {e}",
                payload.supplier_id
            ))
        })?;

        Ok(())
    }

    async fn handle_purchase_order_created(&self, event: Event) -> HandlerResult {
        tracing::debug!(
            "[srm] 采购订单创建事件 - event_type={:?}, trace_id={:?}",
            event.event_type,
            event.trace_id
        );

        let payload: PurchaseOrderCreatedPayload = event.parse_payload().map_err(|e| {
            TopemsError::ValidationFailed(format!("解析采购订单创建事件 payload 失败: {}", e))
        })?;

        // 该表有租户维度且事件本应携带租户：缺失/nil 显式失败进入重试/DLQ，禁止静默 ACK。
        let tenant_id = require_event_tenant(&event)
            .map_err(|e| {
                TopemsError::ValidationFailed(format!(
                    "[srm] 采购订单→履约同步缺少租户上下文 - order_id={}: {e}",
                    payload.order_id
                ))
            })?
            .get();

        tracing::debug!(
            "[srm] 采购订单创建: {} ({})，供应商: {:?}，金额: {:?}",
            payload.order_no,
            payload.order_id,
            payload.supplier_name,
            payload.total_amount
        );

        let db = Db::new(self.db.clone(), "srm, public, shared");
        let mut scope = db.scope_for_tenant(tenant_id).await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!("打开采购履约同步作用域失败: {e}"))
        })?;

        if let Some(supplier_id) = payload.supplier_id {
            let perf_count = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM srm.supplier_performance WHERE supplier_id = $1 AND tenant_id = $2",
            )
            .bind(supplier_id)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await
            .map_err(|e| {
                TopemsError::DatabaseQuery(format!(
                    "查询供应商履约记录失败 - tenant_id={tenant_id}, supplier_id={supplier_id}: {e}"
                ))
            })?;

            let result = sqlx::query(
                "INSERT INTO srm.supplier_performance (supplier_id, order_count, total_amount, last_order_date, tenant_id, created_at, updated_at)
                 VALUES ($1, 1, $2, $3, $5, $4, $4)
                 ON CONFLICT (supplier_id, tenant_id) DO UPDATE SET
                     order_count = srm.supplier_performance.order_count + 1,
                     total_amount = srm.supplier_performance.total_amount + EXCLUDED.total_amount,
                     last_order_date = EXCLUDED.last_order_date,
                     updated_at = EXCLUDED.updated_at",
            )
            .bind(supplier_id)
            .bind(payload.total_amount.unwrap_or(rust_decimal::Decimal::ZERO))
            .bind(Utc::now().date_naive())
            .bind(Utc::now())
            .bind(tenant_id)
            .execute(&mut scope)
            .await
            .map_err(|e| {
                TopemsError::DatabaseQuery(format!(
                    "供应商履约记录同步失败 - tenant_id={tenant_id}, supplier_id={supplier_id}: {e}"
                ))
            })?;

            tracing::debug!(
                "[srm] 供应商履约记录同步成功: supplier_id={}, perf_records={}, rows={}",
                supplier_id,
                perf_count + 1,
                result.rows_affected()
            );
        } else {
            tracing::warn!("[srm] 采购订单无供应商ID，跳过履约记录同步");
        }

        scope.commit().await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!(
                "提交采购履约同步失败 - tenant_id={tenant_id}, order_id={}: {e}",
                payload.order_id
            ))
        })?;

        Ok(())
    }

    /// 供应商数据同步事件处理（SCM→SRM 方向：写入 scm_supplier_snapshots）
    async fn handle_supplier_data_sync(&self, event: Event) -> HandlerResult {
        let payload: SupplierDataSyncRequestedPayload = event.parse_payload().map_err(|e| {
            TopemsError::ValidationFailed(format!(
                "解析 SupplierDataSyncRequested payload 失败: {}",
                e
            ))
        })?;

        tracing::info!(
            "[srm] 收到 SupplierDataSyncRequested 事件 - supplier_id={}, supplier_name={}, direction={}",
            payload.supplier_id,
            payload.supplier_name,
            payload.sync_direction
        );

        // 租户只来自 payload.tenant_id；缺失/nil 显式失败进入重试/DLQ，
        // 禁止降级为零 UUID 写共享供应商行。
        let tenant_id = payload.tenant_id.filter(|t| !t.is_nil()).ok_or_else(|| {
            TopemsError::ValidationFailed(format!(
                "[srm] SupplierDataSyncRequested 缺少租户上下文：supplier_id={}",
                payload.supplier_id
            ))
        })?;

        if payload.sync_direction != "scm_to_srm" {
            tracing::debug!(
                "[srm] 跳过非 scm_to_srm 方向的同步事件 - direction={}",
                payload.sync_direction
            );
            return Ok(());
        }

        let now = Utc::now();
        let db = Db::new(self.db.clone(), "srm, public, shared");
        let mut scope = db.scope_for_tenant(tenant_id).await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!("打开供应商同步作用域失败: {e}"))
        })?;

        let existing_srm_count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM srm.suppliers WHERE id = $1 AND tenant_id = $2",
        )
        .bind(payload.supplier_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| {
            TopemsError::DatabaseQuery(format!(
                "查询 SRM 供应商是否存在失败 - tenant_id={tenant_id}, supplier_id={}: {e}",
                payload.supplier_id
            ))
        })?;

        if existing_srm_count > 0 {
            sqlx::query(
                r#"UPDATE srm.suppliers
                    SET name = $2, legal_name = $3, contact_person = $4,
                        phone = $5, email = $6, address = $7,
                        tax_id = $8, status = $9, sync_from_scm = TRUE,
                        scm_supplier_id = $10, updated_at = $11
                WHERE id = $1 AND tenant_id = $12"#,
            )
            .bind(payload.supplier_id)
            .bind(&payload.supplier_name)
            .bind(&payload.short_name)
            .bind(&payload.contact_name)
            .bind(&payload.contact_phone)
            .bind(&payload.email)
            .bind(&payload.address)
            .bind(&payload.tax_number)
            .bind(&payload.status)
            .bind(payload.supplier_id)
            .bind(now)
            .bind(tenant_id)
            .execute(&mut scope)
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("更新 suppliers 失败: {}", e)))?;
        } else {
            let supplier_no = format!(
                "SUP-{}",
                payload
                    .supplier_id
                    .to_string()
                    .split('-')
                    .next()
                    .unwrap_or("")
            );

            sqlx::query(
                r#"INSERT INTO srm.suppliers
                    (id, tenant_id, supplier_no, name, legal_name, contact_person,
                     phone, email, address, tax_id, status,
                     risk_level, sync_from_scm, scm_supplier_id,
                     created_at, updated_at)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'low', TRUE, $12, $13, $14)"#,
            )
            .bind(payload.supplier_id)
            .bind(tenant_id)
            .bind(supplier_no)
            .bind(&payload.supplier_name)
            .bind(&payload.short_name)
            .bind(&payload.contact_name)
            .bind(&payload.contact_phone)
            .bind(&payload.email)
            .bind(&payload.address)
            .bind(&payload.tax_number)
            .bind(&payload.status)
            .bind(payload.supplier_id)
            .bind(now)
            .bind(now)
            .execute(&mut scope)
            .await
            .map_err(|e| TopemsError::DatabaseQuery(format!("创建 suppliers 失败: {}", e)))?;
        }

        sqlx::query(
            r#"INSERT INTO srm.scm_supplier_snapshots
                (id, supplier_code, name, short_name, contact_name, contact_phone,
                 email, address, tax_number, bank_account, status,
                 synced_at, tenant_id, created_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14)
            ON CONFLICT (id) DO UPDATE SET
                supplier_code = EXCLUDED.supplier_code,
                name = EXCLUDED.name,
                short_name = EXCLUDED.short_name,
                contact_name = EXCLUDED.contact_name,
                contact_phone = EXCLUDED.contact_phone,
                email = EXCLUDED.email,
                address = EXCLUDED.address,
                tax_number = EXCLUDED.tax_number,
                bank_account = EXCLUDED.bank_account,
                status = EXCLUDED.status,
                synced_at = EXCLUDED.synced_at,
                updated_at = EXCLUDED.synced_at"#,
        )
        .bind(payload.supplier_id)
        .bind(
            payload
                .supplier_id
                .to_string()
                .split('-')
                .next()
                .map(|s| format!("SCM-{}", s))
                .unwrap_or_else(|| "SCM".to_string()),
        )
        .bind(&payload.supplier_name)
        .bind(&payload.short_name)
        .bind(&payload.contact_name)
        .bind(&payload.contact_phone)
        .bind(&payload.email)
        .bind(&payload.address)
        .bind(&payload.tax_number)
        .bind(&payload.bank_account)
        .bind(&payload.status)
        .bind(now)
        .bind(tenant_id)
        .bind(now)
        .execute(&mut scope)
        .await
        .map_err(|e| {
            TopemsError::DatabaseQuery(format!(
                "写入 srm.scm_supplier_snapshots 失败 - tenant_id={tenant_id}, supplier_id={}: {e}",
                payload.supplier_id
            ))
        })?;

        scope.commit().await.map_err(|e| {
            TopemsError::DatabaseTransaction(format!(
                "提交供应商同步失败 - tenant_id={tenant_id}, supplier_id={}: {e}",
                payload.supplier_id
            ))
        })?;

        Ok(())
    }
}

pub async fn start_event_subscribers(
    db: PgPool,
    event_publisher: Option<Arc<EventPublisher>>,
    supplier_cache: Arc<AsyncL2Cache<serde_json::Value>>,
) -> Result<(), TopemsError> {
    let handlers = SrmEventHandlers::new(db, event_publisher, supplier_cache.clone());
    let subscriber = handlers
        .build_subscriber()
        .map_err(|e| TopemsError::Internal(format!("事件订阅者初始化失败: {e}")))?;

    // 创建缓存失效监听器，注册供应商缓存处理器
    let mut cache_invalidation_listener = CacheInvalidationListener::new("srm");
    let supplier_cache_handler =
        AsyncL2CacheInvalidationHandler::new("srm_supplier_cache", supplier_cache, "srm:supplier:");
    cache_invalidation_listener.register_handler(supplier_cache_handler);
    let cache_invalidation_listener = Arc::new(cache_invalidation_listener);

    tracing::info!("[srm] 启动事件订阅者，注册 3 类业务事件 + 1 个缓存失效事件 handler");
    tokio::spawn(async move {
        if let Err(e) = subscriber.start_listening().await {
            tracing::error!("[srm] 事件订阅者异常退出: {}", e);
        }
    });

    // 订阅缓存失效事件
    let cache_listener = cache_invalidation_listener;
    let cache_subscriber = EventSubscriber::new("srm-cache-invalidation")
        .map_err(|e| TopemsError::Internal(format!("事件订阅者初始化失败: {e}")))?
        .subscribe(vec![EventType::CacheInvalidated], move |event| {
            let listener = cache_listener.clone();
            Box::pin(async move {
                if let Ok(payload) = event.parse_payload::<CacheInvalidatedPayload>() {
                    let invalidation_event = CacheInvalidationEvent {
                        source_service: payload.source_service,
                        source_instance: payload.source_instance,
                        cache_key_pattern: payload.cache_key_pattern,
                        invalidation_level: InvalidationLevel::from_str(
                            &payload.invalidation_level,
                        ),
                        reason: payload.reason,
                    };
                    listener.dispatch_invalidation(&invalidation_event);
                }
            })
        });

    tokio::spawn(async move {
        if let Err(e) = cache_subscriber.start_listening().await {
            tracing::error!("[srm] 缓存失效事件订阅者异常退出: {}", e);
        }
    });

    Ok(())
}
