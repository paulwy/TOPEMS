import apiClient from '../../client';
import type { ApiResponse } from '../../client';
import type {
  PaginationParams,
  Customer,
  CreateCustomerRequest,
  UpdateCustomerRequest,
} from './types';

export const customerApi = {
  async list(params?: PaginationParams): Promise<
    ApiResponse<{
      customers: Customer[];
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
    if (params?.category) searchParams.set('category', params.category);
    if (params?.industry) searchParams.set('industry', params.industry);

    const queryString = searchParams.toString();
    // 后端 /erp/customers 返回 PaginatedResponse { items, total, page, page_size, total_pages }；
    // 历史类型写的是 customers，这里归一两种形态，避免下拉拿到 undefined。
    const res = await apiClient.erp.get<
      | {
          customers?: Customer[];
          items?: Customer[];
          total?: number;
          page?: number;
          page_size?: number;
        }
      | Customer[]
    >(`/customers${queryString ? `?${queryString}` : ''}`);
    const d = res.data as unknown;
    if (Array.isArray(d)) {
      return {
        ...res,
        data: {
          customers: d,
          total: d.length,
          page: params?.page ?? 1,
          page_size: params?.pageSize ?? d.length,
        },
      };
    }
    const obj = d as {
      customers?: Customer[];
      items?: Customer[];
      total?: number;
      page?: number;
      page_size?: number;
    };
    const customers = obj?.customers ?? obj?.items ?? [];
    return {
      ...res,
      data: {
        customers,
        total: obj?.total ?? customers.length,
        page: obj?.page ?? params?.page ?? 1,
        page_size: obj?.page_size ?? params?.pageSize ?? customers.length,
      },
    };
  },

  async get(id: string): Promise<ApiResponse<Customer>> {
    return apiClient.erp.get(`/customers/${id}`);
  },

  async create(data: CreateCustomerRequest): Promise<ApiResponse<Customer>> {
    return apiClient.erp.post('/customers', data);
  },

  async update(id: string, data: UpdateCustomerRequest): Promise<ApiResponse<Customer>> {
    return apiClient.erp.put(`/customers/${id}`, data);
  },

  async delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.erp.delete(`/customers/${id}`);
  },
};
