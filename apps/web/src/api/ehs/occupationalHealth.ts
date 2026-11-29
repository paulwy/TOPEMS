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


/**
 * 体检记录表单把「异常项目」做成一段文本，库表是 jsonb 数组。
 * 这里统一拆成数组，避免整段字符串被当成单个异常项。
 */
function normalizeExamRecordPayload<T extends object>(data: T): T {
  const src = { ...data } as Record<string, unknown>;
  const raw = src.abnormal_items;
  if (typeof raw === 'string') {
    const items = raw
      .split(/[,，;；\n]/)
      .map((v) => v.trim())
      .filter(Boolean);
    src.abnormal_items = items;
  }
  return src as T;
}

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
    const keyword = params?.keyword ?? params?.search;
    if (keyword) queryParams.append('keyword', keyword);
    if (params?.exam_type) queryParams.append('exam_type', params.exam_type);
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
    return apiClient.ehs.post<HealthCheckPlan>('/occupational-health/check-plans', data);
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
    const keyword = params?.keyword ?? params?.search;
    if (keyword) queryParams.append('keyword', keyword);
    if (params?.employee_id) queryParams.append('employee_id', params.employee_id);
    if (params?.plan_id) queryParams.append('plan_id', params.plan_id);
    if (params?.exam_type) queryParams.append('exam_type', params.exam_type);
    if (params?.status) queryParams.append('status', params.status);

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
    return apiClient.ehs.post<HealthCheckRecord>(
      '/occupational-health/check-records',
      normalizeExamRecordPayload(data)
    );
  },

  updateHealthCheckRecord: async (
    id: string,
    data: Partial<UpdateHealthCheckRecordRequest>
  ): Promise<ApiResponse<HealthCheckRecord>> => {
    return apiClient.ehs.put<HealthCheckRecord>(
      `/occupational-health/check-records/${id}`,
      normalizeExamRecordPayload(data)
    );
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
    const keyword = params?.keyword ?? params?.search;
    if (keyword) queryParams.append('keyword', keyword);
    if (params?.employee_id) queryParams.append('employee_id', params.employee_id);
    if (params?.status) queryParams.append('status', params.status);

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

};

export default occupationalHealthApi;
