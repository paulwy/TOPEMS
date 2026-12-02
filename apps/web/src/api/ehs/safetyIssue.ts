import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  CreateRectificationRequest,
  CreateSafetyIssueRequest,
  CreateVerificationRequest,
  ListQueryParams,
  PaginatedResponse,
  Rectification,
  SafetyIssue,
  SafetyIssueDetail,
  UpdateRectificationRequest,
  Verification,
} from './types';

export const safetyIssueApi = {
  listSafetyIssues: async (
    params?: ListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<SafetyIssue>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<SafetyIssue>>(`/issues?${queryParams.toString()}`);
  },

  getSafetyIssue: async (id: string): Promise<ApiResponse<SafetyIssueDetail>> => {
    return apiClient.ehs.get<SafetyIssueDetail>(`/issues/${id}`);
  },

  createSafetyIssue: async (data: CreateSafetyIssueRequest): Promise<ApiResponse<SafetyIssue>> => {
    // 后端 /issues 的 CreateSafetyHazardRequest 主字段叫 name（必填），
    // 前端表单叫 title；source 后端没有该列。原样透传会 422 missing field `name`
    const src = data as unknown as Record<string, unknown>;
    return apiClient.ehs.post<SafetyIssue>('/issues', {
      hazard_no: (src.hazard_no as string | undefined) ?? undefined,
      name: data.title,
      category: data.category,
      level: data.level,
      description: data.description ?? undefined,
      location: data.location ?? undefined,
      status: (src.status as string | undefined) ?? undefined,
      reported_by: (src.reported_by as string | undefined) ?? undefined,
    });
  },

  updateSafetyIssue: async (
    id: string,
    data: Partial<CreateSafetyIssueRequest>
  ): Promise<ApiResponse<SafetyIssue>> => {
    return apiClient.ehs.put<SafetyIssue>(`/issues/${id}`, data);
  },

  deleteSafetyIssue: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/issues/${id}`);
  },

  startRectification: async (
    issueId: string,
    data: CreateRectificationRequest
  ): Promise<ApiResponse<Rectification>> => {
    return apiClient.ehs.post<Rectification>(`/issues/${issueId}/rectification`, data);
  },

  updateRectification: async (
    issueId: string,
    data: UpdateRectificationRequest
  ): Promise<ApiResponse<Rectification>> => {
    return apiClient.ehs.put<Rectification>(`/issues/${issueId}/rectification`, data);
  },

  submitRectification: async (issueId: string): Promise<ApiResponse<Rectification>> => {
    return apiClient.ehs.post<Rectification>(`/issues/${issueId}/rectification/submit`, {});
  },

  verifySafetyIssue: async (
    issueId: string,
    data: CreateVerificationRequest
  ): Promise<ApiResponse<Verification>> => {
    return apiClient.ehs.post<Verification>(`/issues/${issueId}/verification`, data);
  },

  closeSafetyIssue: async (id: string): Promise<ApiResponse<SafetyIssue>> => {
    return apiClient.ehs.post<SafetyIssue>(`/issues/${id}/close`, {});
  },
};

export default safetyIssueApi;
