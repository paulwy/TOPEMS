import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 入库单与库存流水对账（/api/scm/inbound-orders/stock-reconcile*，T142）
 *
 * 收货会写 purchase_in 流水，但质检入库、发货登记等来路把单据置成 received
 * 却没写流水，于是就出现「货收了、单结了、库里没这笔账」。库存台账只有 SKU 维度
 * 的账实差异，指不出是哪张入库单漏的。
 */
export type ReconcileAction = 'ok' | 'backfill' | 'adjust' | 'review';

export interface ReconcileRow {
  inboundId: string;
  orderNumber: string;
  poNo?: string | null;
  supplierName?: string | null;
  status: string;
  receivedAt?: string | null;
  daysSince?: number | null;
  quantity: number;
  movementCount: number;
  movementQuantity: number;
  gap: number;
  unit?: string | null;
  itemName?: string | null;
  movementNo?: string | null;
  warehouseId?: string | null;
  blockers: string[];
  warnings: string[];
  canFix: boolean;
  nextAction: ReconcileAction;
  hint: string;
}

export interface ReconcileBoard {
  rows: ReconcileRow[];
  total: number;
  matched: number;
  missing: number;
  mismatch: number;
  duplicate: number;
  orphan: number;
  gapQuantity: number;
  days: number;
  hint: string;
}

export interface FixResult {
  inboundId: string;
  orderNumber: string;
  kind: string;
  quantity: number;
  ok: boolean;
  movementNo?: string | null;
  reason: string;
}

export interface FixSummary {
  requested: number;
  fixed: number;
  skipped: number;
  dryRun: boolean;
  results: FixResult[];
  hint: string;
}

export const stockReconcileApi = {
  board(only?: 'risk' | 'all', days?: number): Promise<ApiResponse<ReconcileBoard>> {
    const params = new URLSearchParams();
    if (only) params.set('only', only);
    if (days) params.set('days', String(days));
    const suffix = params.toString() ? `?${params.toString()}` : '';
    return apiClient.scm.get<ReconcileBoard>(`/inbound-orders/stock-reconcile${suffix}`);
  },
  fix(payload: { inboundIds?: string[]; dryRun?: boolean }): Promise<ApiResponse<FixSummary>> {
    return apiClient.scm.post<FixSummary>('/inbound-orders/stock-reconcile-fix', payload);
  },
};
