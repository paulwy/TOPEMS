import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 已审批订单转入库单的落地体检与批量转单（/api/scm/purchase-orders/transfer-*，T140）
 *
 * 转单链路后端一直完整，但前端只有行按钮一张张点；失败原因只躺在
 * sync_retry_count / sync_error 里，页头「转单失败 0」看不出是没失败还是没人点过。
 * 另有一类脏数据：状态是 confirmed 但入库单快照不存在，收货台永远等不到货。
 */
export type TransferAction = 'transfer' | 'retry' | 'fix' | 'done' | 'broken';

export interface TransferRow {
  orderId: string;
  poNo: string;
  status: string;
  supplierName?: string | null;
  supplierStatus?: string | null;
  frozen: boolean;
  expectedDate?: string | null;
  daysToDeliver?: number | null;
  totalAmount: number;
  itemCount: number;
  quantityTotal: number;
  lineAmount: number;
  inboundOrderNumber?: string | null;
  inboundStatus?: string | null;
  transferredAt?: string | null;
  failedBefore: number;
  lastError?: string | null;
  blockers: string[];
  warnings: string[];
  canTransfer: boolean;
  nextAction: TransferAction;
  hint: string;
}

export interface TransferBoard {
  rows: TransferRow[];
  total: number;
  ready: number;
  retry: number;
  fix: number;
  done: number;
  broken: number;
  readyQuantity: number;
  hint: string;
}

export interface TransferResult {
  orderId: string;
  poNo: string;
  quantity: number;
  ok: boolean;
  inboundOrderNumber?: string | null;
  reason: string;
}

export interface TransferSummary {
  requested: number;
  transferred: number;
  skipped: number;
  dryRun: boolean;
  results: TransferResult[];
  hint: string;
}

export const inboundTransferApi = {
  board(only?: 'risk' | 'all'): Promise<ApiResponse<TransferBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<TransferBoard>(`/purchase-orders/transfer-board${suffix}`);
  },
  transfer(payload: {
    orderIds?: string[];
    dryRun?: boolean;
    warehouseId?: string;
  }): Promise<ApiResponse<TransferSummary>> {
    return apiClient.scm.post<TransferSummary>('/purchase-orders/transfer-batch', payload);
  },
};
