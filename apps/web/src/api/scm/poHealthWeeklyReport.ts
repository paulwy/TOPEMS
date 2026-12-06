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
  /** T193：纪要末尾追加的兑现与复发结论。 */
  commitmentRate: number | null;
  commitmentOnTime: number;
  commitmentLate: number;
  commitmentOpenOverdue: number;
  avgLateDays: number | null;
  recurringCount: number;
  recurringLabels: string;
  /** T195：会议待办执行情况。 */
  followupOpen: number;
  followupOverdue: number;
  followupDone: number;
  followupOnTimeRate: number | null;
  /** T199：供应商回执响应概况。 */
  receiptTotal: number;
  receiptPending: number;
  receiptStale: number;
  receiptRate: number;
  receiptAvgHours: number | null;
  receiptEscalated: number;
  receiptEscalationPending: number;
  receiptEscalationRate: number | null;
  /** T207：供应商考核整改闭环情况。 */
  supplierLowCount: number;
  supplierActionsTotal: number;
  supplierActionsNew: number;
  supplierActionsClosed: number;
  supplierActionsOverdue: number;
  supplierRelapses: number;
  supplierReviewsKeep: number;
  supplierReviewsDowngrade: number;
  supplierReviewsBackup: number;
  supplierReviewsExpired: number;
  /** T222：已到期待复评中最久的逾期天数 */
  supplierReviewsExpiredMaxDays: number | null;
  /** T223：逾期最久的供应商名 */
  supplierReviewsExpiredWorst: string | null;
}

export const poHealthWeeklyReportApi = {
  get: async (weeks = 4): Promise<ApiResponse<WeeklyReport>> => {
    return apiClient.scm.get(`/purchase-orders/health-weekly-report?weeks=${weeks}`);
  },
};
