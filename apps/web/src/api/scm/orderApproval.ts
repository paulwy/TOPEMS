import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单审批体检与批量审批（/api/scm/purchase-orders/approval-*，T139）
 *
 * 审批原来只校验「当前是 pending」就置 approved，空壳单、金额对不上、交期已过、
 * 供应商停用或冻结、挂的合同过期、单价填错的单子点一下都能批，批完就按错单收货对账。
 * 这里先把每张待审批单的硬挡和提醒算清楚，再提供批量审批。
 */
export type ApprovalAction = 'approve' | 'review' | 'fix';

export interface ApprovalRow {
  orderId: string;
  poNo: string;
  supplierId?: string | null;
  supplierName?: string | null;
  supplierStatus?: string | null;
  frozen: boolean;
  orderDate?: string | null;
  expectedDate?: string | null;
  daysToDeliver?: number | null;
  totalAmount: number;
  itemCount: number;
  lineTotal: number;
  amountGap: number;
  contractNo?: string | null;
  contractExpiry?: string | null;
  contractTotal?: number | null;
  contractUsed: number;
  contractRemaining?: number | null;
  priceDeviationPct?: number | null;
  blockers: string[];
  warnings: string[];
  canApprove: boolean;
  nextAction: ApprovalAction;
  hint: string;
}

export interface ApprovalBoard {
  rows: ApprovalRow[];
  total: number;
  ready: number;
  review: number;
  blocked: number;
  readyAmount: number;
  hint: string;
}

export interface ApproveResult {
  orderId: string;
  poNo: string;
  supplierName?: string | null;
  totalAmount: number;
  ok: boolean;
  reason: string;
}

export interface ApproveSummary {
  requested: number;
  approved: number;
  skipped: number;
  dryRun: boolean;
  results: ApproveResult[];
  hint: string;
}

export const orderApprovalApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<ApprovalBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<ApprovalBoard>(`/purchase-orders/approval-board${suffix}`);
  },
  approve(payload: {
    orderIds?: string[];
    dryRun?: boolean;
    remarks?: string;
  }): Promise<ApiResponse<ApproveSummary>> {
    return apiClient.scm.post<ApproveSummary>('/purchase-orders/approve-batch', payload);
  },
};
