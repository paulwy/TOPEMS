import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购明细价格体检与批量改价（/api/scm/purchase-orders/price-*，T145）
 *
 * 和 T88 的成交价涨幅监控互补：那个盯已成交订单的悄悄涨价，
 * 这个在订单还没批、货还没发的时候，逐行比同料近 N 天成交均价/最低/最高。
 */
export type PriceAction = 'ok' | 'watch' | 'high' | 'low' | 'noBaseline' | 'zero';

export interface PriceRow {
  itemId: string;
  orderId: string;
  poNo: string;
  status: string;
  supplierId?: string | null;
  supplierName?: string | null;
  lineNo: number;
  itemName: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unitPrice: number;
  lineTotal: number;
  avgPrice?: number | null;
  minPrice?: number | null;
  maxPrice?: number | null;
  samples: number;
  deviationPct?: number | null;
  impactAmount: number;
  blockers: string[];
  warnings: string[];
  canRevise: boolean;
  nextAction: PriceAction;
  hint: string;
}

export interface PriceBoard {
  rows: PriceRow[];
  total: number;
  ok: number;
  watch: number;
  high: number;
  low: number;
  noBaseline: number;
  zero: number;
  ready: number;
  overpayAmount: number;
  days: number;
  hint: string;
}

export interface ReviseItemPayload {
  itemId: string;
  unitPrice: number;
}

export interface ReviseOutcome {
  itemId: string;
  poNo: string;
  lineNo: number;
  itemName: string;
  beforePrice: number;
  afterPrice: number;
  beforeTotal: number;
  afterTotal: number;
  changeNo?: number | null;
  ok: boolean;
  reason: string;
}

export interface ReviseSummary {
  requested: number;
  revised: number;
  skipped: number;
  dryRun: boolean;
  beforeAmount: number;
  afterAmount: number;
  results: ReviseOutcome[];
  hint: string;
}

export const poPriceBoardApi = {
  board(params?: {
    only?: 'risk' | 'all';
    days?: number;
  }): Promise<ApiResponse<PriceBoard>> {
    const search = new URLSearchParams();
    if (params?.only) search.set('only', params.only);
    if (params?.days) search.set('days', String(params.days));
    const suffix = search.toString() ? `?${search.toString()}` : '';
    return apiClient.scm.get<PriceBoard>(`/purchase-orders/price-board${suffix}`);
  },
  revise(payload: {
    items: ReviseItemPayload[];
    dryRun?: boolean;
    reason?: string;
  }): Promise<ApiResponse<ReviseSummary>> {
    return apiClient.scm.post<ReviseSummary>('/purchase-orders/price-revise', payload);
  },
};
