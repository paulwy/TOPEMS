/**
 * WMS · 智能补货 API 绑定
 *
 * 后端: svc/wms/src/modules/smart_replenishment/
 * 路由:
 *   GET    /wms/smart-replenishment/suggestions
 *   POST   /wms/smart-replenishment/suggestions/generate
 *   GET    /wms/smart-replenishment/suggestions/{id}
 *   POST   /wms/smart-replenishment/suggestions/{id}
 *   GET    /wms/smart-replenishment/rules
 *   POST   /wms/smart-replenishment/rules
 *   GET    /wms/smart-replenishment/rules/{id}
 *   PUT    /wms/smart-replenishment/rules/{id}
 *   DELETE /wms/smart-replenishment/rules/{id}
 *   GET    /wms/smart-replenishment/statistics
 *   GET    /wms/smart-replenishment/orders
 *   POST   /wms/smart-replenishment/orders
 *   GET    /wms/smart-replenishment/orders/{id}
 *   PUT    /wms/smart-replenishment/orders/{id}
 *   DELETE /wms/smart-replenishment/orders/{id}
 *   GET    /wms/smart-replenishment/orders/{id}/items
 *   POST   /wms/smart-replenishment/orders/{id}/confirm
 *   POST   /wms/smart-replenishment/orders/{id}/complete
 *   GET    /wms/smart-replenishment/safety-stock
 *   GET    /wms/smart-replenishment/safety-stock/{id}
 *   PUT    /wms/smart-replenishment/safety-stock/{id}
 *   POST   /wms/smart-replenishment/safety-stock/batch-update
 *   POST   /wms/smart-replenishment/safety-stock/calculate
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { CalculateSafetyStockRequest, SafetyStockCalculationResult } from './types';

/** 与后端 wms.replenishment_suggestions.status DB_VALUES 对齐：draft / active / confirmed */
export type SuggestionStatus = 'draft' | 'active' | 'confirmed';
type RuleType = 'reorder_point' | 'safety_stock' | 'eoq' | 'periodic';
/** 与后端 wms.replenishment_orders.status DB_VALUES 对齐：pending / confirmed / completed */
export type OrderStatus = 'pending' | 'confirmed' | 'completed';

/**
 * 与后端 GET /wms/smart-replenishment/suggestions 的返回体逐字段对齐
 * （见 svc/wms/src/modules/smart_replenishment/suggestions.rs::suggestion_row_to_json）。
 *
 * 曾经这里写的是 `current_quantity` / `suggestion_date` / `min_order_quantity` / `rule_id` / `reason`，
 * 后端一个都不返回，界面永远显示空值；`material_id` 也不返回 —— `wms.replenishment_suggestions`
 * 表里没有这一列，要补得走迁移。
 */
export interface ReplenishmentSuggestion {
  id: string;
  suggestion_number?: string;
  material_code?: string;
  material_name?: string;
  specification?: string;
  unit?: string;
  warehouse_id?: string;
  warehouse_name?: string;
  location_id?: string;
  current_stock?: number;
  available_stock?: number;
  safety_stock?: number;
  reorder_point?: number;
  max_stock?: number;
  consumption_rate?: number;
  lead_time_days?: number;
  suggested_quantity?: number;
  supplier_id?: string;
  supplier_name?: string;
  status: SuggestionStatus;
  priority?: string;
  trigger_type?: string;
  remarks?: string;
  created_at?: string;
  updated_at?: string;
  /** @deprecated 后端未返回（表内无 material_id 列），待补迁移后启用 */
  material_id?: string;
  /** @deprecated 后端未返回，建单请用 material_code */
  sku?: string;
  /** @deprecated 后端未返回，建议不含单价 */
  unit_price?: number;
}

