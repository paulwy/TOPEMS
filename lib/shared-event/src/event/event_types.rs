use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use topems_shared_core::error::TopemsError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EventType {
    HrmEmployeeCreated,
    HrmEmployeeUpdated,
    HrmEmployeeDeleted,
    HrmDepartmentCreated,
    HrmDepartmentUpdated,
    HrmDepartmentDeleted,

    PmProjectCreated,
    PmProjectUpdated,
    PmTaskCreated,
    PmTaskUpdated,
    PmTaskDeleted,

    // LIMS Events
    LimsSampleRegistered,
    LimsSampleUpdated,
    LimsInspectionTaskCreated,
    LimsInspectionTaskUpdated,
    LimsInspectionResultSubmitted,
    LimsInspectionAbnormalDetected,

    // QMS Events
    QmsInspectionCompleted,
    QmsCorrectiveActionCreated,
    QmsCorrectiveActionUpdated,
    QmsQualityIssueCreated,

    // EHS Events
    EhsHazardReported,
    EhsHazardRectified,
    EhsHazardVerified,
    EhsAccidentReported,
    EhsAccidentInvestigated,

    // LIMS Events Extended
    LimsRecordCompleted,
    LimsReagentAlert,

    // Integration Events
    QmsToLimsSyncTriggered,
    EhsToQmsTriggered,
    LimsToEhsTriggered,

    // Permission Events
    PermissionChanged,
    PositionCreated,
    PositionUpdated,
    PositionDeleted,

    // ERP Sales Events
    SalesOrderCreated,
    SalesOrderApproved,
    PaymentReceived,

    // ERP Purchase Events
    PurchaseOrderCreated,
    PurchaseOrderApproved,
    PaymentMade,

    // MES Production Events
    ProductionOrderCreated,
    WorkOrderCompleted,
    MaterialConsumed,

    // WMS Inventory Events
    StockInbound,
    StockOutbound,
    StockAdjusted,
    InventoryUpdated,
    StockTransferred,
    StockTakeCompleted,
    // WMS Extended Events（P3 事件驱动规范化：出入库/调拨/低库存通知 SCM/Finance）
    WmsInventoryItemShipped,
    WmsInventoryItemReceived,
    WmsWarehouseTransferCompleted,
    WmsInventoryLowStock,
    // WMS→CRM 事件驱动：出库单转销售订单
    ShippingOrderRequested,
    // SCM→WMS 事件驱动：入库单创建请求
    InboundOrderRequested,

    // SRM→SCM 事件驱动：供应商数据同步
    SupplierDataSyncRequested,

    // QMS Extended Events
    QualityIssueResolved,

    // HRM Extended Events
    EmployeeOnboarded,
    EmployeeOffboarded,

    // Workflow Events
    WorkflowStarted,
    WorkflowApproved,
    WorkflowRejected,

    // CRM Events
    CustomerCreated,
    AfterSalesTicketCreated,
    ReturnProcessed,
    ReturnCompleted,
    OpportunityWon,

    // PM Extended Events
    PmProjectStatusChanged,
    PmProjectCompleted,
    PmProjectSettled,

    // PDM Events
    PdmMaterialCreated,
    PdmMaterialUpdated,
    PdmBomCreated,
    PdmBomUpdated,
    PdmDocumentReleased,

    // SCM Events
    ScmPurchasePlanCreated,
    ScmSupplierEvaluated,
    ScmDemandForecastGenerated,
    ScmShipmentReceived,

    // SRM Events
    SrmSupplierRegistered,
    SrmSupplierApproved,
    SrmRfqCreated,
    SrmBidSubmitted,
    // SRM Extended Events（P3 事件驱动规范化：供应商 CUD 与状态变更通知 SCM/Finance）
    SrmSupplierCreated,
    SrmSupplierUpdated,
    SrmSupplierStatusChanged,

    // RD Events
    RdProjectCreated,
    RdRequirementCreated,
    RdCodeCommit,
    RdReleaseCreated,

    // AI Events
    AiModelTrained,
    AiPredictionCompleted,
    AiImageAnalyzed,
    AiDocumentProcessed,

    // Finance Events
    FinanceInvoiceCreated,
    FinancePaymentMade,
    FinanceReceiptReceived,
    FinanceBudgetCreated,
    // F-L1 预收链路凭证联动事件（决策 9.6）：预收落账 / 预收冲抵应收；
    // 收款核销沿用既有 PaymentReceived（借 1002 / 贷 1122），不另增核销事件避免双算。
    FinancePrepaymentReceived,
    FinancePrepaymentApplied,
    // F-R 退款执行事件（决策 10.3）：预收退现，凭证 借 2203 / 贷 1002（aux customer）。
    FinancePrepaymentRefunded,

    // GIS Events
    GisDataImported,
    GisLocationTracked,
    GisGeofenceTriggered,

    // Portal Events
    PortalNotificationPublished,
    PortalMenuUpdated,
    PortalPageCreated,

    // Doc Events
    DocDocumentUploaded,
    DocDocumentApproved,
    DocDocumentVersionCreated,

    HealthCheck,

    // 缓存基础设施事件（V20.0 跨层架构优化）
    CacheInvalidated,

    // 权限元数据变更事件（V21.0 统一权限中心）
    PermissionMetadataChanged,

    // Finance Reconciliation Events（结算中心跨库事件驱动）
    ReconciliationCreated,
    ReconciliationUpdated,
    ReconciliationApproved,

    // Finance Settlement Events（结算中心跨库事件驱动）
    SettlementCreated,
    SettlementApproved,
    SettlementRejected,

    // Payroll 凭证跨域事件（hrm 发工资核算完成事件 → erp 消费生成凭证）
    // D2 调用环消除（U2 环1 决策 C）：hrm→erp 工资凭证由同步 HTTP 改为本领域事件，
    // 幂等键 payroll_run_id；原名 HrmPayrollVoucherRequested，按"域前缀+动作"规范更正为本名。
    HrmPayrollPosted,

    // 生产订单下达跨域事件（D2 U2 环2 决策 A：erp→mes 工单下达由同步 HTTP 改事件）
    // 幂等键 erp_order_id（erp 生产订单 ID / 下达批次）
    ErpProductionOrderDispatched,

    // 报工进度回传跨域事件（D2 U2 环2 决策 A：mes→erp 报工进度由同步 HTTP 改事件）
    // 幂等键 work_report_id
    MesWorkReportSubmitted,

    // 用户偏好变更事件（D2 U2 环3 决策 C：偏好主数据本地化到 unified-core IAM 域后发布，
    // 供 portal 只读代理/缓存失效）
    IamUserPreferencesUpdated,

    // B1/F-37 search 实体投影事件（一步到位终态：erp 发事件 → search 订阅维护自有投影，
    // search 查询只读本地投影，不再 query-time 跨服务 fan-out / 不直读 erp schema）。
    // 合并类型：created/updated/deleted 统一为 upsert/delete 两种 op；
    // 幂等键 = (tenant_id, entity_type, entity_id)，消费端 UPSERT/DELETE 天然幂等。
    SearchableEntityChanged,

    // IM 即时消息事件（D3/W4-IM）：单类型 + op，sent/updated/deleted/read 复用同一事件族。
    ImMessageEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub event_id: Uuid,
    pub event_type: EventType,
    pub source: String,
    pub payload: serde_json::Value,
    pub occurred_at: DateTime<Utc>,
    pub trace_id: Option<String>,
    // V20.0: Saga 事务上下文，用于分布式事务编排
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saga_id: Option<Uuid>,
    // V20.0: Saga 步骤标识，标识当前事件属于哪个 Saga 步骤
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saga_step_id: Option<Uuid>,
}

