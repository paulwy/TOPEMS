import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 返工重提后的审批队列（/api/scm/purchase-requisitions/resubmit-*，T149）
 *
 * T147 退回、T148 补齐重提之后，申请重新回到 pending，却和普通待审申请混在一起，
 * 审批人看不出这是返工过、已改过一轮的单子。这里按重提标记单独拉出来，
 * 标出等待天数、重提轮次和最近说明，可直接通过 / 驳回 / 撤回草稿。
 */

export interface ResubmitApprovalRow {
  requisitionId: string;
  requisitionNo?: string | null;
  title: string;
  supplierId?: string | null;
  supplierName?: string | null;
  totalAmount?: number | null;
  itemCount: number;
  waitDays: number;
  round: number;
  lastNote?: string | null;
  hint: string;
}

export interface ResubmitApprovalBoard {
  rows: ResubmitApprovalRow[];
  total: number;
  overdue: number;
  amount: number;
  staleDays: number;
  hint: string;
}

export interface WithdrawOutcome {
  requisitionId: string;
  requisitionNo?: string | null;
  status: string;
  reason: string;
}

export const requisitionResubmitApprovalApi = {
  board: async (): Promise<ApiResponse<ResubmitApprovalBoard>> => {
    return apiClient.scm.get('/purchase-requisitions/resubmit-approval-board');
  },

  withdraw: async (
    id: string,
    reason: string
  ): Promise<ApiResponse<WithdrawOutcome>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/withdraw`, { reason });
  },
};
