import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改会议待办（T190）
 */

export interface FollowupRow {
  id: string;
  title: string;
  ownerName: string;
  poNo: string | null;
  dueDate: string;
  note: string | null;
  status: string;
  statusLabel: string;
  overdue: boolean;
  daysLeft: number | null;
  doneName: string | null;
  doneAt: string | null;
  doneNote: string | null;
  createdAt: string;
  /** T218：定级类待办反解出的供应商名 */
  supplierName: string | null;
}

export interface FollowupBoard {
  rows: FollowupRow[];
  openCount: number;
  overdueCount: number;
  doneCount: number;
  /** T195：完成率与按期完成率（百分比一位小数）。 */
  completionRate: number | null;
  doneOnTime: number;
  doneLate: number;
  doneOnTimeRate: number | null;
  avgDoneDays: number | null;
  hint: string;
}

export interface CreateFollowupPayload {
  title: string;
  ownerName: string;
  poNo?: string;
  dueDate: string;
  note?: string;
}

export const poHealthFollowupApi = {
  board: async (): Promise<ApiResponse<FollowupBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-followups');
  },
  create: async (payload: CreateFollowupPayload): Promise<ApiResponse<FollowupBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-followups', payload);
  },
  done: async (id: string): Promise<ApiResponse<FollowupBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-followups/done', { id });
  },
  /** 从承诺兑现/复发雷达一键生成待办（T194）。 */
  generate: async (source: 'commitment' | 'recurrence'): Promise<ApiResponse<FollowupBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-followups/generate', { source });
  },
};
