import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  Contraindication,
  ContraindicationListQueryParams,
  CreateContraindicationRequest,
  CreateHealthCheckPlanRequest,
  CreateHealthCheckRecordRequest,
  CreateHealthRecordRequest,
  HealthCheckPlan,
  HealthCheckPlanListQueryParams,
  HealthCheckRecord,
  HealthCheckRecordListQueryParams,
  HealthRecord,
  HealthRecordListQueryParams,
  PaginatedResponse,
  UpdateContraindicationRequest,
  UpdateHealthCheckPlanRequest,
  UpdateHealthCheckRecordRequest,
  UpdateHealthRecordRequest,
} from './types';

export const occupationalHealthApi = {
  listHealthRecords: async (
    params?: HealthRecordListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<HealthRecord>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.department) queryParams.append('department', params.department);
    if (params?.position) queryParams.append('position', params.position);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<HealthRecord>>(
      `/occupational-health/records?${queryParams.toString()}`
    );
  },

  getHealthRecord: async (id: string): Promise<ApiResponse<HealthRecord>> => {
    return apiClient.ehs.get<HealthRecord>(`/occupational-health/records/${id}`);
  },

  createHealthRecord: async (
    data: CreateHealthRecordRequest
  ): Promise<ApiResponse<HealthRecord>> => {
    return apiClient.ehs.post<HealthRecord>('/occupational-health/records', data);
  },

  updateHealthRecord: async (
    id: string,
    data: Partial<UpdateHealthRecordRequest>
  ): Promise<ApiResponse<HealthRecord>> => {
    return apiClient.ehs.put<HealthRecord>(`/occupational-health/records/${id}`, data);
  },

  deleteHealthRecord: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-health/records/${id}`);
  },

  listHealthCheckPlans: async (
    params?: HealthCheckPlanListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<HealthCheckPlan>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.check_type) queryParams.append('check_type', params.check_type);
    if (params?.category) queryParams.append('category', params.category);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<HealthCheckPlan>>(
      `/occupational-health/check-plans?${queryParams.toString()}`
    );
  },

  getHealthCheckPlan: async (id: string): Promise<ApiResponse<HealthCheckPlan>> => {
    return apiClient.ehs.get<HealthCheckPlan>(`/occupational-health/check-plans/${id}`);
  },

  createHealthCheckPlan: async (
    data: CreateHealthCheckPlanRequest
  ): Promise<ApiResponse<HealthCheckPlan>> => {
    // 后端 CreateExamPlanRequest 必填 title + exam_type；前端字段叫 check_type /
    // check_date，直接透传会 422 missing field `exam_type`
    const src = data as unknown as Record<string, unknown>;
    return apiClient.ehs.post<HealthCheckPlan>('/occupational-health/check-plans', {
      title: data.title,
      exam_type: (src.check_type as string | undefined) ?? (src.exam_type as string | undefined) ?? '',
      plan_date: (src.check_date as string | undefined) ?? undefined,
      end_date: data.end_date ?? undefined,
      location: data.location ?? undefined,
      hospital: data.hospital ?? undefined,
      description: data.description ?? undefined,
      organizer: (src.organizer as string | undefined) ?? undefined,
      participants_count: (src.participants_count as number | undefined) ?? undefined,
    });
  },

  updateHealthCheckPlan: async (
    id: string,
    data: Partial<UpdateHealthCheckPlanRequest>
  ): Promise<ApiResponse<HealthCheckPlan>> => {
    return apiClient.ehs.put<HealthCheckPlan>(`/occupational-health/check-plans/${id}`, data);
  },

  deleteHealthCheckPlan: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-health/check-plans/${id}`);
  },

  listHealthCheckRecords: async (
    params?: HealthCheckRecordListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<HealthCheckRecord>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.employee_id) queryParams.append('employee_id', params.employee_id);
    if (params?.check_type) queryParams.append('check_type', params.check_type);
    if (params?.status) queryParams.append('status', params.status);
    if (params?.start_date) queryParams.append('start_date', params.start_date);
    if (params?.end_date) queryParams.append('end_date', params.end_date);

    return apiClient.ehs.get<PaginatedResponse<HealthCheckRecord>>(
      `/occupational-health/check-records?${queryParams.toString()}`
    );
  },

  getHealthCheckRecord: async (id: string): Promise<ApiResponse<HealthCheckRecord>> => {
    return apiClient.ehs.get<HealthCheckRecord>(`/occupational-health/check-records/${id}`);
  },

  createHealthCheckRecord: async (
    data: CreateHealthCheckRecordRequest
  ): Promise<ApiResponse<HealthCheckRecord>> => {
    return apiClient.ehs.post<HealthCheckRecord>('/occupational-health/check-records', data);
  },

  updateHealthCheckRecord: async (
    id: string,
    data: Partial<UpdateHealthCheckRecordRequest>
  ): Promise<ApiResponse<HealthCheckRecord>> => {
    return apiClient.ehs.put<HealthCheckRecord>(`/occupational-health/check-records/${id}`, data);
  },

  deleteHealthCheckRecord: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-health/check-records/${id}`);
  },

  listContraindications: async (
    params?: ContraindicationListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<Contraindication>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.employee_id) queryParams.append('employee_id', params.employee_id);
    if (params?.status) queryParams.append('status', params.status);
    if (params?.hazard_factor) queryParams.append('hazard_factor', params.hazard_factor);

    return apiClient.ehs.get<PaginatedResponse<Contraindication>>(
      `/occupational-health/contraindications?${queryParams.toString()}`
    );
  },

  getContraindication: async (id: string): Promise<ApiResponse<Contraindication>> => {
    return apiClient.ehs.get<Contraindication>(`/occupational-health/contraindications/${id}`);
  },

  createContraindication: async (
    data: CreateContraindicationRequest
  ): Promise<ApiResponse<Contraindication>> => {
    return apiClient.ehs.post<Contraindication>('/occupational-health/contraindications', data);
  },

  updateContraindication: async (
    id: string,
    data: Partial<UpdateContraindicationRequest>
  ): Promise<ApiResponse<Contraindication>> => {
    return apiClient.ehs.put<Contraindication>(
      `/occupational-health/contraindications/${id}`,
      data
    );
  },

  deleteContraindication: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-health/contraindications/${id}`);
  },

  // ── v74 to_bind 补绑（2026-10-29）──
  updateExamPlan: async (
    id: string,
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.ehs.put<Record<string, unknown>>(
      `/occupational-health/exam-plans/${id}`,
      data
    );
  },

  updateExamRecord: async (
    id: string,
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.ehs.put<Record<string, unknown>>(
      `/occupational-health/exam-records/${id}`,
      data
    );
  },
};

export default occupationalHealthApi;
