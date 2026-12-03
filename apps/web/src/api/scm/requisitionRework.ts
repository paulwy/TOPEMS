import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购申请退回后的返工队列（/api/scm/purchase-requisitions/rework-*，T148）
 *
 * 被 T147 退回草稿的申请会和普通草稿混在一起沉底；这里按退回标记筛出来，
 * 算缺明细/缺供应商/零金额，齐套后可直接重新提交审批，不要了则填原因放弃。
 */

export interface RequisitionReworkRow {
  requisitionId: string;
  requisitionNo?: string | null;
  title: string;
  supplierId?: string | null;
  supplierName?: string | null;
  totalAmount?: number | null;
  itemCount: number;
  idleDays: number;
  blockers: string[];
  canResubmit: boolean;
  hint: string;
}

export interface RequisitionReworkBoard {
  rows: RequisitionReworkRow[];
  total: number;
  ready: number;
  blocked: number;
  amount: number;
  hint: string;
}

export interface RequisitionReworkOutcome {
  requisitionId: string;
  requisitionNo?: string | null;
  action: string;
  status: string;
}

export const requisitionReworkApi = {
  board: async (): Promise<ApiResponse<RequisitionReworkBoard>> => {
    return apiClient.scm.get('/purchase-requisitions/rework-board');
  },

  resubmit: async (
    id: string,
    reason?: string
  ): Promise<ApiResponse<RequisitionReworkOutcome>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/rework/resubmit`, { reason });
  },

  abandon: async (
    id: string,
    reason: string
  ): Promise<ApiResponse<RequisitionReworkOutcome>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/rework/abandon`, { reason });
  },
};
