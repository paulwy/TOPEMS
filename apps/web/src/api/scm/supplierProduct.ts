import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';

/** T47：供应商-物料供应关系（供应能力主数据） */
export interface SupplierProduct {
  id: string;
  product_no: string;
  supplier_id?: string | null;
  supplier_no?: string | null;
  supplier_name?: string | null;
  name: string;
  description?: string | null;
  category?: string | null;
  unit?: string | null;
  /** 金额：后端 numeric → Decimal，出网为字符串 */
  unit_price?: string | null;
  currency: string;
  min_order_qty?: number | null;
  lead_time_days?: number | null;
  priority: number;
  status: string;
  specifications?: string | null;
  material_code?: string | null;
  created_at: string;
  updated_at: string;
}

export interface SupplierProductQueryParams {
  page?: number;
  page_size?: number;
  supplier_id?: string;
  status?: string;
  search?: string;
}

export interface CreateSupplierProductRequest {
  product_no?: string;
  supplier_id: string;
  name: string;
  material_code?: string;
  description?: string;
  category?: string;
  unit?: string;
  unit_price?: string;
  currency?: string;
  min_order_qty?: number;
  lead_time_days?: number;
  priority?: number;
  status?: string;
  specifications?: string;
}

export type UpdateSupplierProductRequest = Partial<CreateSupplierProductRequest>;

export const supplierProductApi = {
  list: async (
    params?: SupplierProductQueryParams
  ): Promise<ApiResponse<PaginatedResponse<SupplierProduct>>> => {
    return apiClient.scm.get('/supplier-materials', { params });
  },

  create: async (data: CreateSupplierProductRequest): Promise<ApiResponse<SupplierProduct>> => {
    return apiClient.scm.post('/supplier-materials', data);
  },

  get: async (id: string): Promise<ApiResponse<SupplierProduct>> => {
    return apiClient.scm.get(`/supplier-materials/${id}`);
  },

  update: async (
    id: string,
    data: UpdateSupplierProductRequest
  ): Promise<ApiResponse<SupplierProduct>> => {
    return apiClient.scm.put(`/supplier-materials/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.scm.delete(`/supplier-materials/${id}`);
  },
};
