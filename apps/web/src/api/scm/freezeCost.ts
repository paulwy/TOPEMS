import apiClient from '../client';
import type { ApiResponse } from '../client';

/** T115：冻结代价账——冻结期间被拦、转走、在途三笔钱摊在一行上 */
export interface CostSummary {
  suppliers: number;
  blockedEvents: number;
  blockedAmount: number;
  switchedOrders: number;
  switchedAmount: number;
  inflightOrders: number;
  inflightAmount: number;
  totalExposure: number;
  worstSupplier?: string | null;
  worstExposure: number;
  highCount: number;
  watchCount: number;
  lowCount: number;
}

export interface CostRow {
  supplierId: string;
  supplierName: string;
  level: string;
  frozenDays: number;
  blockedEvents: number;
  blockedAmount: number;
  switchedOrders: number;
  switchedAmount: number;
  switchedTo?: string | null;
  inflightOrders: number;
  inflightAmount: number;
  exposure: number;
  costLevel: 'high' | 'watch' | 'low' | string;
  hint: string;
  /** T116：建议动作 release / switch / hold */
  action: 'release' | 'switch' | 'hold' | string;
}

export interface CostBoard {
  summary: CostSummary;
  items: CostRow[];
}

export const freezeCostApi = {
  board: async (): Promise<ApiResponse<CostBoard>> => {
    return apiClient.scm.get('/suppliers/freeze-cost');
  },
};
