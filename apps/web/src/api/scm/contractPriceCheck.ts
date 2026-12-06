import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 订单价 vs 合同价逐行体检（/api/scm/purchase-orders/contract-price-check，T164）
 *
 * 已承诺订单的每条明细，拿单价去比生效合同里的同名明细单价，
 * 给出偏离度、这次多付多少钱与分档。明细没有物料编码，按名称归一化匹配。
 */

export type PriceStatus = 'ok' | 'over' | 'high' | 'under' | 'noReference';

export interface ContractPriceRow {
  orderId: string;
  poNo: string;
  status: string;
  lineNo: number;
  itemName: string;
  supplierName?: string | null;
  quantity: number;
  unitPrice: number;
  lineAmount: number;
  refPrice?: number | null;
  refContractNo?: string | null;
  sameSupplier: boolean;
  deviationPct?: number | null;
  overpaid: number;
  priceStatus: PriceStatus;
  priceLabel: string;
  risk: 'high' | 'medium' | 'ok';
  hint: string;
}

export interface ContractPriceBoard {
  rows: ContractPriceRow[];
  totalLines: number;
  high: number;
  over: number;
  under: number;
  ok: number;
  noReference: number;
  overpaidAmount: number;
  orderedAmount: number;
  maxDeviationPct: number;
  hint: string;
}

export const contractPriceCheckApi = {
  board: async (overOnly = false): Promise<ApiResponse<ContractPriceBoard>> => {
    return apiClient.scm.get('/purchase-orders/contract-price-check', {
      params: overOnly ? { over: true } : {},
    });
  },
};

export interface FixOutcome {
  itemId: string;
  poNo: string;
  lineNo: number;
  itemName: string;
  beforePrice: number;
  afterPrice: number;
  beforeTotal: number;
  afterTotal: number;
  changeNo?: number | null;
  ok: boolean;
  reason: string;
}

export interface FixSummary {
  requested: number;
  fixed: number;
  skipped: number;
  dryRun: boolean;
  beforeAmount: number;
  afterAmount: number;
  saved: number;
  results: FixOutcome[];
  hint: string;
}

/** 按合同价回填超价明细（T167）：服务端取合同价，前端只负责确认。 */
export const contractPriceFixApi = {
  fix: async (payload: {
    orderIds?: string[];
    dryRun: boolean;
    reason?: string;
  }): Promise<ApiResponse<FixSummary>> => {
    return apiClient.scm.post<FixSummary>('/purchase-orders/contract-price-fix', payload);
  },
};
