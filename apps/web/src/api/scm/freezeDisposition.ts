import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商冻结后的在途订单处置（T91）
 *
 * 冻结只拦住新单，手里还在跑的订单要有人给结论：保留转收 / 转给别家 / 直接停。
 * 处置是真的落到订单上的（转单改 supplier_id，取消改 status=cancelled）。
 */

export interface DispositionItem {
  dispositionId?: string | null;
  orderId: string;
  poNo?: string | null;
  orderStatus?: string | null;
  orderAmount: number;
  orderDate?: string | null;
  expectedDate?: string | null;
  disposition: string;
  targetSupplierId?: string | null;
  targetSupplierName?: string | null;
  remark?: string | null;
  owner?: string | null;
  resolvedAt?: string | null;
  canAbort: boolean;
}

export interface DispositionSummary {
  inflightOrders: number;
  inflightAmount: number;
  pending: number;
  keep: number;
  transfer: number;
  cancel: number;
  needAction: number;
}

export interface DispositionBoard {
  supplierId: string;
  supplierName?: string | null;
  summary: DispositionSummary;
  items: DispositionItem[];
}

export interface ResolveResult {
  dispositionId: string;
  orderId: string;
  poNo?: string | null;
  disposition: string;
  orderStatus?: string | null;
  targetSupplierName?: string | null;
  message: string;
}

export interface PlanResult {
  registered: number;
  already: number;
  inflightOrders: number;
}

export const freezeDispositionApi = {
  board: async (supplierId: string): Promise<ApiResponse<DispositionBoard>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/freeze-dispositions`);
  },

  plan: async (supplierId: string): Promise<ApiResponse<PlanResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/freeze-dispositions/plan`, {});
  },

  resolve: async (
    dispositionId: string,
    payload: {
      disposition: 'keep' | 'transfer' | 'cancel';
      targetSupplierId?: string | null;
      remark?: string;
      owner?: string;
    }
  ): Promise<ApiResponse<ResolveResult>> => {
    return apiClient.scm.post(`/freeze-dispositions/${dispositionId}/resolve`, payload);
  },
};
