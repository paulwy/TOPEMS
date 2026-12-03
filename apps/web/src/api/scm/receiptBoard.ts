import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 收货台：待收入库单体检与批量收货（/api/scm/inbound-orders/receipt-*，T141）
 *
 * `POST /inbound-orders/{id}/receive` 一直能收，但前端只有一个平铺列表：
 * 到货日过了没、单据挂了半个月没人收、供应商早被冻结了还在往里收、
 * 采购单其实已经关闭了，全靠人一张张点开看；批量收货也没有。
 */
export type ReceiptAction = 'receive' | 'review' | 'fix';

export interface ReceiptRow {
  inboundId: string;
  orderNumber: string;
  poNo?: string | null;
  purchaseOrderId?: string | null;
  poStatus?: string | null;
  supplierName?: string | null;
  supplierStatus?: string | null;
  frozen: boolean;
  expectedDate?: string | null;
  daysLate?: number | null;
  quantity: number;
  amount: number;
  createdAt: string;
  agingDays: number;
  blockers: string[];
  warnings: string[];
  canReceive: boolean;
  nextAction: ReceiptAction;
  hint: string;
}

export interface ReceiptBoard {
  rows: ReceiptRow[];
  total: number;
  ready: number;
  review: number;
  fix: number;
  overdue: number;
  frozen: number;
  totalQuantity: number;
  totalAmount: number;
  oldestDays: number;
  hint: string;
}

export interface ReceiptResult {
  inboundId: string;
  orderNumber: string;
  poNo?: string | null;
  quantity: number;
  ok: boolean;
  reason: string;
}

export interface ReceiptSummary {
  requested: number;
  received: number;
  skipped: number;
  dryRun: boolean;
  results: ReceiptResult[];
  hint: string;
}

export const receiptBoardApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<ReceiptBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<ReceiptBoard>(`/inbound-orders/receipt-board${suffix}`);
  },
  receive(payload: {
    inboundIds?: string[];
    dryRun?: boolean;
  }): Promise<ApiResponse<ReceiptSummary>> {
    return apiClient.scm.post<ReceiptSummary>('/inbound-orders/receive-batch', payload);
  },
};
