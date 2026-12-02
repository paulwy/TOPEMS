import apiClient from '../client';
import type { ApiResponse } from '../client';

import { supplierApi } from './supplier';
import { purchaseOrderApi } from './purchaseOrder';
import { purchaseItemApi } from './purchaseItem';
import { supplierEvaluationApi } from './supplierEvaluation';
import { mrpPlanApi } from './mrpPlan';
import { mrpSuggestionApi } from './mrpSuggestion';
import { incomingInspectionApi } from './incomingInspection';
import { incomingReturnApi } from './incomingReturn';
import { returnFollowupApi } from './returnFollowup';
import { qualityLossApi } from './qualityLoss';
import { supplierQualityAlertApi } from './supplierQualityAlert';
export type {
  InspectionConsistencyItem,
  InspectionConsistencyOverview,
  InspectionConsistencyFix,
  InspectionConsistencySummary,
} from './incomingInspection';
import { inspectionRecordApi } from './inspectionRecord';
import { inventoryTurnoverApi } from './inventoryTurnover';
import { dashboardSummaryApi } from './dashboardSummary';
import { inventoryAlertApi } from './inventoryAlert';
import { supplyChainDashboardApi } from './supplyChainDashboard';
import { priceComparisonApi } from './priceComparison';
import { purchaseInquiryApi } from './inquiry';
import { supplierQuoteApi } from './supplierQuote';
import { syncRecordApi } from './syncRecord';
import { auditLogApi } from './auditLog';
import { deliveryAppointmentApi } from './deliveryAppointment';
import { purchaseRequisitionApi } from './purchaseRequisition';
import { purchaseContractApi } from './purchaseContract';
import { contractExecutionApi } from './contractExecution';
import { inboundReceiptApi } from './inboundReceipt';
import { deliveryReceiptApi } from './deliveryReceipt';
import { inventoryLedgerApi } from './inventoryLedger';
import { supplierAdmissionApi } from './supplierAdmission';
import { supplierOnboardingApi } from './supplierOnboarding';
import { scmSettingsApi } from './settings';
import { settingsPolicyApi } from './settingsPolicy';
import { supplierQuotaApi } from './supplierQuota';
import { supplierAutoEvalApi } from './supplierAutoEval';
import { supplierProductApi } from './supplierProduct';

export * from './types';

