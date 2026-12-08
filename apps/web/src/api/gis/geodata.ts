import { apiClient } from '@/api/client';
import type { ApiResponse } from '@/api/client';

/** 后端 `svc/gis/src/models/mod.rs` 的 GeoData */
export interface GeoData {
  id: string;
  tenant_id: string;
  name: string;
  data_type: string;
  format: string;
  file_path?: string | null;
  geojson_data?: unknown;
  feature_count?: number | null;
  extent?: unknown;
  properties_schema?: unknown;
  metadata?: unknown;
  status: string;
  uploaded_by?: string | null;
  created_at: string;
  updated_at: string;
}

/** `CreateGeoData`：name/data_type/format + 可选 geojson_data、metadata */
export interface CreateGeoDataPayload {
  name: string;
  data_type: string;
  format: string;
  geojson_data?: unknown;
  metadata?: unknown;
}

/** `UpdateGeoData`：name/data_type/metadata/status（注意不含 format/geojson） */
export interface UpdateGeoDataPayload {
  name: string;
  data_type: string;
  metadata?: unknown;
  status?: string;
}

/**
 * 空间数据（`/api/gis/geodata`）。写门 `gis:geodata:write`，读门 `gis:geodata:read`。
 * GET 列表返回 `{ geodata: [...], total }`。
 */
export const geoDataApi = {
  list: async (): Promise<GeoData[]> => {
    const res = (await apiClient.gis.get('/geodata')) as unknown as ApiResponse<{
      geodata?: GeoData[];
    }>;
    return res.data?.geodata ?? [];
  },

  get: (id: string): Promise<ApiResponse<GeoData>> => apiClient.gis.get(`/geodata/${id}`),

  create: (payload: CreateGeoDataPayload): Promise<ApiResponse<GeoData>> =>
    apiClient.gis.post('/geodata', payload),

  update: (id: string, payload: UpdateGeoDataPayload): Promise<ApiResponse<GeoData>> =>
    apiClient.gis.put(`/geodata/${id}`, payload),

  remove: (id: string): Promise<ApiResponse<unknown>> => apiClient.gis.delete(`/geodata/${id}`),
};
