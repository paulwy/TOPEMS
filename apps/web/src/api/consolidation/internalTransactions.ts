/**
 * ERP · 合并报表内部交易（svc/erp/src/modules/consolidation/internal_transactions.rs）
 *
 * 路由：
 *   GET  /consolidation/internal-transactions                     列表（分页 + period_from/to + status）
 *   GET  /consolidation/internal-transactions/{id}                详情
 *   POST /consolidation/internal-transactions/{id}/confirm        确认（无 body）
 *   POST /consolidation/internal-transactions/{id}/dispute        争议（body `{reason}`，1–1000 字）
 *
 * 权限：confirm 要 `erp:consolidation-ledger:approve`，dispute 要 `erp:consolidation-ledger:write`。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export type InternalTransactionStatus = 'unmatched' | 'confirmed' | 'disputed' | 'eliminated';

export interface InternalTransaction {
  id: string;
  tenant_id: string;
  transaction_no: string;
  transaction_date: string;
  period: string;
  from_company_id: string;
  from_company_name?: string | null;
  to_company_id: string;
  to_company_name?: string | null;
  transaction_type: string;
  /** 仅资金划转（cash_transfer）有值：operating/investing/financing */
  cash_flow_item?: string | null;
  description?: string | null;
  amount: string | number;
  currency: string;
  elimination_status: InternalTransactionStatus | string;
  eliminated_amount: string | number;
  remaining_amount: string | number;
  confirmed_at?: string | null;
  confirmed_by?: string | null;
  disputed_at?: string | null;
  disputed_by?: string | null;
  disputed_reason?: string | null;
  created_at?: string;
}

export interface ListInternalTransactionsParams {
  page?: number;
  page_size?: number;
  period_from?: string;
  period_to?: string;
  status?: string;
}

interface PaginatedPayload<T> {
  items?: T[];
  total?: number;
  page?: number;
  page_size?: number;
}

export interface CreateInternalTransactionPayload {
  transaction_no?: string;
  /** YYYY-MM-DD；不传后端按当天 */
  transaction_date?: string;
  /** 会计期间，YYYYMM 或 YYYY-MM，落库统一 YYYYMM */
  period: string;
  from_company_id: string;
  to_company_id: string;
  transaction_type: 'current_account' | 'sale_purchase' | 'cash_transfer';
  /** 资金划转必填，其余类型后端拒绝填写 */
  cash_flow_item?: 'operating' | 'investing' | 'financing';
  description?: string;
  amount: number;
  currency?: string;
}

export const internalTransactionApi = {
  /** 台账录入（POST /consolidation/internal-transactions，权限 erp:consolidation-ledger:write） */
  create: async (
    payload: CreateInternalTransactionPayload
  ): Promise<ApiResponse<InternalTransaction>> =>
    apiClient.erp.post<InternalTransaction>('/consolidation/internal-transactions', payload),

  list: async (
    params?: ListInternalTransactionsParams
  ): Promise<ApiResponse<{ items: InternalTransaction[]; total: number }>> => {
    const qs = new URLSearchParams();
    if (params) {
      Object.entries(params).forEach(([key, value]) => {
        if (value !== undefined && value !== null && value !== '') {
          qs.append(key, String(value));
        }
      });
    }
    const suffix = qs.toString();
    const res = await apiClient.erp.get<PaginatedPayload<InternalTransaction>>(
      `/consolidation/internal-transactions${suffix ? `?${suffix}` : ''}`
    );
    return {
      ...res,
      data: {
        items: res.data?.items ?? [],
        total: res.data?.total ?? 0,
      },
    };
  },

  get: async (id: string): Promise<ApiResponse<InternalTransaction>> =>
    apiClient.erp.get<InternalTransaction>(`/consolidation/internal-transactions/${id}`),

  /** 确认：后端无 body，直接 POST */
  confirm: async (id: string): Promise<ApiResponse<InternalTransaction>> =>
    apiClient.erp.post<InternalTransaction>(`/consolidation/internal-transactions/${id}/confirm`),

  /** 争议：reason 必填，后端拒绝空串与 >1000 字 */
  dispute: async (id: string, reason: string): Promise<ApiResponse<InternalTransaction>> =>
    apiClient.erp.post<InternalTransaction>(`/consolidation/internal-transactions/${id}/dispute`, {
      reason,
    }),
};

export default internalTransactionApi;
