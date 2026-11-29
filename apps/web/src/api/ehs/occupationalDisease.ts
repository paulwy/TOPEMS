import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  CreateHazardDetectionRecordRequest,
  CreateHazardFactorRequest,
  CreateOccupationalDiseaseCaseRequest,
  CreateProtectionMeasureRequest,
  HazardDetectionRecord,
  HazardDetectionRecordListQueryParams,
  HazardFactor,
  HazardFactorListQueryParams,
  OccupationalDiseaseCase,
  OccupationalDiseaseCaseListQueryParams,
  PaginatedResponse,
  ProtectionMeasure,
  ProtectionMeasureListQueryParams,
  UpdateHazardDetectionRecordRequest,
  UpdateHazardFactorRequest,
  UpdateOccupationalDiseaseCaseRequest,
  UpdateProtectionMeasureRequest,
} from './types';

/** 表单里的"多个值"输入框是单行文本，这里按中英文逗号/分号/换行拆成数组。 */
function toStrArray(v: unknown): string[] {
  if (Array.isArray(v)) {
    return v.map((x) => String(x)).filter((x) => x.trim().length > 0);
  }
  if (typeof v === 'string') {
    return v
      .split(/[,，;；\n]/)
      .map((x) => x.trim())
      .filter(Boolean);
  }
  return [];
}

/**
 * 提交前整理 payload：
 * - 数组列（sources / affected_positions / related_factors / related_positions）从文本拆成数组；
 * - 数字列空串转 null，避免后端 Option<i32> 反序列化失败（「expected i32」422）。
 */
function normalizeOdsPayload<T extends Record<string, unknown>>(
  payload: T,
  arrayKeys: string[],
  numberKeys: string[] = []
): T {
  const out: Record<string, unknown> = { ...payload };
  for (const key of arrayKeys) {
    if (key in out) out[key] = toStrArray(out[key]);
  }
  for (const key of numberKeys) {
    if (out[key] === '' || out[key] === undefined) out[key] = null;
    else if (typeof out[key] === 'string') out[key] = Number(out[key]);
  }
  return out as T;
}

