//! TOPEMS 事件驱动架构模块
//!
//! 提供事件发布和订阅功能，实现模块间的松耦合通信。
//!
//! V23.0 新增组件：
//! - [`versioning::EventVersionRegistry`]：事件版本注册表，支持灰度迁移
//! - [`schema_registry::SchemaRegistry`]：事件 Schema 注册表，集中管理 payload 校验规则
//! - [`dashboard::EventDashboardGenerator`]：事件治理仪表盘数据生成器
//! - [`dead_letter_queue::DeadLetterQueue`] 增强管理 API：查看/重试/归档/统计

pub mod commit_retry;
pub mod dashboard;
pub mod dead_letter_queue;
pub mod delayed_message;
pub mod error;
pub mod event_types;
pub mod lims_ehs_keys;
pub mod master_data;
pub mod monitor;
pub mod publisher;
pub mod rabbitmq;
pub mod schema_registry;
pub mod stream_publisher;
pub mod stream_subscriber;
pub mod subscriber;
pub mod tenant_context;
pub mod versioning;

pub use dashboard::{
    EventDashboardGenerator, EventGovernanceDashboard, EventGovernanceSummary,
    EventTypeDistribution, RecentEvent, SchemaRegistryStats as DashboardSchemaRegistryStats,
};
pub use dead_letter_queue::{DeadLetter, DeadLetterList, DeadLetterQueue, DeadLetterStats};
pub use delayed_message::{DelayedMessagePublisher, DelayedMessageSubscriber};
pub use error::{EventError, EventResult};
pub use event_types::{
    AfterSalesTicketCreatedPayload, AiDocumentProcessedPayload, AiImageAnalyzedPayload,
    AiModelTrainedPayload, AiPredictionCompletedPayload, CacheInvalidatedPayload,
    CustomerCreatedPayload, DocDocumentApprovedPayload, DocDocumentUploadedPayload,
    DocDocumentVersionCreatedPayload, EhsAccidentReportedPayload, EhsHazardReportedPayload,
    EmployeeOffboardedPayload, EmployeeOnboardedPayload, ErpProductionOrderDispatchedPayload,
    Event, EventType, FinanceBudgetCreatedPayload, FinanceInvoiceCreatedPayload,
    FinancePaymentMadePayload, FinancePrepaymentAppliedPayload, FinancePrepaymentReceivedPayload,
    FinancePrepaymentRefundedPayload, FinanceReceiptReceivedPayload, GisDataImportedPayload,
    GisGeofenceTriggeredPayload, GisLocationTrackedPayload, HrmDepartmentCreatedPayload,
    HrmDepartmentDeletedPayload, HrmDepartmentUpdatedPayload, HrmEmployeeCreatedPayload,
    HrmEmployeeUpdatedPayload, HrmPayrollPostedPayload, HrmPayrollVoucherEntryPayload,
    IamUserPreferencesUpdatedPayload, ImMessageEventPayload, InboundOrderRequestedPayload,
    InventoryUpdatedPayload, LimsInspectionAbnormalDetectedPayload,
    LimsInspectionResultSubmittedPayload, LimsReagentAlertPayload, LimsRecordCompletedPayload,
    LimsSampleRegisteredPayload, MaterialConsumedPayload, MesWorkReportSubmittedPayload,
    OpportunityWonPayload, PaymentMadePayload, PaymentReceivedPayload, PdmBomCreatedPayload,
    PdmBomUpdatedPayload, PdmDocumentReleasedPayload, PdmMaterialCreatedPayload,
    PdmMaterialUpdatedPayload, PermissionChangedPayload, PermissionMetadataChangedPayload,
    PmProjectCompletedPayload, PmProjectCreatedPayload, PmProjectSettledPayload,
    PmProjectStatusChangedPayload, PmProjectUpdatedPayload, PmTaskCreatedPayload,
    PmTaskDeletedPayload, PmTaskUpdatedPayload, PortalMenuUpdatedPayload,
    PortalNotificationPublishedPayload, PositionCreatedPayload, PositionDeletedPayload,
    PositionUpdatedPayload, ProductionOrderCreatedPayload, PurchaseOrderApprovedPayload,
    PurchaseOrderCreatedPayload, QmsCorrectiveActionCreatedPayload, QmsInspectionCompletedPayload,
    QmsQualityIssueCreatedPayload, QualityIssueResolvedPayload, RdCodeCommitPayload,
    RdProjectCreatedPayload, RdReleaseCreatedPayload, RdRequirementCreatedPayload,
    ReconciliationApprovedPayload, ReconciliationCreatedPayload, ReconciliationUpdatedPayload,
    ReturnCompletedPayload, ReturnProcessedPayload, SalesOrderApprovedPayload,
    SalesOrderCreatedPayload, ScmDemandForecastGeneratedPayload, ScmPurchasePlanCreatedPayload,
    ScmShipmentReceivedPayload, ScmSupplierEvaluatedPayload, SearchableEntityChangedPayload,
    SettlementApprovedPayload, SettlementCreatedPayload, SettlementRejectedPayload,
    ShippingOrderRequestedPayload, SrmBidSubmittedPayload, SrmRfqCreatedPayload,
    SrmSupplierApprovedPayload, SrmSupplierCreatedPayload, SrmSupplierRegisteredPayload,
    SrmSupplierStatusChangedPayload, SrmSupplierUpdatedPayload, StockAdjustedPayload,
    StockInboundPayload, StockOutboundPayload, StockTakeCompletedPayload, StockTransferredPayload,
    SupplierDataSyncRequestedPayload, WmsInventoryItemReceivedPayload,
    WmsInventoryItemShippedPayload, WmsInventoryLowStockPayload,
    WmsWarehouseTransferCompletedPayload, WorkOrderCompletedPayload, WorkflowApprovedPayload,
    WorkflowRejectedPayload, WorkflowStartedPayload,
};
pub use lims_ehs_keys::{fnv1a_64, fnv1a_64_hex8, lims_abnormal_hazard_no};
pub use master_data::{
    generate_master_data_id, master_data_id_for, parse_master_data_id, validate_master_data_id,
    MasterDataAction, MasterDataDomain, MasterDataEvent, MasterDataPublisher, MasterDataRef,
};
pub use monitor::{EventMetrics, EventMonitor, EventTrace, TraceStatus};
pub use publisher::EventPublisher;
pub use rabbitmq::{RabbitMqPublisher, RabbitMqSubscriber};
pub use schema_registry::{EventSchema, SchemaRegistry, ValidationResult};
pub use stream_publisher::StreamEventPublisher;
pub use stream_subscriber::{
    ConsumerConfig, StreamEventHandler, StreamEventSubscriber, StreamMdmEventHandler,
};
pub use subscriber::EventSubscriber;
pub use tenant_context::{
    require_event_tenant, EventTenant, TenantContextCode, TenantContextError,
};
pub use versioning::{
    EventVersion, EventVersionEntry, EventVersionRegistry, EventVersionRegistryStats,
};

/// 统一 Redis 异步连接（非订阅阻塞读场景）。
///
/// redis 1.8 默认 `DEFAULT_RESPONSE_TIMEOUT = 500ms`：开发机负载高（多服务 +
/// 并行编译、内存吃紧时）单次 PING/XADD 常常超过 500ms，会被判成 `timed out`，
/// 表现为「commit 后发布 SearchableEntityChanged 失败 → 入重试队列 → 重连也超时
/// → 丢弃事件」，投影因此漏数据。这里统一放宽到 10s，只影响"过慢"判定，
/// 不改变命令语义。
pub(crate) async fn redis_conn(
    client: &redis::Client,
) -> redis::RedisResult<redis::aio::MultiplexedConnection> {
    let cfg = redis::AsyncConnectionConfig::new()
        .set_response_timeout(Some(std::time::Duration::from_secs(10)))
        .set_connection_timeout(Some(std::time::Duration::from_secs(10)));
    client
        .get_multiplexed_async_connection_with_config(&cfg)
        .await
}
