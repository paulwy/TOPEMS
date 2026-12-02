import apiClient from '../client';
import type { ApiResponse, PaginationParams } from '../client';
import type {
  InboundReceiptListResult,
  InboundReceiptSummary,
  ReceiveInboundResult,
} from './types';

export interface InboundReceiptQuery extends PaginationParams {
  status?: string;
  keyword?: string;
}

/**
 * 入库单收货（T58）。
 *
 * T57 之后入库单会以 `pending` 落到快照表，但没有列表、没有收货动作，
 * 单据和库存就此停住。这三个接口补上后半段。
 */
export const inboundReceiptApi = {
  list: async (params?: InboundReceiptQuery): Promise<ApiResponse<InboundReceiptListResult>> => {
    return apiClient.scm.get('/inbound-orders', { params });
  },

  summary: async (): Promise<ApiResponse<InboundReceiptSummary>> => {
    return apiClient.scm.get('/inbound-orders/receipt-summary');
  },

  /** 确认收货：入库单 pending→received，写库存流水，采购单 confirmed→completed */
  receive: async (id: string): Promise<ApiResponse<ReceiveInboundResult>> => {
    return apiClient.scm.post(`/inbound-orders/${id}/receive`);
  },
};
