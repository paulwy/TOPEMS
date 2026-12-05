import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改周报（T185）
 *
 * 按自然周切好新增/闭环/升级/催办，可直接粘进周会纪要。
 */

export interface WeekRow {
  start: string;
  end: string;
  newActions: number;
  closedActions: number;
  net: number;
  escalated: number;
  remindedBatches: number;
  topOwners: string;
  score: number | null;
  note: string;
}

export interface WeeklyReport {
  weeks: number;
  rows: WeekRow[];
  digest: string;
}

export const poHealthWeeklyReportApi = {
  get: async (weeks = 4): Promise<ApiResponse<WeeklyReport>> => {
    return apiClient.scm.get(`/purchase-orders/health-weekly-report?weeks=${weeks}`);
  },
};
