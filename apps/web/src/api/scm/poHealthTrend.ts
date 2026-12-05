import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改健康度趋势（T184）
 *
 * 每天留一条分数快照，回答「在变好还是变差」。
 */

export interface TrendPoint {
  date: string;
  score: number;
  grade: string;
  gradeLabel: string;
  actionsOverdue: number;
  noticesPending: number;
  receiptsOverdue: number;
  behindOwners: number;
  delta: number;
}

export interface HealthTrend {
  days: number;
  points: TrendPoint[];
  latestDelta: number;
  direction: 'up' | 'down' | 'flat';
  hint: string;
}

export const poHealthTrendApi = {
  get: async (days = 14): Promise<ApiResponse<HealthTrend>> => {
    return apiClient.scm.get(`/purchase-orders/health-trend?days=${days}`);
  },
  snapshot: async (): Promise<ApiResponse<TrendPoint>> => {
    return apiClient.scm.post('/purchase-orders/health-trend/snapshot');
  },
};
