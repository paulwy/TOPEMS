import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * 供应商数据一致性体检（T125）。
 * GET /api/scm/suppliers/consistency?code=&limit=
 * 只读：把主档、冻结台账、资质、订单摆在一起找矛盾。
 */
export interface ConsistencySummary {
  suppliersTotal: number;
  affectedSuppliers: number;
  issuesByCode: Record<string, number>;
}

export interface ConsistencyItem {
  code: string;
  label: string;
  supplierId: string;
  supplierNo: string;
  supplierName: string;
  detail: string;
}

export interface ConsistencyBoard {
  summary: ConsistencySummary;
  items: ConsistencyItem[];
  hint: string;
}

export const supplierConsistencyApi = {
  get(code?: string): Promise<ApiResponse<ConsistencyBoard>> {
    return apiClient.scm.get<ConsistencyBoard>('/suppliers/consistency', {
      params: code ? { code } : {},
    });
  },
};
