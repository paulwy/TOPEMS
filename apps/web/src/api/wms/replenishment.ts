import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  ReplenishmentSuggestion,
  ReplenishmentOrder,
  ReplenishmentOrderItem,
  SafetyStockSetting,
  ReplenishmentStatistics,
  CreateReplenishmentOrderRequest,
  UpdateSafetyStockRequest,
  AlertPaginationParams,
  PaginationParams,
  CalculateSafetyStockRequest,
  SafetyStockCalculationResult,
} from './types';

/** 与后端 GET /smart-replenishment/suggestions 对齐：列表字段名为 suggestions 而非 items */
export interface SuggestionListResponse {
  suggestions: ReplenishmentSuggestion[];
  total: number;
  page: number;
  page_size: number;
}

/** 与后端 rule_type 白名单对齐（reorder_point / safety_stock / eoq / periodic / custom） */
export type ReplenishmentRuleType =
  'reorder_point' | 'safety_stock' | 'eoq' | 'periodic' | 'custom';

/** 与 GET /smart-replenishment/rules 的真实响应字段对齐：后端名字字段是 rule_name，没有 material_id/eoq 之类的推算字段 */
export interface ReplenishmentRule {
  id: string;
  rule_name: string;
  rule_type: ReplenishmentRuleType;
  warehouse_id?: string | null;
  warehouse_name?: string | null;
  material_category?: string | null;
  material_code?: string | null;
  safety_stock?: number | null;
  reorder_point?: number | null;
  max_stock?: number | null;
  safety_factor?: number | null;
  lead_time_days?: number | null;
  consumption_days?: number | null;
  enabled: boolean;
  priority_order: number;
  remarks?: string | null;
  created_at: string;
  updated_at: string;
}

/** 与后端 GET /smart-replenishment/rules 对齐：列表字段名为 rules */
export interface RuleListResponse {
  rules: ReplenishmentRule[];
  total: number;
  page: number;
  page_size: number;
}

/** 后端 CreateReplenishmentRuleRequest：必填 name（rule_name 的别名），PUT 允许传 null 表示清空该列 */
export interface CreateReplenishmentRuleRequest {
  name: string;
  rule_type?: ReplenishmentRuleType;
  warehouse_id?: string | null;
  warehouse_name?: string | null;
  material_category?: string | null;
  material_code?: string | null;
  safety_stock?: number | null;
  reorder_point?: number | null;
  max_stock?: number | null;
  safety_factor?: number | null;
  lead_time_days?: number | null;
  consumption_days?: number | null;
  enabled?: boolean;
  priority_order?: number;
  remarks?: string | null;
}

export type UpdateReplenishmentRuleRequest = Partial<
  Omit<CreateReplenishmentRuleRequest, 'name'> & { name: string }
>;

/** 后端 POST /suggestions/{id}：采纳建议时回填确认数量与备注 */
export interface ConfirmSuggestionRequest {
  confirmed_quantity?: number;
  notes?: string;
}

