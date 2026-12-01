import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * MRP 建议「重复下单」体检与核销（/api/scm/mrp-suggestions/coverage，T85）
 *
 * MRP 逐轮跑，同一物料会堆出多条建议；采购员挨条下单就买重了。
 * 这里把「在办采购订单已覆盖多少」算出来，按建议生成时间顺序消耗供应，
 * 逐条给出 全部覆盖 / 部分覆盖 / 需采购 的结论，全被覆盖的可一键核销。
 */

export type CoverageState = 'covered' | 'partial' | 'open';

export interface CoverageRow {
  id: string;
  suggestionNumber: string;
  materialCode: string;
  materialName: string;
  status: string;
  createdAt: string;
  suggestedQuantity: number;
  /** 该物料在办采购订单的合计数量（同物料多条建议共享） */
  supplyQuantity: number;
  coveredQuantity: number;
  remainingGap: number;
  state: CoverageState | string;
  orderRefs: string[];
}

export interface CoverageSummary {
  openSuggestions: number;
  coveredSuggestions: number;
  partialSuggestions: number;
  openOnlySuggestions: number;
  suggestedTotal: number;
  coveredTotal: number;
  gapTotal: number;
}

export interface CoverageOverview {
  summary: CoverageSummary;
  items: CoverageRow[];
}

export interface WriteOffResult {
  suggestionId: string;
  suggestionNumber: string;
  previousStatus: string;
  status: string;
  coveredQuantity: number;
  suggestedQuantity: number;
  orderRefs: string[];
}

export const mrpCoverageApi = {
  overview: async (): Promise<ApiResponse<CoverageOverview>> => {
    return apiClient.scm.get('/mrp-suggestions/coverage');
  },

  refresh: async (): Promise<ApiResponse<CoverageOverview>> => {
    return apiClient.scm.post('/mrp-suggestions/coverage/refresh');
  },

  writeOff: async (id: string): Promise<ApiResponse<WriteOffResult>> => {
    return apiClient.scm.post(`/mrp-suggestions/${id}/write-off`);
  },
};
