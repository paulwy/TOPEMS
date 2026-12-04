import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购合同执行偏差（/api/scm/purchase-contracts/execution-deviation-board，T155）
 *
 * 续签看板管「快到期」，额度看板管「还能下多少」，但没人管「时间过去了、
 * 金额没执行、订单批了不入库」。这里把时间进度与金额执行进度对齐，按偏差
 * 分 high / medium / ok 三档。
 */

export interface DeviationRow {
  contractId: string;
  contractNo: string;
  title: string;
  supplierName?: string | null;
  status: string;
  expiryDate?: string | null;
  daysLeft?: number | null;
  totalAmount: number;
  orderedAmount: number;
  executionRate: number;
  timeProgress?: number | null;
  deviation?: number | null;
  orderCount: number;
  unreceivedOrders: number;
  stalledOrders: number;
  risk: 'high' | 'medium' | 'ok';
  reasons: string[];
  hint: string;
}

export interface DeviationBoard {
  rows: DeviationRow[];
  total: number;
  high: number;
  medium: number;
  ok: number;
  stalledOrders: number;
  hint: string;
}

export const contractExecutionDeviationApi = {
  board: async (riskOnly = false): Promise<ApiResponse<DeviationBoard>> => {
    return apiClient.scm.get('/purchase-contracts/execution-deviation-board', {
      params: riskOnly ? { risk: true } : undefined,
    });
  },
};
