import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改承诺兑现（T191）
 */

export interface OwnerCommitRow {
  /** 责任人姓名；没有责任人时为 null。 */
  ownerName: string | null;
  /** 聚合键：有责任人时为姓名，没有则为 unassigned。 */
  ownerKey: string;
  promised: number;
  onTime: number;
  late: number;
  openIntime: number;
  openOverdue: number;
  onTimeRate: number | null;
  avgLateDays: number | null;
}

export interface CommitOverdueRow {
  poNo: string;
  ownerName: string | null;
  dueDate: string;
  daysOverdue: number;
  status: string;
  statusLabel: string;
}

export interface CommitLateRow {
  poNo: string;
  ownerName: string | null;
  dueDate: string;
  closedOn: string;
  daysLate: number;
}

export interface CommitmentBoard {
  asOf: string;
  promised: number;
  onTime: number;
  late: number;
  openIntime: number;
  openOverdue: number;
  noPromise: number;
  onTimeRate: number | null;
  avgLateDays: number | null;
  severity: string;
  hint: string;
  owners: OwnerCommitRow[];
  overdue: CommitOverdueRow[];
  lateList: CommitLateRow[];
}

export const poHealthCommitmentApi = {
  board: async (): Promise<ApiResponse<CommitmentBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-commitment');
  },
};
