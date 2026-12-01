import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商交付绩效（OTD）台账（/api/scm/suppliers/delivery-performance，T87）
 *
 * 评估单里的「交付分」一直是人手填的，跟实际交期无关。这里用真实交货记录
 * （承诺日 vs 到货日）算一个分出来，并直接写回评估单。
 */

export interface SupplierDeliveryRow {
  supplierId: string;
  supplierName?: string | null;
  orders: number;
  deliveredOrders: number;
  onTimeOrders: number;
  lateOrders: number;
  overdueOrders: number;
  avgDelayDays: number;
  maxDelayDays: number;
  otdRate: number;
  deliveryScore?: number | null;
  evaluationScore?: number | null;
  evaluationNo?: string | null;
  scoreGap?: number | null;
  worstDelayDays: number;
}

export interface DeliverySummary {
  suppliers: number;
  orders: number;
  deliveredOrders: number;
  onTimeOrders: number;
  lateOrders: number;
  overdueOrders: number;
  avgOtdRate: number;
  avgDelayDays: number;
  worstSupplier?: string | null;
  worstScore?: number | null;
  droppedSuppliers: number;
}

export interface DeliveryPerformance {
  windowDays: number;
  summary: DeliverySummary;
  items: SupplierDeliveryRow[];
}

export interface DeliveryWritebackResult {
  supplierId: string;
  supplierName?: string | null;
  deliveryScore?: number | null;
  previousScore?: number | null;
  evaluationNo: string;
  evaluationId: string;
  created: boolean;
  overallScore?: number | null;
}

export interface DeliveryWritebackBatchResult {
  written: number;
  created: number;
  skipped: number;
  results: DeliveryWritebackResult[];
}

export const supplierDeliveryApi = {
  performance: async (params?: {
    days?: number;
    limit?: number;
  }): Promise<ApiResponse<DeliveryPerformance>> => {
    return apiClient.scm.get('/suppliers/delivery-performance', { params });
  },

  writeback: async (
    supplierId: string,
    params?: { days?: number }
  ): Promise<ApiResponse<DeliveryWritebackResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/delivery-performance/writeback`, null, {
      params,
    });
  },

  writebackBatch: async (body?: {
    supplierIds?: string[];
    days?: number;
  }): Promise<ApiResponse<DeliveryWritebackBatchResult>> => {
    return apiClient.scm.post('/suppliers/delivery-performance/writeback-batch', body ?? {});
  },
};
