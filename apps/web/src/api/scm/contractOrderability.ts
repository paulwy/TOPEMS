import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购合同的下单可用性（/api/scm/purchase-contracts/orderability-board，T153）
 *
 * 下单此前只校验合同存在：过期、草稿、额度下满的合同都能继续挂单，
 * 执行率可以超过 100%。后端写路径已改成硬校验，这里给出可下单 / 不可下单
 * 的合同清单与原因，下单前先查，避免提交后才被拦。
 */

export interface ContractOrderabilityRow {
  contractId: string;
  contractNo: string;
  title: string;
  supplierName?: string | null;
  status: string;
  expiryDate?: string | null;
  daysLeft?: number | null;
  totalAmount: number;
  orderedAmount: number;
  remainingAmount: number;
  executionRate: number;
  canOrder: boolean;
  reason?: string | null;
}

export interface ContractOrderabilityBoard {
  rows: ContractOrderabilityRow[];
  total: number;
  blocked: number;
  availableAmount: number;
  expired: number;
  hint: string;
}

export const contractOrderabilityApi = {
  board: async (blockedOnly = false): Promise<ApiResponse<ContractOrderabilityBoard>> => {
    return apiClient.scm.get('/purchase-contracts/orderability-board', {
      params: blockedOnly ? { blocked: true } : undefined,
    });
  },
};
