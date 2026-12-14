import { apiClient } from '@/api/client';
import type { ApiResponse } from '@/api/client';

/** 后端 `svc/gis/src/models/mod.rs` 的 Map（`gis.maps`） */
export interface BaseMap {
  id: string;
  tenant_id: string;
  name: string;
  code: string;
  description?: string | null;
  map_type: string;
  projection?: string | null;
  bounds?: unknown;
  center?: unknown;
  zoom_level?: number | null;
  status: string;
  created_by?: string | null;
  created_at: string;
  updated_at: string;
}

/** `MapLayer`（`gis.map_layers`） */
export interface BaseMapLayer {
  id: string;
  tenant_id: string;
  map_id: string;
  name: string;
  layer_type: string;
  source_type: string;
  source_url?: string | null;
  source_data?: unknown;
  style_config?: unknown;
  opacity?: number | null;
  visible?: boolean | null;
  z_index?: number | null;
  min_zoom?: number | null;
  max_zoom?: number | null;
  properties?: unknown;
  created_at: string;
  updated_at: string;
}

export interface CreateBaseMapPayload {
  name: string;
  code: string;
  description?: string;
  map_type: string;
  projection?: string;
  bounds?: unknown;
  center?: unknown;
  zoom_level?: number;
}

export interface UpdateBaseMapPayload {
  name: string;
  description?: string;
  map_type: string;
  projection?: string;
  bounds?: unknown;
  center?: unknown;
  zoom_level?: number;
  status?: string;
}

export interface CreateMapLayerPayload {
  name: string;
  layer_type: string;
  source_type: string;
  source_url?: string;
  source_data?: unknown;
  style_config?: unknown;
  opacity?: number;
  visible?: boolean;
  z_index?: number;
  min_zoom?: number;
  max_zoom?: number;
  properties?: unknown;
}

/**
 * 底图定义（`/api/gis/maps`）。这是 `gis.maps` 旧实体的管理入口，
 * 与 `/factory-maps`（`api/gis/map.ts`）不是同一张表。
 * 读写均受 `gis:map:read|write` 门禁；列表返回 `{ maps, total }`，图层返回 `{ layers, total }`。
 */
export const baseMapApi = {
  list: async (): Promise<BaseMap[]> => {
    const res = (await apiClient.gis.get('/maps')) as unknown as ApiResponse<{ maps?: BaseMap[] }>;
    return res.data?.maps ?? [];
  },

  create: (payload: CreateBaseMapPayload): Promise<ApiResponse<BaseMap>> =>
    apiClient.gis.post('/maps/create', payload),

  update: (id: string, payload: UpdateBaseMapPayload): Promise<ApiResponse<BaseMap>> =>
    apiClient.gis.put(`/maps/${id}`, payload),

  remove: (id: string): Promise<ApiResponse<unknown>> => apiClient.gis.delete(`/maps/${id}`),

  listLayers: async (mapId: string): Promise<BaseMapLayer[]> => {
    const res = (await apiClient.gis.get(`/maps/${mapId}/layers`)) as unknown as ApiResponse<{
      layers?: BaseMapLayer[];
    }>;
    return res.data?.layers ?? [];
  },

  addLayer: (mapId: string, payload: CreateMapLayerPayload): Promise<ApiResponse<BaseMapLayer>> =>
    apiClient.gis.post(`/maps/${mapId}/layers`, payload),

  removeLayer: (mapId: string, layerId: string): Promise<ApiResponse<unknown>> =>
    apiClient.gis.delete(`/maps/${mapId}/layers/${layerId}`),
};
