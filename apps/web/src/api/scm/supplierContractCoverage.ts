import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商合同覆盖与采购集中度看板（/api/scm/supplier-contracts/coverage-board，T159）
 *
 * T158 从订单看「这单挂没挂合同」，这里换成供应商视角：
 * 谁还在无合同供货、谁的采购额占比过高（断供风险）。
 */

export type CoverageRisk = 'high' | 'medium' | 'ok';

export interface CoverageRow {
  supplierId?: string | null;
  supplierName: string;
  activeContracts: number;
  contractAmount: number;
  orderCount: number;
  orderAmount: number;
  noContractOrders: number;
  noContractAmount: number;
  coverageRate: number;
  concentration: number;
  risk: CoverageRisk;
  reasons: string[];
  hint: string;
}

export interface CoverageBoard {
  rows: CoverageRow[];
  total: number;
  high: number;
  medium: number;
  noContractSuppliers: number;
  noContractAmount: number;
  totalOrderAmount: number;
  topSupplier?: string | null;
  topShare: number;
  windowDays: number;
  unboundContracts: number;
  hint: string;
}

export const supplierContractCoverageApi = {
  board: async (days = 365, onlyRisk = false): Promise<ApiResponse<CoverageBoard>> => {
    return apiClient.scm.get('/supplier-contracts/coverage-board', {
      params: { days, ...(onlyRisk ? { risk: true } : {}) },
    });
  },
};
