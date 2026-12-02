import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 定标前体检（/api/scm/sourcing/award-readiness，T138）
 *
 * 定标是有后果的：定完自动关单、未中标的受邀供应商全部置 declined，后续转单再按中标报价
 * 逐行复制明细。报价少行、有效期已过、供应商停用或仍在冻结、只招到一家，这些坑以前
 * 全靠人记，现在体检先算出来，通过的可以单份或批量定标。
 */
export type AwardAction = 'award' | 'negotiate' | 'fix' | 'wait' | 'done' | 'dead';

export interface ReadinessRow {
  inquiryId: string;
  inquiryNo: string;
  title: string;
  status: string;
  deadline?: string | null;
  daysLeft?: number | null;
  itemCount: number;
  targetAmount: number;
  submittedQuotes: number;
  submittedSuppliers: number;
  minSuppliers: number;
  bestQuoteId?: string | null;
  bestQuoteNo?: string | null;
  bestSupplierId?: string | null;
  bestSupplierName?: string | null;
  bestAmount?: number | null;
  bestDeliveryDays?: number | null;
  bestValidUntil?: string | null;
  bestLines: number;
  secondAmount?: number | null;
  gapPct?: number | null;
  overTargetPct?: number | null;
  blockers: string[];
  warnings: string[];
  canAward: boolean;
  overridable: boolean;
  nextAction: AwardAction;
  hint: string;
}

export interface ReadinessBoard {
  rows: ReadinessRow[];
  total: number;
  ready: number;
  negotiate: number;
  blocked: number;
  waiting: number;
  dead: number;
  readyAmount: number;
  minSuppliers: number;
  hint: string;
}

export interface AwardResult {
  inquiryId: string;
  inquiryNo: string;
  ok: boolean;
  quoteId?: string | null;
  quoteNo?: string | null;
  supplierName?: string | null;
  amount: number;
  reason: string;
}

export interface AwardSummary {
  requested: number;
  awarded: number;
  skipped: number;
  dryRun: boolean;
  results: AwardResult[];
  hint: string;
}

export const awardReadinessApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<ReadinessBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<ReadinessBoard>(`/sourcing/award-readiness${suffix}`);
  },
  award(payload: {
    inquiryId?: string;
    quoteId?: string;
    dryRun?: boolean;
    overrideReason?: string;
  }): Promise<ApiResponse<AwardSummary>> {
    return apiClient.scm.post<AwardSummary>('/sourcing/award-readiness/award', payload);
  },
};
