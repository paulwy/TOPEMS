import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * 合同额度守卫（T133）。
 * GET  /api/scm/purchase-contracts/quota-board
 * GET  /api/scm/purchase-contracts/{id}/attached-orders
 * POST /api/scm/purchase-orders/detach-contract
 *
 * 合同挂上去之后没人看额度：合同额 10 万、挂了 12 万也照样挂。这里把每份合同的
 * 占用算出来，超额标红，挂错的单能直接摘下来（已完成/已关闭的不许摘）。
 */
export type QuotaLevel = 'ok' | 'watch' | 'over' | 'noQuota' | 'expired';

export interface QuotaRow {
  contractId: string;
  contractNo: string;
  title: string;
  supplierName: string;
  totalAmount: number;
  usedAmount: number;
  remainingAmount: number;
  usagePct: number;
  orderCount: number;
  lastOrderDay: string | null;
  expiryDate: string | null;
  level: QuotaLevel;
  hint: string;
}

export interface QuotaBoard {
  contracts: QuotaRow[];
  totalContracts: number;
  overCount: number;
  watchCount: number;
  expiredCount: number;
  totalAmount: number;
  usedAmount: number;
  hint: string;
}

export interface AttachedOrder {
  orderId: string;
  poNo: string;
  amount: number;
  status: string;
  orderDay: string | null;
  detachable: boolean;
  blockReason: string | null;
}

export interface AttachedOrders {
  contractId: string;
  contractNo: string;
  totalAmount: number;
  orders: AttachedOrder[];
}

export interface DetachReceipt {
  detached: number;
  amount: number;
  hint: string;
}

export const contractQuotaApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<QuotaBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<QuotaBoard>(`/purchase-contracts/quota-board${suffix}`);
  },
  attachedOrders(contractId: string): Promise<ApiResponse<AttachedOrders>> {
    return apiClient.scm.get<AttachedOrders>(`/purchase-contracts/${contractId}/attached-orders`);
  },
  detach(orderIds: string[]): Promise<ApiResponse<DetachReceipt>> {
    return apiClient.scm.post<DetachReceipt>('/purchase-orders/detach-contract', { orderIds });
  },
};
