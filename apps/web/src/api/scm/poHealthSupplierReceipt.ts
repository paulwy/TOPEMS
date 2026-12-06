import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商协同回执台账（T198）
 */

export interface ReceiptRow {
  id: string;
  poNo: string;
  supplierName: string;
  channel: string;
  channelLabel: string;
  requestTitle: string;
  status: string;
  sentOn: string;
  sentAt: string;
  daysWaiting: number;
  stale: boolean;
  respondedAt: string | null;
  responseHours: number | null;
  responseNote: string | null;
  respondedBy: string | null;
  operatorName: string | null;
  /** T208：该供应商整改销号后再次低于考核线。 */
  supplierRelapsed: boolean;
}

export interface ReceiptBoard {
  asOf: string;
  requestCount: number;
  pendingCount: number;
  respondedCount: number;
  staleCount: number;
  responseRate: number;
  avgResponseHours: number | null;
  severity: string;
  hint: string;
  rows: ReceiptRow[];
}

export interface SendPayload {
  poNo: string;
  requestTitle: string;
  supplierName?: string;
  channel?: string;
}

export const poHealthSupplierReceiptApi = {
  board: async (): Promise<ApiResponse<ReceiptBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-supplier-receipts');
  },
  send: async (payload: SendPayload): Promise<ApiResponse<ReceiptBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-supplier-receipts/send', payload);
  },
  ack: async (id: string, note?: string): Promise<ApiResponse<ReceiptBoard>> => {
    return apiClient.scm.post('/purchase-orders/health-supplier-receipts/ack', { id, note });
  },
};
