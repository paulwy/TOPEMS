import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购申请落地体检 + 批量转单（/api/scm/purchase-requisitions/landing-*，T146）
 *
 * 把「草稿久放 / 审批久等 / 批了却缺供应商或明细 / 可转未转」的申请放在一张队列里，
 * 支持勾选可转的申请批量生成草稿采购订单（dryRun 只校验不落库）。
 */

export interface RequisitionLandingRow {
  requisitionId: string;
  requisitionNo?: string | null;
  title: string;
  status: string;
  approvalStatus?: string | null;
  supplierId?: string | null;
  supplierName?: string | null;
  totalAmount?: number | null;
  itemCount: number;
  hasOrder: boolean;
  requiredDate?: string | null;
  createdAt: string;
  ageDays: number;
  blockers: string[];
  warnings: string[];
  canConvert: boolean;
  nextAction: string;
  hint: string;
}

export interface RequisitionLandingBoard {
  rows: RequisitionLandingRow[];
  total: number;
  ready: number;
  blocked: number;
  stale: number;
  converted: number;
  readyAmount: number;
  staleDays: number;
  hint: string;
}

export interface RequisitionLandingQuery {
  only?: 'risk' | 'all';
  staleDays?: number;
}

export interface RequisitionLandingResult {
  requisitionId: string;
  requisitionNo?: string | null;
  title: string;
  ok: boolean;
  created: boolean;
  poNo?: string | null;
  amount?: number | null;
  reason: string;
}

export interface RequisitionLandingConvertResult {
  requested: number;
  converted: number;
  skipped: number;
  dryRun: boolean;
  amount: number;
  results: RequisitionLandingResult[];
  hint: string;
}

export const requisitionLandingApi = {
  board: async (
    params?: RequisitionLandingQuery
  ): Promise<ApiResponse<RequisitionLandingBoard>> => {
    return apiClient.scm.get('/purchase-requisitions/landing-board', { params });
  },

  convert: async (
    ids: string[],
    dryRun = false
  ): Promise<ApiResponse<RequisitionLandingConvertResult>> => {
    return apiClient.scm.post('/purchase-requisitions/landing-convert', { ids, dryRun });
  },
};
