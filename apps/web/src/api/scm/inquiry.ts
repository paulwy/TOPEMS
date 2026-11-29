import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  PurchaseInquiry,
  PurchaseInquiryListResult,
  PurchaseInquiryQueryParams,
  CreatePurchaseInquiryRequest,
  UpdatePurchaseInquiryRequest,
} from './types';

/**
 * 询价单（SCM /inquiries）
 *
 * 后端：svc/scm/src/modules/purchase_inquiry.rs
 *   GET/POST  /inquiries
 *   GET/PUT/DELETE /inquiries/{id}
 *   POST /inquiries/{id}/publish|close|cancel
 */
export const purchaseInquiryApi = {
  list: async (
    params?: PurchaseInquiryQueryParams
  ): Promise<ApiResponse<PurchaseInquiryListResult>> => {
    return apiClient.scm.get('/inquiries', { params });
  },

  create: async (data: CreatePurchaseInquiryRequest): Promise<ApiResponse<PurchaseInquiry>> => {
    return apiClient.scm.post('/inquiries', data);
  },

  get: async (id: string): Promise<ApiResponse<PurchaseInquiry>> => {
    return apiClient.scm.get(`/inquiries/${id}`);
  },

  update: async (
    id: string,
    data: UpdatePurchaseInquiryRequest
  ): Promise<ApiResponse<PurchaseInquiry>> => {
    return apiClient.scm.put(`/inquiries/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.scm.delete(`/inquiries/${id}`);
  },

  publish: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.scm.post(`/inquiries/${id}/publish`);
  },

  close: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.scm.post(`/inquiries/${id}/close`);
  },

  cancel: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.scm.post(`/inquiries/${id}/cancel`);
  },
};

/** createCrudPageAdapter 要求 delete 存在；旧代码里有叫 remove 的写法，保留别名 */
export const purchaseInquiryApiCompat = {
  ...purchaseInquiryApi,
  remove: purchaseInquiryApi.delete,
};

export default purchaseInquiryApi;
