import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { PaginationParams, PaginatedResult } from '@/api/erp/types';

/**
 * 资产分类管理（表 erp.asset_categories）
 * 后端已实现完整 CRUD（svc/erp/src/modules/asset_category.rs，挂载路由 /erp/asset-categories），
 * 下方 5 个方法契约 list/get/create/update/delete 与后端一一对应；
 * 响应层将 parent_id 映射为驼峰 parentId。
 */
export interface AssetCategory {
  id: string;
  name: string;
  code: string;
  parentId?: string;
  description?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateAssetCategoryRequest {
  name: string;
  code: string;
  parentId?: string;
  description?: string;
  status?: string;
}

/**
 * 编辑请求：parentId 三态与后端一致
 * - 不传：保持原上级
 * - null / '': 清空上级（移回根节点）
 * - UUID 字符串：改挂到该上级
 */
interface UpdateAssetCategoryRequest {
  name?: string;
  code?: string;
  parentId?: string | null;
  description?: string;
  status?: string;
}

/** 列表参数：parentId 命中后端子树筛选（返回该节点及其全部后代） */
export interface AssetCategoryListParams extends PaginationParams {
  parentId?: string;
}

export const assetCategoryApi = {
  list: async (
    params?: AssetCategoryListParams
  ): Promise<ApiResponse<PaginatedResult<AssetCategory>>> => {
    const searchParams = new URLSearchParams();
    if (params?.page) searchParams.set('page', params.page.toString());
    if (params?.page_size) searchParams.set('page_size', params.page_size.toString());
    if (params?.search) searchParams.set('search', params.search);
    if (params?.status) searchParams.set('status', params.status);
    if (params?.parentId) searchParams.set('parent_id', params.parentId);

    const queryString = searchParams.toString();
    return apiClient.erp.get<PaginatedResult<AssetCategory>>(
      `/asset-categories${queryString ? `?${queryString}` : ''}`
    );
  },

  listAll: async (pageSize = 100): Promise<AssetCategory[]> => {
    const all: AssetCategory[] = [];
    let page = 1;
    let total: number | undefined;

    while (true) {
      const response = await assetCategoryApi.list({
        page,
        page_size: pageSize,
      } as PaginationParams);
      const items = response.data?.items ?? [];
      all.push(...items);
      total = response.data?.total;

      if (
        items.length === 0 ||
        items.length < pageSize ||
        (typeof total === 'number' && all.length >= total)
      ) {
        break;
      }

      page += 1;
    }

    return all;
  },

  get: async (id: string): Promise<ApiResponse<AssetCategory>> => {
    return apiClient.erp.get<AssetCategory>(`/asset-categories/${id}`);
  },

  create: async (data: CreateAssetCategoryRequest): Promise<ApiResponse<AssetCategory>> => {
    return apiClient.erp.post<AssetCategory>('/asset-categories', data);
  },

  update: async (
    id: string,
    data: UpdateAssetCategoryRequest
  ): Promise<ApiResponse<AssetCategory>> => {
    return apiClient.erp.put<AssetCategory>(`/asset-categories/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.erp.delete<string>(`/asset-categories/${id}`);
  },
};

export default assetCategoryApi;
