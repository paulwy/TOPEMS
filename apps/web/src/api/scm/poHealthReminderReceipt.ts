import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 催办回执（T182）
 *
 * 催办发出去之后没人认，台账上看和催一次一样。这里按批次记录接收人是否确认收到，
 * 超过 24 小时没人认的批次单独标出来。
 */

export interface ReceiptRow {
  batchNo: string;
  level: string;
  levelLabel: string;
  poCount: number;
  ownerText: string;
  sentAt?: string | null;
  hours: number;
  status: string;
  statusLabel: string;
  ackedAt?: string | null;
  ackedName?: string | null;
  note?: string | null;
}

export interface ReceiptBoard {
  rows: ReceiptRow[];
  batches: number;
  pending: number;
  acked: number;
  overdue: number;
  oldestHours: number;
  hint: string;
}

export const poHealthReminderReceiptApi = {
  list: async (params?: { pending_only?: boolean }): Promise<ApiResponse<ReceiptBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/reminders/receipts', { params });
  },

  ack: async (
    batchNo: string,
    note?: string
  ): Promise<ApiResponse<{ ackedAt: string; hint: string }>> => {
    return apiClient.scm.post('/purchase-orders/health-actions/reminders/receipts/ack', {
      batchNo,
      note,
    });
  },
};
