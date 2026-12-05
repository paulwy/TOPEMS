import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改承诺日改期申请（T187）
 *
 * 责任人填新日期与原因，主管批准后才回写 due_date。
 */

export interface DueRequestRow {
  id: string;
  poNo: string;
  ownerName: string | null;
  oldDue: string | null;
  newDue: string;
  daysPushed: number;
  reason: string;
  status: 'pending' | 'approved' | 'rejected';
  statusLabel: string;
  decidedName: string | null;
  decidedAt: string | null;
  decisionNote: string | null;
  createdAt: string;
}

export interface DueRequestBoard {
  rows: DueRequestRow[];
  pending: number;
  approved: number;
  rejected: number;
  hint: string;
}

export interface DueRequestCreatePayload {
  poNo: string;
  newDue: string;
  reason: string;
}

export const poHealthDueRequestApi = {
  list: async (): Promise<ApiResponse<DueRequestBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-due-requests');
  },
  create: async (payload: DueRequestCreatePayload): Promise<ApiResponse<DueRequestRow>> => {
    return apiClient.scm.post('/purchase-orders/health-due-requests', payload);
  },
  decide: async (
    id: string,
    approve: boolean,
    note?: string,
  ): Promise<ApiResponse<DueRequestRow>> => {
    return apiClient.scm.post('/purchase-orders/health-due-requests/decide', { id, approve, note });
  },
};
