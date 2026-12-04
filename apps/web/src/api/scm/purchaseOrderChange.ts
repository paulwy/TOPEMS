import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单变更与剩余终止（T70）
 *
 * 订单审批后以前完全锁死：交期要顺延、供应商只能供一半，都只能口头确认。
 * 这里把变更做成留痕动作，终止则记录关闭原因。
 */

export interface PoChangePreviewItem {
  lineNo: number;
  itemName: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unitPrice: number;
  totalPrice: number;
}

export interface PoChangePreview {
  orderId: string;
  poNo: string;
  status: string;
  changeable: boolean;
  blockReason?: string | null;
  receivedInbounds: number;
  changeCount: number;
  expectedDate?: string | null;
  totalAmount: number;
  /** T154：订单挂着合同时带出合同额度，变更前可先看会不会超 */
  contractId?: string | null;
  contractNo?: string | null;
  contractStatus?: string | null;
  contractDaysLeft?: number | null;
  contractTotalAmount?: number | null;
  contractRemainingAmount?: number | null;
  items: PoChangePreviewItem[];
}

export interface PoChangeItemInput {
  lineNo: number;
  quantity?: number;
  unitPrice?: number;
}

export interface PoChangePayload {
  expectedDate?: string;
  items: PoChangeItemInput[];
  reason: string;
}

export interface PoChangeResult {
  orderId: string;
  poNo: string;
  changeNo: number;
  beforeTotal: number;
  afterTotal: number;
  changedLines: number;
}

export interface PoTerminateResult {
  orderId: string;
  poNo: string;
  status: string;
  cancelledLines: number;
  reason: string;
}

export const purchaseOrderChange = {
  preview: async (orderId: string): Promise<ApiResponse<PoChangePreview>> => {
    return apiClient.scm.get(`/purchase-orders/${orderId}/change/preview`);
  },
  apply: async (
    orderId: string,
    payload: PoChangePayload
  ): Promise<ApiResponse<PoChangeResult>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/change`, payload);
  },
  terminate: async (orderId: string, reason: string): Promise<ApiResponse<PoTerminateResult>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/terminate`, { reason });
  },
};
