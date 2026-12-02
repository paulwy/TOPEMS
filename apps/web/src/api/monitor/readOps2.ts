/**
 * Monitor · 只读补绑（v74 待确认）
 *
 * 后端: svc/monitor/src/modules/monitor/alerts.rs
 * 路由: GET /api/monitor/suppression —— 返回数组（无分页包装）
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { SuppressionRule } from './routing';

export const monitorReadOps2 = {
  listSuppressionRules: (): Promise<ApiResponse<SuppressionRule[]>> =>
    apiClient.monitor.get('/suppression'),
};

export default monitorReadOps2;