// 与 GET /smart-replenishment/rules 的真实响应字段对齐：后端没有 material_id /
// min_quantity / max_quantity / eoq / review_period_days，名字字段是 rule_name。
interface ReplenishmentRule {
  id: string;
  rule_name: string;
  rule_type: RuleType;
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

/**
 * 与后端 /wms/smart-replenishment/orders 的返回体逐字段对齐
 * （见 svc/wms/src/modules/smart_replenishment/orders.rs::order_row_to_json）。
 *
 * `wms.replenishment_orders` 只有 warehouse_id / warehouse_name / status /
 * total_quantity / total_amount 这几列：原来的 order_no、order_type、supplier_*、
 * expected_date、notes、created_by、confirmed_at、completed_at、total_items 后端全部不返回，
 * 其中 order_no 连名字都不对（后端是 order_number），列表里订单号一列永远是空。
 */
export interface ReplenishmentOrder {
  id: string;
  order_number?: string;
  status: OrderStatus;
  warehouse_id?: string;
  warehouse_name?: string;
  total_quantity?: number;
  total_amount?: number;
  created_at?: string;
  updated_at?: string;
}

/** 与后端 GET /wms/smart-replenishment/orders/{id}/items 对齐 */
export interface ReplenishmentOrderItem {
  id: string;
  order_id?: string;
  line_number?: number;
  sku?: string;
  material_name?: string;
  specification?: string;
  unit?: string;
  quantity?: number;
  unit_price?: number;
  total_amount?: number;
  status?: 'pending' | 'confirmed' | 'completed';
  created_at?: string;
  updated_at?: string;
}

// 与 GET /smart-replenishment/safety-stock 的真实响应字段对齐：
// 后端没有 material_id / avg_demand / service_level / last_calculated_at，
// 多出来的是 specification / safety_factor / consumption_days。
interface SafetyStock {
  id: string;
  warehouse_id?: string | null;
  warehouse_name?: string | null;
  material_code: string;
  material_name: string;
  specification?: string | null;
  safety_stock: number;
  reorder_point: number;
  max_stock?: number | null;
  safety_factor?: number | null;
  lead_time_days?: number | null;
  consumption_days?: number | null;
  created_at?: string;
  updated_at: string;
}

interface SuggestionListResponse {
  suggestions: ReplenishmentSuggestion[];
  total: number;
  page: number;
  page_size: number;
}

interface RuleListResponse {
  rules: ReplenishmentRule[];
  total: number;
  page: number;
  page_size: number;
}

interface OrderListResponse {
  items: ReplenishmentOrder[];
  total: number;
  page: number;
  page_size: number;
}

interface OrderItemListResponse {
  items: ReplenishmentOrderItem[];
  total: number;
}

interface SafetyStockListResponse {
  items: SafetyStock[];
  total: number;
  page: number;
  page_size: number;
}

/** 与后端 GET /api/wms/smart-replenishment/statistics 对齐（建议维度聚合，不含订单数量） */
export interface ReplenishmentStatistics {
  total_suggestions: number;
  draft_count: number;
  active_count: number;
  confirmed_count: number;
  urgent_count: number;
  high_count: number;
  total_suggested_quantity: number;
}

// 后端 CreateReplenishmentRuleRequest：必填 rule_name（同时接受 `name` 别名），
// rule_type 走白名单 reorder_point / safety_stock / eoq / periodic / custom。
interface CreateReplenishmentRuleRequest {
  name: string;
  rule_type?: RuleType;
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

// PUT 允许改仓库与物料范围；传 null 表示清空该列，缺省表示保持不变。
interface UpdateReplenishmentRuleRequest {
  name?: string;
  rule_type?: RuleType;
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

/** 与后端 POST /wms/smart-replenishment/suggestions/generate 的 ReplenishmentComputeRequest 对齐 */
interface ComputeReplenishmentRequest {
  warehouse_id?: string;
  include_all_warehouses?: boolean;
  rule_based_only?: boolean;
  /** 1..=365，后端越界直接 400 */
  consumption_period_days?: number;
}

/** 与后端 ConfirmSuggestionRequest 对齐：confirmed_quantity / supplier_id / remarks（原写 notes，被后端静默丢弃） */
interface ConfirmSuggestionRequest {
  confirmed_quantity?: number;
  supplier_id?: string;
  remarks?: string;
}

/**
 * 与后端 CreateOrderRequest 对齐。
 *
 * 表里没有 order_type / supplier_* / expected_date / notes / priority / remarks 这些列，
 * 原来传了也全被丢弃；total_quantity / total_amount 由服务端按明细汇总，客户端不必传。
 */
export interface CreateReplenishmentOrderRequest {
  warehouse_id?: string;
  warehouse_name?: string;
  items: Array<{
    sku: string;
    material_name: string;
    specification?: string;
    unit: string;
    quantity: number;
    unit_price?: number;
  }>;
}

/** 与后端 UpdateOrderRequest 对齐：只能改仓库归属，状态只能走确认/完成接口 */
interface UpdateReplenishmentOrderRequest {
  warehouse_id?: string;
  warehouse_name?: string;
  status?: OrderStatus;
}

// 单条更新：字段全部可选，显式 null = 清空该列，缺省 = 保持不变。
export interface UpdateSafetyStockRequest {
  safety_stock?: number | null;
  reorder_point?: number | null;
  max_stock?: number | null;
  safety_factor?: number | null;
  lead_time_days?: number | null;
  consumption_days?: number | null;
}

// 批量更新：后端同时支持 `{updates:[…]}` 与 `{ids:[…], …字段}`，
// 前端用 updates（每行可以填不同的值）。
interface BatchUpdateSafetyStockRequest {
  updates: Array<{
    id: string;
    safety_stock?: number | null;
    reorder_point?: number | null;
    max_stock?: number | null;
  }>;
}

export const advancedReplenishmentApi = {
  // ==================== 建议 ====================

  listSuggestions: async (params?: {
    page?: number;
    page_size?: number;
    status?: SuggestionStatus;
    warehouse_id?: string;
    /** 后端按 material_name / material_code 模糊匹配，原 material_id 参数被静默忽略 */
    search?: string;
  }): Promise<ApiResponse<SuggestionListResponse>> => {
    return apiClient.wms.get('/smart-replenishment/suggestions', { params });
  },

  generateSuggestions: async (
    data?: ComputeReplenishmentRequest
  ): Promise<ApiResponse<SuggestionListResponse>> => {
    return apiClient.wms.post('/smart-replenishment/suggestions/generate', data ?? {});
  },

  getSuggestion: async (id: string): Promise<ApiResponse<ReplenishmentSuggestion>> => {
    return apiClient.wms.get(`/smart-replenishment/suggestions/${id}`);
  },

  confirmSuggestion: async (
    id: string,
    data?: ConfirmSuggestionRequest
  ): Promise<ApiResponse<ReplenishmentSuggestion>> => {
    return apiClient.wms.post(`/smart-replenishment/suggestions/${id}`, data ?? {});
  },

  // ==================== 规则 ====================

  listRules: async (params?: {
    page?: number;
    page_size?: number;
    rule_type?: RuleType;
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

  // ==================== 统计 ====================

  getStatistics: async (): Promise<ApiResponse<ReplenishmentStatistics>> => {
    return apiClient.wms.get('/smart-replenishment/statistics');
  },

  // ==================== 订单 ====================

  listOrders: async (params?: {
    page?: number;
    page_size?: number;
    status?: OrderStatus;
    /** 后端按 order_number 模糊匹配 */
    search?: string;
    warehouse_id?: string;
  }): Promise<ApiResponse<OrderListResponse>> => {
    return apiClient.wms.get('/smart-replenishment/orders', { params });
  },

  createOrder: async (
    data: CreateReplenishmentOrderRequest
  ): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.post('/smart-replenishment/orders', data);
  },

  getOrder: async (id: string): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.get(`/smart-replenishment/orders/${id}`);
  },

  updateOrder: async (
    id: string,
    data: UpdateReplenishmentOrderRequest
  ): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.put(`/smart-replenishment/orders/${id}`, data);
  },

