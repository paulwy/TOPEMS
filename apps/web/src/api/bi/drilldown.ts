/**
 * BI · 下钻路径（/drilldown/path、/drilldown/drill-down、/drilldown/roll-up）
 *
 * analytics 服务的响应是 { success, message, data }（不带 code），与主 ApiResponse 形状不同，
 * 这里显式声明，避免调用方误读 code。
 *
 * 后端语义：
 * - GET /drilldown/path 列出可用路径（levels / measures 是 JSON 数组）；
 * - POST /drilldown/drill-down 权限 `analytics:viz:write`，从 current_level 下钻到 +1 级，
 *   且**已到最深层会直接报错**（"Already at the lowest drill level"），前端需要先按 levels.length 校验。
 */
import apiClient from '../client';

export interface DrilldownPath {
  id: string;
  name: string;
  description?: string | null;
  datasource_id?: string | null;
  levels: unknown;
  measures: unknown;
  owner_id?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
}

export interface DrilldownResult {
  path_id: string;
  path_name: string;
  from_level: number;
  to_level: number;
  drill_dimension: string;
  drill_value?: string | null;
  levels: unknown;
  data: unknown[];
  drilled_at: string;
}

export interface DrilldownQueryRequest {
  path_id: string;
  current_level: number;
  drill_dimension: string;
  drill_value?: string;
  filters?: Record<string, unknown>;
}

interface AnalyticsResponse<T> {
  success?: boolean;
  message?: string;
  data?: T;
  error?: string;
  code?: number;
}

export interface UpdateDrilldownPathInput {
  name?: string;
  description?: string;
  levels?: unknown[];
  measures?: unknown[];
}

export const drilldownApi = {
  listPaths: async (): Promise<AnalyticsResponse<{ items: DrilldownPath[]; total: number }>> =>
    (await apiClient.bi.get('/drilldown/path')) as unknown as AnalyticsResponse<{
      items: DrilldownPath[];
      total: number;
    }>,

  drillDown: async (req: DrilldownQueryRequest): Promise<AnalyticsResponse<DrilldownResult>> =>
    (await apiClient.bi.post(
      '/drilldown/drill-down',
      req
    )) as unknown as AnalyticsResponse<DrilldownResult>,

  rollUp: async (req: DrilldownQueryRequest): Promise<AnalyticsResponse<DrilldownResult>> =>
    (await apiClient.bi.post(
      '/drilldown/roll-up',
      req
    )) as unknown as AnalyticsResponse<DrilldownResult>,

  // 后端 UpdateDrilldownPathRequest 四个字段全 Option，COALESCE 更新：只传要改的字段。
  updatePath: async (
    id: string,
    req: UpdateDrilldownPathInput
  ): Promise<AnalyticsResponse<DrilldownPath>> =>
    (await apiClient.bi.put(
      `/drilldown/path/${id}`,
      req
    )) as unknown as AnalyticsResponse<DrilldownPath>,

  // 后端 DELETE 实为 `UPDATE ... SET deleted_at = NOW()`，是软删，不是物理删除。
  deletePath: async (id: string): Promise<AnalyticsResponse<null>> =>
    (await apiClient.bi.delete(`/drilldown/path/${id}`)) as unknown as AnalyticsResponse<null>,
};

export default drilldownApi;
