import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 会议待办逾期升级（T196）
 */

export interface EscalationCandidate {
  followupId: string;
  title: string;
  /** 责任人姓名；数据缺失时为 null。 */
  ownerName: string | null;
  dueDate: string;
  daysPast: number;
  tier: string;
  tierLabel: string;
  alreadyEscalated: boolean;
}

export interface EscalationRow {
  id: string;
  title: string;
  /** 责任人姓名；数据缺失时为 null。 */
  ownerName: string | null;
  dueDate: string | null;
  daysPast: number | null;
  tier: string;
  tierLabel: string;
  escalateTo: string;
  status: string;
  statusLabel: string;
  ackedName: string | null;
  ackedAt: string | null;
  createdAt: string;
}

export interface EscalationBoard {
  asOf: string;
  pendingCount: number;
  overdueCount: number;
  escalatedCount: number;
  pendingAck: number;
  severity: string;
  hint: string;
  candidates: EscalationCandidate[];
  history: EscalationRow[];
}

export const poHealthFollowupEscalationApi = {
  board: async (): Promise<ApiResponse<EscalationBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-followups/escalations');
  },
  run: async (): Promise<ApiResponse<EscalationBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-followups/escalations', {});
  },
  ack: async (id: string): Promise<ApiResponse<EscalationBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-followups/escalations/ack', { id });
  },
};
