import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单综合体检（/api/scm/purchase-orders/health-check，T166）
 *
 * 把同一张在途订单上的硬信号合成一行：未挂合同 / 合同失效 / 超额度 /
 * 高于合同价 / 无请购来源 / 供应商未登记，给出风险分与处置提示。
 */

export interface HealthRow {
  orderId: string;
  poNo: string;
  status: string;
  supplierName?: string | null;
  totalAmount: number;
  orderDate?: string | null;
  contractNo?: string | null;
  score: number;
  risk: 'high' | 'medium' | 'ok';
  flags: string[];
  flagLabels: string[];
  hint: string;
}

export interface HealthBoard {
  rows: HealthRow[];
  totalOrders: number;
  high: number;
  medium: number;
  ok: number;
  noContract: number;
  contractInvalid: number;
  overQuota: number;
  priceAboveContract: number;
  noRequisition: number;
  supplierMissing: number;
  hint: string;
}

export const poHealthCheckApi = {
  board: async (riskOnly = false): Promise<ApiResponse<HealthBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-check', {
      params: riskOnly ? { risk: true } : {},
    });
  },
};
