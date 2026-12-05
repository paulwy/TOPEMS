import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改健康度总览（T183）
 *
 * 把处置、催办、升级、兜底、回执几条链路的待处理项收成一个分数：
 * 100 分起扣，超期未闭环、升级待确认、兜底自动升级、催办超时未回执、
 * 掉队责任人各扣固定分，处理完自然回血。
 */

export interface OverviewItem {
  key: string;
  label: string;
  count: number;
  severity: 'alert' | 'watch' | 'ok';
  hint: string;
}

export interface HealthOverview {
  score: number;
  grade: string;
  gradeLabel: string;
  actionsTotal: number;
  actionsOpen: number;
  actionsOverdue: number;
  noticesTotal: number;
  noticesPending: number;
  noticesAuto: number;
  receiptBatches: number;
  receiptsPending: number;
  receiptsOverdue: number;
  behindOwners: number;
  items: OverviewItem[];
  hint: string;
}

export const poHealthOverviewApi = {
  get: async (): Promise<ApiResponse<HealthOverview>> => {
    return apiClient.scm.get('/purchase-orders/health-overview');
  },
};