  deleteOrder: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.wms.delete(`/smart-replenishment/orders/${id}`);
  },

  listOrderItems: async (orderId: string): Promise<ApiResponse<OrderItemListResponse>> => {
    return apiClient.wms.get(`/smart-replenishment/orders/${orderId}/items`);
  },

  confirmOrder: async (id: string): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.post(`/smart-replenishment/orders/${id}/confirm`, {});
  },

  completeOrder: async (id: string): Promise<ApiResponse<ReplenishmentOrder>> => {
    return apiClient.wms.post(`/smart-replenishment/orders/${id}/complete`, {});
  },

  // ==================== 安全库存 ====================

  listSafetyStock: async (params?: {
    page?: number;
    page_size?: number;
    warehouse_id?: string;
    material_id?: string;
  }): Promise<ApiResponse<SafetyStockListResponse>> => {
    return apiClient.wms.get('/smart-replenishment/safety-stock', { params });
  },

  getSafetyStock: async (id: string): Promise<ApiResponse<SafetyStock>> => {
    return apiClient.wms.get(`/smart-replenishment/safety-stock/${id}`);
  },

  updateSafetyStock: async (
    id: string,
    data: UpdateSafetyStockRequest
  ): Promise<ApiResponse<SafetyStock>> => {
    return apiClient.wms.put(`/smart-replenishment/safety-stock/${id}`, data);
  },

  batchUpdateSafetyStock: async (
    data: BatchUpdateSafetyStockRequest
  ): Promise<ApiResponse<{ updated_count: number }>> => {
    return apiClient.wms.post('/smart-replenishment/safety-stock/batch-update', data);
  },

  calculateSafetyStock: async (
    data: CalculateSafetyStockRequest
  ): Promise<ApiResponse<SafetyStockCalculationResult>> => {
    return apiClient.wms.post('/smart-replenishment/safety-stock/calculate', data);
  },
};

export default advancedReplenishmentApi;
