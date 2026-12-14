/**
 * ERP · 公司作用域参数（svc/erp/src/modules/settings.rs:57）
 *
 * 路由：
 *   GET    /system/company-settings           列表（本司覆盖 + 集团母版 + 平台默认三层）
 *   PUT    /system/company-settings           批量保存（body `{settings: {key: "value"}}`）
 *   GET    /system/company-settings/{key}     单键读取
 *   PUT    /system/company-settings/{key}     单键保存（body `{value, description?, category?}`）
 *   DELETE /system/company-settings/{key}     删除本司覆盖行（回退上级）
 *
 * 注意：这组接口要求公司上下文（后端 `require_company_context` 缺失时 400 fail-closed）。
 * 前端不注入 x-company-id，依赖后端按「用户默认公司 / 唯一成员」兜底。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

/** `company` = 本司覆盖行（可写）；`master` / `platform` = 只读上级行 */
export type CompanySettingSource = 'company' | 'master' | 'platform';

export interface CompanySettingItem {
  key: string;
  value?: string | null;
  description?: string | null;
  category?: string | null;
  source: CompanySettingSource | string;
}

export interface CompanySettingUpdateBody {
  value: string;
  description?: string;
  category?: string;
}

export const companySettingsApi = {
  listCompanySettings: async (params?: {
    category?: string;
    search?: string;
  }): Promise<ApiResponse<CompanySettingItem[]>> => {
    const qs = new URLSearchParams();
    if (params?.category) qs.append('category', params.category);
    if (params?.search) qs.append('search', params.search);
    const suffix = qs.toString();
    return apiClient.erp.get<CompanySettingItem[]>(
      `/system/company-settings${suffix ? `?${suffix}` : ''}`
    );
  },

  getCompanySetting: async (key: string): Promise<ApiResponse<CompanySettingItem>> =>
    apiClient.erp.get<CompanySettingItem>(`/system/company-settings/${encodeURIComponent(key)}`),

  updateCompanySetting: async (
    key: string,
    data: CompanySettingUpdateBody
  ): Promise<ApiResponse<CompanySettingItem>> =>
    apiClient.erp.put<CompanySettingItem>(
      `/system/company-settings/${encodeURIComponent(key)}`,
      data
    ),

  /** 批量保存：只提交本司可写键 */
  batchUpdateCompanySettings: async (
    settings: Record<string, string>
  ): Promise<ApiResponse<CompanySettingItem[]>> =>
    apiClient.erp.put<CompanySettingItem[]>('/system/company-settings', { settings }),

  deleteCompanySetting: async (key: string): Promise<ApiResponse<CompanySettingItem>> =>
    apiClient.erp.delete<CompanySettingItem>(`/system/company-settings/${encodeURIComponent(key)}`),
};

export default companySettingsApi;