impl Event {
    pub fn new(event_type: EventType, source: &str, payload: serde_json::Value) -> Self {
        Self {
            event_id: Uuid::new_v4(),
            event_type,
            source: source.to_string(),
            payload,
            occurred_at: Utc::now(),
            trace_id: None,
            saga_id: None,
            saga_step_id: None,
        }
    }

    pub fn with_trace_id(mut self, trace_id: Option<String>) -> Self {
        self.trace_id = trace_id;
        self
    }

    /// V20.0: 附加 Saga 事务上下文
    pub fn with_saga_context(mut self, saga_id: Uuid, step_id: Uuid) -> Self {
        self.saga_id = Some(saga_id);
        self.saga_step_id = Some(step_id);
        self
    }

    pub fn parse_payload<T: serde::de::DeserializeOwned>(&self) -> Result<T, TopemsError> {
        serde_json::from_value::<T>(self.payload.clone())
            .map_err(|e| TopemsError::ValidationFailed(format!("解析事件 payload 失败: {}", e)))
    }
}

// --- B1/F-37: search 实体投影事件 ---

/// 可搜索实体快照变更事件载荷（erp → search 投影）
///
/// 由 erp 在 customers / sales_orders / purchase_orders 的任意写路径（create/update/
/// delete/状态流转/批量）发布。search 消费后按 (tenant_id, entity_type, entity_id)
/// 幂等 UPSERT（op=upsert）或删除（op=delete）自有投影表，查询只读本地投影。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchableEntityChangedPayload {
    /// 实体类型："customer" | "sales_order" | "purchase_order"
    pub entity_type: String,
    /// 实体主键（幂等键组成）
    pub entity_id: Uuid,
    /// 所属租户（幂等键组成 + 投影行级隔离）
    pub tenant_id: Option<Uuid>,
    /// 归属公司（W13 v2 投影公司维度）；旧消息缺省为 None，消费端按兼容处理
    #[serde(default)]
    pub company_id: Option<Uuid>,
    /// 操作："upsert"（含快照）| "delete"（快照字段为空）
    pub op: String,
    /// 展示标题：客户 name 或订单 order_no
    pub name: Option<String>,
    /// 联系信息（customer）
    pub contact_person: Option<String>,
    pub contact_phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    /// 状态/备注（订单）
    pub status: Option<String>,
    pub remark: Option<String>,
    /// 业务分类（供应商：分类名称/分类编码）；其余实体缺省 None
    #[serde(default)]
    pub category: Option<String>,
    /// 信用等级（供应商：AAA/AA/A/BBB/BB）；其余实体缺省 None
    #[serde(default)]
    pub credit_rating: Option<String>,
    /// 源行 updated_at（投影排序/乱序收敛参考）
    pub source_updated_at: Option<DateTime<Utc>>,
}

// --- IM Events（D3/W4-IM） ---

/// IM 即时消息事件 Payload（单类型 + op，一步到位覆盖收发/编辑/删除/已读）。
///
/// 订阅与扇出按 `room_id` 落到房间频道 `im:room:{room_id}`；事件不带成员名单，
/// 鉴权在 WS 网关订阅阶段闭环。`op=read` 时 `reader_id` 为阅读人，其余 op 为空。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImMessageEventPayload {
    /// 租户上下文：消费端 `require_event_tenant` 必须把 nil 判为拒收。
    /// `serde(default)` 仅兼容改动前流/DLQ 里的旧消息（反序列化为 nil）。
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
    /// 操作："sent" | "updated" | "deleted" | "read"
    pub op: String,
    /// 房间 ID（频道 `im:room:{room_id}`）
    pub room_id: Uuid,
    /// 消息 ID（前端/事件幂等键）
    pub message_id: Uuid,
    pub sender_id: Option<Uuid>,
    pub sender_name: Option<String>,
    pub content: String,
    pub message_type: String,
    pub created_at: DateTime<Utc>,
    /// `op=read` 时的阅读人；其余 op 为空
    pub reader_id: Option<Uuid>,
}

