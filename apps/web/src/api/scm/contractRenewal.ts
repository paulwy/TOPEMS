import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购合同到期续签看板（/api/scm/purchase-contracts/renewal-*，T151）
 *
 * 合同页此前只有「已过期 / 已终止」才能续签：生效中的合同快到期了既不提示、
 * 也不允许提前发起，只能等它过期后被动发现，期间下单容易撞上无合同可挂的断档。
 * 这里按到期日扫出窗口内（含已过期）的生效合同，带剩余天数、合同额、已下单额、
 * 执行率与剩余额度，并可对单份合同提前写新到期日、退回草稿重走审批。
 */

export interface ContractRenewalRow {
  contractId: string;
  contractNo: string;
  title: string;
  supplierId?: string | null;
  supplierName?: string | null;
  expiryDate: string;
  daysLeft: number;
  /** overdue / d30 / d60 / d90 */
  bucket: string;
  totalAmount: number;
  orderedAmount: number;
  remainingAmount: number;
  executionRate: number;
  hint: string;
}

export interface ContractRenewalBoard {
  rows: ContractRenewalRow[];
  total: number;
  overdue: number;
  within30: number;
  amount: number;
  windowDays: number;
  hint: string;
}

export interface RenewEarlyOutcome {
  contractId: string;
  contractNo: string;
  status: string;
  expiryDate: string;
  reason: string;
}

export const contractRenewalApi = {
  board: async (days = 90): Promise<ApiResponse<ContractRenewalBoard>> => {
    return apiClient.scm.get('/purchase-contracts/renewal-board', { params: { days } });
  },

  renewEarly: async (
    id: string,
    expiryDate: string,
    reason: string
  ): Promise<ApiResponse<RenewEarlyOutcome>> => {
    return apiClient.scm.post(`/purchase-contracts/${id}/renew-early`, {
      expiryDate,
      reason,
    });
  },
};
