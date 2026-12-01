import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 配额分单（/api/scm/quota-allocation，T82）
 *
 * 供应商物料上的 `quotaPercentage`（22.3% / 39.64% / 38.06%）以前只是存着，
 * 采购员下订单仍是手工拆数量。这里按配额把需求数量拆到各家，并一次性生成
 * 每供应商一张草稿采购订单——拆分明细与订单共享 `allocationGroup`，可回查。
 */

export interface QuotaCandidate {
  materialCode: string;
  materialName: string;
  supplierCount: number;
  totalQuota: number;
}

export interface AllocationLine {
  supplierId: string;
  supplierName: string;
  quotaPercentage: number;
  quantity: number;
  quantityWithMinOrder: number;
  raisedToMinOrder: boolean;
  unitPrice?: number | null;
  minOrderQty?: number | null;
  leadTimeDays?: number | null;
  amount?: number | null;
}

export interface AllocationPreview {
  materialCode: string;
  materialName: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  totalQuota: number;
  lines: AllocationLine[];
  adjustedTotal: number;
  note?: string | null;
}

export interface CreatedOrder {
  id: string;
  orderNumber: string;
  supplierId: string;
  supplierName: string;
  quotaPercentage: number;
  quantity: number;
  amount?: number | null;
}

export interface AllocationResult {
  allocationGroup: string;
  materialCode: string;
  materialName: string;
  requestedQuantity: number;
  allocatedQuantity: number;
  orders: CreatedOrder[];
  note?: string | null;
}

export interface CommitPayload {
  materialCode: string;
  quantity: number;
  respectMinOrder?: boolean;
  expectedDate?: string;
  remarks?: string;
}

export const quotaAllocationApi = {
  candidates: async (): Promise<ApiResponse<QuotaCandidate[]>> => {
    return apiClient.scm.get('/quota-allocation/candidates');
  },

  preview: async (
    materialCode: string,
    quantity: number
  ): Promise<ApiResponse<AllocationPreview>> => {
    return apiClient.scm.get('/quota-allocation/preview', {
      params: { materialCode, quantity },
    });
  },

  commit: async (payload: CommitPayload): Promise<ApiResponse<AllocationResult>> => {
    return apiClient.scm.post('/quota-allocation/commit', payload);
  },
};
