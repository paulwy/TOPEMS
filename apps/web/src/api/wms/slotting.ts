/**
 * WMS · 库位优化 (Slotting) API 绑定
 *
 * 后端: svc/wms/src/modules/slotting.rs
 * 路由:
 *   POST   /slotting/optimize
 *   GET    /slotting/suggestions
 *   GET    /slotting/suggestions/{id}
 *   POST   /slotting/suggestions/{id}/apply
 *   POST   /slotting/suggestions/{id}/reject
 *   GET    /slotting/zones
 *   POST   /slotting/zones
 *   GET    /slotting/rules
 *   POST   /slotting/rules
 *   GET    /slotting/impact-analysis（后端当前固定 501：缺拣货距离/布局评分基线）
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 与后端 OPTIMIZE_STRATEGIES 一一对应：frequency / abc / affinity */
export type SlottingStrategy = 'frequency' | 'abc' | 'affinity';

/** 优化范围：建议粒度就是分区，all 与 zone 等价；category 后端未落地（400） */
export type SlottingScope = 'all' | 'zone' | 'category';

export type SlottingZoneType =
  | 'fast_mover'
  | 'slow_mover'
  | 'bulk'
  | 'small_parts'
  | 'hazardous';

export type SlottingRuleType =
  | 'velocity_class'
  | 'category_based'
  | 'capacity'
  | 'compatibility';

export type SlottingSuggestionStatus = 'pending' | 'applied' | 'rejected';

export interface SlottingSuggestion {
  id: string;
  tenant_id?: string | null;
  warehouse_id: string;
  /** 建议由库存物料生成，库表无 material_id 列，后端固定回 null */
  material_id?: string | null;
  material_code: string;
  material_name: string;
  current_location_id?: string | null;
  suggested_location_id?: string | null;
  suggested_location_name?: string | null;
  reason: string;
  score: number;
  expected_improvement: number;
  status: SlottingSuggestionStatus;
  created_at: string;
  applied_at?: string | null;
}

export interface SlottingZone {
  id: string;
  tenant_id?: string | null;
  warehouse_id: string;
  name: string;
  zone_type: SlottingZoneType;
  location_ids: string[];
  is_active: boolean;
  created_at: string;
}

export interface SlottingRule {
  id: string;
  tenant_id?: string | null;
  warehouse_id: string;
  rule_type: SlottingRuleType;
  priority: number;
  conditions: Array<Record<string, unknown>>;
  actions: Array<Record<string, unknown>>;
  is_active: boolean;
  created_at: string;
}

/** 后端当前固定 501，保留类型仅供后续落地时对接 */
export interface SlottingImpactAnalysis {
  current_pick_distance: number;
  optimized_pick_distance: number;
  distance_reduction_percent: number;
  current_slotting_score: number;
  optimized_slotting_score: number;
  affected_orders: number;
  affected_materials: number;
  implementation_cost_estimate: number;
}

export interface RunSlottingOptimizationRequest {
  warehouse_id?: string;
  strategy?: SlottingStrategy;
  scope?: SlottingScope;
}

export interface RunSlottingOptimizationResult {
  task_id: string;
  suggestions_count: number;
  strategy: string;
  scope: string;
  /** true = 没有启用规则，未生成任何建议 */
  degraded: boolean;
  /** 没有候选（库存为空/已在目标库位/已有待处理建议）时的原因说明 */
  message?: string | null;
}

export interface SlottingSuggestionListResponse {
  items: SlottingSuggestion[];
  total: number;
  page: number;
  page_size: number;
}

/** 应用建议的结果：inventory_moved=false 表示该建议未绑定物料/目标库位，仅标记已采纳 */
export interface ApplySlottingSuggestionResult {
  id: string;
  status: SlottingSuggestionStatus;
  inventory_moved: boolean;
  affected_rows: number;
}

export interface RejectSlottingSuggestionResult {
  id: string;
  status: SlottingSuggestionStatus;
}

export interface CreateSlottingZoneRequest {
  warehouse_id: string;
  name: string;
  zone_type?: SlottingZoneType;
  location_ids?: string[];
  is_active?: boolean;
}

export interface CreateSlottingRuleRequest {
  warehouse_id: string;
  rule_type?: SlottingRuleType;
  priority?: number;
  conditions?: Array<Record<string, unknown>>;
  actions?: Array<Record<string, unknown>>;
  is_active?: boolean;
}

export const slottingApi = {
  /** 后端读 JSON body（不是 query），传 params 位置会 422 */
  runOptimization: async (
    data?: RunSlottingOptimizationRequest
  ): Promise<ApiResponse<RunSlottingOptimizationResult>> => {
    return apiClient.wms.post('/slotting/optimize', data ?? {});
  },

  listSuggestions: async (params?: {
    warehouse_id?: string;
    status?: SlottingSuggestionStatus;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<SlottingSuggestionListResponse>> => {
    return apiClient.wms.get('/slotting/suggestions', { params });
  },

  getSuggestion: async (id: string): Promise<ApiResponse<SlottingSuggestion>> => {
    return apiClient.wms.get(`/slotting/suggestions/${id}`);
  },

  applySuggestion: async (id: string): Promise<ApiResponse<ApplySlottingSuggestionResult>> => {
    return apiClient.wms.post(`/slotting/suggestions/${id}/apply`);
  },

  /** 表里没有 reject_reason 列，后端不接受 reason，传了也会被丢弃 */
  rejectSuggestion: async (id: string): Promise<ApiResponse<RejectSlottingSuggestionResult>> => {
    return apiClient.wms.post(`/slotting/suggestions/${id}/reject`);
  },

  listZones: async (warehouseId?: string): Promise<ApiResponse<SlottingZone[]>> => {
    return apiClient.wms.get('/slotting/zones', { params: { warehouse_id: warehouseId } });
  },

  createZone: async (data: CreateSlottingZoneRequest): Promise<ApiResponse<SlottingZone>> => {
    return apiClient.wms.post('/slotting/zones', data);
  },

  listRules: async (warehouseId?: string): Promise<ApiResponse<SlottingRule[]>> => {
    return apiClient.wms.get('/slotting/rules', { params: { warehouse_id: warehouseId } });
  },

  createRule: async (data: CreateSlottingRuleRequest): Promise<ApiResponse<SlottingRule>> => {
    return apiClient.wms.post('/slotting/rules', data);
  },

  getImpactAnalysis: async (params?: {
    warehouse_id?: string;
  }): Promise<ApiResponse<SlottingImpactAnalysis>> => {
    return apiClient.wms.get('/slotting/impact-analysis', { params });
  },
};

export default slottingApi;