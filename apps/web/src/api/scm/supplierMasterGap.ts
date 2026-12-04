import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商主数据缺口体检（/api/scm/suppliers/master-data-gaps，T162）
 *
 * 合同/订单引用的 supplier_id 在 scm.suppliers 不存在或已删除。
 */

export type GapKind = 'unregistered' | 'deleted';

export interface GapRow {
  supplierId: string;
  supplierName?: string | null;
  masterName?: string | null;
  kind: GapKind;
  contractCount: number;
  contractAmount: number;
  orderCount: number;
  orderAmount: number;
  lastSeen?: string | null;
  risk: 'high' | 'medium';
  hint: string;
}

export interface GapBoard {
  rows: GapRow[];
  totalGaps: number;
  unregistered: number;
  deleted: number;
  contractCount: number;
  orderCount: number;
  orderAmount: number;
  unassignedOrders: number;
  hint: string;
}

export const supplierMasterGapApi = {
  board: async (kind?: GapKind): Promise<ApiResponse<GapBoard>> => {
    return apiClient.scm.get('/suppliers/master-data-gaps', {
      params: kind ? { kind } : {},
    });
  },
};
