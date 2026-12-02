import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 退货单库存冲销体检与补冲（/api/scm/incoming-returns/stock-*，T143）
 *
 * 退货单 status 走到 shipped / completed，但「有没有真的从库存里减掉」没人管：
 * 没有 return_out 流水，账上库存就虚高；多冲一次，库存又被凭空吃掉。
 */
export type ClosureAction = 'ok' | 'post' | 'reverse';

export interface ClosureRow {
  returnId: string;
  returnNumber: string;
  status: string;
  materialName?: string | null;
  materialCode?: string | null;
  unit?: string | null;
  quantity: number;
  supplierName?: string | null;
  poNo?: string | null;
  warehouseName?: string | null;
  shippedAt?: string | null;
  daysSince?: number | null;
  movementCount: number;
  movementQuantity: number;
  gap: number;
  movementNo?: string | null;
  settlementMode?: string | null;
  settlementAmount: number;
  blockers: string[];
  warnings: string[];
  canPost: boolean;
  nextAction: ClosureAction;
  hint: string;
}

export interface ClosureBoard {
  rows: ClosureRow[];
  total: number;
  matched: number;
  missing: number;
  over: number;
  unsettled: number;
  stale: number;
  totalQuantity: number;
  hint: string;
}

export interface PostResult {
  returnId: string;
  returnNumber: string;
  kind: string;
  quantity: number;
  ok: boolean;
  movementNo?: string | null;
  reason: string;
}

export interface PostSummary {
  requested: number;
  posted: number;
  skipped: number;
  dryRun: boolean;
  results: PostResult[];
  hint: string;
}

export const returnStockClosureApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<ClosureBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<ClosureBoard>(`/incoming-returns/stock-board${suffix}`);
  },
  post(payload: { returnIds?: string[]; dryRun?: boolean }): Promise<ApiResponse<PostSummary>> {
    return apiClient.scm.post<PostSummary>('/incoming-returns/stock-post', payload);
  },
};
