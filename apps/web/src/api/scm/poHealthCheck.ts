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
  /** 导出体检清单 CSV（T170）。与看板同一个聚合，勾了「只看有风险」就只导命中行。 */
  exportCsv: async (riskOnly = false): Promise<Blob> => {
    // scm 客户端 returnData=true，拦截器已把 axios response 拆成 body，这里拿到的就是 Blob。
    const blob = await apiClient.scm.get<Blob>('/purchase-orders/health-check/export', {
      params: riskOnly ? { risk: true } : {},
      responseType: 'blob' as never,
    });
    return blob as unknown as Blob;
  },
};
