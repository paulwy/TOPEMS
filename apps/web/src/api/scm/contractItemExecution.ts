import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 合同明细执行对账（/api/scm/purchase-contracts/item-execution，T163）
 *
 * 生效合同的逐行明细与挂该合同的订单明细按名称匹配，给出执行量与状态。
 * 订单明细没有物料编码，名称匹配为权宜口径，命中方式在行上体现。
 */

export type ExecStatus = 'not_started' | 'partial' | 'done' | 'over';

export interface ItemExecutionRow {
  contractId: string;
  contractNo: string;
  lineNumber: number;
  productName: string;
  productCode?: string | null;
  deliveryDate?: string | null;
  contractQty: number;
  contractAmount: number;
  orderedQty: number;
  orderedAmount: number;
  executionRate: number;
  status: ExecStatus;
  risk: 'high' | 'medium' | 'ok';
  matchedOrders: number;
  hint: string;
}

export interface ItemExecutionBoard {
  rows: ItemExecutionRow[];
  totalItems: number;
  notStarted: number;
  partial: number;
  done: number;
  over: number;
  overdue: number;
  contractAmount: number;
  orderedAmount: number;
  executionRate: number;
  unmatchedOrderItems: number;
  unmatchedOrderAmount: number;
  hint: string;
}

export const contractItemExecutionApi = {
  board: async (unfinished = false): Promise<ApiResponse<ItemExecutionBoard>> => {
    return apiClient.scm.get('/purchase-contracts/item-execution', {
      params: unfinished ? { unfinished: true } : {},
    });
  },
};
