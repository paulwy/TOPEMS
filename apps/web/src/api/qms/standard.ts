import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  QualityStandard,
  CreateQualityStandardRequest,
  QualityStandardBackend,
  UpdateQualityStandardRequestBackend,
  StandardRevision,
  QmsPaginatedResponse,
} from './types';
import { adaptStandardToFrontend, adaptStandardToBackend, normalizeAdapterInput } from './adapters';

export const standardApi = {
  listStandards: async (): Promise<ApiResponse<QualityStandard[]>> => {
    const response =
      await apiClient.qms.get<QmsPaginatedResponse<QualityStandardBackend>>('/standards');
    const adaptedData = (response.data?.standards || []).map(adaptStandardToFrontend);
    return { ...response, data: adaptedData };
  },

  getStandard: async (id: string): Promise<ApiResponse<QualityStandard | undefined>> => {
    const response = await apiClient.qms.get<QualityStandardBackend>(`/standards/${id}`);
    return {
      ...response,
      data: response.data ? adaptStandardToFrontend(response.data) : ({} as QualityStandard),
    };
  },

  createStandard: async (
    data: CreateQualityStandardRequest
  ): Promise<ApiResponse<QualityStandard | undefined>> => {
    const backendData = adaptStandardToBackend(normalizeAdapterInput(data));
    const response = await apiClient.qms.post<QualityStandardBackend>('/standards', backendData);
    return {
      ...response,
      data: response.data ? adaptStandardToFrontend(response.data) : ({} as QualityStandard),
    };
  },

  updateStandard: async (
    id: string,
    data: CreateQualityStandardRequest
  ): Promise<ApiResponse<QualityStandard | undefined>> => {
    const backendData: UpdateQualityStandardRequestBackend = {
      name: data.name,
      description: data.description,
      category: data.category,
      version: data.version,
      status: data.status,
    };
    const response = await apiClient.qms.put<QualityStandardBackend>(
      `/standards/${id}`,
      backendData
    );
    return {
      ...response,
      data: response.data ? adaptStandardToFrontend(response.data) : ({} as QualityStandard),
    };
  },

  deleteStandard: async (id: string): Promise<ApiResponse<boolean>> => {
    return apiClient.qms.delete<boolean>(`/standards/${id}`);
  },

  listRevisions: async (standardId: string): Promise<ApiResponse<StandardRevision[]>> => {
    const response = await apiClient.qms.get<
      StandardRevision[] | { revisions?: StandardRevision[] }
    >(`/standards/${standardId}/revisions`);
    const raw = response.data;
    const arr = Array.isArray(raw) ? raw : (raw?.revisions ?? []);
    return { ...response, data: arr };
  },
};
