import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单请购来源体检（/api/scm/purchase-orders/requisition-source-audit，T161）
 */

export type SourceGap = 'no_requisition' | 'no_requisition_no_contract';

export interface SourceRow {
  orderId: string;
  orderNo: string;
  status: string;
  supplierId?: string | null;
  supplierName?: string | null;
  totalAmount: number;
  createdAt?: string | null;
  contractNo?: string | null;
  gap: SourceGap;
  risk: 'high' | 'medium';
  hint: string;
}

export interface SourceAudit {
  rows: SourceRow[];
  totalOrders: number;
  withRequisition: number;
  withoutRequisition: number;
  severe: number;
  sourceRate: number;
  gapAmount: number;
  severeAmount: number;
  windowDays: number;
  hint: string;
}

export const requisitionSourceApi = {
  audit: async (days = 180, severe = false): Promise<ApiResponse<SourceAudit>> => {
    return apiClient.scm.get('/purchase-orders/requisition-source-audit', {
      params: { days, ...(severe ? { severe: true } : {}) },
    });
  },
};
