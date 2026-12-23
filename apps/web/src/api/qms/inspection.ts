import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  QualityCheck,
  CreateQualityCheckRequest,
  QualityInspectionBackend,
  UpdateQualityInspectionRequestBackend,
  AssignInspectionRequestBackend,
  SubmitInspectionResultRequestBackend,
  AuditInspectionRequestBackend,
  InspectionResult,
  InspectionAudit,
  QmsPaginatedResponse,
  ReportDefectRequestBackend,
  DefectRecord,
  ApprovalRequestBackend,
} from './types';
import {
  adaptInspectionToFrontend,
  adaptInspectionToBackend,
  normalizeAdapterInput,
} from './adapters';

export const inspectionApi = {
  listChecks: async (query?: {
    page?: number;
    pageSize?: number;
    search?: string;
    type?: string;
    status?: string;
  }): Promise<ApiResponse<QualityCheck[]>> => {
    const response = await apiClient.qms.get<QmsPaginatedResponse<QualityInspectionBackend>>(
      '/checks',
      {
        params: {
          page: query?.page,
          page_size: query?.pageSize,
          search: query?.search || undefined,
          inspection_type: query?.type || undefined,
          status: query?.status || undefined,
        },
      }
    );
    const adaptedData = (response.data?.inspections || []).map(adaptInspectionToFrontend);
    return {
      ...response,
      data: adaptedData,
      total: response.data?.total,
    } as ApiResponse<QualityCheck[]> & { total?: number };
  },

  getCheck: async (id: string): Promise<ApiResponse<QualityCheck | undefined>> => {
    const response = await apiClient.qms.get<QualityInspectionBackend>(`/checks/${id}`);
    return {
      ...response,
      data: response.data ? adaptInspectionToFrontend(response.data) : ({} as QualityCheck),
    };
  },

  createCheck: async (
    data: CreateQualityCheckRequest
  ): Promise<ApiResponse<QualityCheck | undefined>> => {
    const backendData = adaptInspectionToBackend(normalizeAdapterInput(data));
    const response = await apiClient.qms.post<QualityInspectionBackend>('/checks', backendData);
    return {
      ...response,
      data: response.data ? adaptInspectionToFrontend(response.data) : ({} as QualityCheck),
    };
  },

  updateCheck: async (
    id: string,
    data: CreateQualityCheckRequest
  ): Promise<ApiResponse<QualityCheck | undefined>> => {
    const backendData: UpdateQualityInspectionRequestBackend = {
      inspection_type: data.inspection_type,
      product_name: data.product_name,
      standard_id: data.standard_id,
      quantity: data.quantity,
    };
    const response = await apiClient.qms.put<QualityInspectionBackend>(
      `/checks/${id}`,
      backendData
    );
    return {
      ...response,
      data: response.data ? adaptInspectionToFrontend(response.data) : ({} as QualityCheck),
    };
  },

  deleteCheck: async (id: string): Promise<ApiResponse<boolean>> => {
    return apiClient.qms.delete<boolean>(`/checks/${id}`);
  },

  assignCheck: async (
    id: string,
    data: AssignInspectionRequestBackend
  ): Promise<ApiResponse<QualityCheck | undefined>> => {
    const response = await apiClient.qms.post<QualityInspectionBackend>(
      `/checks/${id}/assign`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptInspectionToFrontend(response.data) : ({} as QualityCheck),
    };
  },

  submitCheckResult: async (
    id: string,
    data: SubmitInspectionResultRequestBackend
  ): Promise<ApiResponse<QualityCheck | undefined>> => {
    const response = await apiClient.qms.post<QualityInspectionBackend>(
      `/checks/${id}/submit`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptInspectionToFrontend(response.data) : ({} as QualityCheck),
    };
  },

  auditCheck: async (
    id: string,
    data: AuditInspectionRequestBackend
  ): Promise<ApiResponse<QualityCheck | undefined>> => {
    const response = await apiClient.qms.post<QualityInspectionBackend>(
      `/checks/${id}/audit`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptInspectionToFrontend(response.data) : ({} as QualityCheck),
    };
  },

  reworkCheck: async (
    id: string,
    data: AuditInspectionRequestBackend
  ): Promise<ApiResponse<QualityCheck | undefined>> => {
    const response = await apiClient.qms.post<QualityInspectionBackend>(
      `/checks/${id}/rework`,
      data
    );
    return {
      ...response,
      data: response.data ? adaptInspectionToFrontend(response.data) : ({} as QualityCheck),
    };
  },

  getCheckResults: async (id: string): Promise<ApiResponse<InspectionResult[]>> => {
    const response = await apiClient.qms.get<InspectionResult[] | { results?: InspectionResult[] }>(
      `/checks/${id}/results`
    );
    const raw = response.data;
    const arr = Array.isArray(raw) ? raw : (raw?.results ?? []);
    return { ...response, data: arr };
  },

  getCheckAudits: async (id: string): Promise<ApiResponse<InspectionAudit[]>> => {
    const response = await apiClient.qms.get<InspectionAudit[] | { audits?: InspectionAudit[] }>(
      `/checks/${id}/audits`
    );
    const raw = response.data;
    const arr = Array.isArray(raw) ? raw : (raw?.audits ?? []);
    return { ...response, data: arr };
  },

  // ── v74 to_bind 补绑（2026-10-29）──
  // 后端 approve/reject 的 body 是 ApprovalRequest{operator, comment?}，operator 必填；
  // 原来调 POST 不带 body 会被 422 拒掉。
  approveInspection: async (
    id: string,
    data: ApprovalRequestBackend
  ): Promise<ApiResponse<QualityCheck>> => {
    return apiClient.qms.post<QualityCheck>(`/checks/${id}/approve`, data);
  },

  rejectInspection: async (
    id: string,
    data: ApprovalRequestBackend
  ): Promise<ApiResponse<QualityCheck>> => {
    return apiClient.qms.post<QualityCheck>(`/checks/${id}/reject`, data);
  },

  /** 缺陷记录列表（GET /defect-records，数据源 qa_inspection_results 中不合格行） */
  listDefectRecords: async (params?: {
    page?: number;
    page_size?: number;
  }): Promise<
    ApiResponse<{ items: DefectRecord[]; total: number; page: number; page_size: number }>
  > => {
    return apiClient.qms.get('/defect-records', { params });
  },

  /** 检验过程中追加单条不合格项（POST /defect-records，不推动检验单状态） */
  reportDefect: async (
    data: ReportDefectRequestBackend
  ): Promise<ApiResponse<InspectionResult>> => {
    return apiClient.qms.post<InspectionResult>('/defect-records', data);
  },
};
