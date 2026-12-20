import apiClient from '../../client';
import type { ApiResponse } from '../../client';
import type {
  PaginationParams,
  Supplier,
  CreateSupplierRequest,
  UpdateSupplierRequest,
} from './types';

export const supplierApi = {
  async list(params?: PaginationParams): Promise<
    ApiResponse<{
      suppliers: Supplier[];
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

    const queryString = searchParams.toString();
    // 后端 /erp/suppliers 返回 PaginatedResponse { items, total, page, page_size, total_pages }；
    // 历史类型写的是 suppliers，这里归一两种形态，避免下拉拿到 undefined。
    const res = await apiClient.erp.get<
      | {
          suppliers?: Supplier[];
          items?: Supplier[];
          total?: number;
          page?: number;
          page_size?: number;
        }
      | Supplier[]
    >(`/suppliers${queryString ? `?${queryString}` : ''}`);
    const d = res.data as unknown;
    if (Array.isArray(d)) {
      return {
        ...res,
        data: {
          suppliers: d,
          total: d.length,
          page: params?.page ?? 1,
          page_size: params?.pageSize ?? d.length,
        },
      };
    }
    const obj =
      (d as {
        suppliers?: Supplier[];
        items?: Supplier[];
        total?: number;
        page?: number;
        page_size?: number;
      }) ?? {};
    const suppliers = obj.suppliers ?? obj.items ?? [];
    return {
      ...res,
      data: {
        suppliers,
        total: obj.total ?? suppliers.length,
        page: obj.page ?? params?.page ?? 1,
        page_size: obj.page_size ?? params?.pageSize ?? suppliers.length,
      },
    };
  },

  async get(id: string): Promise<ApiResponse<Supplier>> {
    return apiClient.erp.get(`/suppliers/${id}`);
  },

  async create(data: CreateSupplierRequest): Promise<ApiResponse<Supplier>> {
    return apiClient.erp.post('/suppliers', data);
  },

  async update(id: string, data: UpdateSupplierRequest): Promise<ApiResponse<Supplier>> {
    return apiClient.erp.put(`/suppliers/${id}`, data);
  },

  async delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.erp.delete(`/suppliers/${id}`);
  },
};
