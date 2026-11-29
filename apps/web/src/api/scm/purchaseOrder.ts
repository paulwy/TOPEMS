import apiClient from '../client';
import type { ApiResponse, PaginatedResponse, PaginationParams } from '../client';
import type {
  PurchaseOrder,
  PurchaseOrderItemsResult,
  CreatePurchaseOrderRequest,
  UpdatePurchaseOrderRequest,
  PurchaseOrderItemInput,
  PurchaseOrderItemMutationResult,
  PurchaseOrderItemDeleteResult,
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

  /** 新增明细行（T34：草稿/待审批阶段可手工补行） */
  createItem: async (
    id: string,
    data: PurchaseOrderItemInput
  ): Promise<ApiResponse<PurchaseOrderItemMutationResult>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/items`, data);
  },

  /** 更新明细行：数量/单价改动后由后端重算小计与订单总额 */
  updateItem: async (
    id: string,
    itemId: string,
    data: PurchaseOrderItemInput
  ): Promise<ApiResponse<PurchaseOrderItemMutationResult>> => {
    return apiClient.scm.put(`/purchase-orders/${id}/items/${itemId}`, data);
  },

  /** 删除明细行（软删） */
  deleteItem: async (
    id: string,
    itemId: string
  ): Promise<ApiResponse<PurchaseOrderItemDeleteResult>> => {
    return apiClient.scm.delete(`/purchase-orders/${id}/items/${itemId}`);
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
