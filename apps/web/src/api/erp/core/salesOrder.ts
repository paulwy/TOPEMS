import apiClient from '../../client';
import type { ApiResponse } from '../../client';
import type {
  PaginationParams,
  SalesOrder,
  SalesOrderStats,
  CreateSalesOrderRequest,
  UpdateSalesOrderRequest,
} from './types';

type SalesOrderListData = {
  orders?: SalesOrder[];
  items?: SalesOrder[];
  total?: number;
  page?: number;
  page_size?: number;
};

export const salesOrderApi = {
  async list(params?: PaginationParams): Promise<
    ApiResponse<{
      orders: SalesOrder[];
      total: number;
      page: number;
      page_size: number;
    }>
  > {
    const searchParams = new URLSearchParams();
    if (params?.page) searchParams.set('page', params.page.toString());
    if (params?.pageSize) searchParams.set('page_size', params.pageSize.toString());
    if (params?.search) searchParams.set('search', params.search);
    if (params?.status) searchParams.set('status', params.status);

    const queryString = searchParams.toString();
    const response = await apiClient.erp.get<SalesOrderListData>(
      `/sales-orders${queryString ? `?${queryString}` : ''}`
    );

    const data = response.data ?? {};
    const orders = data.orders ?? data.items ?? [];

    return {
      ...response,
      data: {
        ...data,
        orders,
        total: data.total ?? orders.length,
        page: data.page ?? params?.page ?? 1,
        page_size: data.page_size ?? params?.pageSize ?? 10,
      },
    };
  },

  /** 服务端统计：总单数 / 按状态分布 / 各阶段金额（GET /erp/sales-orders/stats） */
  async stats(): Promise<ApiResponse<SalesOrderStats>> {
    return apiClient.erp.get('/sales-orders/stats');
  },

  async get(id: string): Promise<ApiResponse<SalesOrder>> {
    return apiClient.erp.get(`/sales-orders/${id}`);
  },

  async create(data: CreateSalesOrderRequest): Promise<ApiResponse<SalesOrder>> {
    return apiClient.erp.post('/sales-orders', data);
  },

  async update(id: string, data: UpdateSalesOrderRequest): Promise<ApiResponse<SalesOrder>> {
    return apiClient.erp.put(`/sales-orders/${id}`, data);
  },

  async delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.erp.delete(`/sales-orders/${id}`);
  },

  async approve(id: string): Promise<ApiResponse<SalesOrder>> {
    return apiClient.erp.put(`/sales-orders/${id}/approve`);
  },

  async ship(id: string): Promise<ApiResponse<SalesOrder>> {
    return apiClient.erp.put(`/sales-orders/${id}/ship`);
  },

  async complete(id: string): Promise<ApiResponse<SalesOrder>> {
    return apiClient.erp.put(`/sales-orders/${id}/complete`);
  },

  async cancel(id: string): Promise<ApiResponse<SalesOrder>> {
    return apiClient.erp.put(`/sales-orders/${id}/cancel`);
  },
};
