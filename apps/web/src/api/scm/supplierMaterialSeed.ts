import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * 新供应商挂料（T128）。
 * GET  /api/scm/suppliers/{idOrNo}/material-seed
 * POST /api/scm/suppliers/{idOrNo}/material-seed
 *
 * 准入建档只解决了「这家公司存在」，没解决「这家公司供什么」：
 * supplier_products 一行都没有，物料×供应商对照里看不到它，照样下不了单。
 * 这里按在采的物料给候选，挂上之后对照里就能选这家了。
 */
export interface SeedSupplier {
  id: string;
  code: string;
  name: string;
  status: string;
}

export interface SeedCandidate {
  materialCode: string;
  materialName: string;
  unit?: string | null;
  lastPrice?: number | null;
  orderCount: number;
  linked: boolean;
  linkedPrice?: number | null;
}

export interface SeedBoard {
  supplier: SeedSupplier;
  linkedCount: number;
  pendingCount: number;
  suggestedQuota: number;
  candidates: SeedCandidate[];
  hint: string;
}

export interface SeedItem {
  materialCode: string;
  materialName?: string | null;
  unit?: string | null;
  unitPrice?: number | null;
  leadTimeDays?: number | null;
  quotaPercentage?: number | null;
}

export interface SeedApplyReceipt {
  inserted: number;
  updated: number;
  skipped: number;
  linkedCount: number;
  hint: string;
}

export const supplierMaterialSeedApi = {
  board(idOrNo: string): Promise<ApiResponse<SeedBoard>> {
    return apiClient.scm.get<SeedBoard>(
      `/suppliers/${encodeURIComponent(idOrNo)}/material-seed`
    );
  },
  apply(
    idOrNo: string,
    items: SeedItem[],
    defaultLeadTimeDays?: number
  ): Promise<ApiResponse<SeedApplyReceipt>> {
    return apiClient.scm.post<SeedApplyReceipt>(
      `/suppliers/${encodeURIComponent(idOrNo)}/material-seed`,
      { items, defaultLeadTimeDays }
    );
  },
};
