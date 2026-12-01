import apiClient from '../client';
import type { ApiResponse } from '../client';

/** T120：草稿单提交就绪体检——提交前把每种会被拦的问题说清楚 */
export interface DraftIssue {
  level: 'block' | 'warn' | string;
  code: string;
  text: string;
}

export interface DraftRow {
  orderId: string;
  orderNo: string;
  supplierName: string;
  supplierStatus?: string | null;
  headAmount: number;
  itemAmount: number;
  itemCount: number;
  orderDate?: string | null;
  expectedDate?: string | null;
  firstCode?: string | null;
  issues: DraftIssue[];
  ready: boolean;
}

export interface DraftSummary {
  drafts: number;
  ready: number;
  blocked: number;
  warnOnly: number;
}

export interface DraftBoard {
  summary: DraftSummary;
  hint: string;
  items: DraftRow[];
}

export const draftReadinessApi = {
  board: async (): Promise<ApiResponse<DraftBoard>> => {
    return apiClient.scm.get('/purchase-orders/draft-readiness');
  },
};

/** T121：一键修——表头金额对齐明细合计、缺到货日按约定交期补上 */
export interface DraftFixReceipt {
  orderId: string;
  orderNo: string;
  fixed: string[];
  remaining: string[];
  headAmount: number;
  itemAmount: number;
  expectedDate?: string | null;
  hint: string;
}

export const draftFixApi = {
  fix: async (orderId: string): Promise<ApiResponse<DraftFixReceipt>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/fix-draft`);
  },
};
