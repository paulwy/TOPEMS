import { apiClient } from '../client';
import type { ApiResponse, PaginatedResult } from '../../types/finance';

/** B1-S3 预收台账状态：open 有余额可继续冲抵 / settled 余额为 0 已结清 */
export type PrepaymentStatus = 'open' | 'settled';

/** 预收冲抵追溯明细（erp_prepayment_applications，随详情回传） */
export interface PrepaymentApplication {
  id: string;
  receivable_id?: string | null;
  invoice_no?: string | null;
  customer_name?: string | null;
  amount: number;
  currency?: string | null;
  applied_at?: string | null;
}

/** 客户预收台账项（对齐后端 GET /prepayments 与 GET /prepayments/{id} 出参） */
export interface Prepayment {
  id: string;
  customer_id?: string | null;
  customer_name?: string | null;
  currency?: string | null;
  amount: number;
  balance: number;
  status: PrepaymentStatus;
  source_collection_id?: string | null;
  remark?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
  /** 冲抵追溯明细，仅详情接口回传 */
  applications?: PrepaymentApplication[];
}

/** 显式登记预收入参（POST /prepayments）；amount 必须大于 0，currency 缺省后端按 CNY */
export interface CreatePrepaymentPayload {
  customer_id?: string;
  customer_name: string;
  currency?: string;
  amount: number | string;
  remark?: string;
}

/** 预收冲抵应收入参（POST /prepayments/{id}/apply） */
export interface ApplyPrepaymentPayload {
  receivable_id: string;
  amount: number | string;
}

export interface PrepaymentQueryParams {
  page?: number;
  page_size?: number;
  status?: PrepaymentStatus;
  customer_id?: string;
}

/** 预收冲抵响应：回写预收余额/状态 + 累计后的应收快照 */
export interface ApplyPrepaymentResult {
  prepayment_id: string;
  balance: number;
  status: PrepaymentStatus;
  receivable?: unknown;
  message?: string;
}

/** F-L2 对账差异标记：matched 一致 / draft_unposted 草稿未过账 / legacy_gap 历史存量或缺凭证 */
export type PrepaymentReconcileStatus = 'matched' | 'draft_unposted' | 'legacy_gap';

/** F-L2 对账客户维度下钻明细 */
export interface PrepaymentReconcileCustomer {
  customer_id?: string | null;
  customer_name?: string | null;
  currency?: string | null;
  principal: number;
  balance: number;
  count: number;
}

/** F-L2 预收 ↔ 2203 预收账款只读对账结果（只核对不过账） */
export interface PrepaymentReconcileResult {
  account_code: string;
  account_name: string;
  ledger: {
    open_principal: number;
    open_balance: number;
    open_count: number;
  };
  voucher: {
    posted_credit_balance: number;
    draft_in_transit_net: number;
    reference_credit_balance: number;
  };
  diff: {
    balance_diff: number;
    principal_diff: number;
    status: PrepaymentReconcileStatus;
    source: string;
  };
  customers: PrepaymentReconcileCustomer[];
}

export const prepaymentApi = {
  list: (params?: PrepaymentQueryParams): Promise<ApiResponse<PaginatedResult<Prepayment>>> => {
    return apiClient.finance.get('/prepayments', { params });
  },

  get: (id: string): Promise<ApiResponse<Prepayment>> => {
    return apiClient.finance.get(`/prepayments/${id}`);
  },

  create: (data: CreatePrepaymentPayload): Promise<ApiResponse<Prepayment>> => {
    return apiClient.finance.post('/prepayments', data);
  },

  apply: (
    id: string,
    data: ApplyPrepaymentPayload
  ): Promise<ApiResponse<ApplyPrepaymentResult>> => {
    return apiClient.finance.post(`/prepayments/${id}/apply`, data);
  },

  reconcile: (): Promise<ApiResponse<PrepaymentReconcileResult>> => {
    return apiClient.finance.get('/prepayments/reconciliation');
  },
};
