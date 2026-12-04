import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 续签发起后的待重新提审队列（/api/scm/purchase-contracts/renewal-followup-board，T152）
 *
 * T151 的提前续签把合同退回 draft 并清空审批：它不再出现在到期看板里，
 * 在合同列表中也只是普通草稿，发起后很容易一直没人重新提审。
 * 这里按备注里的「提前续签」审计行把这类合同单独列出来，标出等待天数、
 * 当时的原因和新到期日，可逐行 / 批量重新提审（复用既有 submit）。
 */

export interface RenewalFollowupRow {
  contractId: string;
  contractNo: string;
  title: string;
  supplierName?: string | null;
  expiryDate: string;
  daysToExpiry: number;
  totalAmount: number;
  waitDays: number;
  renewedBy: string;
  reason: string;
  stale: boolean;
  hint: string;
}

export interface RenewalFollowupBoard {
  rows: RenewalFollowupRow[];
  total: number;
  stale: number;
  expiringSoon: number;
  amount: number;
  staleDays: number;
  hint: string;
}

export const contractRenewalFollowupApi = {
  board: async (days = 0): Promise<ApiResponse<RenewalFollowupBoard>> => {
    return apiClient.scm.get('/purchase-contracts/renewal-followup-board', {
      params: days > 0 ? { days } : undefined,
    });
  },
};
