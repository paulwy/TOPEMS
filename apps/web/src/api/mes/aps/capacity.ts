import apiClient from '../../client';
import type { ApiResponse, PaginatedResponse } from '../../client';
import type {
  Capacity,
  CreateCapacityRequest,
  UpdateCapacityRequest,
  PaginationParams,
  ApprovalRequest,
  ApprovalResponse,
} from './types';

export const capacityApi = {
  list: async (params?: PaginationParams): Promise<ApiResponse<PaginatedResponse<Capacity>>> => {
    return apiClient.mes.get('/capacities', { params });
  },

  get: async (id: string): Promise<ApiResponse<Capacity>> => {
    return apiClient.mes.get(`/capacities/${id}`);
  },

  create: async (data: CreateCapacityRequest): Promise<ApiResponse<Capacity>> => {
    return apiClient.mes.post('/capacities', data);
  },

  update: async (id: string, data: UpdateCapacityRequest): Promise<ApiResponse<Capacity>> => {
    return apiClient.mes.put(`/capacities/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.mes.delete(`/capacities/${id}`);
  },

  // ---- 审批端点 ----
  submit: async (
    id: string,
    operator: string,
    comment?: string
  ): Promise<ApiResponse<ApprovalResponse>> => {
    return apiClient.mes.post(`/capacities/${id}/submit`, {
      operator,
      comment,
    } as ApprovalRequest);
  },

  allocate: async (
    id: string,
    operator: string,
    comment?: string
  ): Promise<ApiResponse<ApprovalResponse>> => {
    return apiClient.mes.post(`/capacities/${id}/allocate`, {
      operator,
      comment,
    } as ApprovalRequest);
  },

  release: async (
    id: string,
    operator: string,
    comment?: string
  ): Promise<ApiResponse<ApprovalResponse>> => {
    return apiClient.mes.post(`/capacities/${id}/release`, {
      operator,
      comment,
    } as ApprovalRequest);
  },
};

export default capacityApi;
