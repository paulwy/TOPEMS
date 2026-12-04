import { apiClient } from '../client';
import type { ApiResponse, PaginatedResult } from '../../types/finance';

/** 退款状态机（决策 10.2）：pending 申请 → approved 审批通过 → refunded 已退款；旁路 rejected 驳回 */
export type RefundStatus = 'pending' | 'approved' | 'refunded' | 'rejected';

/** 退款多态来源：本期仅 prepayment 开放，receivable / collection 预留后续批次 */
export type RefundSourceType = 'prepayment' | 'receivable' | 'collection';

/** 原路退款单据台账项（对齐后端 GET /refunds 与 GET /refunds/{id} 出参） */
export interface RefundRecord {
  id: string;
  refund_no?: string | null;
  source_type: RefundSourceType;
  source_id: string;
  customer_id?: string | null;
  customer_name?: string | null;
  currency?: string | null;
  amount: number;
  reason?: string | null;
  status: RefundStatus;
  reject_reason?: string | null;
  applicant_id?: string | null;
  approver_id?: string | null;
  approved_at?: string | null;
  refunded_at?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
}

/** 申请退款入参（POST /refunds）；本期仅预收余额退款，amount 必须大于 0 且不超出预收可用余额 */
export interface CreateRefundPayload {
  source_type?: RefundSourceType;
  source_id: string;
  amount: number | string;
  reason?: string;
  currency?: string;
}

/** 驳回入参（POST /refunds/{id}/reject） */
export interface RejectRefundPayload {
  reason?: string;
}

export interface RefundQueryParams {
  page?: number;
  page_size?: number;
  status?: RefundStatus;
  source_type?: RefundSourceType;
  customer_id?: string;
}

/** 退款动作响应：回写状态与（执行时）预收余额快照 */
export interface RefundActionResult {
  id: string;
  status: RefundStatus | 'cancelled';
  amount?: number;
  prepayment_balance?: number;
  message?: string;
}

export const refundApi = {
  list: (params?: RefundQueryParams): Promise<ApiResponse<PaginatedResult<RefundRecord>>> => {
    return apiClient.finance.get('/refunds', { params });
  },

  get: (id: string): Promise<ApiResponse<RefundRecord>> => {
    return apiClient.finance.get(`/refunds/${id}`);
  },

  create: (data: CreateRefundPayload): Promise<ApiResponse<RefundActionResult>> => {
    return apiClient.finance.post('/refunds', data);
  },

  approve: (id: string): Promise<ApiResponse<RefundActionResult>> => {
    return apiClient.finance.post(`/refunds/${id}/approve`);
  },

  reject: (id: string, data: RejectRefundPayload): Promise<ApiResponse<RefundActionResult>> => {
    return apiClient.finance.post(`/refunds/${id}/reject`, data);
  },

  execute: (id: string): Promise<ApiResponse<RefundActionResult>> => {
    return apiClient.finance.post(`/refunds/${id}/execute`);
  },

  cancel: (id: string): Promise<ApiResponse<RefundActionResult>> => {
    return apiClient.finance.post(`/refunds/${id}/cancel`);
  },
};
