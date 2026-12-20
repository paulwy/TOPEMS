import apiClient from '../../client';
import type { ApiResponse } from '../../client';
import type {
  PaginationParams,
  PurchaseOrder,
  CreatePurchaseOrderRequest,
  UpdatePurchaseOrderRequest,
} from './types';

export const purchaseOrderApi = {
  async list(params?: PaginationParams): Promise<
    ApiResponse<{
      orders: PurchaseOrder[];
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
    // 后端 /erp/purchase-orders 返回 PaginatedResponse { items, total, page, page_size, total_pages }；
    // 历史类型写的是 orders，这里归一两种形态（裸数组也兼容），避免列表恒空。
    const res = await apiClient.erp.get<
      | {
          orders?: PurchaseOrder[];
          items?: PurchaseOrder[];
          total?: number;
          page?: number;
          page_size?: number;
        }
      | PurchaseOrder[]
    >(`/purchase-orders${queryString ? `?${queryString}` : ''}`);
    const d = res.data as unknown;
    if (Array.isArray(d)) {
      return {
        ...res,
        data: {
          orders: d,
          total: d.length,
          page: params?.page ?? 1,
          page_size: params?.pageSize ?? d.length,
        },
      };
    }
    const obj =
      (d as {
        orders?: PurchaseOrder[];
        items?: PurchaseOrder[];
        total?: number;
        page?: number;
        page_size?: number;
      }) ?? {};
    const orders = obj.orders ?? obj.items ?? [];
    return {
      ...res,
      data: {
        orders,
        total: obj.total ?? orders.length,
        page: obj.page ?? params?.page ?? 1,
        page_size: obj.page_size ?? params?.pageSize ?? orders.length,
      },
    };
  },

  async get(id: string): Promise<ApiResponse<PurchaseOrder>> {
    return apiClient.erp.get(`/purchase-orders/${id}`);
  },

  async create(data: CreatePurchaseOrderRequest): Promise<ApiResponse<PurchaseOrder>> {
    return apiClient.erp.post('/purchase-orders', data);
  },

  async update(id: string, data: UpdatePurchaseOrderRequest): Promise<ApiResponse<PurchaseOrder>> {
    return apiClient.erp.put(`/purchase-orders/${id}`, data);
  },

  async delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.erp.delete(`/purchase-orders/${id}`);
  },

  async approve(id: string): Promise<ApiResponse<PurchaseOrder>> {
    return apiClient.erp.put(`/purchase-orders/${id}/approve`);
  },

  async cancel(id: string): Promise<ApiResponse<PurchaseOrder>> {
    return apiClient.erp.put(`/purchase-orders/${id}/cancel`);
  },
};
