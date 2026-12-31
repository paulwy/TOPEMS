import { apiClient } from '../client';
import type { ApiResponse } from '../client';
import type { Money } from '../../utils/money';

// ==================== 类型定义（对齐 svc/finance/src/modules/settlement_v55.rs）====================

export interface ReconciliationRule {
  id: string;
  name: string;
  match_type: string;
  tolerance: number;
  enabled: boolean;
}

export interface ReconciliationResult {
  id: string;
  bank_transaction_id: string;
  system_record_id: string;
  match_status: string;
  confidence: number;
  difference_amount: Money;
  notes?: string | null;
}

export interface CreateRuleRequest {
  name: string;
  match_type?: string;
  tolerance?: number;
  enabled?: boolean;
}

export interface BankTransaction {
  id: string;
  date: string;
  description: string;
  amount: number;
  currency: string;
  reference: string;
  counterparty: string;
}

export interface SystemRecord {
  id: string;
  date: string;
  record_type: string;
  amount: number;
  currency: string;
  reference: string;
  counterparty: string;
}

export interface ReconcileBatchRequest {
  bank_transactions: BankTransaction[];
  system_records: SystemRecord[];
}

export interface ReconcileSingleRequest {
  bank_transaction: BankTransaction;
  system_record: SystemRecord;
}

export interface Invoice {
  id: string;
  number: string;
  vendor: string;
  invoice_date: string;
  total_amount: Money;
  tax_amount: Money;
  status: string;
}

export interface InvoiceItem {
  id: string;
  invoice_id: string;
  description: string;
  quantity: number;
  unit_price: Money;
  amount: Money;
  tax_rate: Money;
}

export type InvoiceWithItems = Invoice & { items: InvoiceItem[] };

export interface InvoiceItemInput {
  description: string;
  quantity?: number;
  unit_price?: number;
  amount?: number;
  tax_rate?: number;
}

export interface RecognizeInvoiceRequest {
  raw_text?: string;
  number?: string;
  vendor?: string;
  invoice_date?: string;
  total_amount?: number;
  tax_amount?: number;
  items?: InvoiceItemInput[];
}

export interface RecognizedInvoice {
  invoice: Invoice;
  items: InvoiceItem[];
}

export interface PaymentRequest {
  id: string;
  amount: Money;
  currency: string;
  from_account: string;
  to_account: string;
  method: string;
  reference: string;
  scheduled_at?: string | null;
}

export interface PaymentResult {
  id: string;
  request_id: string;
  status: string;
  transaction_ref?: string | null;
  fee: Money;
  processed_at?: string | null;
}

export interface PaymentInitiationResult {
  request: PaymentRequest;
  result: PaymentResult;
}

export interface InitiatePaymentRequest {
  amount: number;
  currency?: string;
  from_account: string;
  to_account: string;
  method?: string;
  reference: string;
}

export interface SchedulePaymentRequest extends InitiatePaymentRequest {
  scheduled_at: string;
}

export interface PaymentMethodInfo {
  method: string;
  fee_rate: number;
}

const BASE = '/finance-v55';

export const settlementV55Api = {
  // --- 对账 ---
  createReconRule: (data: CreateRuleRequest): Promise<ApiResponse<ReconciliationRule>> =>
    apiClient.finance.post(`${BASE}/reconcile/rules`, data),

  listReconRules: (params?: { enabled?: boolean }): Promise<ApiResponse<ReconciliationRule[]>> =>
    apiClient.finance.get(`${BASE}/reconcile/rules`, { params }),

  reconcileBatch: (data: ReconcileBatchRequest): Promise<ApiResponse<ReconciliationResult[]>> =>
    apiClient.finance.post(`${BASE}/reconcile/batch`, data),

  reconcileSingle: (data: ReconcileSingleRequest): Promise<ApiResponse<ReconciliationResult[]>> =>
    apiClient.finance.post(`${BASE}/reconcile/single`, data),

  getReconResults: (params?: { status?: string }): Promise<ApiResponse<ReconciliationResult[]>> =>
    apiClient.finance.get(`${BASE}/reconcile/results`, { params }),

  approveMatch: (id: string): Promise<ApiResponse<ReconciliationResult>> =>
    apiClient.finance.put(`${BASE}/reconcile/match/${id}/approve`, {}),

  disputeMatch: (id: string): Promise<ApiResponse<ReconciliationResult>> =>
    apiClient.finance.put(`${BASE}/reconcile/match/${id}/dispute`, {}),

  // --- 发票 ---
  recognizeInvoice: (data: RecognizeInvoiceRequest): Promise<ApiResponse<RecognizedInvoice>> =>
    apiClient.finance.post(`${BASE}/invoice/recognize`, data),

  getInvoice: (id: string): Promise<ApiResponse<InvoiceWithItems>> =>
    apiClient.finance.get(`${BASE}/invoice/${id}`),

  listInvoices: (params?: { status?: string }): Promise<ApiResponse<Invoice[]>> =>
    apiClient.finance.get(`${BASE}/invoices`, { params }),

  validateInvoice: (id: string): Promise<ApiResponse<Invoice>> =>
    apiClient.finance.post(`${BASE}/invoice/${id}/validate`, {}),

  postInvoice: (id: string): Promise<ApiResponse<Invoice>> =>
    apiClient.finance.post(`${BASE}/invoice/${id}/post`, {}),

  matchInvoice: (data: {
    invoice_id: string;
    purchase_order_id: string;
  }): Promise<ApiResponse<Invoice>> =>
    apiClient.finance.post(`${BASE}/invoice/match`, data),

  // --- 付款 ---
  initiatePayment: (data: InitiatePaymentRequest): Promise<ApiResponse<PaymentInitiationResult>> =>
    apiClient.finance.post(`${BASE}/payment/initiate`, data),

  getPaymentStatus: (id: string): Promise<ApiResponse<PaymentResult>> =>
    apiClient.finance.get(`${BASE}/payment/${id}/status`),

  reversePayment: (id: string): Promise<ApiResponse<PaymentResult>> =>
    apiClient.finance.post(`${BASE}/payment/${id}/reverse`, {}),

  listPayments: (params?: { status?: string }): Promise<ApiResponse<PaymentRequest[]>> =>
    apiClient.finance.get(`${BASE}/payments`, { params }),

  schedulePayment: (data: SchedulePaymentRequest): Promise<ApiResponse<PaymentRequest>> =>
    apiClient.finance.post(`${BASE}/payment/schedule`, data),

  getSupportedMethods: (): Promise<ApiResponse<PaymentMethodInfo[]>> =>
    apiClient.finance.get(`${BASE}/payment/methods`),
};
