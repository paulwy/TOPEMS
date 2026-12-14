import apiClient from '../client';
import type { ApiResponse } from '../client';
import { accountApi } from './account';
import { voucherApi } from './voucher';
import { receivablePayableApi } from './receivablePayable';
import { reportApi } from './report';
import { periodApi } from './period';
import { counterpartyFinanceApi } from './counterparty';
import { paymentApi } from './payment';
import { expenseApprovalApi } from './expenseApproval';
import { expenseLimitApi } from './expenseLimit';
import { cashFlowApi } from './cashFlow';
import { voucherTemplateApi } from './voucherTemplate';
import { auxAccountApi } from './auxAccount';
import { expenseApi } from './expense';
import { budgetApi } from './budget';
import { reconciliationApi } from './reconciliation';
import { riskV54Api } from './riskV54';
import { treasuryV58Api } from './treasuryV58';
import { settlementV55Api } from './settlementV55';
import { riskV59Api } from './riskV59';
import { taxApi } from './tax';
import { currencyApi } from './currency';
import { openingBalanceApi } from './openingBalance';
import { prepaymentApi } from './prepayment';
import { refundApi } from './refund';
import { reportSubscriptionApi } from './reportSubscription';

export { accountApi } from './account';
// 客户财务（原 api/crmFinance，2026-11-30 并入；实际打 finance 服务）
export { crmFinanceApi } from './crmFinance';
export type { SalesInvoice, CollectionRecord } from './crmFinance';
export { voucherApi } from './voucher';
export { reportApi } from './report';
export { financeReportApi, toBackendPeriod } from './report';
export { counterpartyFinanceApi } from './counterparty';
export { paymentApi } from './payment';
export { expenseApprovalApi } from './expenseApproval';
export { expenseLimitApi } from './expenseLimit';
export type { ExpenseLimit, ExpenseLimitUpsert } from './expenseLimit';
export { cashFlowApi } from './cashFlow';
export { expenseApi } from './expense';
export { budgetApi } from './budget';
export { taxApi } from './tax';
export { treasuryV58Api } from './treasuryV58';
export { settlementV55Api } from './settlementV55';
export { riskV59Api } from './riskV59';
export { accountingSubjectApi } from './accountingSubject';
export { openingBalanceApi } from './openingBalance';
export { bankAccountApi } from './bankAccount';
export type { OpeningBalance } from './openingBalance';
export { prepaymentApi } from './prepayment';
export type {
  Prepayment,
  PrepaymentStatus,
  CreatePrepaymentPayload,
  ApplyPrepaymentPayload,
  PrepaymentReconcileResult,
  PrepaymentReconcileStatus,
  PrepaymentReconcileCustomer,
} from './prepayment';
export { refundApi } from './refund';
export { reportSubscriptionApi } from './reportSubscription';
export type {
  ReportSubscription,
  ReportSubscriptionPage,
  ReportSubscriptionQuery,
  ReportSubscriptionInput,
  ReportSubscriptionType,
  ReportSubscriptionFrequency,
  ReportSubscriptionFormat,
} from './reportSubscription';
export type {
  RefundRecord,
  RefundStatus,
  RefundSourceType,
  CreateRefundPayload,
  RejectRefundPayload,
  RefundActionResult,
} from './refund';
export { currencyApi } from './currency';
export { auxAccountApi } from './auxAccount';

// ============================================================================
// ERP → Finance 类型迁移（B1 阶段）
// 语义上属于财务模块的 Budget / AccountingSubject / FinancialVoucher 等类型
// 已从 @/api/erp/types.ts 迁移至此，Finance 页面请使用此来源。ERP 侧同名
// 类型已标记 @deprecated，后续将移除。
// Budget 取 @/api/finance/budget 的 API 完整模型（可空字段 + 页面详情字段），
// types.ts 的 Budget 为展示模型（id/status 必填），页面数据流以 API 模型为准。
// ============================================================================
export type { Budget, BudgetItem } from './budget';
export type {
  AccountingSubject,
  FinancialVoucher,
  VoucherItemRequest,
  AuxAccount,
  CashFlowItem,
} from './types';

export type {
  VoucherEntry,
  VoucherStatus,
  VoucherType,
  CreateVoucherRequest,
} from '@topems/shared-types';

export interface FinanceDashboardStats {
  total_vouchers: number;
  draft_vouchers: number;
  submitted_vouchers: number;
  approved_vouchers: number;
  posted_vouchers: number;
  total_payments: number;
  pending_payments: number;
  total_receivables: number;
  overdue_receivables: number;
  total_payables: number;
  overdue_payables: number;
  pending_approvals: number;
}

export const financeApi = {
  account: accountApi,
  voucher: voucherApi,
  receivablePayable: receivablePayableApi,
  report: reportApi,
  period: periodApi,
  counterparty: counterpartyFinanceApi,
  payment: paymentApi,
  expenseApproval: expenseApprovalApi,
  expenseLimit: expenseLimitApi,
  cashFlow: cashFlowApi,
  voucherTemplate: voucherTemplateApi,
  auxAccount: auxAccountApi,
  expense: expenseApi,
  budget: budgetApi,
  reconciliation: reconciliationApi,
  riskV54: riskV54Api,
  treasuryV58: treasuryV58Api,
  settlementV55: settlementV55Api,
  riskV59: riskV59Api,
  tax: taxApi,
  currency: currencyApi,
  openingBalance: openingBalanceApi,
  prepayment: prepaymentApi,
  refund: refundApi,
  reportSubscription: reportSubscriptionApi,

  async getDashboard(): Promise<ApiResponse<FinanceDashboardStats>> {
    return apiClient.finance.get<FinanceDashboardStats>('/dashboard');
  },
};

export { receivableApi, payableApi } from './receivablePayable';
export type { Receivable, Payable } from '../erp/types';
export default financeApi;
