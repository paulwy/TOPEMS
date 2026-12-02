import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * SCM → MDM 供应商补推（T130）。
 * GET  /api/scm/suppliers/mdm-gap
 * POST /api/scm/suppliers/{idOrNo}/push-to-mdm
 * POST /api/scm/suppliers/mdm-push-batch
 *
 * 准入建档只写 scm.suppliers，供应商列表页读的却是 MDM；刚建档的供应商在列表里
 * 搜不到，只能靠编号去别的面板捞。这里把缺的那一头补齐。
 */
export interface MdmGapRow {
  supplierId: string;
  supplierNo: string;
  supplierName: string;
  status: string;
  materialCount: number;
  orderCount: number;
  fromAdmission: boolean;
  lastError: string | null;
  retryCount: number;
  ready: boolean;
  /** 名字看着像测试/临时档案，自动批量会跳过，手动仍可推 */
  autoSkip: boolean;
  reason: string | null;
}

export interface MdmGapBoard {
  total: number;
  dormantSkipped: number;
  rows: MdmGapRow[];
  hint: string;
}

export interface MdmPushReceipt {
  supplierNo: string;
  supplierName: string;
  mdmSupplierId: string;
  created: boolean;
  hint: string;
}

export interface MdmPushFailure {
  supplierNo: string;
  supplierName: string;
  reason: string;
}

export interface MdmPushBatchReceipt {
  created: MdmPushReceipt[];
  reused: MdmPushReceipt[];
  failed: MdmPushFailure[];
  hint: string;
}

export const supplierMdmSyncApi = {
  gap(params?: { scope?: string }): Promise<ApiResponse<MdmGapBoard>> {
    return apiClient.scm.get<MdmGapBoard>('/suppliers/mdm-gap', {
      params: params ?? {},
    });
  },
  pushOne(idOrNo: string): Promise<ApiResponse<MdmPushReceipt>> {
    return apiClient.scm.post<MdmPushReceipt>(
      `/suppliers/${encodeURIComponent(idOrNo)}/push-to-mdm`,
      {}
    );
  },
  pushBatch(ids?: string[]): Promise<ApiResponse<MdmPushBatchReceipt>> {
    return apiClient.scm.post<MdmPushBatchReceipt>('/suppliers/mdm-push-batch', {
      ids,
    });
  },
};
