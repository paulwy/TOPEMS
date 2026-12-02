import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  SupplierQuote,
  SupplierQuoteDetail,
  SupplierQuoteListResult,
  SupplierQuoteQueryParams,
  CreateSupplierQuoteRequest,
  UpdateSupplierQuoteRequest,
} from './types';

/**
 * 供应商报价（SCM /quotes）
 *
 * 后端：svc/scm/src/modules/price_comparison.rs
 *   GET/POST /quotes
 *   GET/PUT/DELETE /quotes/{id}
 *   POST /quotes/{id}/submit
 *
 * 报价行按询价明细行（inquiry_item_id）挂载，后端按询价数量算行小计与合计。
 */
export const supplierQuoteApi = {
  list: async (
    params?: SupplierQuoteQueryParams
  ): Promise<ApiResponse<SupplierQuoteListResult>> => {
    return apiClient.scm.get('/quotes', { params });
  },

  create: async (data: CreateSupplierQuoteRequest): Promise<ApiResponse<SupplierQuote>> => {
    return apiClient.scm.post('/quotes', data);
  },

  get: async (id: string): Promise<ApiResponse<SupplierQuoteDetail>> => {
    return apiClient.scm.get(`/quotes/${id}`);
  },

  update: async (
    id: string,
    data: UpdateSupplierQuoteRequest
  ): Promise<ApiResponse<SupplierQuote>> => {
    return apiClient.scm.put(`/quotes/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.scm.delete(`/quotes/${id}`);
  },

  submit: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.scm.post(`/quotes/${id}/submit`);
  },
};

export default supplierQuoteApi;
