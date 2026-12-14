/**
 * Monitor · 告警抑制规则（/api/monitor/suppression）
 *
 * 后端 `svc/monitor/src/modules/monitor/alerts.rs`：
 * - GET 列表返回 data 直接是数组（`json!(items)`），无 total；
 * - POST 需要完整规则体 `SuppressionRule`（name 必填、duration_minutes > 0）；
 * - PUT 是**全量覆盖**（不是 COALESCE）：name/description/conditions/duration_minutes/enabled 都要传；
 * - DELETE 软删（`deleted_at = NOW()`）。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface MonitorSuppressionCondition {
  field: string;
  operator: string;
  value: unknown;
}

export interface MonitorSuppressionRule {
  id: string;
  name: string;
  description?: string | null;
  conditions: MonitorSuppressionCondition[];
  duration_minutes: number;
  enabled: boolean;
  created_at?: string | null;
  updated_at?: string | null;
}

export interface MonitorSuppressionInput {
  name: string;
  description?: string;
  conditions: MonitorSuppressionCondition[];
  duration_minutes: number;
  enabled: boolean;
}

export const suppressionApi = {
  list: (): Promise<ApiResponse<MonitorSuppressionRule[]>> =>
    apiClient.monitor.get<MonitorSuppressionRule[]>('/suppression'),

  create: (data: MonitorSuppressionInput): Promise<ApiResponse<MonitorSuppressionRule>> =>
    apiClient.monitor.post<MonitorSuppressionRule>('/suppression', data),

  update: (
    id: string,
    data: MonitorSuppressionInput
  ): Promise<ApiResponse<MonitorSuppressionRule>> =>
    apiClient.monitor.put<MonitorSuppressionRule>(`/suppression/${id}`, data),

  remove: (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.monitor.delete<unknown>(`/suppression/${id}`),
};

export default suppressionApi;
