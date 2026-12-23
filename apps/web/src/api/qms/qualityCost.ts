import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  QualityCost,
  CreateQualityCostRequest,
  QualityCostBackend,
  UpdateQualityCostRequestBackend,
  CostStatistics,
  CostStatisticsBackend,
  CostTrendItem,
  CostTrendItemBackend,
} from './types';
import {
  adaptQualityCostToFrontend,
  adaptQualityCostToBackend,
  adaptCostStatisticsToFrontend,
  adaptCostTrendItemToFrontend,
} from './adapters';

export const qualityCostApi = {
  listQualityCosts: async (): Promise<ApiResponse<QualityCost[]>> => {
    const response = await apiClient.qms.get<{ costs?: QualityCostBackend[] }>('/quality-costs');
    const adaptedData = (response.data?.costs || []).map(adaptQualityCostToFrontend);
    return { ...response, data: adaptedData };
  },

  getQualityCost: async (id: string): Promise<ApiResponse<QualityCost | undefined>> => {
    const response = await apiClient.qms.get<QualityCostBackend>(`/quality-costs/${id}`);
    return {
      ...response,
      data: response.data ? adaptQualityCostToFrontend(response.data) : ({} as QualityCost),
    };
  },

  createQualityCost: async (
    data: CreateQualityCostRequest
  ): Promise<ApiResponse<QualityCost | undefined>> => {
    const backendData = adaptQualityCostToBackend(data);
    const response = await apiClient.qms.post<QualityCostBackend>('/quality-costs', backendData);
    return {
      ...response,
      data: response.data ? adaptQualityCostToFrontend(response.data) : ({} as QualityCost),
    };
  },

  updateQualityCost: async (
    id: string,
    data: Partial<CreateQualityCostRequest>
  ): Promise<ApiResponse<QualityCost | undefined>> => {
    // 复用 create 的映射（兼容 CrudPage 已转好的 snake_case）
    const backendData: UpdateQualityCostRequestBackend = adaptQualityCostToBackend(
      data as unknown as Record<string, unknown>
    ) as UpdateQualityCostRequestBackend;
    const response = await apiClient.qms.put<QualityCostBackend>(
      `/quality-costs/${id}`,
      backendData
    );
    return {
      ...response,
      data: response.data ? adaptQualityCostToFrontend(response.data) : ({} as QualityCost),
    };
  },

  deleteQualityCost: async (id: string): Promise<ApiResponse<boolean>> => {
    return apiClient.qms.delete<boolean>(`/quality-costs/${id}`);
  },

  getCostStatistics: async (params?: {
    startDate?: string;
    endDate?: string;
  }): Promise<ApiResponse<CostStatistics | undefined>> => {
    const response = await apiClient.qms.get<CostStatisticsBackend>('/quality-costs/statistics', {
      params: {
        start_date: params?.startDate,
        end_date: params?.endDate,
      },
    });
    return {
      ...response,
      data: response.data ? adaptCostStatisticsToFrontend(response.data) : ({} as CostStatistics),
    };
  },

  getCostTrend: async (params?: {
    startDate?: string;
    endDate?: string;
    period?: string;
  }): Promise<ApiResponse<CostTrendItem[]>> => {
    const response = await apiClient.qms.get<
      CostTrendItemBackend[] | { trend?: CostTrendItemBackend[] }
    >('/quality-costs/trend', {
      params: {
        start_date: params?.startDate,
        end_date: params?.endDate,
        period: params?.period,
      },
    });
    const raw = response.data;
    const arr = Array.isArray(raw) ? raw : (raw?.trend ?? []);
    const adaptedData = arr.map(adaptCostTrendItemToFrontend);
    return { ...response, data: adaptedData };
  },
};
