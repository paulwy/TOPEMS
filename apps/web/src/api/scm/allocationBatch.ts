import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 配额分单批次（/api/scm/allocation-batches，T83）
 *
 * T82 按配额拆出的订单共享一个 allocationGroup，但拆完就散了：
 * 订单被终止、明细被改、甚至整张被删，批次上的计划量不会自己变。
 * 这里把"计划 vs 实下"摆到台面上，并支持一次核对把结论写回批次状态。
 */

export type BatchStatus = 'draft' | 'verified' | 'mismatch';
export type LineState = 'ok' | 'short' | 'over' | 'missing';

export interface AllocationBatchRow {
  id: string;
  materialCode: string;
  materialName: string;
  requestedQuantity: number;
  totalQuota?: number | null;
  status: BatchStatus | string;
  note?: string | null;
  createdAt: string;
  verifiedAt?: string | null;
  lineCount: number;
  plannedQuantity: number;
  actualQuantity: number;
  mismatchCount: number;
}

export interface AllocationBatchLine {
  id: string;
  supplierId?: string | null;
  supplierName: string;
  quotaPercentage?: number | null;
  plannedQuantity: number;
  orderId?: string | null;
  orderNumber?: string | null;
  orderStatus?: string | null;
  actualQuantity?: number | null;
  delta?: number | null;
  state: LineState | string;
}

export interface AllocationBatchDetail {
  batch: AllocationBatchRow;
  lines: AllocationBatchLine[];
}

export const allocationBatchApi = {
  list: async (limit = 30): Promise<ApiResponse<AllocationBatchRow[]>> => {
    return apiClient.scm.get('/allocation-batches', { params: { limit } });
  },

  detail: async (id: string): Promise<ApiResponse<AllocationBatchDetail>> => {
    return apiClient.scm.get(`/allocation-batches/${id}`);
  },

  verify: async (id: string): Promise<ApiResponse<AllocationBatchDetail>> => {
    return apiClient.scm.post(`/allocation-batches/${id}/verify`);
  },
};
