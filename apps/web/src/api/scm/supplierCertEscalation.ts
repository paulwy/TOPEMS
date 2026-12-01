import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 资质催办超期升级（T104）
 *
 * T102 能发起催办、T103 能看到超期，但催不动之后没有下一步：
 * 再催一次没人记，要冻结还得去冻结台账重填一遍。这里两个动作都落地。
 */

export interface CertEscalationRow {
  requestId: string;
  supplierId: string;
  supplierNo?: string | null;
  supplierName?: string | null;
  certType?: string | null;
  certName?: string | null;
  owner?: string | null;
  dueDate?: string | null;
  overdueDays: number;
  remindCount: number;
  lastRemindedAt?: string | null;
  escalatedLevel?: string | null;
  escalatedAt?: string | null;
  /** none / remind / freeze / exit_review */
  suggestedLevel: string;
}

export interface CertEscalationSummary {
  openCount: number;
  overdueCount: number;
  escalatedCount: number;
  frozenCount: number;
  maxOverdueDays: number;
}

export interface CertEscalationBoard {
  summary: CertEscalationSummary;
  items: CertEscalationRow[];
  remindExtendDays: number;
  freezeAfterDays: number;
  exitAfterDays: number;
}

export interface EscalateResult {
  item: CertEscalationRow;
  level: string;
  supplierStatus: string;
  blocksOrder: boolean;
  /** T105：冻完还剩几单在途、多少钱 */
  inflightOrders: number;
  inflightAmount: number;
  hint: string;
}

export const certEscalationApi = {
  board: async (): Promise<ApiResponse<CertEscalationBoard>> => {
    return apiClient.scm.get('/suppliers/cert-escalations');
  },
  remind: async (
    requestId: string,
    payload: { extendDays?: number; note?: string }
  ): Promise<ApiResponse<CertEscalationRow>> => {
    return apiClient.scm.post(`/suppliers/certificate-requests/${requestId}/remind`, payload);
  },
  escalate: async (
    requestId: string,
    payload: { level: 'freeze' | 'exit_review'; note: string }
  ): Promise<ApiResponse<EscalateResult>> => {
    return apiClient.scm.post(`/suppliers/certificate-requests/${requestId}/escalate`, payload);
  },
};
