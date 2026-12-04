import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 闭环复核（/api/scm/purchase-orders/health-actions/closure-audit，T173）
 *
 * 「已闭环」原来只是一个状态标记，点一下就闭环，没人复核整改到底做没做。
 * 这里拿当前体检结果反查已闭环的单：同类问题还在就打回重新处置。
 */

export type AuditVerdict = 'pass' | 'suspect' | 'changed';

export interface AuditRow {
  poNo: string;
  supplierName?: string | null;
  totalAmount?: number | null;
  riskScore: number;
  closedAt?: string | null;
  flagsBefore: string[];
  flagLabelsBefore: string[];
  flagsNow: string[];
  flagLabelsNow: string[];
  verdict: AuditVerdict;
  verdictLabel: string;
  lastAuditedAt?: string | null;
  lastVerdict?: AuditVerdict | null;
  hint: string;
}

export interface AuditBoard {
  rows: AuditRow[];
  total: number;
  pass: number;
  suspect: number;
  changed: number;
  hint: string;
}

export interface AuditRunResult {
  batchNo: string;
  audited: number;
  pass: number;
  suspect: number;
  changed: number;
  reopened: string[];
  hint: string;
}

export const poHealthClosureAuditApi = {
  board: async (): Promise<ApiResponse<AuditBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/closure-audit');
  },
  run: async (payload?: { poNos?: string[]; note?: string }): Promise<ApiResponse<AuditRunResult>> => {
    return apiClient.scm.post('/purchase-orders/health-actions/closure-audit', payload ?? {});
  },
};
