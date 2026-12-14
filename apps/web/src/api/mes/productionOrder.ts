import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  PaginationParams,
  ProductionOrder,
  CreateProductionOrderRequest,
  UpdateProductionOrderRequest,
  CreateFromErpRequest,
} from './types';

export const productionOrderApi = {
  async list(params?: PaginationParams): Promise<
    ApiResponse<{
      orders: ProductionOrder[];
      total: number;
      page: number;
      page_size: number;
    }>
  > {
    const searchParams = new URLSearchParams();
    if (params?.page) searchParams.set('page', params.page.toString());
    if (params?.page_size) searchParams.set('page_size', params.page_size.toString());
    if (params?.search) searchParams.set('search', params.search);
    if (params?.status) searchParams.set('status', params.status);

    const queryString = searchParams.toString();
    return apiClient.mes.get(`/orders${queryString ? `?${queryString}` : ''}`);
  },

  async get(id: string): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.get(`/orders/${id}`);
  },

  async create(data: CreateProductionOrderRequest): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.post('/orders', data);
  },

  async update(
    id: string,
    data: UpdateProductionOrderRequest
  ): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.put(`/orders/${id}`, data);
  },

  async delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.mes.delete(`/orders/${id}`);
  },

  async release(id: string): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.put(`/orders/${id}/release`);
  },

  async start(id: string): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.put(`/orders/${id}/start`);
  },

  async complete(id: string): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.put(`/orders/${id}/complete`);
  },

  async cancel(id: string): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.put(`/orders/${id}/cancel`);
  },

  /** 后端 PUT /orders/{id}/pause（production_order.rs），此前前端缺这对方法 */
  async pause(id: string): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.put(`/orders/${id}/pause`);
  },

  async resume(id: string): Promise<ApiResponse<ProductionOrder>> {
    return apiClient.mes.put(`/orders/${id}/resume`);
  },

  async createFromErp(data: CreateFromErpRequest): Promise<ApiResponse<ProductionOrder[]>> {
    return apiClient.mes.post('/orders/from-erp', data);
  },
};
