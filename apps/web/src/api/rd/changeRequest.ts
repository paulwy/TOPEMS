import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * RD · 变更请求 API（svc/rd/src/modules/change_management.rs）
 *
 * 路由：
 *   GET    /change-requests                      列表（分页 + status）
 *   POST   /change-requests                      新建（status 由后端写死 submitted，tenant 从 claims 取）
 *   GET    /change-requests/{id}                 详情
 *   PUT    /change-requests/{id}                 修改（不含 status）
 *   DELETE /change-requests/{id}                 删除
 *   POST   /change-requests/{id}/transition      状态流转（body `{to}`）
 *   POST   /change-requests/{id}/change-orders   建变更单
 *   GET    /change-orders                        变更单列表
 */

export type ChangeRequestStatusValue =
  'submitted' | 'under_review' | 'approved' | 'rejected' | 'closed';

export interface ChangeRequest {
  id: string;
  tenant_id: string;
  project_id?: string | null;
  title: string;
  description?: string | null;
  change_type: string;
  priority: string;
  status: ChangeRequestStatusValue | string;
  impact_score: number;
  scope_docs: number;
  scope_phases: number;
  proposed_by?: string | null;
  created_at?: string;
  updated_at?: string;
}

export interface CreateChangeRequestRequest {
  project_id?: string;
  title: string;
  description?: string;
  change_type: string;
  priority?: string;
  scope_docs?: number;
  scope_phases?: number;
  proposed_by?: string;
}

export interface UpdateChangeRequestRequest {
  title?: string;
  description?: string;
  change_type?: string;
  priority?: string;
  scope_docs?: number;
  scope_phases?: number;
  proposed_by?: string;
}

export interface ListChangeRequestsParams {
  status?: string;
  page?: number;
  page_size?: number;
}

interface ChangeRequestListPayload {
  items?: ChangeRequest[];
  total?: number;
  page?: number;
  page_size?: number;
  total_pages?: number;
}

// ── v74 to_bind 补绑（2026-10-29）+ v118 补列表/增删改（2026-12-08）──
export const changeRequestApi = {
  listChangeRequests: async (
    params?: ListChangeRequestsParams
  ): Promise<ApiResponse<{ items: ChangeRequest[]; total: number }>> => {
    const searchParams = new URLSearchParams();
    if (params) {
      Object.entries(params).forEach(([key, value]) => {
        if (value !== undefined && value !== null && value !== '') {
          searchParams.append(key, String(value));
        }
      });
    }
    const qs = searchParams.toString();
    const res = await apiClient.rd.get<ChangeRequestListPayload>(
      `/change-requests${qs ? `?${qs}` : ''}`
    );
    return {
      ...res,
      data: {
        items: res.data?.items ?? [],
        total: res.data?.total ?? 0,
      },
    };
  },

  createChangeRequest: async (
    data: CreateChangeRequestRequest
  ): Promise<ApiResponse<ChangeRequest>> =>
    apiClient.rd.post<ChangeRequest>('/change-requests', data),

  updateChangeRequest: async (
    id: string,
    data: UpdateChangeRequestRequest
  ): Promise<ApiResponse<ChangeRequest>> =>
    apiClient.rd.put<ChangeRequest>(`/change-requests/${id}`, data),

  deleteChangeRequest: async (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.rd.delete<unknown>(`/change-requests/${id}`),

  getChangeRequest: async (id: string): Promise<ApiResponse<ChangeRequest>> => {
    return apiClient.rd.get(`/change-requests/${id}`);
  },

  transitionChangeRequest: async (
    id: string,
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.rd.post(`/change-requests/${id}/transition`, data);
  },

  createChangeOrder: async (
    id: string,
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.rd.post(`/change-requests/${id}/change-orders`, data);
  },
};

export default changeRequestApi;
