import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 体检整改跟踪（/api/scm/purchase-orders/health-actions，T171）
 *
 * 体检只解决“发现问题”，这张表解决“问题归谁”：每张问题单的处置状态、
 * 责任人、承诺关闭日期、是否逾期，以及整体闭环率。
 */

export type ActionStatus = 'open' | 'notified' | 'closed';

export interface ActionRow {
  poNo: string;
  supplierName?: string | null;
  totalAmount: number;
  riskScore: number;
  risk: 'high' | 'medium' | 'ok';
  flags: string[];
  flagLabels: string[];
  status: ActionStatus;
  statusLabel: string;
  ownerName?: string | null;
  dueDate?: string | null;
  note?: string | null;
  overdue: boolean;
  daysToDue?: number | null;
  remindCount: number;
  lastRemindedAt?: string | null;
  hint: string;
}

export interface ActionBoard {
  rows: ActionRow[];
  totalOrders: number;
  open: number;
  notified: number;
  closed: number;
  overdue: number;
  closureRate: number;
  highUnclosed: number;
  hint: string;
}

export interface ActionSavePayload {
  poNo: string;
  status: ActionStatus;
  ownerName?: string;
  dueDate?: string;
  note?: string;
}

export interface ActionSaveResult {
  poNo: string;
  status: ActionStatus;
  statusLabel: string;
  updated: boolean;
}

export const poHealthActionApi = {
  board: async (unfinishedOnly = false): Promise<ApiResponse<ActionBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions', {
      params: unfinishedOnly ? { unfinished: true } : {},
    });
  },
  save: async (payload: ActionSavePayload): Promise<ApiResponse<ActionSaveResult>> => {
    return apiClient.scm.post('/purchase-orders/health-actions', payload);
  },
};
