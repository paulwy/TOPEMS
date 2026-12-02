import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 合同生效体检与一键推进（/api/scm/purchase-contracts/activation-board，T136）
 *
 * 草稿走到生效这一段以前是裸状态机：金额空着、供应商已经冻结，点两下也能批成
 * approved。这里先把每份未生效合同卡在哪摆出来，体检通过的一步推到底。
 */
export type NextActionKind = 'submit' | 'approve' | 'fix' | 'none';

export interface ActivationRow {
  contractId: string;
  contractNo: string;
  title: string;
  supplierName: string;
  status: string;
  totalAmount: number;
  effectiveDate?: string | null;
  expiryDate?: string | null;
  daysLeft?: number | null;
  nextAction: NextActionKind;
  canAdvance: boolean;
  blockers: string[];
  warnings: string[];
  attachedOrders: number;
  lastYearAmount: number;
  hint: string;
}

export interface ActivationBoard {
  rows: ActivationRow[];
  total: number;
  submitReady: number;
  approveReady: number;
  blocked: number;
  amountBlocked: number;
  hint: string;
}

export interface AdvanceResult {
  contractId: string;
  contractNo: string;
  supplierName: string;
  action: NextActionKind;
  fromStatus: string;
  toStatus?: string | null;
  ok: boolean;
  reason: string;
}

export interface AdvanceSummary {
  requested: number;
  submitted: number;
  approved: number;
  skipped: number;
  wouldAdvance: number;
  dryRun: boolean;
  results: AdvanceResult[];
  hint: string;
}

export const contractActivationApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<ActivationBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<ActivationBoard>(`/purchase-contracts/activation-board${suffix}`);
  },
  advance(payload: {
    contractIds?: string[];
    dryRun?: boolean;
  }): Promise<ApiResponse<AdvanceSummary>> {
    return apiClient.scm.post<AdvanceSummary>('/purchase-contracts/advance-activation', payload);
  },
};
