import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  CreateInquiryOrderResult,
  InquiryAwardInfo,
  InquiryOrderListResult,
  InquiryQuoteComparison,
  InquirySupplier,
  InquirySupplierListResult,
  InviteInquirySuppliersRequest,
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
 *   GET/POST /inquiries/{id}/suppliers
 *   DELETE /inquiries/{id}/suppliers/{linkId}
 *   GET  /inquiries/{id}/quote-comparison
 *   POST/DELETE /inquiries/{id}/award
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

  /** 受邀供应商名单（含已报价推导） */
  listSuppliers: async (id: string): Promise<ApiResponse<InquirySupplierListResult>> => {
    return apiClient.scm.get(`/inquiries/${id}/suppliers`);
  },

  /** 邀请供应商参与报价，仅草稿询价可改 */
  inviteSuppliers: async (
    id: string,
    data: InviteInquirySuppliersRequest
  ): Promise<ApiResponse<{ inquiryId: string; invitedCount: number }>> => {
    return apiClient.scm.post(`/inquiries/${id}/suppliers`, data);
  },

  /** 报价对比矩阵（只有已提交报价参与最低价判定） */
  quoteComparison: async (id: string): Promise<ApiResponse<InquiryQuoteComparison>> => {
    return apiClient.scm.get(`/inquiries/${id}/quote-comparison`);
  },

  /** 定标：把某张已提交报价设为中标，询价单转 completed */
  awardQuote: async (
    id: string,
    quoteId: string,
    overrideReason?: string
  ): Promise<
    ApiResponse<{ inquiryId: string; status: string; award: InquiryAwardInfo | null }>
  > => {
    return apiClient.scm.post(`/inquiries/${id}/award`, {
      quoteId,
      ...(overrideReason ? { overrideReason } : {}),
    });
  },

  /** 撤销定标：询价单回 active，名单按有无报价恢复 */
  revokeAward: async (
    id: string
  ): Promise<ApiResponse<{ inquiryId: string; status: string; award: null }>> => {
    return apiClient.scm.delete(`/inquiries/${id}/award`);
  },

  /** 由定标结果生成采购订单（同一询价只落一张有效单，重复调用返回既有单） */
  createOrder: async (
    id: string,
    data?: { expectedDate?: string; remarks?: string }
  ): Promise<ApiResponse<CreateInquiryOrderResult>> => {
    return apiClient.scm.post(`/inquiries/${id}/create-order`, data ?? {});
  },

  /** 该询价单已生成的采购订单 */
  listOrders: async (id: string): Promise<ApiResponse<InquiryOrderListResult>> => {
    return apiClient.scm.get(`/inquiries/${id}/orders`);
  },

  /** 撤销邀请 */
  removeSupplier: async (
    id: string,
    linkId: string
  ): Promise<ApiResponse<{ inquiryId: string; invitedCount: number }>> => {
    return apiClient.scm.delete(`/inquiries/${id}/suppliers/${linkId}`);
  },
};

/** createCrudPageAdapter 要求 delete 存在；旧代码里有叫 remove 的写法，保留别名 */
export const purchaseInquiryApiCompat = {
  ...purchaseInquiryApi,
  remove: purchaseInquiryApi.delete,
};

export default purchaseInquiryApi;
