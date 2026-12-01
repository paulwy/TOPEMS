import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface QualityLossSummary {
  days: number;
  batches: number;
  failedBatches: number;
  inspectedQuantity: number;
  failedQuantity: number;
  returnedQuantity: number;
  scrappedQuantity: number;
  concessionQuantity: number;
  defectRate: number | null;
  returnRate: number | null;
  returnOrders: number;
  suppliersInvolved: number;
  deductedAmount: number;
  deductionCount: number;
  replacementPendingQuantity: number;
}

export interface SupplierLossRow {
  supplierId?: string | null;
  supplierName: string;
  batches: number;
  failedBatches: number;
  inspectedQuantity: number;
  passedQuantity: number;
  failedQuantity: number;
  returnedQuantity: number;
  scrappedQuantity: number;
  concessionQuantity: number;
  defectRate: number | null;
  returnRate: number | null;
  suggestedQualityScore: number | null;
  level: 'good' | 'watch' | 'risk' | 'unknown' | string;
  deductionCount: number;
  deductedAmount: number;
  replacementPendingQuantity: number;
  replacementReceivedQuantity: number;
}

export interface MaterialLossRow {
  materialCode: string;
  materialName?: string | null;
  batches: number;
  inspectedQuantity: number;
  failedQuantity: number;
  returnedQuantity: number;
  scrappedQuantity: number;
  concessionQuantity: number;
  defectRate: number | null;
}

export interface QualityLossOverview {
  summary: QualityLossSummary;
  suppliers: SupplierLossRow[];
  materials: MaterialLossRow[];
}

export const qualityLossApi = {
  /** 质量损失台账：按供应商/物料聚合检验、处置与退货数量 */
  overview: async (params?: {
    days?: number;
    supplier_id?: string;
  }): Promise<ApiResponse<QualityLossOverview>> => {
    return apiClient.scm.get('/quality-loss', { params });
  },
};

export default qualityLossApi;
