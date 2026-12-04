import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface ChangeQuotaRow {
  orderId: string;
  orderNo: string;
  orderStatus: string;
  orderAmount: number;
  contractId: string;
  contractNo: string;
  contractStatus: string;
  supplierName?: string | null;
  daysLeft?: number | null;
  contractTotalAmount: number;
  contractRemainingAmount: number;
  slack?: number | null;
  tight: boolean;
  blockedReason?: string | null;
  hint: string;
}

export interface ChangeQuotaBoard {
  rows: ChangeQuotaRow[];
  total: number;
  tight: number;
  blocked: number;
  headroomAmount: number;
  hint: string;
}

export const changeQuotaBoardApi = {
  board: async (tight = false): Promise<ApiResponse<ChangeQuotaBoard>> => {
    return apiClient.scm.get('/purchase-orders/change-quota-board', {
      params: tight ? { tight: true } : undefined,
    });
  },
};
