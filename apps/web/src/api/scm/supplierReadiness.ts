import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * 供应商「能不能下单」体检（T129）。
 * GET /api/scm/suppliers/readiness-board?only=blocked&scope=active
 * GET /api/scm/suppliers/{idOrNo}/readiness
 *
 * 状态、物料、价格、资质、冻结分散在五张表，只有真去下单被拒了才知道卡在哪。
 * 这里逐家给结论：block 挡住下单，warn 只是提醒。
 */
export interface ReadinessIssue {
  key: string;
  label: string;
  severity: 'block' | 'warn';
  detail: string;
}

export interface ReadinessRow {
  supplierId: string;
  supplierNo: string;
  supplierName: string;
  status: string;
  level: 'ready' | 'watch' | 'blocked';
  ready: boolean;
  materialCount: number;
  pricedCount: number;
  validCertCount: number;
  frozenCount: number;
  orderCount: number;
  fromAdmission: boolean;
  issues: ReadinessIssue[];
  fixableBySeed: boolean;
}

export interface ReadinessSummary {
  total: number;
  ready: number;
  watch: number;
  blocked: number;
  dormant: number;
}

export interface ReadinessBoard {
  summary: ReadinessSummary;
  rows: ReadinessRow[];
  hint: string;
}

export const supplierReadinessApi = {
  board(params?: { only?: string; scope?: string }): Promise<ApiResponse<ReadinessBoard>> {
    return apiClient.scm.get<ReadinessBoard>('/suppliers/readiness-board', {
      params: params ?? {},
    });
  },
  one(idOrNo: string): Promise<ApiResponse<ReadinessRow>> {
    return apiClient.scm.get<ReadinessRow>(
      `/suppliers/${encodeURIComponent(idOrNo)}/readiness`
    );
  },
};
