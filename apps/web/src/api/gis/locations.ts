import { apiClient } from '@/api/client';
import type { ApiResponse } from '@/api/client';

/** 后端 `models::Location`（`gis.locations`） */
export interface GisLocation {
  id: string;
  tenant_id: string;
  name: string;
  code?: string | null;
  location_type: string;
  position: unknown;
  address?: string | null;
  description?: string | null;
  properties?: unknown;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateLocationPayload {
  name: string;
  code?: string;
  location_type: string;
  position: unknown;
  address?: string;
  description?: string;
  properties?: unknown;
}

export interface UpdateLocationPayload {
  name: string;
  location_type: string;
  position: unknown;
  address?: string;
  description?: string;
  properties?: unknown;
  status?: string;
}

export interface SearchLocationPayload {
  query: string;
  location_type?: string;
}

/**
 * 地点库（`/api/gis/locations`）。这是 `gis.locations` 实体（名称/编码/类型/坐标/地址），
 * 与 `gis.business_locations`（`api/gis/business.ts`）不是同一张表。
 * 列表返回 `{locations,total}`，搜索返回 `{locations,total,query}`。
 */
export const locationApi = {
  list: async (): Promise<GisLocation[]> => {
    const res = (await apiClient.gis.get('/locations')) as unknown as ApiResponse<{
      locations?: GisLocation[];
    }>;
    return res.data?.locations ?? [];
  },

  search: async (payload: SearchLocationPayload): Promise<GisLocation[]> => {
    const res = (await apiClient.gis.post('/locations/search', payload)) as unknown as ApiResponse<{
      locations?: GisLocation[];
    }>;
    return res.data?.locations ?? [];
  },

  create: (payload: CreateLocationPayload): Promise<ApiResponse<GisLocation>> =>
    apiClient.gis.post('/locations/create', payload),

  update: (id: string, payload: UpdateLocationPayload): Promise<ApiResponse<GisLocation>> =>
    apiClient.gis.put(`/locations/${id}`, payload),

  remove: (id: string): Promise<ApiResponse<unknown>> => apiClient.gis.delete(`/locations/${id}`),
};
