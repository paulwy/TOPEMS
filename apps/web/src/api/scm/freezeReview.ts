import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 冻结供应商的历史订单复盘（T92）
 *
 * 把冻结日前后两段窗口的交付、退货、扣款、检验放一起比，
 * 给出判定，并允许落一条正式结论（解冻 / 继续冻结 / 考虑换供）。
 */

export interface ReviewSegment {
  orders: number;
  amount: number;
  delivered: number;
  overdue: number;
  onTimeRate: number;
  avgOverdueDays: number;
  returns: number;
  returnQuantity: number;
  deductionAmount: number;
  inspections: number;
  inspectedQuantity: number;
  failedQuantity: number;
  passRate: number;
}

export interface ReviewRecord {
  id: string;
  decision: string;
  verdict?: string | null;
  note?: string | null;
  owner?: string | null;
  createdAt?: string | null;
}

export interface ReviewBoard {
  supplierId: string;
  supplierName?: string | null;
  level?: string | null;
  reason?: string | null;
  frozenOn?: string | null;
  frozenDays: number;
  windowDays: number;
  before: ReviewSegment;
  after: ReviewSegment;
  inflightOrders: number;
  inflightAmount: number;
  verdict: string;
  onTimeDelta: number;
  reviews: ReviewRecord[];
}

export const freezeReviewApi = {
  board: async (supplierId: string): Promise<ApiResponse<ReviewBoard>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/freeze-review`);
  },

  conclude: async (
    supplierId: string,
    payload: { decision: 'release' | 'continue' | 'replace'; note?: string; owner?: string }
  ): Promise<ApiResponse<{ decision: string; review: ReviewRecord }>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/freeze-review/conclude`, payload);
  },
};
