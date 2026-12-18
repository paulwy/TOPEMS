import apiClient from '../../client';
import type { ApiResponse, PaginatedResponse } from '../../client';
import type {
  DemandForecast,
  CreateDemandForecastRequest,
  UpdateDemandForecastRequest,
  PaginationParams,
} from './types';

type ForecastListResponse = PaginatedResponse<DemandForecast> & {
  forecasts?: DemandForecast[];
};

export const forecastApi = {
  list: async (
    params?: PaginationParams
  ): Promise<ApiResponse<PaginatedResponse<DemandForecast>>> => {
    const response = await apiClient.mes.get('/demand-forecasts', { params });
    const data = response?.data as ForecastListResponse | undefined;
    const items = data?.forecasts ?? (data as { items?: DemandForecast[] } | undefined)?.items;

    if (!data || !items) {
      return response;
    }

    return {
      ...response,
      data: {
        ...data,
        items,
      },
    };
  },

  get: async (id: string): Promise<ApiResponse<DemandForecast>> => {
    return apiClient.mes.get(`/demand-forecasts/${id}`);
  },

  create: async (data: CreateDemandForecastRequest): Promise<ApiResponse<DemandForecast>> => {
    return apiClient.mes.post('/demand-forecasts', data);
  },

  update: async (
    id: string,
    data: UpdateDemandForecastRequest
  ): Promise<ApiResponse<DemandForecast>> => {
    return apiClient.mes.put(`/demand-forecasts/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.mes.delete(`/demand-forecasts/${id}`);
  },

  calculate: async (id: string): Promise<ApiResponse<DemandForecast>> => {
    return apiClient.mes.post(`/demand-forecasts/${id}/calculate`);
  },

  validate: async (id: string): Promise<ApiResponse<DemandForecast>> => {
    return apiClient.mes.post(`/demand-forecasts/${id}/validate`);
  },
};

export default forecastApi;
