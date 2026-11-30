import apiClient from '../client';
import type { ApiResponse } from '../client';

export type AlertLevel = 'critical' | 'warning' | 'ok' | 'unknown';

export interface SupplierAlertSummary {
  days: number;
  threshold: number;
  suppliers: number;
  critical: number;
  warning: number;
  ok: number;
  avgGap: number | null;
  pendingSync: number;
}

export interface SupplierAlertRow {
  supplierId: string | null;
  supplierName: string;
  batches: number;
  failedBatches: number;
  inspectedQuantity: number;
  failedQuantity: number;
  returnedQuantity: number;
  concessionQuantity: number;
  defectRate: number | null;
  returnRate: number | null;
  suggestedQualityScore: number | null;
  recordedQualityScore: number | null;
  recordedOverallScore: number | null;
  evaluationNo: string | null;
  evaluationId: string | null;
  tier: string;
  gap: number | null;
  level: AlertLevel | string;
  action: string;
  needsSync: boolean;
  syncBlocker: string | null;
  matchedByName: boolean;
}

export interface SupplierAlertOverview {
  summary: SupplierAlertSummary;
  rows: SupplierAlertRow[];
}

export interface SyncQualityScoreResult {
  supplierId: string;
  supplierName: string;
  evaluationNo: string;
  changed: boolean;
  beforeQuality: number | null;
  afterQuality: number;
  beforeOverall: number | null;
  afterOverall: number;
  tier: string;
}

export const supplierQualityAlertApi = {
  /** 供应商质量预警：建议质量分与最新评估单对比 */
  overview: async (params?: {
    days?: number;
    threshold?: number;
  }): Promise<ApiResponse<SupplierAlertOverview>> => {
    return apiClient.scm.get('/supplier-quality-alerts', { params });
  },

  /** 把建议质量分回写进该供应商最新评估单（幂等） */
  syncQualityScore: async (supplierId: string): Promise<ApiResponse<SyncQualityScoreResult>> => {
    return apiClient.scm.post(`/supplier-quality-alerts/${supplierId}/sync-quality-score`, {});
  },
};

export default supplierQualityAlertApi;
