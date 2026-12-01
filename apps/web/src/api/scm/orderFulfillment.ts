import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单履约台账（/api/scm/purchase-orders/fulfillment，T86）
 *
 * 订了 500、到货 300、入库 280，剩下 220 谁去追？这页把四个数摆在一起，
 * 并给出两个出口：到货未入库的一键补建入库单，部分交货的尾量一键结案。
 */

export type FulfillmentState =
  | 'settled'
  | 'over'
  | 'complete'
  | 'awaiting_inbound'
  | 'partial'
  | 'in_transit'
  | 'no_delivery';

export interface FulfillmentRow {
  id: string;
  poNo: string;
  supplierName?: string | null;
  status: string;
  orderDate?: string | null;
  expectedDate?: string | null;
  orderedQuantity: number;
  arrivedQuantity: number;
  pendingQuantity: number;
  receivedQuantity: number;
  remainingQuantity: number;
  shortClosedQuantity: number;
  lineCount: number;
  inboundNumber?: string | null;
  state: FulfillmentState | string;
  canCloseShort: boolean;
  canAdoptArrival: boolean;
}

export interface FulfillmentSummary {
  totalOrders: number;
  completeOrders: number;
  partialOrders: number;
  awaitingInbound: number;
  inTransit: number;
  noDelivery: number;
  overReceived: number;
  settledOrders: number;
  remainingQuantity: number;
  shortClosedQuantity: number;
}

export interface FulfillmentLedger {
  summary: FulfillmentSummary;
  items: FulfillmentRow[];
}

export interface CloseShortResult {
  purchaseOrderId: string;
  poNo: string;
  previousStatus: string;
  status: string;
  orderedQuantity: number;
  receivedQuantity: number;
  shortClosedQuantity: number;
}

export interface AdoptArrivalResult {
  purchaseOrderId: string;
  poNo: string;
  inboundOrderId: string;
  inboundOrderNumber: string;
  created: boolean;
  quantity: number;
}

export const orderFulfillmentApi = {
  ledger: async (params?: {
    status?: string;
    limit?: number;
  }): Promise<ApiResponse<FulfillmentLedger>> => {
    return apiClient.scm.get('/purchase-orders/fulfillment', { params });
  },

  closeShort: async (id: string): Promise<ApiResponse<CloseShortResult>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/fulfillment/close-short`);
  },

  adoptArrival: async (id: string): Promise<ApiResponse<AdoptArrivalResult>> => {
    return apiClient.scm.post(`/purchase-orders/${id}/fulfillment/adopt-arrival`);
  },
};
