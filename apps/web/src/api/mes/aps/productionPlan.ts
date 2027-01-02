import apiClient from '../../client';
import type { ApiResponse, PaginatedResponse } from '../../client';
import type {
  ExecutionComparison,
  ExecutionGranularity,
  ProductionPlan,
  CreateProductionPlanRequest,
  UpdateProductionPlanRequest,
  PaginationParams,
  ApprovalRequest,
  ApprovalResponse,
} from './types';

export const productionPlanApi = {
  list: async (
    params?: PaginationParams
  ): Promise<ApiResponse<PaginatedResponse<ProductionPlan>>> => {
    return apiClient.mes.get('/production-plans', { params });
  },

  get: async (id: string): Promise<ApiResponse<ProductionPlan>> => {
    return apiClient.mes.get(`/production-plans/${id}`);
  },

  create: async (data: CreateProductionPlanRequest): Promise<ApiResponse<ProductionPlan>> => {
    return apiClient.mes.post('/production-plans', data);
  },

  update: async (
    id: string,
    data: UpdateProductionPlanRequest
  ): Promise<ApiResponse<ProductionPlan>> => {
    return apiClient.mes.put(`/production-plans/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.mes.delete(`/production-plans/${id}`);
  },

  /**
   * 计划执行对比（计划 vs 实际产出）
   *
   * 计划量按自然日在计划窗口内分摊，实际量取窗口内报工输出。
   * 计划未设置起止日期时后端返回 400。
   */
  getExecutionComparison: async (
    id: string,
    granularity?: ExecutionGranularity
  ): Promise<ApiResponse<ExecutionComparison>> => {
    return apiClient.mes.get(`/production-plans/${id}/execution-comparison`, {
      params: granularity ? { granularity } : undefined,
    });
  },

  // ---- 审批端点 ----
  submit: async (
    id: string,
    operator: string,
    comment?: string
  ): Promise<ApiResponse<ApprovalResponse>> => {
    return apiClient.mes.post(`/production-plans/${id}/submit`, {
      operator,
      comment,
    } as ApprovalRequest);
  },

  approve: async (
    id: string,
    operator: string,
    comment?: string
  ): Promise<ApiResponse<ApprovalResponse>> => {
    return apiClient.mes.post(`/production-plans/${id}/approve`, {
      operator,
      comment,
    } as ApprovalRequest);
  },

  reject: async (
    id: string,
    operator: string,
    comment?: string
  ): Promise<ApiResponse<ApprovalResponse>> => {
    return apiClient.mes.post(`/production-plans/${id}/reject`, {
      operator,
      comment,
    } as ApprovalRequest);
  },
};

export default productionPlanApi;