export { supplierApi } from './supplier';
export { purchaseOrderApi } from './purchaseOrder';
export { incomingInspectionApi } from './incomingInspection';
export type {
  InspectionInboundPreview,
  InspectionInboundResult,
  NoticeClosure,
  ConfirmArrivalResult,
  AssignWarehouseRequest,
  AssignWarehouseResult,
  DispositionOption,
  DispositionPreview,
  DispositionRequest,
  DispositionResult,
} from './incomingInspection';
export { incomingReturnApi } from './incomingReturn';
export { returnFollowupApi } from './returnFollowup';
export type {
  ReturnFollowup,
  ReturnFollowupSummary,
  ReturnFollowupListData,
  FollowupType,
  FollowupStatus,
  CreateFollowupRequest,
  CreateFollowupResult,
  ClosureRow,
  ClosureSummary,
  ClosureOverview,
  CompleteFollowupResult,
  CloseReadyResult,
} from './returnFollowup';
export type {
  ReturnOrder,
  ReturnOrderListData,
  ReturnOrderSummary,
  ReturnOrderQueryParams,
  ReturnActionResult,
  ReturnStatusBucket,
} from './incomingReturn';
export { qualityLossApi } from './qualityLoss';
export type {
  QualityLossOverview,
  QualityLossSummary,
  SupplierLossRow,
  MaterialLossRow,
} from './qualityLoss';
export { supplierQualityAlertApi } from './supplierQualityAlert';
export type {
  SupplierAlertOverview,
  SupplierAlertRow,
  SupplierAlertSummary,
  SyncQualityScoreResult,
} from './supplierQualityAlert';
export { syncRecordApi } from './syncRecord';
export { auditLogApi } from './auditLog';
export { deliveryAppointmentApi } from './deliveryAppointment';
export type { DeliveryOverview, DeliveryScheduleBucket } from './deliveryAppointment';
export { scmAnalyticsApi } from './analytics';
export * from './analytics';
export { purchaseItemApi } from './purchaseItem';
export { supplierEvaluationApi } from './supplierEvaluation';
export { mrpPlanApi } from './mrpPlan';
export { mrpSuggestionApi } from './mrpSuggestion';
export { inspectionRecordApi } from './inspectionRecord';
export { inventoryTurnoverApi } from './inventoryTurnover';
export { dashboardSummaryApi } from './dashboardSummary';
export { inventoryAlertApi } from './inventoryAlert';
export { supplyChainDashboardApi } from './supplyChainDashboard';
export { priceComparisonApi } from './priceComparison';
export { purchaseInquiryApi } from './inquiry';
export { supplierQuoteApi } from './supplierQuote';
export { purchaseRequisitionApi } from './purchaseRequisition';
export { purchaseContractApi } from './purchaseContract';
export { contractExecutionApi } from './contractExecution';
export { inboundReceiptApi } from './inboundReceipt';
export { deliveryReceiptApi } from './deliveryReceipt';
export type {
  DeliveryBoard,
  ReceivePreview,
  ReceivePreviewItem,
  ReceiveCandidateOrder,
  ReceiveByAppointmentResult,
  LinkOrderResult,
} from './deliveryReceipt';
export { inventoryLedgerApi } from './inventoryLedger';
export type {
  PurchaseInboundOverview,
  InboundTransferLine,
  InboundReceiptLine,
  InboundReceiptListResult,
  InboundReceiptSummary,
  ReceiveInboundResult,
  InventoryOverview,
  InventoryStockLine,
  InventoryStockResult,
  InventoryMovementLine,
  InventoryMovementResult,
} from './types';
export type {
  ContractExecution,
  ContractOrderLine,
  ExecutionSummary,
} from './contractExecution';
export { supplierAdmissionApi } from './supplierAdmission';
export { supplierOnboardingApi } from './supplierOnboarding';
export type {
  OnboardingOverview,
  OnboardingProfile,
  PendingProfileItem,
  SupplierConflict,
  MaterializeResult,
} from './supplierOnboarding';
export { scmSettingsApi } from './settings';
export { settingsPolicyApi } from './settingsPolicy';
export { supplierQuotaApi } from './supplierQuota';
export { supplierAutoEvalApi } from './supplierAutoEval';
export type {
  EvalOverview,
  EvalResultRow,
  EvalRunResult,
  EvalScores,
} from './supplierAutoEval';
export type {
  MaterialQuota,
  QuotaOverview,
  QuotaSummary,
  QuotaSupplierRow,
  SaveAllocationsResult,
} from './supplierQuota';
export type {
  PolicyBundle,
  PolicyImpact,
  PolicyScope,
  SupplierTierRow,
  ThresholdPolicy,
  TierPolicy,
} from './settingsPolicy';
export { supplierProductApi } from './supplierProduct';

export const scmApi = {
  suppliers: supplierApi,
  purchaseOrders: purchaseOrderApi,
  purchaseItems: purchaseItemApi,
  evaluations: supplierEvaluationApi,
  deliveryAppointments: deliveryAppointmentApi,
  mrpPlans: mrpPlanApi,
  mrpSuggestions: mrpSuggestionApi,
  incomingInspections: incomingInspectionApi,
  incomingReturns: incomingReturnApi,
  returnFollowups: returnFollowupApi,
  qualityLoss: qualityLossApi,
  supplierQualityAlerts: supplierQualityAlertApi,
  inspectionRecords: inspectionRecordApi,
  inventoryTurnover: inventoryTurnoverApi,
  dashboardSummary: dashboardSummaryApi,
  inventoryAlerts: inventoryAlertApi,
  supplyChainDashboard: supplyChainDashboardApi,
  priceComparisons: priceComparisonApi,
  purchaseInquiries: purchaseInquiryApi,
  supplierQuotes: supplierQuoteApi,
  syncRecords: syncRecordApi,
  auditLogs: auditLogApi,
  purchaseRequisitions: purchaseRequisitionApi,
  purchaseContracts: purchaseContractApi,
  contractExecution: contractExecutionApi,
  inboundReceipts: inboundReceiptApi,
  inventoryLedger: inventoryLedgerApi,
  deliveryReceipt: deliveryReceiptApi,
  supplierAdmissions: supplierAdmissionApi,
  supplierOnboarding: supplierOnboardingApi,
  supplierProducts: supplierProductApi,
  settings: scmSettingsApi,
  settingsPolicy: settingsPolicyApi,
  supplierQuota: supplierQuotaApi,
  supplierAutoEval: supplierAutoEvalApi,

  health: async (): Promise<ApiResponse<string>> => {
    return apiClient.scm.get('/health');
  },
};

export default scmApi;
