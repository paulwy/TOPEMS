import apiClient from '../../client';
import type { ApiResponse } from '../../client';
import type { PaginationParams } from './types';

export interface FixedAsset {
  id: string;
  asset_code: string;
  asset_name: string;
  asset_type: string;
  asset_category: string;
  purchase_date?: string;
  original_value: number;
  accumulated_depreciation: number;
  net_value?: number;
  salvage_value?: number;
  expected_life?: number;
  monthly_depreciation?: number;
  depreciation_method: string;
  useful_life_months: number;
  depreciation_period?: string;
  department_id?: string;
  department_name?: string;
  location?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

interface FixedAssetListResponse {
  items: FixedAsset[];
  total: number;
}

/** 创建请求：对齐后端 `CreateFixedAssetRequest`。asset_type/asset_category 均可省，
 * 后端按 asset_category → general 回落；purchase_date 必填（表列 NOT NULL）。 */
interface CreateFixedAssetRequest {
  asset_code: string;
  asset_name: string;
  asset_type?: string;
  asset_category?: string;
  purchase_date?: string;
  original_value: number;
  salvage_value?: number;
  depreciation_method?: string;
  useful_life_months?: number;
  expected_life?: number;
  department_id?: string;
  department_name?: string;
  location?: string;
}

interface UpdateFixedAssetRequest {
  asset_name?: string;
  asset_type?: string;
  asset_category?: string;
  purchase_date?: string;
  original_value?: number;
  accumulated_depreciation?: number;
  salvage_value?: number;
  expected_life?: number;
  depreciation_method?: string;
  useful_life_months?: number;
  department_id?: string;
  department_name?: string;
  location?: string;
  status?: string;
}

/** 折旧请求：后端 `DepreciateRequest` 只接受 period(YYYY-MM) 与 asset_ids。
 * `depreciation_date` 后端从未接收，传了会被静默丢弃，故移除。 */
interface DepreciateAssetsRequest {
  asset_ids?: string[];
  period: string;
}

/** 折旧结果：与 `svc/erp/src/modules/fixed_asset.rs::depreciate_assets` 返回体一致。
 * 不 export：`@/api/erp` 的 barrel 已由 `./types` 导出同名类型，重复导出会让该名在 barrel 中不可用。 */
interface DepreciationResult {
  depreciated_count: number;
  skipped_count?: number;
  skipped_fully_depreciated?: number;
  errors: string[];
  period: string;
}

const resolvePageSize = (params?: PaginationParams): string | undefined => {
  const ps =
    (params as { pageSize?: number } | undefined)?.pageSize ??
    (params as { page_size?: number } | undefined)?.page_size;
  return ps ? ps.toString() : undefined;
};

export const fixedAssetApi = {
  async list(
    params?: PaginationParams & { asset_type?: string; department_id?: string }
  ): Promise<ApiResponse<FixedAssetListResponse>> {
    const searchParams = new URLSearchParams();
    if (params?.page) searchParams.set('page', params.page.toString());
    const ps = resolvePageSize(params);
    if (ps) searchParams.set('page_size', ps);
    if (params?.search) searchParams.set('search', params.search);
    if (params?.status) searchParams.set('status', params.status);
    if ((params as { asset_type?: string })?.asset_type)
      searchParams.set('asset_type', (params as { asset_type?: string }).asset_type as string);
    if ((params as { department_id?: string })?.department_id)
      searchParams.set(
        'department_id',
        (params as { department_id?: string }).department_id as string
      );

    const queryString = searchParams.toString();
    return apiClient.erp.get<FixedAssetListResponse>(
      `/fixed-assets${queryString ? `?${queryString}` : ''}`
    );
  },

  async get(id: string): Promise<ApiResponse<FixedAsset>> {
    return apiClient.erp.get<FixedAsset>(`/fixed-assets/${id}`);
  },

  async create(
    data: Partial<FixedAsset> | CreateFixedAssetRequest
  ): Promise<ApiResponse<FixedAsset>> {
    return apiClient.erp.post<FixedAsset>('/fixed-assets', data);
  },

  async update(
    id: string,
    data: Partial<FixedAsset> | UpdateFixedAssetRequest
  ): Promise<ApiResponse<FixedAsset>> {
    return apiClient.erp.put<FixedAsset>(`/fixed-assets/${id}`, data);
  },

  async remove(id: string): Promise<ApiResponse<string>> {
    return apiClient.erp.delete<string>(`/fixed-assets/${id}`);
  },
  async delete(id: string): Promise<ApiResponse<string>> {
    return this.remove(id);
  },

  async depreciate(data: DepreciateAssetsRequest): Promise<ApiResponse<DepreciationResult>> {
    return apiClient.erp.post<DepreciationResult>('/fixed-assets/depreciate', data);
  },
};
