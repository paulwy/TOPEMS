import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单变更台账（/api/scm/purchase-orders/change-ledger，T156）
 *
 * 改单会写 `po_change_logs`，但此前只有写入没有查询入口。这里按时间窗把
 * 变更次数、金额增减、交期调整和原因列出来，方便月末复盘与审计。
 */

export interface ChangeLedgerRow {
  id: string;
  orderId: string;
  orderNo: string;
  changeNo: number;
  beforeTotal: number;
  afterTotal: number;
  delta: number;
  direction: 'increase' | 'decrease' | 'flat';
  beforeExpectedDate?: string | null;
  afterExpectedDate?: string | null;
  dateChanged: boolean;
  reason: string;
  changedBy?: string | null;
  createdAt: string;
}

export interface ChangeLedger {
  rows: ChangeLedgerRow[];
  total: number;
  orders: number;
  increaseAmount: number;
  decreaseAmount: number;
  netChange: number;
  dateChanges: number;
  windowDays: number;
  hint: string;
}

export const poChangeLedgerApi = {
  ledger: async (days = 90, keyword?: string): Promise<ApiResponse<ChangeLedger>> => {
    return apiClient.scm.get('/purchase-orders/change-ledger', {
      params: { days, ...(keyword ? { keyword } : {}) },
    });
  },
};
