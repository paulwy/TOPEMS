import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  EightDReport,
  CreateEightDReportRequest,
  EightDReportBackend,
  UpdateEightDReportRequestBackend,
  EightDAuditLog,
  EightDAuditLogBackend,
} from './types';
import {
  adaptEightDReportToFrontend,
  adaptEightDReportToBackend,
  adaptEightDAuditLogToFrontend,
  normalizeAdapterInput,
} from './adapters';

export interface EightDApprovalPayload {
  operator: string;
  comment?: string;
}

export const eightDApi = {
  listEightDReports: async (): Promise<ApiResponse<EightDReport[]>> => {
    // 服务失败就如实失败：调用方（列表/统计卡）按 react-query 的 error 态展示重试，
    // 不能返回 success:true + 伪造报表——那会让页面把「示例 8D 单」当成真实待办处理。
    const response = await apiClient.qms.get<{ reports?: EightDReportBackend[] }>('/eightd');
    const adaptedData = (response.data?.reports || []).map(adaptEightDReportToFrontend);
    return { ...response, data: adaptedData };
  },

  getEightDReport: async (id: string): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.get<EightDReportBackend>(`/eightd/${id}`);
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  createEightDReport: async (
    data: CreateEightDReportRequest
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const backendData = adaptEightDReportToBackend(normalizeAdapterInput(data));
    const response = await apiClient.qms.post<EightDReportBackend>('/eightd', backendData);
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  updateEightDReport: async (
    id: string,
    data: Partial<CreateEightDReportRequest>
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const backendData: UpdateEightDReportRequestBackend = {
      title: data.title,
      problem_description: data.problemDescription,
      d2_problem_description: data.problemDescription,
      severity: data.severity,
      priority: data.priority,
      source: data.source,
      product_id: data.productId,
      product_name: data.productName,
      customer: data.customer,
      assignee: data.assignee,
      due_date: data.dueDate,
      d1_team: data.d1Team,
      d1_leader: data.d1Leader,
      d3_containment_action: data.d3ContainmentAction,
      d4_root_cause: data.d4RootCause,
      d4_cause_analysis: data.d4CauseAnalysis,
      d5_permanent_action: data.d5PermanentAction,
      d6_verification_result: data.d6VerificationResult ?? data.d6_verification_result_raw,
      d7_preventive_action: data.d7PreventiveAction ?? data.d7_preventive_action_raw,
      d8_congratulations: data.d8Congratulations,
    };
    const response = await apiClient.qms.put<EightDReportBackend>(`/eightd/${id}`, backendData);
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  deleteEightDReport: async (id: string): Promise<ApiResponse<boolean>> => {
    return apiClient.qms.delete<boolean>(`/eightd/${id}`);
  },

  updateD1Team: async (
    id: string,
    data: { teamLeader?: string; teamMembers?: string[]; content?: string }
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.post<EightDReportBackend>(`/eightd/${id}/d1-team`, {
      team_leader: data.teamLeader,
      team_members: data.teamMembers,
      content: data.content,
    });
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  submitD3Containment: async (
    id: string,
    data: { content: string; operator?: string }
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.post<EightDReportBackend>(
      `/eightd/${id}/d3-containment`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  submitD4RootCause: async (
    id: string,
    data: { content: string; operator?: string }
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.post<EightDReportBackend>(
      `/eightd/${id}/d4-root-cause`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  submitD5PermanentAction: async (
    id: string,
    data: { content: string; operator?: string }
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.post<EightDReportBackend>(
      `/eightd/${id}/d5-permanent-action`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  verifyD6Effectiveness: async (
    id: string,
    data: { content: string; operator?: string; isEffective: boolean }
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.post<EightDReportBackend>(`/eightd/${id}/d6-verify`, data);
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  submitD7Preventive: async (
    id: string,
    data: { content: string; operator?: string }
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.post<EightDReportBackend>(
      `/eightd/${id}/d7-preventive`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  closeEightDReport: async (
    id: string,
    data: { content?: string; operator?: string }
  ): Promise<ApiResponse<EightDReport | undefined>> => {
    const response = await apiClient.qms.post<EightDReportBackend>(`/eightd/${id}/close`, data);
    return {
      ...response,
      data: response.data ? adaptEightDReportToFrontend(response.data) : ({} as EightDReport),
    };
  },

  getEightDAuditLogs: async (id: string): Promise<ApiResponse<EightDAuditLog[]>> => {
    const response = await apiClient.qms.get<
      EightDAuditLogBackend[] | { logs?: EightDAuditLogBackend[] }
    >(`/eightd/${id}/audit-logs`);
    const raw = response.data;
    const arr = Array.isArray(raw) ? raw : (raw?.logs ?? []);
    const adaptedData = arr.map(adaptEightDAuditLogToFrontend);
    return { ...response, data: adaptedData };
  },

  // ── v74 to_bind 补绑（2026-10-29）──
  // 2026-12-08 修：后端三个审批端点都要求 EightDApprovalRequest{operator, comment?}，
  // operator 是必填字段；此前这里发空 body，serde 反序列化直接 400（点了没反应）。
  approveEightd: async (
    id: string,
    data: EightDApprovalPayload
  ): Promise<ApiResponse<EightDReport>> => {
    return apiClient.qms.post<EightDReport>(`/eightd/${id}/approve`, data);
  },

  closeEightdApproval: async (
    id: string,
    data: EightDApprovalPayload
  ): Promise<ApiResponse<EightDReport>> => {
    return apiClient.qms.post<EightDReport>(`/eightd/${id}/close-approval`, data);
  },

  cancelEightd: async (
    id: string,
    data: EightDApprovalPayload
  ): Promise<ApiResponse<EightDReport>> => {
    return apiClient.qms.post<EightDReport>(`/eightd/${id}/cancel`, data);
  },
};
