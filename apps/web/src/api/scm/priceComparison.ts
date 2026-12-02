import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  PriceComparison,
  PriceComparisonDetail,
  PriceComparisonCandidatesResult,
  CreatePriceComparisonRequest,
  UpdatePriceComparisonRequest,
  PriceComparisonQueryParams,
  SupplierQuote,
  SupplierQuoteDetail,
  CreateSupplierQuoteRequest,
  PriceComparisonResult,
} from './types';

export const priceComparisonApi = {
  list: async (
    params?: PriceComparisonQueryParams
  ): Promise<ApiResponse<PaginatedResponse<PriceComparison>>> => {
    return apiClient.scm.get('/comparisons', { params });
  },

  /** T49：创建后后端直接返回平铺详情（含 items 与排名） */
  create: async (
    data: CreatePriceComparisonRequest
  ): Promise<ApiResponse<PriceComparisonDetail>> => {
    return apiClient.scm.post('/comparisons', data);
  },

  get: async (id: string): Promise<ApiResponse<PriceComparisonDetail>> => {
    return apiClient.scm.get(`/comparisons/${id}`);
  },

  /** T49：按询价单拉候选报价，后端自动算价格分/交付分 */
  candidates: async (
    inquiryId: string
  ): Promise<ApiResponse<PriceComparisonCandidatesResult>> => {
    return apiClient.scm.get('/comparisons/candidates', { params: { inquiry_id: inquiryId } });
  },

  update: async (
    id: string,
    data: UpdatePriceComparisonRequest
  ): Promise<ApiResponse<PriceComparison>> => {
    return apiClient.scm.put(`/comparisons/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.scm.delete(`/comparisons/${id}`);
  },

  approve: async (id: string): Promise<ApiResponse<PriceComparison>> => {
    return apiClient.scm.post(`/comparisons/${id}/approve`);
  },

  result: async (id: string): Promise<ApiResponse<PriceComparisonResult>> => {
    return apiClient.scm.get(`/comparisons/${id}`);
  },

  /** 按询价单取报价（后端 /quotes?inquiry_id=...，返回 {quotes,total}） */
  quotes: async (
    inquiryId: string
  ): Promise<ApiResponse<{ quotes: SupplierQuote[]; total: number }>> => {
    return apiClient.scm.get('/quotes', { params: { inquiry_id: inquiryId } });
  },

  createQuote: async (data: CreateSupplierQuoteRequest): Promise<ApiResponse<SupplierQuote>> => {
    return apiClient.scm.post('/quotes', data);
  },

  getQuote: async (id: string): Promise<ApiResponse<SupplierQuoteDetail>> => {
    return apiClient.scm.get(`/quotes/${id}`);
  },

  updateQuote: async (
    id: string,
    data: CreateSupplierQuoteRequest
  ): Promise<ApiResponse<SupplierQuote>> => {
    return apiClient.scm.put(`/quotes/${id}`, data);
  },

  submitQuote: async (id: string): Promise<ApiResponse<SupplierQuote>> => {
    return apiClient.scm.post(`/quotes/${id}/submit`);
  },

  deleteQuote: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.scm.delete(`/quotes/${id}`);
  },
};
