import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商风险画像（/api/scm/suppliers/risk-profile，T168）
 *
 * 供应商 360 是“选中一家看细节”，这里反过来：按供应商把在途与历史订单聚合成一张排行，
 * 把 T162 主数据缺口、T164 合同价、T166 订单六项信号落到“这家反复出哪类问题”。
 */

export interface SupplierRiskRow {
  supplierId: string;
  supplierName: string;
  registered: boolean;
  orderCount: number;
  orderAmount: number;
  contractCount: number;
  contractAmount: number;
  noContractCount: number;
  noContractAmount: number;
  contractInvalidCount: number;
  priceAboveLines: number;
  overpaidAmount: number;
  noRequisitionCount: number;
  score: number;
  risk: 'high' | 'medium' | 'ok';
  flags: string[];
  hint: string;
}

export interface SupplierRiskBoard {
  rows: SupplierRiskRow[];
  totalSuppliers: number;
  high: number;
  medium: number;
  ok: number;
  noContractAmount: number;
  overpaidAmount: number;
  unregistered: number;
  hint: string;
}

export const supplierRiskProfileApi = {
  board: async (params?: { risk?: boolean }): Promise<ApiResponse<SupplierRiskBoard>> =>
    apiClient.scm.get('/suppliers/risk-profile', { params }),
};
