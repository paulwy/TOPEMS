import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * 合同覆盖体检（T132）。
 * GET  /api/scm/purchase-orders/contract-coverage
 * POST /api/scm/purchase-orders/attach-contract
 *
 * 合同台账只算挂着合同的单；合同外跑掉的订单没人统计 —— 谁家该签年度框架、
 * 谁家按单采购就行，这里算清楚，并支持一键把现成合同挂上去。
 */
export type CoverageAdvice = 'signFramework' | 'watch' | 'perOrder';

export interface ContractOption {
  contractId: string;
  contractNo: string;
  title: string;
  totalAmount: number;
  expiryDate: string | null;
  remainingAmount: number;
}

export interface CoverageRow {
  supplierId: string;
  supplierName: string;
  orderCount: number;
  amount: number;
  firstDay: string | null;
  lastDay: string | null;
  advice: CoverageAdvice;
  hint: string;
  contracts: ContractOption[];
}

export interface CoverageBoard {
  totalOrders: number;
  totalAmount: number;
  attachable: number;
  rows: CoverageRow[];
  hint: string;
}

export interface AttachReceipt {
  contractNo: string;
  attached: number;
  amount: number;
  hint: string;
}

export const contractCoverageApi = {
  board(): Promise<ApiResponse<CoverageBoard>> {
    return apiClient.scm.get<CoverageBoard>('/purchase-orders/contract-coverage');
  },
  attach(payload: {
    contractId: string;
    supplierId?: string;
    orderIds?: string[];
  }): Promise<ApiResponse<AttachReceipt>> {
    return apiClient.scm.post<AttachReceipt>('/purchase-orders/attach-contract', payload);
  },
};