export const occupationalDiseaseApi = {
  listHazardFactors: async (
    params?: HazardFactorListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<HazardFactor>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.keyword) queryParams.append('keyword', params.keyword);
    if (params?.search) queryParams.append('keyword', params.search);
    if (params?.factor_type) queryParams.append('factor_type', params.factor_type);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<HazardFactor>>(
      `/occupational-diseases/factors?${queryParams.toString()}`
    );
  },

  getHazardFactor: async (id: string): Promise<ApiResponse<HazardFactor>> => {
    return apiClient.ehs.get<HazardFactor>(`/occupational-diseases/factors/${id}`);
  },

  createHazardFactor: async (
    data: CreateHazardFactorRequest
  ): Promise<ApiResponse<HazardFactor>> => {
    return apiClient.ehs.post<HazardFactor>(
      '/occupational-diseases/factors',
      normalizeOdsPayload(
        data as unknown as Record<string, unknown>,
        ['sources', 'affected_positions'],
        ['affected_count']
      )
    );
  },

  updateHazardFactor: async (
    id: string,
    data: Partial<UpdateHazardFactorRequest>
  ): Promise<ApiResponse<HazardFactor>> => {
    return apiClient.ehs.put<HazardFactor>(
      `/occupational-diseases/factors/${id}`,
      normalizeOdsPayload(
        data as unknown as Record<string, unknown>,
        ['sources', 'affected_positions'],
        ['affected_count']
      )
    );
  },

  deleteHazardFactor: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-diseases/factors/${id}`);
  },

  listHazardDetectionRecords: async (
    params?: HazardDetectionRecordListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<HazardDetectionRecord>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.keyword) queryParams.append('keyword', params.keyword);
    if (params?.search) queryParams.append('keyword', params.search);
    if (params?.factor_id) queryParams.append('factor_id', params.factor_id);
    if (params?.result) queryParams.append('result', params.result);
    if (params?.start_date) queryParams.append('start_date', params.start_date);
    if (params?.end_date) queryParams.append('end_date', params.end_date);

    return apiClient.ehs.get<PaginatedResponse<HazardDetectionRecord>>(
      `/occupational-diseases/detection-records?${queryParams.toString()}`
    );
  },

  getHazardDetectionRecord: async (id: string): Promise<ApiResponse<HazardDetectionRecord>> => {
    return apiClient.ehs.get<HazardDetectionRecord>(
      `/occupational-diseases/detection-records/${id}`
    );
  },

  createHazardDetectionRecord: async (
    data: CreateHazardDetectionRecordRequest
  ): Promise<ApiResponse<HazardDetectionRecord>> => {
    return apiClient.ehs.post<HazardDetectionRecord>(
      '/occupational-diseases/detection-records',
      data
    );
  },

  updateHazardDetectionRecord: async (
    id: string,
    data: Partial<UpdateHazardDetectionRecordRequest>
  ): Promise<ApiResponse<HazardDetectionRecord>> => {
    return apiClient.ehs.put<HazardDetectionRecord>(
      `/occupational-diseases/detection-records/${id}`,
      data
    );
  },

  deleteHazardDetectionRecord: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-diseases/detection-records/${id}`);
  },

  listOccupationalDiseaseCases: async (
    params?: OccupationalDiseaseCaseListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<OccupationalDiseaseCase>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.employee_id) queryParams.append('employee_id', params.employee_id);
    if (params?.disease_type) queryParams.append('disease_type', params.disease_type);
    if (params?.status) queryParams.append('status', params.status);
    if (params?.severity) queryParams.append('severity', params.severity);

    return apiClient.ehs.get<PaginatedResponse<OccupationalDiseaseCase>>(
      `/occupational-diseases/cases?${queryParams.toString()}`
    );
  },

  getOccupationalDiseaseCase: async (id: string): Promise<ApiResponse<OccupationalDiseaseCase>> => {
    return apiClient.ehs.get<OccupationalDiseaseCase>(`/occupational-diseases/cases/${id}`);
  },

  createOccupationalDiseaseCase: async (
    data: CreateOccupationalDiseaseCaseRequest
  ): Promise<ApiResponse<OccupationalDiseaseCase>> => {
    return apiClient.ehs.post<OccupationalDiseaseCase>('/occupational-diseases/cases', data);
  },

  updateOccupationalDiseaseCase: async (
    id: string,
    data: Partial<UpdateOccupationalDiseaseCaseRequest>
  ): Promise<ApiResponse<OccupationalDiseaseCase>> => {
    return apiClient.ehs.put<OccupationalDiseaseCase>(`/occupational-diseases/cases/${id}`, data);
  },

  deleteOccupationalDiseaseCase: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-diseases/cases/${id}`);
  },

  listProtectionMeasures: async (
    params?: ProtectionMeasureListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<ProtectionMeasure>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.keyword) queryParams.append('keyword', params.keyword);
    if (params?.search) queryParams.append('keyword', params.search);
    if (params?.measure_type) queryParams.append('measure_type', params.measure_type);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<ProtectionMeasure>>(
      `/occupational-diseases/protection-measures?${queryParams.toString()}`
    );
  },

  getProtectionMeasure: async (id: string): Promise<ApiResponse<ProtectionMeasure>> => {
    return apiClient.ehs.get<ProtectionMeasure>(`/occupational-diseases/protection-measures/${id}`);
  },

  createProtectionMeasure: async (
    data: CreateProtectionMeasureRequest
  ): Promise<ApiResponse<ProtectionMeasure>> => {
    return apiClient.ehs.post<ProtectionMeasure>(
      '/occupational-diseases/protection-measures',
      normalizeOdsPayload(data as unknown as Record<string, unknown>, [
        'related_factors',
        'related_positions',
      ])
    );
  },

  updateProtectionMeasure: async (
    id: string,
    data: Partial<UpdateProtectionMeasureRequest>
  ): Promise<ApiResponse<ProtectionMeasure>> => {
    return apiClient.ehs.put<ProtectionMeasure>(
      `/occupational-diseases/protection-measures/${id}`,
      normalizeOdsPayload(data as unknown as Record<string, unknown>, [
        'related_factors',
        'related_positions',
      ])
    );
  },

  deleteProtectionMeasure: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-diseases/protection-measures/${id}`);
  },

  // ── v74 to_bind 补绑（2026-10-29）──
  createDiseaseCase: async (
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.ehs.post<Record<string, unknown>>('/occupational-diseases/cases', data);
  },

  deleteDiseaseCase: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/occupational-diseases/cases/${id}`);
  },
};

export default occupationalDiseaseApi;
