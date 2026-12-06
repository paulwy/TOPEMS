import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 供应商响应时效考核（T204） */

export interface SupplierScore {
  supplierName: string;
  requests: number;
  responded: number;
  pending: number;
  overdue: number;
  escalated: number;
  avgRespondHours: number;
  overdueRate: number;
  escalationRate: number;
  score: number;
  grade: string;
  /** T206：该供应商落下的整改动作，总数 / 未闭环 / 已闭环 */
  actionsTotal: number;
  actionsOpen: number;
  actionsClosed: number;
  /** T209：复评定级状态 none / reviewing / decided */
  reviewStatus: string;
  reviewVerdict: string | null;
  reviewVerdictLabel: string | null;
  reviewedOn: string | null;
  /** T211：有效期与剩余天数（负数为已过期） */
  reviewValidUntil: string | null;
  reviewDaysLeft: number | null;
}

export interface ReviewResult {
  supplierName: string;
  verdict: string;
  verdictLabel: string;
  /** T213：本次定级自动销号的复评待办数 */
  closedFollowups: number;
  message: string;
}

export async function submitSupplierReview(payload: {
  supplierName: string;
  verdict: 'keep' | 'downgrade' | 'backup';
  note?: string;
}): Promise<ReviewResult> {
  const res = await apiClient.scm.post<ApiResponse<ReviewResult>>(
    '/purchase-orders/health-supplier-receipts/supplier-scorecard/reviews',
    payload,
  );
  return (res as unknown as { data: ReviewResult }).data;
}

export interface SupplierScorecard {
  suppliers: SupplierScore[];
  totalSuppliers: number;
  avgRespondHours: number;
  belowThreshold: number;
  hint: string;
  basis: string;
}

export interface ToActionsResult {
  created: number;
  skipped: number;
  suppliers: number;
  message: string;
}

export interface RelapseFollowupResult {
  created: number;
  skipped: number;
  suppliers: number;
  message: string;
}

export async function createFollowupsForRelapses(): Promise<RelapseFollowupResult> {
  const res = await apiClient.scm.post<ApiResponse<RelapseFollowupResult>>(
    '/purchase-orders/health-supplier-receipts/supplier-scorecard/relapses/to-followups',
  );
  return (res as unknown as { data: RelapseFollowupResult }).data;
}

export async function createActionsForLowSuppliers(): Promise<ToActionsResult> {
  const res = await apiClient.scm.post<ApiResponse<ToActionsResult>>(
    '/purchase-orders/health-supplier-receipts/supplier-scorecard/to-actions',
  );
  return (res as unknown as { data: ToActionsResult }).data;
}

export async function fetchSupplierScorecard(): Promise<SupplierScorecard> {
  const res = await apiClient.scm.get<ApiResponse<SupplierScorecard>>(
    '/purchase-orders/health-supplier-receipts/supplier-scorecard',
  );
  return (res as unknown as { data: SupplierScorecard }).data;
}
