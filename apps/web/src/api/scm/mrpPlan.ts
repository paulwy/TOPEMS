import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  MrpPlan,
  MrpPlanCalculateResult,
  MrpPlanDetail,
  MrpPlanQueryParams,
  CreateMrpPlanRequest,
  UpdateMrpPlanRequest,
} from './types';

/**
 * MRP 计划（/api/scm/mrp-plans）
 *
 * 注意：此文件此前把"计划"接到了 /mrp/suggestions 上 —— list/create/get/update/delete
 * 全部打的是建议接口，"计算"打的是建议确认接口，字段错位导致计划页永远空白。
 * 现在指向 T51 新增的 mrp_plans 后端模块：计划是运算的归档单元，
 * 运算结果（建议）仍落在 /mrp/suggestions，靠 plan_id 归属到计划。
 */
export const mrpPlanApi = {
  list: async (params?: MrpPlanQueryParams): Promise<ApiResponse<PaginatedResponse<MrpPlan>>> => {
    return apiClient.scm.get('/mrp-plans', { params });
  },

  create: async (data: CreateMrpPlanRequest): Promise<ApiResponse<MrpPlan>> => {
    return apiClient.scm.post('/mrp-plans', data);
  },

  get: async (id: string): Promise<ApiResponse<MrpPlanDetail>> => {
    return apiClient.scm.get(`/mrp-plans/${id}`);
  },

  update: async (id: string, data: UpdateMrpPlanRequest): Promise<ApiResponse<MrpPlan>> => {
    return apiClient.scm.put(`/mrp-plans/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.scm.delete(`/mrp-plans/${id}`);
  },

  /** 在计划上执行 MRP 运算，结果归属该计划 */
  calculate: async (id: string): Promise<ApiResponse<MrpPlanCalculateResult>> => {
    return apiClient.scm.post(`/mrp-plans/${id}/calculate`);
  },

  /** 取消计划（已取消的不再可运算） */
  cancel: async (id: string): Promise<ApiResponse<MrpPlan>> => {
    return apiClient.scm.post(`/mrp-plans/${id}/cancel`);
  },
};