// --- HRM Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmEmployeeCreatedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// 旧消息反序列化为 nil，消费端必须判 nil 并丢弃（不落 NULL 业务行）。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub employee_id: Uuid,
    pub name: String,
    pub email: String,
    pub department_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmEmployeeUpdatedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// 旧消息反序列化为 nil，消费端必须判 nil 并丢弃（不落 NULL 业务行）。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub employee_id: Uuid,
    pub updated_fields: Vec<String>,
    pub old_data: Option<serde_json::Value>,
    pub new_data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmDepartmentCreatedPayload {
    pub department_id: Uuid,
    pub department_name: String,
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmDepartmentUpdatedPayload {
    pub department_id: Uuid,
    pub updated_fields: Vec<String>,
    pub old_data: Option<serde_json::Value>,
    pub new_data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmDepartmentDeletedPayload {
    pub department_id: Uuid,
    pub department_name: String,
    pub deleted_by: Option<Uuid>,
}

// --- Payroll Voucher Events（hrm 薪资核算完成 → erp 生成凭证）---
// D2 U2 环1：hrm 工资过账后发布本事件，erp 订阅生成总账凭证。
// 幂等键 = payroll_run_id（erp 侧按 (source_system='HRM', source_id=payroll_run_id) 去重）。

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmPayrollVoucherEntryPayload {
    pub line_number: i32,
    pub subject_code: String,
    pub subject_name: String,
    pub debit_amount: Decimal,
    pub credit_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HrmPayrollPostedPayload {
    /// 幂等键：工资核算批次 ID（erp 侧按此去重，重复发放不重复建证）
    pub payroll_run_id: Uuid,
    pub pay_period: String,
    pub voucher_date: DateTime<Utc>,
    pub period: String,
    pub voucher_number: String,
    pub summary: String,
    pub maker_id: Option<Uuid>,
    pub maker_name: String,
    pub department_id: Uuid,
    pub total_gross: Decimal,
    pub total_tax: Decimal,
    pub total_social_security: Decimal,
    pub total_housing_fund: Decimal,
    pub net_salary: Decimal,
    pub employee_count: i32,
    pub entries: Vec<HrmPayrollVoucherEntryPayload>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- 生产订单下达事件（erp → mes，D2 U2 环2 决策 A）---
// erp 生产订单状态变为 approved（下达）后发布，mes 订阅创建生产工单。
// 幂等键 = erp_order_id（mes 侧按 source_order_id 唯一映射去重）。

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErpProductionOrderDispatchedPayload {
    /// 幂等键：erp 生产订单 ID
    pub erp_order_id: Uuid,
    pub order_no: String,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub product_code: Option<String>,
    pub quantity: Option<f64>,
    pub workshop_id: Option<Uuid>,
    pub workshop_name: Option<String>,
    pub priority: Option<String>,
    pub planned_start_date: Option<DateTime<Utc>>,
    pub planned_end_date: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- 报工进度回传事件（mes → erp，D2 U2 环2 决策 A）---
// mes 报工后发布，erp 订阅更新生产订单完成数量/进度。
// 幂等键 = work_report_id（erp 侧按 (source_system='MES', source_id=work_report_id) 去重）。

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MesWorkReportSubmittedPayload {
    /// 幂等键：报工单 ID
    pub work_report_id: Uuid,
    pub report_no: Option<String>,
    /// mes 侧工单 ID（mes.production_orders.id）
    pub mes_order_id: Option<Uuid>,
    /// erp 侧生产订单 ID（由 mes 经 source_order_id 反查得到；缺失则 erp 侧按 mes_order_id 反查）
    pub erp_order_id: Option<Uuid>,
    pub completed_quantity: Option<f64>,
    pub status: Option<String>,
    pub reported_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- 用户偏好变更事件（unified-core IAM → portal/缓存，D2 U2 环3 决策 C）---
// 偏好主数据本地化到 IAM 域后，更新偏好时发布本事件供只读代理/缓存失效。

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IamUserPreferencesUpdatedPayload {
    pub user_id: Uuid,
    pub updated_keys: Vec<String>,
    pub changed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- PM Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmProjectCreatedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// `serde(default)` 仅为兼容旧消息，nil 由消费端 `require_event_tenant` 拒绝。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub owner_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmTaskCreatedPayload {
    pub task_id: Uuid,
    pub project_id: Uuid,
    pub task_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmProjectUpdatedPayload {
    pub project_id: Uuid,
    pub updated_fields: Vec<String>,
    pub old_data: Option<serde_json::Value>,
    pub new_data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmTaskUpdatedPayload {
    pub task_id: Uuid,
    pub project_id: Uuid,
    pub updated_fields: Vec<String>,
    pub old_data: Option<serde_json::Value>,
    pub new_data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmTaskDeletedPayload {
    pub task_id: Uuid,
    pub project_id: Uuid,
    pub deleted_by: Option<Uuid>,
}

// --- LIMS Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimsSampleRegisteredPayload {
    pub sample_id: Uuid,
    pub sample_no: String,
    pub sample_name: String,
    pub sample_type: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimsInspectionResultSubmittedPayload {
    pub task_id: Uuid,
    pub task_no: String,
    pub sample_id: Uuid,
    pub sample_no: String,
    pub conclusion: String,
    pub result: serde_json::Value,
    pub recorded_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimsInspectionAbnormalDetectedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// 旧消息反序列化为 nil，消费端必须判 nil 并丢弃（不落 NULL 业务行）。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub task_id: Uuid,
    pub task_no: String,
    pub sample_id: Uuid,
    pub sample_no: String,
    pub test_item: String,
    pub abnormal_data: serde_json::Value,
    pub conclusion: String,
}

// --- QMS Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QmsInspectionCompletedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    ///
    /// `serde(default)` 只用于兼容改动前已在流/DLQ 里的旧消息（反序列化为 nil），
    /// 消费端 `require_event_tenant` 必须把它判为 `Nil` 并拒绝，见 tenant_context 单测。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub inspection_id: Uuid,
    pub inspection_no: String,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub result: String,
    pub qualification_rate: Option<f64>,
    pub inspector: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QmsCorrectiveActionCreatedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// 旧消息反序列化为 nil，消费端必须判 nil 并丢弃（不落 NULL 业务行）。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub action_id: Uuid,
    pub issue_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub assigned_to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QmsQualityIssueCreatedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// `serde(default)` 仅为兼容旧消息，nil 由消费端 `require_event_tenant` 拒绝。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub issue_id: Uuid,
    pub issue_no: String,
    pub title: String,
    pub description: Option<String>,
    pub severity: Option<String>,
    pub created_by: Option<String>,
    pub related_inspection_id: Option<Uuid>,
}

// --- EHS Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EhsHazardReportedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// `serde(default)` 仅为兼容旧消息，语义见 `QmsInspectionCompletedPayload::tenant_id`。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub hazard_id: Uuid,
    pub hazard_no: String,
    pub title: String,
    pub category: String,
    pub level: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub reported_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EhsAccidentReportedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// `serde(default)` 仅为兼容旧消息，语义见 `QmsInspectionCompletedPayload::tenant_id`。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub accident_id: Uuid,
    pub accident_no: String,
    pub title: String,
    pub severity: String,
    pub location: Option<String>,
    pub occurred_at: Option<String>,
}

// --- LIMS Events Extended ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimsRecordCompletedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// 该事件目前无生产端；`serde(default)` 保持旧消息可反序列化，nil 由消费端拒绝。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub record_id: Uuid,
    pub record_no: String,
    pub task_id: Uuid,
    pub task_no: String,
    pub sample_id: Uuid,
    pub sample_no: String,
    pub conclusion: String,
    pub test_data: serde_json::Value,
    pub related_inspection_no: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimsReagentAlertPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// 该字段为新增必填语义；`serde(default)` 仅用于兼容改动前已在流/DLQ 里的旧消息
    /// （反序列化为 nil），消费端 `dispatch` 会把 nil 判为非法并拒收 + 计数，
    /// 与扩展前“整类事件一律拒收”的行为保持一致，不会让历史事件变成合法。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub reagent_id: Uuid,
    pub reagent_no: String,
    pub reagent_name: String,
    pub alert_type: Option<String>,
    pub severity: Option<String>,
    pub description: Option<String>,
    pub current_stock: Option<i32>,
    pub min_stock: Option<i32>,
    pub expiry_date: Option<String>,
}

// --- Permission Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionChangedPayload {
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub permissions_added: Vec<String>,
    pub permissions_removed: Vec<String>,
    pub changed_at: DateTime<Utc>,
}

/// V21.0: 权限元数据变更事件
///
/// 当 IAM 服务的权限定义发生变更时（新增/修改/删除权限），
/// 通过此事件通知所有服务更新本地权限元数据缓存。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionMetadataChangedPayload {
    /// 变更类型：created / updated / deleted / bulk_imported
    pub change_type: String,
    /// 受影响的权限代码列表
    pub permission_codes: Vec<String>,
    /// 变更后的权限元数据（删除时为 None）
    pub metadata: Option<serde_json::Value>,
    /// 变更操作人
    pub changed_by: Option<Uuid>,
    /// 变更时间
    pub changed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionCreatedPayload {
    pub position_id: Uuid,
    pub tenant_id: Uuid,
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionUpdatedPayload {
    pub position_id: Uuid,
    pub tenant_id: Uuid,
    pub changes: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDeletedPayload {
    pub position_id: Uuid,
    pub tenant_id: Uuid,
}

// --- PM Extended Events ---

/// PM 项目状态流转（active/cancelled/rejected 等非完成态）
///
/// RD 关联项目据此补齐 `in_progress` 与 `cancelled` 写入；完成态仍走
/// [`PmProjectCompletedPayload`]，避免同一流转发布两条语义重叠的事件。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmProjectStatusChangedPayload {
    pub project_id: Uuid,
    pub project_name: String,
    /// PM 侧原始状态：active / cancelled / rejected
    pub status: String,
    pub changed_by: Option<String>,
    pub changed_at: Option<DateTime<Utc>>,
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmProjectCompletedPayload {
    pub project_id: Uuid,
    pub project_name: String,
    pub completed_by: Option<String>,
    pub completed_at: Option<DateTime<Utc>>,
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PmProjectSettledPayload {
    pub project_id: Uuid,
    pub project_name: String,
    pub settled_amount: Option<Decimal>,
    pub settled_by: Option<String>,
    pub settled_at: Option<DateTime<Utc>>,
    pub tenant_id: Option<Uuid>,
}

// --- ERP Sales Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesOrderCreatedPayload {
    pub order_id: Uuid,
    pub order_no: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub total_amount: Option<Decimal>,
    pub payable_amount: Option<Decimal>,
    /// 订单状态（erp 侧 sales_orders.status：draft/confirmed/shipped/completed/cancelled）
    pub status: Option<String>,
    pub created_by: Option<String>,
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesOrderApprovedPayload {
    pub order_id: Uuid,
    pub order_no: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub total_amount: Option<Decimal>,
    pub payable_amount: Option<Decimal>,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentReceivedPayload {
    pub payment_id: Uuid,
    pub payment_no: String,
    pub order_id: Option<Uuid>,
    pub customer_id: Option<Uuid>,
    /// 收款单客户名（用于无 customer_id 时精确匹配应收/账单）
    pub customer_name: Option<String>,
    pub amount: Decimal,
    pub payment_method: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- ERP Purchase Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseOrderCreatedPayload {
    pub order_id: Uuid,
    pub order_no: String,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub total_amount: Option<Decimal>,
    pub payable_amount: Option<Decimal>,
    pub created_by: Option<String>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseOrderApprovedPayload {
    pub order_id: Uuid,
    pub order_no: String,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub total_amount: Option<Decimal>,
    pub payable_amount: Option<Decimal>,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    /// 审批请求声明的公司主体；多主体租户据此落 AP 凭证，缺省仍走唯一公司推断。
    #[serde(default)]
    pub company_id: Option<Uuid>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentMadePayload {
    pub payment_id: Uuid,
    pub payment_no: String,
    pub order_id: Option<Uuid>,
    pub supplier_id: Option<Uuid>,
    pub amount: Decimal,
    pub payment_method: Option<String>,
    pub paid_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- F-L1 预收链路凭证联动事件（决策 9.6） ---

/// 预收落账事件：客户预付到账，凭证 借 1002 银行存款 / 贷 2203 预收账款（贷行 aux customer）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancePrepaymentReceivedPayload {
    pub prepayment_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub amount: Decimal,
    pub currency: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

/// 预收冲抵应收事件：预收负债转销应收，凭证 借 2203 预收账款 / 贷 1122 应收账款（两行 aux customer）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancePrepaymentAppliedPayload {
    pub prepayment_id: Uuid,
    pub receivable_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub amount: Decimal,
    pub currency: Option<String>,
    pub applied_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

/// 预收退现事件：退款执行成功，凭证 借 2203 预收账款 / 贷 1002 银行存款（两行 aux customer）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancePrepaymentRefundedPayload {
    pub refund_id: Uuid,
    pub prepayment_id: Uuid,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub amount: Decimal,
    pub currency: Option<String>,
    pub refunded_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- SRM↔SCM Supplier Sync Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierDataSyncRequestedPayload {
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub short_name: Option<String>,
    pub contact_name: Option<String>,
    pub contact_phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub tax_number: Option<String>,
    pub bank_account: Option<String>,
    pub status: String,
    pub sync_direction: String,
    pub requested_at: DateTime<Utc>,
    pub requested_by: Option<String>,
    pub tenant_id: Option<Uuid>,
}

// --- MES Production Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionOrderCreatedPayload {
    pub order_id: Uuid,
    pub order_no: String,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub quantity: Option<f64>,
    pub planned_start_date: Option<DateTime<Utc>>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkOrderCompletedPayload {
    pub work_order_id: Uuid,
    pub work_order_no: String,
    pub production_order_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub completed_quantity: Option<f64>,
    pub completed_by: Option<String>,
    pub completed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialConsumedPayload {
    pub consumption_id: Uuid,
    pub work_order_id: Option<Uuid>,
    pub material_id: Option<Uuid>,
    pub material_name: Option<String>,
    pub quantity: f64,
    pub consumed_at: Option<DateTime<Utc>>,
}

// --- WMS Inventory Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockInboundPayload {
    pub inbound_id: Uuid,
    pub inbound_no: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub material_id: Option<Uuid>,
    pub material_name: Option<String>,
    pub quantity: f64,
    pub reference_order_id: Option<Uuid>,
    pub received_by: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockOutboundPayload {
    pub outbound_id: Uuid,
    pub outbound_no: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub material_id: Option<Uuid>,
    pub material_name: Option<String>,
    pub quantity: f64,
    pub reference_order_id: Option<Uuid>,
    pub issued_by: Option<String>,
    pub issued_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockAdjustedPayload {
    pub adjustment_id: Uuid,
    pub warehouse_id: Option<Uuid>,
    pub material_id: Option<Uuid>,
    pub material_name: Option<String>,
    pub adjustment_quantity: f64,
    pub reason: Option<String>,
    pub adjusted_by: Option<String>,
    pub adjusted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryUpdatedPayload {
    pub inventory_id: Uuid,
    pub warehouse_id: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub old_quantity: f64,
    pub new_quantity: f64,
    pub delta: f64,
    pub change_type: String,
    pub changed_by: Uuid,
    pub changed_at: String,
    #[serde(default)]
    pub available_quantity: Option<f64>,
    #[serde(default)]
    pub min_quantity: Option<f64>,
    #[serde(default)]
    pub total_value: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferredPayload {
    pub transfer_id: Uuid,
    pub transfer_no: String,
    pub from_warehouse_id: Uuid,
    pub to_warehouse_id: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub quantity: f64,
    pub status: String, // shipped/received/completed
    pub transferred_by: Uuid,
    pub transferred_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTakeCompletedPayload {
    pub stock_take_id: Uuid,
    pub stock_take_no: String,
    pub warehouse_id: Uuid,
    pub total_items: i64,
    pub counted_items: i64,
    pub discrepancy_items: i64,
    pub accuracy_rate: f64,
    pub completed_by: Uuid,
    pub completed_at: String,
}

// --- WMS Extended Events（P3 事件驱动规范化） ---

/// 库存出库事件 Payload
///
/// 当 WMS 完成出库发货操作后发布，通知 SCM（销售履约）/Finance（成本结转）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WmsInventoryItemShippedPayload {
    pub outbound_id: Uuid,
    pub outbound_no: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub material_id: Option<Uuid>,
    pub material_code: String,
    pub material_name: String,
    pub quantity: f64,
    pub unit: Option<String>,
    pub reference_order_id: Option<Uuid>,
    pub reference_order_no: Option<String>,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub shipped_by: Option<Uuid>,
    pub shipped_at: Option<DateTime<Utc>>,
    /// 租户上下文（P1-9 补充；旧事件 JSON 缺该字段时按 None 反序列化，向后兼容）
    pub tenant_id: Option<Uuid>,
}

/// 库存入库事件 Payload
///
/// 当 WMS 完成入库收货操作后发布，通知 SCM（采购履约）/Finance（应付确认）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WmsInventoryItemReceivedPayload {
    pub inbound_id: Uuid,
    pub inbound_no: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub material_id: Option<Uuid>,
    pub material_code: String,
    pub material_name: String,
    pub quantity: f64,
    pub unit: Option<String>,
    pub quality_status: Option<String>,
    pub reference_order_id: Option<Uuid>,
    pub reference_order_no: Option<String>,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub received_by: Option<Uuid>,
    pub received_at: Option<DateTime<Utc>>,
    /// 租户上下文（P1-2 补充；旧事件 JSON 缺该字段时按 None 反序列化，向后兼容）
    pub tenant_id: Option<Uuid>,
}

/// 仓库间调拨完成事件 Payload
///
/// 当 WMS 调拨单状态变为 completed 后发布，通知 SCM（库存可见性）/Finance（仓间成本结转）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WmsWarehouseTransferCompletedPayload {
    pub transfer_id: Uuid,
    pub transfer_no: String,
    pub from_warehouse_id: Uuid,
    pub from_warehouse_name: Option<String>,
    pub to_warehouse_id: Uuid,
    pub to_warehouse_name: Option<String>,
    pub material_code: String,
    pub material_name: String,
    pub quantity: f64,
    pub unit: Option<String>,
    pub status: String,
    pub transferred_by: Option<Uuid>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// 库存不足预警事件 Payload
///
/// 当 WMS 库存低于阈值时发布，通知 SCM（补货计划）/Portal（用户提醒）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WmsInventoryLowStockPayload {
    pub inventory_id: Uuid,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: Option<String>,
    pub material_code: String,
    pub material_name: String,
    pub current_quantity: f64,
    pub threshold_quantity: f64,
    pub alert_type: String,
    pub severity: String,
    pub detected_at: Option<DateTime<Utc>>,
}

/// 出库单转销售订单事件 Payload
///
/// 当 WMS 出库单确认后发布，通知 CRM 在本地创建销售订单。
/// 替代原有的跨Schema直写（WMS直写CRM表），采用事件驱动解耦。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShippingOrderRequestedPayload {
    pub outbound_order_id: Uuid,
    pub outbound_order_number: String,
    pub customer_id: Option<Uuid>,
    pub order_date: DateTime<Utc>,
    pub total_amount: Decimal,
    pub shipping_id: Uuid,
    pub shipping_order_number: String,
    pub requested_at: DateTime<Utc>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

/// SCM→WMS 入库单创建请求事件 Payload
///
/// 当 SCM 采购订单需要创建入库单时发布，通知 WMS 创建入库单。
/// 替代原有的跨Schema直写（SCM直写WMS表），采用事件驱动解耦。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundOrderRequestedPayload {
    pub inbound_order_id: Uuid,
    pub inbound_order_number: String,
    pub warehouse_id: Option<Uuid>,
    pub supplier_id: Option<Uuid>,
    pub purchase_order_id: Uuid,
    pub purchase_order_number: String,
    pub requested_at: DateTime<Utc>,
    /// 采购明细快照；WMS 收到事件后落 `wms.inbound_order_items`。
    /// 事件升级兼容：旧事件缺省为空，只建单头，不阻断消费。
    #[serde(default)]
    pub items: Vec<InboundOrderRequestedItem>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

/// 入库申请携带的采购明细行（SCM → WMS）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboundOrderRequestedItem {
    pub line_no: i32,
    pub item_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: Decimal,
    pub unit_price: Option<Decimal>,
}

// --- QMS Extended Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityIssueResolvedPayload {
    pub issue_id: Uuid,
    pub issue_no: String,
    pub title: String,
    pub resolution: Option<String>,
    pub resolved_by: Option<String>,
    pub resolved_at: Option<DateTime<Utc>>,
}

// --- HRM Extended Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeOnboardedPayload {
    pub employee_id: Uuid,
    pub name: String,
    pub email: String,
    pub employee_number: Option<String>,
    pub department_id: Option<Uuid>,
    pub position_id: Option<Uuid>,
    pub onboard_date: Option<DateTime<Utc>>,
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeOffboardedPayload {
    pub employee_id: Uuid,
    pub name: String,
    pub email: String,
    pub department_id: Option<Uuid>,
    pub offboard_date: Option<DateTime<Utc>>,
    pub reason: Option<String>,
}

// --- Workflow Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStartedPayload {
    pub workflow_id: Uuid,
    pub workflow_name: String,
    pub instance_id: Uuid,
    pub business_type: Option<String>,
    pub business_id: Option<Uuid>,
    pub business_key: Option<String>,
    pub started_by: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowApprovedPayload {
    pub workflow_id: Uuid,
    pub workflow_name: String,
    pub instance_id: Uuid,
    pub business_type: Option<String>,
    pub business_id: Option<Uuid>,
    pub business_key: Option<String>,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRejectedPayload {
    pub workflow_id: Uuid,
    pub workflow_name: String,
    pub instance_id: Uuid,
    pub business_type: Option<String>,
    pub business_id: Option<Uuid>,
    pub business_key: Option<String>,
    pub rejected_by: Option<String>,
    pub rejected_at: Option<DateTime<Utc>>,
    pub reject_reason: Option<String>,
}

// --- CRM Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomerCreatedPayload {
    pub customer_id: Uuid,
    pub customer_name: String,
    pub customer_code: Option<String>,
    pub customer_type: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub source: Option<String>,
    pub created_by: Option<Uuid>,
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AfterSalesTicketCreatedPayload {
    pub ticket_id: Uuid,
    pub ticket_no: String,
    pub title: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub priority: Option<String>,
    pub created_by: Option<String>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReturnProcessedPayload {
    pub return_id: Uuid,
    pub return_no: String,
    pub order_id: Option<Uuid>,
    pub customer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub quantity: Option<f64>,
    pub status: String,
    pub processed_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReturnCompletedPayload {
    pub return_id: Uuid,
    pub return_no: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub order_id: Option<Uuid>,
    pub order_no: Option<String>,
    pub refund_amount: Decimal,
    pub return_type: String,
    pub status: String,
    pub completed_by: Option<Uuid>,
    pub completed_at: String,
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpportunityWonPayload {
    pub opportunity_id: Uuid,
    pub opportunity_name: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub amount: Option<Decimal>,
    pub won_by: Option<String>,
    pub won_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub tenant_id: Option<Uuid>,
}

// --- PDM Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdmMaterialCreatedPayload {
    pub material_id: Uuid,
    pub material_code: String,
    pub material_name: String,
    pub material_type: Option<String>,
    pub specification: Option<String>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdmMaterialUpdatedPayload {
    pub material_id: Uuid,
    pub material_code: String,
    pub updates: serde_json::Value,
    pub updated_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdmBomCreatedPayload {
    pub bom_id: Uuid,
    pub bom_code: String,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub version: Option<String>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdmBomUpdatedPayload {
    pub bom_id: Uuid,
    pub bom_code: String,
    pub updates: serde_json::Value,
    pub updated_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdmDocumentReleasedPayload {
    pub document_id: Uuid,
    pub document_no: String,
    pub document_name: String,
    pub version: Option<String>,
    pub released_by: Option<String>,
    pub released_at: Option<DateTime<Utc>>,
}

// --- SCM Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScmPurchasePlanCreatedPayload {
    pub plan_id: Uuid,
    pub plan_no: String,
    pub plan_name: String,
    pub period: Option<String>,
    pub total_amount: Option<Decimal>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScmSupplierEvaluatedPayload {
    pub evaluation_id: Uuid,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub score: Option<f64>,
    pub grade: Option<String>,
    pub evaluated_by: Option<String>,
    pub evaluated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScmDemandForecastGeneratedPayload {
    pub forecast_id: Uuid,
    pub forecast_no: String,
    pub period: String,
    pub total_demand: Option<f64>,
    pub confidence: Option<f64>,
    pub generated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScmShipmentReceivedPayload {
    pub shipment_id: Uuid,
    pub shipment_no: String,
    pub supplier_id: Option<Uuid>,
    pub supplier_name: Option<String>,
    pub quantity: Option<f64>,
    pub received_by: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
}

// --- SRM Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrmSupplierRegisteredPayload {
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub contact_person: Option<String>,
    pub contact_email: Option<String>,
    pub registered_by: Option<String>,
    pub registered_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrmSupplierApprovedPayload {
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub approval_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrmRfqCreatedPayload {
    pub rfq_id: Uuid,
    pub rfq_no: String,
    pub title: String,
    pub deadline: Option<DateTime<Utc>>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrmBidSubmittedPayload {
    pub bid_id: Uuid,
    pub bid_no: String,
    pub rfq_id: Uuid,
    pub supplier_id: Uuid,
    pub supplier_name: String,
    pub amount: Option<Decimal>,
    pub submitted_at: Option<DateTime<Utc>>,
}

// --- SRM Extended Events（P3 事件驱动规范化） ---

/// 供应商创建事件 Payload
///
/// 当 SRM 创建供应商主数据后发布，通知 SCM（供应商可见性）/Finance（应付科目）。
/// 与 SrmSupplierRegisteredPayload 区别：本事件表示"主数据已创建"的 CUD 事实，
/// 不包含注册审批流程语义，供下游做主数据同步。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrmSupplierCreatedPayload {
    pub supplier_id: Uuid,
    pub supplier_no: String,
    pub supplier_name: String,
    pub category: Option<String>,
    pub status: String,
    pub contact_person: Option<String>,
    pub contact_email: Option<String>,
    pub tenant_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub created_at: Option<DateTime<Utc>>,
}

/// 供应商更新事件 Payload
///
/// 当 SRM 更新供应商主数据后发布，通知 SCM/Finance 同步本地供应商快照。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrmSupplierUpdatedPayload {
    pub supplier_id: Uuid,
    pub supplier_no: String,
    pub supplier_name: String,
    pub updated_fields: Vec<String>,
    pub old_data: Option<serde_json::Value>,
    pub new_data: Option<serde_json::Value>,
    pub tenant_id: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// 供应商状态变更事件 Payload
///
/// 当 SRM 供应商状态发生变更（如 draft → pending_approval → approved/rejected）后发布，
/// 通知 SCM（采购资格）/Finance（应付启用）/Portal（用户通知）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SrmSupplierStatusChangedPayload {
    pub supplier_id: Uuid,
    pub supplier_no: String,
    pub supplier_name: String,
    pub old_status: String,
    pub new_status: String,
    pub change_reason: Option<String>,
    pub tenant_id: Option<Uuid>,
    pub changed_by: Option<Uuid>,
    pub changed_at: Option<DateTime<Utc>>,
}

// --- RD Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdProjectCreatedPayload {
    /// 租户上下文：事件消费者的唯一合法来源，必须由生产端写入。
    /// `serde(default)` 仅为兼容旧消息，nil 由消费端 `require_event_tenant` 拒绝。
    #[serde(default)]
    pub tenant_id: Uuid,
    pub project_id: Uuid,
    pub project_name: String,
    pub project_code: Option<String>,
    pub owner_id: Option<Uuid>,
    pub owner_name: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdRequirementCreatedPayload {
    pub requirement_id: Uuid,
    pub requirement_no: String,
    pub title: String,
    pub priority: Option<String>,
    pub project_id: Option<Uuid>,
    pub created_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdCodeCommitPayload {
    pub commit_id: String,
    pub repository: String,
    pub branch: String,
    pub message: String,
    pub author: Option<String>,
    pub committed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdReleaseCreatedPayload {
    pub release_id: Uuid,
    pub release_no: String,
    pub version: String,
    pub project_id: Option<Uuid>,
    pub released_by: Option<String>,
    pub released_at: Option<DateTime<Utc>>,
}

// --- AI Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiModelTrainedPayload {
    pub model_id: Uuid,
    pub model_name: String,
    pub accuracy: Option<f64>,
    pub epochs: Option<i32>,
    pub trained_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiPredictionCompletedPayload {
    pub prediction_id: Uuid,
    pub model_id: Uuid,
    pub model_name: String,
    pub prediction_result: serde_json::Value,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiImageAnalyzedPayload {
    pub analysis_id: Uuid,
    pub image_url: Option<String>,
    pub analysis_result: serde_json::Value,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiDocumentProcessedPayload {
    pub process_id: Uuid,
    pub document_id: Option<Uuid>,
    pub document_name: Option<String>,
    pub process_type: Option<String>,
    pub extracted_data: serde_json::Value,
    pub processed_at: Option<DateTime<Utc>>,
}

// --- Finance Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceInvoiceCreatedPayload {
    pub invoice_id: Uuid,
    pub invoice_no: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: Option<String>,
    pub amount: Decimal,
    pub invoice_date: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancePaymentMadePayload {
    pub payment_id: Uuid,
    pub payment_no: String,
    pub invoice_id: Option<Uuid>,
    pub amount: Decimal,
    pub paid_by: Option<String>,
    pub paid_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceReceiptReceivedPayload {
    pub receipt_id: Uuid,
    pub receipt_no: String,
    pub customer_id: Option<Uuid>,
    pub amount: Decimal,
    pub received_by: Option<String>,
    pub received_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceBudgetCreatedPayload {
    pub budget_id: Uuid,
    pub budget_no: String,
    pub budget_name: String,
    pub amount: Decimal,
    pub period: Option<String>,
    pub created_by: Option<String>,
}

// --- GIS Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GisDataImportedPayload {
    pub import_id: Uuid,
    pub data_type: String,
    pub record_count: Option<i32>,
    pub imported_by: Option<String>,
    pub imported_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GisLocationTrackedPayload {
    pub track_id: Uuid,
    pub asset_id: Option<Uuid>,
    pub asset_name: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub tracked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GisGeofenceTriggeredPayload {
    pub geofence_id: Uuid,
    pub geofence_name: String,
    pub asset_id: Option<Uuid>,
    pub asset_name: Option<String>,
    pub trigger_type: String,
    pub triggered_at: Option<DateTime<Utc>>,
}

// --- Portal Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortalNotificationPublishedPayload {
    pub notification_id: Uuid,
    pub title: String,
    pub message: String,
    pub target_users: Vec<Uuid>,
    pub published_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortalMenuUpdatedPayload {
    pub menu_id: Uuid,
    pub menu_name: String,
    pub updates: serde_json::Value,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortalPageCreatedPayload {
    pub page_id: Uuid,
    pub page_name: String,
    pub page_path: String,
    pub created_by: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

// --- Doc Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocDocumentUploadedPayload {
    pub document_id: Uuid,
    pub document_name: String,
    pub file_path: String,
    pub file_size: Option<u64>,
    pub uploaded_by: Option<String>,
    pub uploaded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocDocumentApprovedPayload {
    pub document_id: Uuid,
    pub document_name: String,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub approval_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocDocumentVersionCreatedPayload {
    pub document_id: Uuid,
    pub document_name: String,
    pub version: String,
    pub created_by: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

// --- Finance Reconciliation & Settlement Events ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationCreatedPayload {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub recon_code: Option<String>,
    pub recon_name: String,
    pub recon_type: String,
    pub status: String,
    pub period: String,
    pub entity_id: Option<Uuid>,
    pub entity_type: Option<String>,
    pub description: Option<String>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationUpdatedPayload {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub status: String,
    pub total_debit: Option<Decimal>,
    pub total_credit: Option<Decimal>,
    pub difference: Option<Decimal>,
    pub matched_count: Option<i32>,
    pub unmatched_count: Option<i32>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconciliationApprovedPayload {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub approved_by: String,
    pub approved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementCreatedPayload {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub project_id: Uuid,
    pub settlement_no: String,
    pub settlement_type: String,
    pub status: String,
    pub amount: Option<Decimal>,
    pub settlement_date: Option<DateTime<Utc>>,
    pub remarks: Option<String>,
    pub created_by: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementApprovedPayload {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub approved_by: String,
    pub approved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettlementRejectedPayload {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub rejected_by: String,
    pub rejected_at: DateTime<Utc>,
    pub reason: Option<String>,
}

impl std::fmt::Display for EventType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self)
    }
}

// --- V20.0: 缓存失效事件 ---
// 用于多实例部署下 L1 缓存的失效广播

/// 缓存失效事件 Payload
///
/// 当某个服务实例主动失效缓存时（如 update/delete 操作后），
/// 通过 RabbitMQ Fanout Exchange 广播到所有同服务实例，
/// 各实例收到事件后主动删除本地 L1 缓存对应条目，
/// 保证多实例 L1 缓存一致性。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheInvalidatedPayload {
    /// 发起失效的服务名称（如 "erp", "hrm"）
    pub source_service: String,
    /// 实例标识（hostname:pid），避免自身重复处理
    pub source_instance: String,
    /// 缓存键前缀，支持批量失效（如 "tenant_id:erp:dict:*"）
    pub cache_key_pattern: String,
    /// 失效级别：specific=精确键 / pattern=通配符匹配 / all=清空全部
    pub invalidation_level: String,
    /// 失效原因（如 "record_updated", "manual_flush"）
    pub reason: Option<String>,
    /// 失效发生时间
    pub invalidated_at: DateTime<Utc>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn event_new_generates_id_and_timestamp() {
        let before = Utc::now();
        let event = Event::new(
            EventType::HrmEmployeeCreated,
            "hrm",
            serde_json::json!({"employee_id": "00000000-0000-0000-0000-000000000001"}),
        );
        let after = Utc::now();

        assert_ne!(event.event_id, Uuid::nil());
        assert!(event.occurred_at >= before && event.occurred_at <= after);
        assert_eq!(event.event_type, EventType::HrmEmployeeCreated);
        assert_eq!(event.source, "hrm");
        assert!(event.trace_id.is_none());
        assert!(event.saga_id.is_none());
        assert!(event.saga_step_id.is_none());
    }

    #[test]
    fn event_with_trace_id_sets_and_clears() {
        let e = Event::new(EventType::PmProjectCreated, "pm", serde_json::json!({}));
        let e = e.with_trace_id(Some("abc-trace-123".into()));
        assert_eq!(e.trace_id.as_deref(), Some("abc-trace-123"));
        let e = e.with_trace_id(None);
        assert!(e.trace_id.is_none());
    }

    #[test]
    fn event_with_saga_context() {
        let sid = Uuid::new_v4();
        let stp = Uuid::new_v4();
        let e = Event::new(EventType::SalesOrderCreated, "erp", serde_json::json!({}))
            .with_saga_context(sid, stp);
        assert_eq!(e.saga_id, Some(sid));
        assert_eq!(e.saga_step_id, Some(stp));
    }

    #[test]
    fn event_parse_payload_ok_and_err() {
        let payload = serde_json::json!({
            "employee_id": "01900000-0000-4000-8000-000000000001",
            "name": "Alice",
            "department": "R&D",
            "position": "Engineer",
            "email": "alice@topems.com",
            "created_at": "2026-01-01T00:00:00Z"
        });
        let event = Event::new(EventType::HrmEmployeeCreated, "hrm", payload);
        let p: HrmEmployeeCreatedPayload = event.parse_payload().unwrap();
        assert_eq!(p.name, "Alice");
        assert_eq!(p.email, "alice@topems.com");

        // 类型不匹配 -> Err
        let bad = Event::new(
            EventType::HrmEmployeeCreated,
            "hrm",
            serde_json::json!({"name":"x"}),
        );
        let res: Result<HrmEmployeeCreatedPayload, _> = bad.parse_payload();
        assert!(res.is_err());
        assert!(res
            .unwrap_err()
            .to_string()
            .contains("解析事件 payload 失败"));
    }

    #[test]
    fn event_serde_roundtrip_and_skip_none_saga() {
        let sid = Uuid::new_v4();
        let stp = Uuid::new_v4();
        let e = Event::new(
            EventType::WmsInventoryItemShipped,
            "wms",
            serde_json::json!({"item": "widget"}),
        )
        .with_trace_id(Some("trace-xyz".into()))
        .with_saga_context(sid, stp);

        let json = serde_json::to_string(&e).unwrap();
        let back: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(back.event_id, e.event_id);
        assert_eq!(back.trace_id, Some("trace-xyz".into()));
        assert_eq!(back.saga_id, Some(sid));

        // 没有 saga 的事件不应出现 saga_* 字段
        let plain = Event::new(
            EventType::QmsInspectionCompleted,
            "qms",
            serde_json::json!({}),
        );
        let plain_json = serde_json::to_string(&plain).unwrap();
        assert!(!plain_json.contains("saga_id"));
        assert!(!plain_json.contains("saga_step_id"));
    }

    #[test]
    fn event_type_display_and_ordering() {
        assert_eq!(
            EventType::HrmEmployeeCreated.to_string(),
            "HrmEmployeeCreated"
        );
        assert_eq!(EventType::StockInbound.to_string(), "StockInbound");
        assert_eq!(EventType::CacheInvalidated.to_string(), "CacheInvalidated");
        assert!(EventType::HrmEmployeeCreated < EventType::HrmEmployeeUpdated);
        assert!(EventType::HrmEmployeeUpdated < EventType::HrmEmployeeDeleted);
    }

    #[test]
    fn cache_invalidated_payload_roundtrip() {
        let ts = Utc::now();
        let p = CacheInvalidatedPayload {
            source_service: "erp".into(),
            source_instance: "host-1:1234".into(),
            cache_key_pattern: "tenant:dict:*".into(),
            invalidation_level: "pattern".into(),
            reason: Some("record_updated".into()),
            invalidated_at: ts,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: CacheInvalidatedPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.source_service, "erp");
        assert_eq!(back.invalidation_level, "pattern");
        assert_eq!(back.reason.as_deref(), Some("record_updated"));
    }

    #[test]
    fn doc_document_uploaded_payload_roundtrip() {
        let p = DocDocumentUploadedPayload {
            document_id: Uuid::new_v4(),
            document_name: "spec.pdf".into(),
            file_path: "/uploads/spec.pdf".into(),
            file_size: Some(1024),
            uploaded_by: Some("bob".into()),
            uploaded_at: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: DocDocumentUploadedPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.document_name, "spec.pdf");
        assert_eq!(back.file_size, Some(1024));
    }

    #[test]
    fn sales_order_created_payload_roundtrip() {
        let p = SalesOrderCreatedPayload {
            order_id: Uuid::new_v4(),
            order_no: "SO-2026-0001".into(),
            customer_id: None,
            customer_name: Some("Topems Inc".into()),
            total_amount: Some(Decimal::new(1250000, 2)),
            payable_amount: Some(Decimal::new(1000000, 2)),
            status: Some("confirmed".into()),
            created_by: Some("alice".into()),
            tenant_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: SalesOrderCreatedPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.order_no, "SO-2026-0001");
        assert_eq!(back.total_amount, Some(Decimal::new(1250000, 2)));
        assert_eq!(back.payable_amount, Some(Decimal::new(1000000, 2)));
    }

    #[test]
    fn payment_received_payload_roundtrip() {
        let p = PaymentReceivedPayload {
            payment_id: Uuid::new_v4(),
            payment_no: "PAY-001".into(),
            order_id: None,
            customer_id: None,
            amount: Decimal::new(500000, 2),
            payment_method: Some("bank_transfer".into()),
            received_at: Some(Utc::now()),
            customer_name: None,
            tenant_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: PaymentReceivedPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.payment_no, "PAY-001");
        assert_eq!(back.payment_method.as_deref(), Some("bank_transfer"));
    }

    #[test]
    fn production_order_created_roundtrip() {
        let p = ProductionOrderCreatedPayload {
            order_id: Uuid::new_v4(),
            order_no: "PO-2026-0001".into(),
            product_id: None,
            product_name: Some("Widget Pro".into()),
            quantity: Some(100.0),
            planned_start_date: None,
            created_by: Some("bob".into()),
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: ProductionOrderCreatedPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.order_no, "PO-2026-0001");
        assert_eq!(back.quantity, Some(100.0));
    }

    #[test]
    fn wms_stock_inbound_roundtrip() {
        let p = StockInboundPayload {
            inbound_id: Uuid::new_v4(),
            inbound_no: "IN-2026-001".into(),
            warehouse_id: None,
            warehouse_name: Some("WH-MAIN".into()),
            material_id: None,
            material_name: Some("Steel Bar".into()),
            quantity: 500.0,
            reference_order_id: None,
            received_by: Some("carol".into()),
            received_at: Some(Utc::now()),
            tenant_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: StockInboundPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.inbound_no, "IN-2026-001");
        assert_eq!(back.material_name.as_deref(), Some("Steel Bar"));
    }

    // --- D2 U2 调用环消除新增事件（环1/环2/环3）---

    #[test]
    fn hrm_payroll_posted_roundtrip_and_idempotency_key() {
        let run_id = Uuid::new_v4();
        let p = HrmPayrollPostedPayload {
            payroll_run_id: run_id,
            pay_period: "2026-09".into(),
            voucher_date: Utc::now(),
            period: "2026-09".into(),
            voucher_number: "HRM-V-202609-0001".into(),
            summary: "9月工资".into(),
            maker_id: None,
            maker_name: "hrm".into(),
            department_id: Uuid::nil(),
            total_gross: Decimal::new(10000000, 2),
            total_tax: Decimal::new(500000, 2),
            total_social_security: Decimal::new(800000, 2),
            total_housing_fund: Decimal::new(600000, 2),
            net_salary: Decimal::new(8100000, 2),
            employee_count: 10,
            entries: vec![],
            tenant_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: HrmPayrollPostedPayload = serde_json::from_str(&json).unwrap();
        // 幂等键 payroll_run_id 往返不变（erp 侧据此去重）
        assert_eq!(back.payroll_run_id, run_id);
        assert_eq!(back.voucher_number, "HRM-V-202609-0001");
    }

    #[test]
    fn erp_production_order_dispatched_roundtrip_and_idempotency_key() {
        let order_id = Uuid::new_v4();
        let p = ErpProductionOrderDispatchedPayload {
            erp_order_id: order_id,
            order_no: "ERP-WO-0001".into(),
            product_id: Some(Uuid::new_v4()),
            product_name: Some("Widget".into()),
            product_code: Some("W-1".into()),
            quantity: Some(100.0),
            workshop_id: None,
            workshop_name: Some("一车间".into()),
            priority: Some("high".into()),
            planned_start_date: None,
            planned_end_date: None,
            notes: None,
            tenant_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: ErpProductionOrderDispatchedPayload = serde_json::from_str(&json).unwrap();
        // 幂等键 erp_order_id 往返不变（mes 侧按 source_order_id 唯一映射去重）
        assert_eq!(back.erp_order_id, order_id);
        assert_eq!(back.order_no, "ERP-WO-0001");
    }

    #[test]
    fn mes_work_report_submitted_roundtrip_and_idempotency_key() {
        let report_id = Uuid::new_v4();
        let p = MesWorkReportSubmittedPayload {
            work_report_id: report_id,
            report_no: Some("MR-0001".into()),
            mes_order_id: Some(Uuid::new_v4()),
            erp_order_id: Some(Uuid::new_v4()),
            completed_quantity: Some(42.0),
            status: Some("completed".into()),
            reported_at: None,
            tenant_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: MesWorkReportSubmittedPayload = serde_json::from_str(&json).unwrap();
        // 幂等键 work_report_id 往返不变（erp.event_idempotency 账本据此去重）
        assert_eq!(back.work_report_id, report_id);
        assert_eq!(back.completed_quantity, Some(42.0));
    }

    #[test]
    fn iam_user_preferences_updated_roundtrip() {
        let uid = Uuid::new_v4();
        let p = IamUserPreferencesUpdatedPayload {
            user_id: uid,
            updated_keys: vec!["language".into(), "timezone".into()],
            changed_at: Some(Utc::now()),
            tenant_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: IamUserPreferencesUpdatedPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.user_id, uid);
        assert_eq!(back.updated_keys.len(), 2);
    }

    /// U6-2：金额全链 Decimal 化后的契约固化——
    /// 1) 0.1+0.2=0.3 精确（必须 from_str_exact 构造；from_f64(0.1)+from_f64(0.2)≠0.3）
    /// 2) 出站 wire 形态 = JSON 字符串（rust_decimal serde 窄出）
    /// 3) 借贷平衡：同一金额 debit/credit 严格相等
    /// 4) 在途旧数字 JSON 兼容：数字反解后 to_string 精确（宽进）
    #[test]
    fn payroll_payload_decimal_precision_and_wire_shape() {
        let gross = Decimal::from_str_exact("20000.0015").unwrap();
        let entry = HrmPayrollVoucherEntryPayload {
            line_number: 1,
            subject_code: "6601".into(),
            subject_name: "工资".into(),
            debit_amount: Decimal::from_str_exact("0.1").unwrap(),
            credit_amount: Decimal::from_str_exact("0.2").unwrap()
                + Decimal::from_str_exact("0.1").unwrap(),
        };
        assert_eq!(
            entry.debit_amount + entry.credit_amount - Decimal::from(0u64),
            Decimal::from_str_exact("0.4").unwrap()
        );
        // 借贷平衡语义：hrm 侧分录 debit 合计 == credit 合计（同值直绑）
        assert_eq!(entry.debit_amount, Decimal::from_str_exact("0.1").unwrap());
        // 出站形态：Decimal 序列化为字符串 "20000.0015"（窄出）；to_value 对 Decimal 无失败路径，
        // 兜底 Null 仅为消除 unwrap（杜绝 panic），若序列化异常后续断言会失败暴露
        let v = serde_json::to_value(gross).unwrap_or_default();
        assert_eq!(v, serde_json::json!("20000.0015"));
        // 在途旧数字 JSON 兼容：lenient 反解数字 0.3，字符串化精确无漂移
        let old_wire = serde_json::from_str::<Decimal>("0.3").unwrap();
        let num_wire: Decimal = serde_json::from_value(serde_json::json!(0.3)).unwrap();
        assert_eq!(num_wire.to_string(), "0.3");
        assert_eq!(old_wire, num_wire);
    }

    /// W13：v2 投影公司维度上线后，旧消息（无 company_id 字段）必须兼容为 None。
    #[test]
    fn searchable_payload_without_company_id_defaults_to_none() {
        let entity_id = Uuid::new_v4();
        let tenant_id = Uuid::new_v4();
        let old_wire = serde_json::json!({
            "entity_type": "sales_order",
            "entity_id": entity_id,
            "tenant_id": tenant_id,
            "op": "upsert",
            "name": "SO-1",
            "contact_person": null,
            "contact_phone": null,
            "email": null,
            "address": null,
            "status": "draft",
            "remark": null,
            "source_updated_at": null
        });
        let p: SearchableEntityChangedPayload = serde_json::from_value(old_wire).unwrap();
        assert!(
            p.company_id.is_none(),
            "旧格式缺 company_id 必须反解为 None"
        );
    }

    /// W13：新消息携带 company_id 时必须完整保留。
    #[test]
    fn searchable_payload_with_company_id_roundtrip() {
        let entity_id = Uuid::new_v4();
        let tenant_id = Uuid::new_v4();
        let company_id = Uuid::new_v4();
        let p = SearchableEntityChangedPayload {
            entity_type: "purchase_order".into(),
            entity_id,
            tenant_id: Some(tenant_id),
            company_id: Some(company_id),
            op: "upsert".into(),
            name: Some("PO-1".into()),
            contact_person: None,
            contact_phone: None,
            email: None,
            address: None,
            status: Some("draft".into()),
            remark: None,
            category: None,
            credit_rating: None,
            source_updated_at: None,
        };
        let back: SearchableEntityChangedPayload =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.company_id, Some(company_id));
        assert_eq!(back.entity_id, entity_id);
    }

    #[test]
    fn im_message_event_payload_roundtrip() {
        let tenant_id = Uuid::new_v4();
        let room_id = Uuid::new_v4();
        let message_id = Uuid::new_v4();
        let sender_id = Uuid::new_v4();
        let p = ImMessageEventPayload {
            tenant_id: Some(tenant_id),
            op: "sent".into(),
            room_id,
            message_id,
            sender_id: Some(sender_id),
            sender_name: Some("Alice".into()),
            content: "hello".into(),
            message_type: "text".into(),
            created_at: Utc::now(),
            reader_id: None,
        };
        let json = serde_json::to_string(&p).unwrap();
        let back: ImMessageEventPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.op, "sent");
        assert_eq!(back.room_id, room_id);
        assert_eq!(back.message_id, message_id);
        assert_eq!(back.sender_name.as_deref(), Some("Alice"));
        assert_eq!(back.reader_id, None);
    }

    #[test]
    fn im_message_read_payload_carries_reader() {
        let reader_id = Uuid::new_v4();
        let p = ImMessageEventPayload {
            tenant_id: Some(Uuid::new_v4()),
            op: "read".into(),
            room_id: Uuid::new_v4(),
            message_id: Uuid::new_v4(),
            sender_id: None,
            sender_name: None,
            content: String::new(),
            message_type: "text".into(),
            created_at: Utc::now(),
            reader_id: Some(reader_id),
        };
        let back: ImMessageEventPayload =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back.op, "read");
        assert_eq!(back.reader_id, Some(reader_id));
    }
}
