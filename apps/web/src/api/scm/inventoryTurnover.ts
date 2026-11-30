import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  InventoryTurnoverStat,
  InventoryTurnoverQueryParams,
  InventoryTurnoverDaysStat,
  TurnoverDaysQueryParams,
  AbcAnalysisResponse,
  TurnoverTrendResponse,
  TurnoverAnalysisQueryParams,
} from './types';

/**
 * 库存周转分析（只读）。
 *
 * 四个端点的返回包络并不一致，这里按后端真实形状声明，避免页面再次凭空取字段：
 * - list / days：分页包络与扁平统计对象
 * - abc-analysis：`{ abc_analysis, start_date, end_date }`
 * - trend：`{ trend, start_date, end_date }`
 */
export const inventoryTurnoverApi = {
  list: async (
    params?: InventoryTurnoverQueryParams
  ): Promise<ApiResponse<PaginatedResponse<InventoryTurnoverStat>>> => {
    return apiClient.scm.get('/inventory-turnover', { params });
  },

  /** 明细按物料编码查询（路径参数是 material_code，不是行 id） */
  get: async (
    materialCode: string,
    params?: TurnoverAnalysisQueryParams
  ): Promise<ApiResponse<InventoryTurnoverStat>> => {
    return apiClient.scm.get(`/inventory-turnover/${encodeURIComponent(materialCode)}`, {
      params,
    });
  },

  days: async (
    params?: TurnoverDaysQueryParams
  ): Promise<ApiResponse<InventoryTurnoverDaysStat>> => {
    return apiClient.scm.get('/inventory-turnover/days', { params });
  },

  abcClassification: async (
    params?: TurnoverAnalysisQueryParams
  ): Promise<ApiResponse<AbcAnalysisResponse>> => {
    return apiClient.scm.get('/inventory-turnover/abc-analysis', { params });
  },

  trend: async (
    params?: TurnoverAnalysisQueryParams
  ): Promise<ApiResponse<TurnoverTrendResponse>> => {
    return apiClient.scm.get('/inventory-turnover/trend', { params });
  },
};

export default inventoryTurnoverApi;
