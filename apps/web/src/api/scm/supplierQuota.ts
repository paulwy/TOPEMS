import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { QuotaPolicy } from './settingsPolicy';

/**
 * 供应商物料配额（/api/scm/supplier-quota，T63）
 *
 * 配额模板里的「最低配额比例」「自动平衡」以前没有落点，这里把它们真正接到
 * `scm.supplier_products.quota_percentage` 上：同一物料的多个供应商各占多少配额，
 * 由配额模板校验，并能一键按单价/优先级平衡。
 */

export interface QuotaSupplierRow {
  id: string;
  supplierId: string;
  supplierName: string;
  supplierCode?: string | null;
  productNo?: string | null;
  unitPrice?: number | null;
  priority: number;
  quotaPercentage?: number | null;
}

export interface MaterialQuota {
  materialCode: string;
  productName: string;
  supplierCount: number;
  suppliers: QuotaSupplierRow[];
  allocatedTotal: number;
  balanced: boolean;
  meetsMin: boolean;
  unallocated: boolean;
}

export interface QuotaSummary {
  materialsTotal: number;
  multiSupplier: number;
  unallocated: number;
  belowMin: number;
  balanced: number;
}

export interface QuotaOverview {
  materials: MaterialQuota[];
  summary: QuotaSummary;
  policy: QuotaPolicy;
}

export interface SaveAllocationsResult {
  materialCode: string;
  saved: number;
  rebalanced: boolean;
  allocatedTotal: number;
}

export const supplierQuotaApi = {
  materials: async (multiSupplierOnly = true): Promise<ApiResponse<QuotaOverview>> => {
    return apiClient.scm.get('/supplier-quota/materials', {
      params: { multiSupplierOnly },
    });
  },

  save: async (
    materialCode: string,
    allocations: { id: string; percentage: number }[]
  ): Promise<ApiResponse<SaveAllocationsResult>> => {
    return apiClient.scm.put(
      `/supplier-quota/materials/${encodeURIComponent(materialCode)}`,
      { allocations }
    );
  },

  autoBalance: async (materialCode: string): Promise<ApiResponse<SaveAllocationsResult>> => {
    return apiClient.scm.post(
      `/supplier-quota/materials/${encodeURIComponent(materialCode)}/auto-balance`
    );
  },
};
