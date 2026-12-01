import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * 退货结算台账（T127）。
 * 退货单发出去/完成后，「钱怎么回来」没有记录：退款、换货、折让扣款、核销。
 */
export type SettleMode = 'refund' | 'replace' | 'deduct' | 'writeoff';

export interface SettleBoardItem {
  id: string;
  returnNumber: string;
  supplierId: string | null;
  supplierName: string | null;
  materialCode: string | null;
  materialName: string | null;
  unit: string | null;
  returnQuantity: number;
  reason: string | null;
  status: string;
  shippedAt: string | null;
  settlementMode: SettleMode | null;
  settlementAmount: number | null;
  settlementNote: string | null;
  settledAt: string | null;
}

export interface SettleBoard {
  summary: {
    openReturns: number;
    openQuantity: number;
    settledReturns: number;
    settledAmount: number;
    bySupplier: {
      supplierId: string | null;
      supplierName: string;
      returns: number;
      quantity: number;
      settledAmount: number;
    }[];
  };
  items: SettleBoardItem[];
  hint: string;
}

export interface SettleReceipt {
  returnId: string;
  returnNumber: string;
  mode: SettleMode;
  modeLabel: string;
  amount: number | null;
  hint: string;
}

export const returnSettlementApi = {
  board: (): Promise<ApiResponse<SettleBoard>> =>
    apiClient.scm.get('/incoming-returns/settlement-board'),
  settle: (
    returnId: string,
    payload: { mode: SettleMode; amount?: number | null; note?: string | null }
  ): Promise<ApiResponse<SettleReceipt>> =>
    apiClient.scm.post(`/incoming-returns/${returnId}/settle`, payload),
};