export const smartReplenishmentApi = {
  listSuggestions: async (
    params?: AlertPaginationParams & { priority?: string; status?: string }
  ): Promise<ApiResponse<SuggestionListResponse>> => {
    return apiClient.wms.get('/smart-replenishment/suggestions', { params });
  },

  getSuggestion: async (id: string): Promise<ApiResponse<ReplenishmentSuggestion>> => {
    return apiClient.wms.get(`/smart-replenishment/suggestions/${id}`);
  },

  generateSuggestions: async (data?: {
    warehouse_id?: string;
    sku?: string;
    category_id?: string;
  }): Promise<ApiResponse<{ count: number; suggestions: ReplenishmentSuggestion[] }>> => {
    return apiClient.wms.post('/smart-replenishment/suggestions/generate', data);
  },

  getStatistics: async (params?: {
    warehouse_id?: string;
    period?: string;
  }): Promise<ApiResponse<ReplenishmentStatistics>> => {
    return apiClient.wms.get('/smart-replenishment/statistics', { params });
  },

  listOrders: async (
    params?: PaginationParams
  ): Promise<ApiResponse<PaginatedResponse<ReplenishmentOrder>>> => {
    return apiClient.wms.get('/smart-replenishment/orders', { params });
  },

  getOrder: async (id: string): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.get(`/smart-replenishment/orders/${id}`);
  },

  createOrder: async (
    data: CreateReplenishmentOrderRequest
  ): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.post('/smart-replenishment/orders', data);
  },

  updateOrder: async (
    id: string,
    data: Partial<ReplenishmentOrder>
  ): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.put(`/smart-replenishment/orders/${id}`, data);
  },

  deleteOrder: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.wms.delete(`/smart-replenishment/orders/${id}`);
  },

  listOrderItems: async (
    order_id: string
  ): Promise<ApiResponse<{ items: ReplenishmentOrderItem[]; total: number }>> => {
    return apiClient.wms.get(`/smart-replenishment/orders/${order_id}/items`);
  },

  confirmOrder: async (id: string): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.post(`/smart-replenishment/orders/${id}/confirm`);
  },

  completeOrder: async (id: string): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.post(`/smart-replenishment/orders/${id}/complete`);
  },

  listSafetyStock: async (
    params?: PaginationParams
  ): Promise<ApiResponse<PaginatedResponse<SafetyStockSetting>>> => {
    return apiClient.wms.get('/smart-replenishment/safety-stock', { params });
  },

  getSafetyStock: async (id: string): Promise<ApiResponse<SafetyStockSetting>> => {
    return apiClient.wms.get(`/smart-replenishment/safety-stock/${id}`);
  },

  updateSafetyStock: async (
    id: string,
    data: UpdateSafetyStockRequest
  ): Promise<ApiResponse<SafetyStockSetting>> => {
    return apiClient.wms.put(`/smart-replenishment/safety-stock/${id}`, data);
  },

  batchUpdateSafetyStock: async (
    data: UpdateSafetyStockRequest & { ids: string[] }
  ): Promise<ApiResponse<{ updated_count: number }>> => {
    return apiClient.wms.post('/smart-replenishment/safety-stock/batch-update', data);
  },

  calculateSafetyStock: async (
    data: CalculateSafetyStockRequest
  ): Promise<ApiResponse<SafetyStockCalculationResult>> => {
    return apiClient.wms.post('/smart-replenishment/safety-stock/calculate', data);
  },

  /** 采纳建议：POST /smart-replenishment/suggestions/{id} */
  confirmSuggestion: async (
    id: string,
    data?: ConfirmSuggestionRequest
  ): Promise<ApiResponse<ReplenishmentSuggestion>> => {
    return apiClient.wms.post(`/smart-replenishment/suggestions/${id}`, data ?? {});
  },

  listRules: async (params?: {
    page?: number;
    page_size?: number;
    rule_type?: ReplenishmentRuleType;
    enabled?: boolean;
    warehouse_id?: string;
  }): Promise<ApiResponse<RuleListResponse>> => {
    return apiClient.wms.get('/smart-replenishment/rules', { params });
  },

  createRule: async (
    data: CreateReplenishmentRuleRequest
  ): Promise<ApiResponse<ReplenishmentRule>> => {
    return apiClient.wms.post('/smart-replenishment/rules', data);
  },

  getRule: async (id: string): Promise<ApiResponse<ReplenishmentRule>> => {
    return apiClient.wms.get(`/smart-replenishment/rules/${id}`);
  },

  updateRule: async (
    id: string,
    data: UpdateReplenishmentRuleRequest
  ): Promise<ApiResponse<ReplenishmentRule>> => {
    return apiClient.wms.put(`/smart-replenishment/rules/${id}`, data);
  },

  deleteRule: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.wms.delete(`/smart-replenishment/rules/${id}`);
  },
};

export default smartReplenishmentApi;
