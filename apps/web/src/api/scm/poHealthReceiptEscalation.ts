import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商回执超时升级（T200）
 */

export interface ReceiptEscalationCandidate {
  receiptId: string;
  poNo: string;
  supplierName: string;
  requestTitle: string;
  sentDay: string;
  daysPast: number;
  tier: string;
  tierLabel: string;
  alreadyEscalated: boolean;
}

export interface ReceiptEscalationRow {
  id: string;
  poNo: string;
  supplierName: string;
  requestTitle: string;
  daysPast: number | null;
  tier: string;
  tierLabel: string;
  escalateTo: string;
  status: string;
  statusLabel: string;
  ackedName: string | null;
  ackedAt: string | null;
  createdAt: string;
  remindCount: number;
  lastRemindedAt: string | null;
  escalatedToLead: boolean;
  leadAt: string | null;
}

export interface ReceiptEscalationBoard {
  asOf: string;
  pendingCount: number;
  overdueCount: number;
  escalatedCount: number;
  pendingAck: number;
  pendingLead: number;
  leadEscalated: number;
  severity: string;
  hint: string;
  candidates: ReceiptEscalationCandidate[];
  history: ReceiptEscalationRow[];
}

export const poHealthReceiptEscalationApi = {
  list: async (): Promise<ApiResponse<ReceiptEscalationBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-supplier-receipts/escalations');
  },
  run: async (note?: string): Promise<ApiResponse<ReceiptEscalationBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-supplier-receipts/escalations/run', {
      note,
    });
  },
  ack: async (id: string, note?: string): Promise<ApiResponse<ReceiptEscalationBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-supplier-receipts/escalations/ack', {
      id,
      note,
    });
  },
  remind: async (id: string): Promise<ApiResponse<ReceiptEscalationBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-supplier-receipts/escalations/remind', {
      id,
    });
  },
  leadEscalate: async (): Promise<ApiResponse<ReceiptEscalationBoard>> => {
    return apiClient.scm.post(
      '/purchase-orders/health-supplier-receipts/escalations/lead-escalate',
      {}
    );
  },
};
