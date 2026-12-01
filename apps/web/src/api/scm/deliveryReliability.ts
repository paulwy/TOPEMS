import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商交期可靠性（/api/scm/purchase-orders/delivery-reliability，T135）
 *
 * 交期台账停在「这一单」，但采购真正想知道的是「这家还靠不靠谱」：催了几次、
 * 改了几次期、改完又超了几次。这里按供应商把历史算成逾期率与爽约次数。
 */
export type ReliabilityLevel = 'reliable' | 'watch' | 'risky' | 'broken';

export interface ReliabilityRow {
  supplierId?: string | null;
  supplierName: string;
  trackedOrders: number;
  overdueOrders: number;
  overdueRate: number;
  maxOverdueDays: number;
  avgOverdueDays: number;
  urgeCount: number;
  promiseCount: number;
  brokenPromises: number;
  level: ReliabilityLevel;
  hint: string;
  worstPoNo?: string | null;
  worstOverdueDays: number;
}

export interface ReliabilityBoard {
  suppliers: number;
  trackedOrders: number;
  overdueOrders: number;
  brokenSuppliers: number;
  riskySuppliers: number;
  rows: ReliabilityRow[];
  hint: string;
}

export const deliveryReliabilityApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<ReliabilityBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<ReliabilityBoard>(`/purchase-orders/delivery-reliability${suffix}`);
  },
};
