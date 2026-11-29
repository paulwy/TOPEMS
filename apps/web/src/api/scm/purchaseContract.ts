import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  PurchaseContract,
  PurchaseContractDetail,
  CreatePurchaseContractRequest,
  UpdatePurchaseContractRequest,
  PurchaseContractQueryParams,
  RenewPurchaseContractRequest,
} from './types';

/**
 * 采购合同 API。
 *
 * T48：详情/创建/更新/终止/续签统一返回带明细的详情结构（合同头字段平铺 + items），
 * 详情弹窗与编辑回填因此能拿到真实字段与明细。
 */
export const purchaseContractApi = {
  list: async (
    params?: PurchaseContractQueryParams
  ): Promise<ApiResponse<PaginatedResponse<PurchaseContract>>> => {
    return apiClient.scm.get('/purchase-contracts', { params });
  },

  create: async (
    data: CreatePurchaseContractRequest
  ): Promise<ApiResponse<PurchaseContractDetail>> => {
    return apiClient.scm.post('/purchase-contracts', data);
  },

  get: async (id: string): Promise<ApiResponse<PurchaseContractDetail>> => {
    return apiClient.scm.get(`/purchase-contracts/${id}`);
  },

  update: async (
    id: string,
    data: UpdatePurchaseContractRequest
  ): Promise<ApiResponse<PurchaseContractDetail>> => {
    return apiClient.scm.put(`/purchase-contracts/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.scm.delete(`/purchase-contracts/${id}`);
  },

  submit: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseContract>> => {
    return apiClient.scm.post(`/purchase-contracts/${id}/submit`, { remarks });
  },

  approve: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseContract>> => {
    return apiClient.scm.post(`/purchase-contracts/${id}/approve`, { remarks });
  },

  reject: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseContract>> => {
    return apiClient.scm.post(`/purchase-contracts/${id}/reject`, { remarks });
  },

  cancel: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseContract>> => {
    return apiClient.scm.post(`/purchase-contracts/${id}/cancel`, { remarks });
  },

  terminate: async (
    id: string,
    remarks?: string
  ): Promise<ApiResponse<PurchaseContractDetail>> => {
    return apiClient.scm.post(`/purchase-contracts/${id}/terminate`, { remarks });
  },

  renew: async (
    id: string,
    data?: RenewPurchaseContractRequest
  ): Promise<ApiResponse<PurchaseContractDetail>> => {
    return apiClient.scm.post(`/purchase-contracts/${id}/renew`, data ?? {});
  },
};
