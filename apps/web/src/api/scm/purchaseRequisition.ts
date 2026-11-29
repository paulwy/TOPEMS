import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  PurchaseRequisition,
  CreatePurchaseRequisitionRequest,
  UpdatePurchaseRequisitionRequest,
  PurchaseRequisitionQueryParams,
  PurchaseRequisitionItemInput,
  PurchaseRequisitionItemMutationResult,
  PurchaseRequisitionItemDeleteResult,
  PurchaseRequisitionItemsResult,
} from './types';

/** 转单生成的采购订单摘要（后端返回 created=false 表示幂等命中既有单） */
export interface ConvertedPurchaseOrderSummary {
  id: string;
  po_no: string;
  status: string;
  total_amount?: number | null;
  supplier_id?: string | null;
  requisition_id?: string | null;
}

export interface ConvertRequisitionToOrderResult {
  created: boolean;
  order: ConvertedPurchaseOrderSummary;
  requisition: PurchaseRequisition;
}

export const purchaseRequisitionApi = {
  list: async (
    params?: PurchaseRequisitionQueryParams
  ): Promise<ApiResponse<PaginatedResponse<PurchaseRequisition>>> => {
    return apiClient.scm.get('/purchase-requisitions', { params });
  },

  create: async (
    data: CreatePurchaseRequisitionRequest
  ): Promise<ApiResponse<PurchaseRequisition>> => {
    return apiClient.scm.post('/purchase-requisitions', data);
  },

  get: async (id: string): Promise<ApiResponse<PurchaseRequisition>> => {
    return apiClient.scm.get(`/purchase-requisitions/${id}`);
  },

  update: async (
    id: string,
    data: UpdatePurchaseRequisitionRequest
  ): Promise<ApiResponse<PurchaseRequisition>> => {
    return apiClient.scm.put(`/purchase-requisitions/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.scm.delete(`/purchase-requisitions/${id}`);
  },

  submit: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseRequisition>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/submit`, { remarks });
  },

  approve: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseRequisition>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/approve`, { remarks });
  },

  reject: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseRequisition>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/reject`, { remarks });
  },

  cancel: async (id: string, remarks?: string): Promise<ApiResponse<PurchaseRequisition>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/cancel`, { remarks });
  },

  convertToOrder: async (id: string): Promise<ApiResponse<ConvertRequisitionToOrderResult>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/convert-to-order`);
  },

  listItems: async (id: string): Promise<ApiResponse<PurchaseRequisitionItemsResult>> => {
    return apiClient.scm.get(`/purchase-requisitions/${id}/items`);
  },

  createItem: async (
    id: string,
    data: PurchaseRequisitionItemInput
  ): Promise<ApiResponse<PurchaseRequisitionItemMutationResult>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/items`, data);
  },

  updateItem: async (
    id: string,
    itemId: string,
    data: PurchaseRequisitionItemInput
  ): Promise<ApiResponse<PurchaseRequisitionItemMutationResult>> => {
    return apiClient.scm.put(`/purchase-requisitions/${id}/items/${itemId}`, data);
  },

  deleteItem: async (
    id: string,
    itemId: string
  ): Promise<ApiResponse<PurchaseRequisitionItemDeleteResult>> => {
    return apiClient.scm.delete(`/purchase-requisitions/${id}/items/${itemId}`);
  },
};
