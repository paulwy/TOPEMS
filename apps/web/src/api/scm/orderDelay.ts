import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单交期延误预警与催办闭环（/api/scm/purchase-orders/delay-watch，T89）
 *
 * 订单下达后 expected_date 是死的，供应商口头改期只留在电话里。这里把「还剩多少没交、
 * 逾期几天」摆出来，催办与改期都留痕，新交期直接回写订单。
 */

export interface DelayRow {
  id: string;
  poNo: string;
  supplierId?: string | null;
  supplierName?: string | null;
  status: string;
  orderDate?: string | null;
  promisedDate: string;
  orderedQuantity: number;
  receivedQuantity: number;
  remainingQuantity: number;
  overdueDays: number;
  level: string;
  lineCount: number;
  urgeCount: number;
  lastUrgeAt?: string | null;
  lastOwner?: string | null;
  nextPromiseDate?: string | null;
  lastRemark?: string | null;
  lastFollowupId?: string | null;
}

export interface DelaySummary {
  orders: number;
  overdueOrders: number;
  critical: number;
  warn: number;
  notice: number;
  dueSoon: number;
  overdueQuantity: number;
  avgOverdueDays: number;
  maxOverdueDays: number;
  urgedOrders: number;
  promisedOrders: number;
}

export interface DelayLedger {
  horizonDays: number;
  summary: DelaySummary;
  items: DelayRow[];
}

export interface DelayFollowup {
  id: string;
  orderId: string;
  orderNo: string;
  action: string;
  level?: string | null;
  overdueDays: number;
  remainingQuantity: number;
  promisedDate?: string | null;
  channel?: string | null;
  owner?: string | null;
  remark?: string | null;
  status: string;
  createdAt?: string | null;
}

export interface UrgeResult {
  followup: DelayFollowup;
  urgeCount: number;
}

export interface PromiseResult {
  followup: DelayFollowup;
  previousPromisedDate?: string | null;
  newPromisedDate: string;
  previousOverdueDays: number;
  newOverdueDays: number;
}

export const orderDelayApi = {
  ledger: async (params?: {
    horizon?: number;
    limit?: number;
  }): Promise<ApiResponse<DelayLedger>> => {
    return apiClient.scm.get('/purchase-orders/delay-watch', { params });
  },

  urge: async (
    orderId: string,
    payload?: { channel?: string; owner?: string; remark?: string }
  ): Promise<ApiResponse<UrgeResult>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/delay/urge`, payload ?? {});
  },

  promise: async (
    orderId: string,
    payload: { promisedDate: string; remark?: string; owner?: string }
  ): Promise<ApiResponse<PromiseResult>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/delay/promise`, payload);
  },

  followups: async (orderId: string): Promise<ApiResponse<DelayFollowup[]>> => {
    return apiClient.scm.get(`/purchase-orders/${orderId}/delay/followups`);
  },
};
