import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  MrpSuggestion,
  MrpSuggestionQueryParams,
  MrpSuggestionListResponse,
  MrpMaterialSummaryQueryParams,
  MrpMaterialSummaryListResponse,
} from './types';

export interface MrpComputeParams {
  forecast_days?: number;
  include_sales_orders?: boolean;
  include_forecast?: boolean;
  safety_stock_factor?: number;
}

export interface MrpComputeResult {
  suggestions?: MrpSuggestion[];
  items?: MrpSuggestion[];
  total?: number;
  total_suggestions?: number;
  total_items?: number;
  purchase_suggestions?: number;
  production_suggestions?: number;
  plan_id?: string;
  message?: string;
  forecast_days?: number;
  safety_stock_factor?: number;
  inputs?: {
    materials?: number;
    sales_order_items?: number;
    demand_forecasts?: number;
  };
}

export interface MrpRequisitionResult {
  requisition_id: string;
  requisition_no: string;
  suggestion_id: string;
  quantity: number;
  material_code: string;
}

export const mrpSuggestionApi = {
  list: async (
    params?: MrpSuggestionQueryParams
  ): Promise<ApiResponse<MrpSuggestionListResponse>> => {
    return apiClient.scm.get('/mrp-suggestions', { params });
  },

  get: async (id: string): Promise<ApiResponse<MrpSuggestion>> => {
    return apiClient.scm.get(`/mrp-suggestions/${id}`);
  },

  summary: async (
    params?: MrpMaterialSummaryQueryParams
  ): Promise<ApiResponse<MrpMaterialSummaryListResponse>> => {
    return apiClient.scm.get('/mrp-suggestions/summary', { params });
  },

  /** T45：真正执行 MRP 运算（后端只有 POST /mrp/suggestions，此前前端从未调用） */
  compute: async (params?: MrpComputeParams): Promise<ApiResponse<MrpComputeResult>> => {
    return apiClient.scm.post('/mrp/suggestions', params ?? {});
  },

  confirm: async (
    id: string,
    data?: { confirmed_quantity?: number; supplier_id?: string; remarks?: string }
  ): Promise<ApiResponse<MrpSuggestion>> => {
    return apiClient.scm.post(`/mrp/suggestions/${id}/confirm`, data ?? {});
  },

  reject: async (id: string, data?: { remarks?: string }): Promise<ApiResponse<MrpSuggestion>> => {
    return apiClient.scm.post(`/mrp/suggestions/${id}/reject`, data ?? {});
  },

  toRequisition: async (id: string): Promise<ApiResponse<MrpRequisitionResult>> => {
    return apiClient.scm.post(`/mrp/suggestions/${id}/to-requisition`, {});
  },

  /** 调整建议（数量/供应商/提前期/日期/备注）。后端无状态限制，UI 只对 pending/draft 开放。 */
  update: async (
    id: string,
    data: {
      suggested_quantity?: number;
      supplier_id?: string;
      lead_time_days?: number;
      suggested_order_date?: string;
      suggested_delivery_date?: string;
      remarks?: string;
    }
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.scm.put(`/mrp/suggestions/${id}`, data);
  },

  /** 删除建议（同样只对 pending/draft 开放） */
  remove: async (id: string): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.scm.delete(`/mrp/suggestions/${id}`);
  },

  importForecasts: async (payload: {
    items: { material_code: string; quantity: number; forecast_date: string }[];
  }): Promise<ApiResponse<{ imported: number }>> => {
    return apiClient.scm.post('/mrp/demand-forecasts/import', payload);
  },
};
