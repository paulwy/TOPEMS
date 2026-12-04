import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 体检整改催办（/api/scm/purchase-orders/health-actions/reminders，T172）
 *
 * 跟踪表只有主动打开才看得见，承诺日期过期也没人提。
 * 这里把「该催的单」挑出来：已逾期、临期（默认 3 天内）、高危但没约定关闭日期，
 * 并按单生成一段可直接发出去的话术，一键登记催办批次留痕。
 */

export type ReminderLevel = 'overdue' | 'due_soon' | 'unplanned';

export interface ReminderRow {
  poNo: string;
  supplierName?: string | null;
  totalAmount: number;
  riskScore: number;
  risk: 'high' | 'medium' | 'ok';
  flags: string[];
  flagLabels: string[];
  status: 'open' | 'notified' | 'closed';
  ownerName?: string | null;
  dueDate?: string | null;
  level: ReminderLevel;
  levelLabel: string;
  daysLeft?: number | null;
  remindCount: number;
  lastRemindedAt?: string | null;
  message: string;
}

export interface ReminderBoard {
  rows: ReminderRow[];
  total: number;
  overdue: number;
  dueSoon: number;
  unplanned: number;
  noOwner: number;
  days: number;
  hint: string;
}

export interface ReminderSkipped {
  poNo: string;
  reason: string;
}

export interface ReminderRegisterResult {
  batchNo: string;
  channel: string;
  registered: number;
  skipped: ReminderSkipped[];
  messages: string[];
  hint: string;
}

export const poHealthReminderApi = {
  board: async (days = 3): Promise<ApiResponse<ReminderBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/reminders', { params: { days } });
  },
  register: async (payload: {
    poNos: string[];
    channel?: 'inapp' | 'feishu';
    note?: string;
  }): Promise<ApiResponse<ReminderRegisterResult>> => {
    return apiClient.scm.post('/purchase-orders/health-actions/reminders', payload);
  },
};
