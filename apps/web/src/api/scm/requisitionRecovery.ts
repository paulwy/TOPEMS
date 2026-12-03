import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购申请僵局恢复（/api/scm/purchase-requisitions/recovery-*，T147）
 *
 * 「已审批但缺供应商/缺明细」的申请转不了单，原来的取消接口又只收 draft/pending，
 * 等于卡死。这里给出两个正式出口：退回草稿补齐后重提，或填原因终止。
 */

export interface RequisitionRecoveryRow {
  requisitionId: string;
  requisitionNo?: string | null;
  title: string;
  supplierId?: string | null;
  supplierName?: string | null;
  totalAmount?: number | null;
  itemCount: number;
  ageDays: number;
  issues: string[];
  hint: string;
}

export interface RequisitionRecoveryBoard {
  rows: RequisitionRecoveryRow[];
  total: number;
  noItems: number;
  noSupplier: number;
  amount: number;
  hint: string;
}

export interface RequisitionRecoveryOutcome {
  requisitionId: string;
  requisitionNo?: string | null;
  action: string;
  status: string;
  reason: string;
}

export const requisitionRecoveryApi = {
  board: async (): Promise<ApiResponse<RequisitionRecoveryBoard>> => {
    return apiClient.scm.get('/purchase-requisitions/recovery-board');
  },

  reopen: async (
    id: string,
    reason: string
  ): Promise<ApiResponse<RequisitionRecoveryOutcome>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/reopen`, { reason });
  },

  terminate: async (
    id: string,
    reason: string
  ): Promise<ApiResponse<RequisitionRecoveryOutcome>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/terminate`, { reason });
  },
};
