import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 后端 `modules/iam/company_scope.rs` 的 CompanyScopeRow */
export interface CompanyScope {
  company_id: string;
  company_code: string;
  company_name: string;
  /** read / write / consolidate（后端 ACCESS_LEVELS） */
  access_level: string;
}

export interface CompanyScopePayload {
  company_id: string;
  access_level: string;
}

interface CompanyScopesData {
  user_id: string;
  tenant_id: string;
  scopes: CompanyScope[];
}

const scopeParams = (tenantId?: string) =>
  tenantId ? { params: { tenant_id: tenantId } } : undefined;

/**
 * 用户 ↔ 法人主体数据范围（`/iam/users/{id}/company-scopes`）。
 * PUT 为**全量替换**，`scopes: []` 表示清空；未配置任何范围时该用户在主体端点按 fail-closed 被拒。
 */
export const companyScopeApi = {
  get: (userId: string, tenantId?: string): Promise<ApiResponse<CompanyScopesData>> => {
    return apiClient.iam.get(`/users/${userId}/company-scopes`, scopeParams(tenantId));
  },

  update: (
    userId: string,
    scopes: CompanyScopePayload[],
    tenantId?: string
  ): Promise<ApiResponse<CompanyScopesData>> => {
    return apiClient.iam.put(`/users/${userId}/company-scopes`, { scopes }, scopeParams(tenantId));
  },
};
