/**
 * Monitor · 告警批量操作与统计 API 绑定
 *
 * 后端: svc/monitor/src/modules/monitor/alerts.rs
 * 路由（统一前缀 /api/monitor）:
 *   POST   /alerts/acknowledge   { ids: string[] }
 *   POST   /alerts/resolve       { ids: string[] }
 *   GET    /alerts/statistics
 *   GET    /alerts/{id}/history
 *   GET    /alerts/{id}/timeline
 *
 * 批量接口返回 { processed, failed, alert_ids }，不是单一计数。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { AlertHistoryEntry, AlertStatistics, AlertTimelinePoint } from './alert';

export type { AlertStatistics, AlertHistoryEntry, AlertTimelinePoint };

/** 批量处理结果 */
export interface AlertBatchResult {
  processed: number;
  failed: number;
  /** 实际被更新的告警 id */
  alert_ids: string[];
}

export const alertBatchApi = {
  acknowledgeAlerts: (ids: string[]): Promise<ApiResponse<AlertBatchResult>> => {
    return apiClient.monitor.post('/alerts/acknowledge', { ids });
  },

  resolveAlerts: (ids: string[]): Promise<ApiResponse<AlertBatchResult>> => {
    return apiClient.monitor.post('/alerts/resolve', { ids });
  },

  /** 统计接口不接受筛选参数，按整租户汇总 */
  getStatistics: (): Promise<ApiResponse<AlertStatistics>> => {
    return apiClient.monitor.get('/alerts/statistics');
  },

  getHistory: (alertId: string): Promise<ApiResponse<AlertHistoryEntry[]>> => {
    return apiClient.monitor.get(`/alerts/${alertId}/history`);
  },

  getTimeline: (alertId: string): Promise<ApiResponse<AlertTimelinePoint[]>> => {
    return apiClient.monitor.get(`/alerts/${alertId}/timeline`);
  },
};

export default alertBatchApi;
