import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单终止剩余台账（/api/scm/purchase-orders/termination-ledger，T157）
 *
 * 终止剩余只写 closed_reason 就结束，事后想复盘「停了几单、谁家老被停、
 * 什么原因」只能翻库。这里按时间窗汇总终止单与原因分布。
 */

export interface TerminationRow {
  orderId: string;
  orderNo: string;
  supplierName?: string | null;
  contractNo?: string | null;
  totalAmount: number;
  itemCount: number;
  inboundCount: number;
  reason: string;
  closedAt?: string | null;
  openDays?: number | null;
}

export interface TerminationReason {
  reason: string;
  count: number;
  amount: number;
}

export interface TerminationLedger {
  rows: TerminationRow[];
  total: number;
  suppliers: number;
  closedAmount: number;
  repeatSuppliers: number;
  avgOpenDays: number;
  topReasons: TerminationReason[];
  windowDays: number;
  hint: string;
}

export const poTerminationLedgerApi = {
  ledger: async (days = 90, keyword?: string): Promise<ApiResponse<TerminationLedger>> => {
    return apiClient.scm.get('/purchase-orders/termination-ledger', {
      params: { days, ...(keyword ? { keyword } : {}) },
    });
  },
};
