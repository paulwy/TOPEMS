/**
 * Monitor · 写端点补绑（v74 to_bind 批 2）
 *
 * 后端: svc/monitor/src/modules/monitor/{alerts,business_metrics,slo}.rs
 * 说明：原实现把 `/suppression/{id}` 当字面量路径发送（未替换 id），
 * 请求必然打到不存在的 `/api/monitor/suppression/{id}`；这里改为显式 id 参数。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { AlertTemplate, AlertTemplateInput } from './template';
import type { SuppressionRule } from './routing';
import type { Slo, SloRequest } from './slo';
import type { BusinessMetric, BusinessMetricRequest } from './businessMetric';

export const monitorWriteApi = {
  createTemplate: (data: AlertTemplateInput): Promise<ApiResponse<AlertTemplate>> =>
    apiClient.monitor.post('/templates', data),

  createSuppressionRule: (data: SuppressionRule): Promise<ApiResponse<SuppressionRule>> =>
    apiClient.monitor.post('/suppression', data),

  updateSuppressionRule: (
    id: string,
    data: SuppressionRule
  ): Promise<ApiResponse<SuppressionRule>> => apiClient.monitor.put(`/suppression/${id}`, data),

  deleteSuppressionRule: (id: string): Promise<ApiResponse<{ id: string }>> =>
    apiClient.monitor.delete(`/suppression/${id}`),

  createSlo: (data: SloRequest): Promise<ApiResponse<Slo>> => apiClient.monitor.post('/slos', data),

  createBusinessMetric: (data: BusinessMetricRequest): Promise<ApiResponse<BusinessMetric>> =>
    apiClient.monitor.post('/business-metrics', data),
};

export default monitorWriteApi;
