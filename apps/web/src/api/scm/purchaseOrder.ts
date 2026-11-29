import apiClient from '../client';
import type { ApiResponse, PaginatedResponse, PaginationParams } from '../client';
import type {
  PurchaseOrder,
  PurchaseOrderItemsResult,
  CreatePurchaseOrderRequest,
  UpdatePurchaseOrderRequest,
} from './types';

export const purchaseOrderApi = {
  list: async (
    params?: PaginationParams
  ): Promise<ApiResponse<PaginatedResponse<PurchaseOrder>>> => {
    return apiClient.scm.get('/purchase-orders', { params });
  },

  create: async (data: CreatePurchaseOrderRequest): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.post('/purchase-orders', data);
  },

  get: async (id: string): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.get(`/purchase-orders/${id}`);
  },

  update: async (
    id: string,
    data: UpdatePurchaseOrderRequest
  ): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.put(`/purchase-orders/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.scm.delete(`/purchase-orders/${id}`);
  },

  /** 订单明细行（T33：此前订单只有表头，无明细可看） */
  listItems: async (id: string): Promise<ApiResponse<PurchaseOrderItemsResult>> => {
    return apiClient.scm.get(`/purchase-orders/${id}/items`);
  },

  approve: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/approve`, { remarks });
  },

  reject: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/reject`, { remarks });
  },

  confirm: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/confirm`, { remarks });
  },

  cancel: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/cancel`, { remarks });
  },

  close: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseOrder>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/close`, { remarks });
  },
};
