import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * 供应商状态回落 MDM（T131）。
 * GET  /api/scm/suppliers/mdm-status-drift
 * POST /api/scm/suppliers/{idOrNo}/align-mdm-status
 * POST /api/scm/suppliers/mdm-status-align-batch
 *
 * 冻结、退出、拉黑只改 scm.suppliers.status，列表页读的是 MDM。SCM 停了 MDM 还写着
 * active —— 列表看着能用，实际建单被拦。
 */
export type DriftSeverity = 'ok' | 'drift' | 'missing' | 'gone' | 'noNumber';

export interface DriftRow {
  supplierId: string;
  supplierNo: string;
  supplierName: string;
  scmStatus: string;
  mdmStatus: string | null;
  mdmSupplierId: string | null;
  targetStatus: string;
  severity: DriftSeverity;
  fixable: boolean;
  hint: string;
}

export interface DriftBoard {
  compared: number;
  drifted: number;
  missing: number;
  gone: number;
  noNumber: number;
  rows: DriftRow[];
  hint: string;
}

export interface AlignReceipt {
  supplierNo: string;
  supplierName: string;
  fromStatus: string;
  toStatus: string;
  hint: string;
}

export interface AlignFailure {
  supplierNo: string;
  supplierName: string;
  reason: string;
}

export interface AlignBatchReceipt {
  aligned: AlignReceipt[];
  failed: AlignFailure[];
  hint: string;
}

export const supplierMdmStatusApi = {
  drift(params?: { scope?: string }): Promise<ApiResponse<DriftBoard>> {
    return apiClient.scm.get<DriftBoard>('/suppliers/mdm-status-drift', {
      params: params ?? {},
    });
  },
  alignOne(idOrNo: string): Promise<ApiResponse<AlignReceipt>> {
    return apiClient.scm.post<AlignReceipt>(
      `/suppliers/${encodeURIComponent(idOrNo)}/align-mdm-status`,
      {}
    );
  },
  alignBatch(ids?: string[]): Promise<ApiResponse<AlignBatchReceipt>> {
    return apiClient.scm.post<AlignBatchReceipt>('/suppliers/mdm-status-align-batch', {
      ids,
    });
  },
};
