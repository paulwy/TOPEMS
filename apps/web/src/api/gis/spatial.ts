import { apiClient } from '@/api/client';
import type { ApiResponse } from '@/api/client';

export interface SpatialAnalysisResult {
  result: unknown;
  execution_time_ms?: number;
}

/** `BufferRequest`：geometry + distance + 可选 unit */
export interface BufferRequest {
  geometry: unknown;
  distance: number;
  unit?: string;
}

/** `IntersectRequest` / `UnionRequest` */
export interface IntersectRequest {
  geometry1: unknown;
  geometry2: unknown;
}

export interface UnionRequest {
  geometries: unknown[];
}

/**
 * 空间分析（`/api/gis/spatial`）。三个端点都返回 `{ result, execution_time_ms }`，
 * 请求体里的 geometry 一律是 GeoJSON Geometry 对象（非 FeatureCollection）。
 */
export const spatialApi = {
  buffer: (payload: BufferRequest): Promise<ApiResponse<SpatialAnalysisResult>> =>
    apiClient.gis.post('/spatial/buffer', payload),

  intersect: (payload: IntersectRequest): Promise<ApiResponse<SpatialAnalysisResult>> =>
    apiClient.gis.post('/spatial/intersect', payload),

  union: (payload: UnionRequest): Promise<ApiResponse<SpatialAnalysisResult>> =>
    apiClient.gis.post('/spatial/union', payload),
};
