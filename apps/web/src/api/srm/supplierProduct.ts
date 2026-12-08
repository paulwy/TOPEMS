/**
 * SRM · 供应商产品 API 绑定
 *
 * 后端: svc/srm/src/modules/supplier_product.rs
 * 路由:
 *   GET    /supplier-products
 *   POST   /supplier-products
 *   GET    /supplier-products/{id}
 *   PUT    /supplier-products/{id}
 *   DELETE /supplier-products/{id}
 *
 * 字段名与后端实体（svc/srm/src/models/supplier_product.rs）严格一致：
 * product_no / unit_price / min_order_qty / lead_time_days / specifications。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface SupplierProduct {
  id: string;
  tenant_id?: string;
  product_no: string;
  supplier_id: string;
  supplier_name?: string | null;
  name: string;
  description?: string | null;
  category?: string | null;
  unit?: string | null;
  unit_price?: number | null;
  currency: string;
  min_order_qty?: number | null;
  lead_time_days?: number | null;
  status: string;
  specifications?: string | null;
  created_by?: string | null;
  created_at: string;
  updated_at: string;
}

/** 后端列表返回体：{ products, total, page, page_size } */
export interface SupplierProductListResult {
  products: SupplierProduct[];
  total: number;
  page: number;
  page_size: number;
}

export interface CreateSupplierProductRequest {
  product_no: string;
  supplier_id: string;
  name: string;
  description?: string;
  category?: string;
  unit?: string;
  unit_price?: number;
  currency: string;
  min_order_qty?: number;
  lead_time_days?: number;
  status: string;
  specifications?: string;
}

export interface UpdateSupplierProductRequest {
  product_no?: string;
  supplier_id?: string;
  name?: string;
  description?: string;
  category?: string;
  unit?: string;
  unit_price?: number;
  currency?: string;
  min_order_qty?: number;
  lead_time_days?: number;
  status?: string;
  specifications?: string;
}

export interface SupplierProductQuery {
  page?: number;
  page_size?: number;
  search?: string;
  status?: string;
  supplier_id?: string;
  category?: string;
}

const buildQuery = (params?: SupplierProductQuery): string => {
  if (!params) return '';
  const usp = new URLSearchParams();
  if (params.page !== undefined) usp.set('page', String(params.page));
  if (params.page_size !== undefined) usp.set('page_size', String(params.page_size));
  if (params.search) usp.set('search', params.search);
  if (params.status) usp.set('status', params.status);
  if (params.supplier_id) usp.set('supplier_id', params.supplier_id);
  if (params.category) usp.set('category', params.category);
  const qs = usp.toString();
  return qs ? `?${qs}` : '';
};

export const supplierProductApi = {
  listProducts: async (
    params?: SupplierProductQuery
  ): Promise<ApiResponse<SupplierProductListResult>> => {
    return apiClient.srm.get(`/supplier-products${buildQuery(params)}`);
  },

  listSupplierProducts: async (
    supplierId: string,
    params?: Omit<SupplierProductQuery, 'supplier_id'>
  ): Promise<ApiResponse<SupplierProductListResult>> => {
    return apiClient.srm.get(
      `/supplier-products${buildQuery({ ...params, supplier_id: supplierId })}`
    );
  },

  getProduct: async (id: string): Promise<ApiResponse<SupplierProduct>> => {
    return apiClient.srm.get(`/supplier-products/${id}`);
  },

  createProduct: async (
    data: CreateSupplierProductRequest
  ): Promise<ApiResponse<SupplierProduct>> => {
    return apiClient.srm.post('/supplier-products', data);
  },

  updateProduct: async (
    id: string,
    data: UpdateSupplierProductRequest
  ): Promise<ApiResponse<SupplierProduct>> => {
    return apiClient.srm.put(`/supplier-products/${id}`, data);
  },

  deleteProduct: async (id: string): Promise<ApiResponse<boolean>> => {
    return apiClient.srm.delete(`/supplier-products/${id}`);
  },
};

export default supplierProductApi;
