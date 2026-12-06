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

export interface BatchRow {
  batchNo: string;
  auditedAt?: string | null;
  operator?: string | null;
  audited: number;
  pass: number;
  suspect: number;
  changed: number;
  poNos: string[];
  summary: string;
}

export interface BatchList {
  rows: BatchRow[];
  total: number;
  audited: number;
  pass: number;
  suspect: number;
  changed: number;
  filtered: boolean;
  hint: string;
}

export interface BatchQuery {
  keyword?: string;
  verdict?: AuditVerdict;
}

const batchParams = (q?: BatchQuery) => {
  const params: Record<string, string> = {};
  if (q?.keyword?.trim()) params.keyword = q.keyword.trim();
  if (q?.verdict) params.verdict = q.verdict;
  return params;
};

export const poHealthClosureAuditApi = {
  board: async (): Promise<ApiResponse<AuditBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/closure-audit');
  },
  run: async (payload?: {
    poNos?: string[];
    note?: string;
  }): Promise<ApiResponse<AuditRunResult>> => {
    return apiClient.scm.post('/purchase-orders/health-actions/closure-audit', payload ?? {});
  },
  batches: async (q?: BatchQuery): Promise<ApiResponse<BatchList>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/closure-audit/batches', {
      params: batchParams(q),
    });
  },
  exportBatches: async (q?: BatchQuery): Promise<Blob> => {
    const blob = await apiClient.scm.get<Blob>(
      '/purchase-orders/health-actions/closure-audit/batches/export',
      { params: batchParams(q), responseType: 'blob' as never }
    );
    return blob as unknown as Blob;
  },
};
