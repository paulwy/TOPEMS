import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 同料多供应商价差体检（/api/scm/purchase-orders/material-price-spread，T165）
 *
 * 同一物料在窗口内各供应商的最近成交价横着比，给出价差幅度与按最低价可省金额。
 * 物料按名称归一化后完全相等分组，不做包含匹配。
 */

export interface SupplierPrice {
  supplierName: string;
  unitPrice: number;
  quantity: number;
  lastOrderDate?: string | null;
}

export interface SpreadRow {
  itemName: string;
  supplierCount: number;
  minPrice: number;
  maxPrice: number;
  spreadPct: number;
  totalQuantity: number;
  totalAmount: number;
  potentialSaving: number;
  bestSupplier: string;
  worstSupplier: string;
  risk: 'high' | 'medium' | 'ok' | 'single';
  hint: string;
  suppliers: SupplierPrice[];
}

export interface SpreadBoard {
  rows: SpreadRow[];
  totalItems: number;
  high: number;
  medium: number;
  ok: number;
  single: number;
  potentialSaving: number;
  comparableAmount: number;
  maxSpreadPct: number;
  days: number;
  hint: string;
}

export const materialPriceSpreadApi = {
  board: async (days = 365): Promise<ApiResponse<SpreadBoard>> => {
    return apiClient.scm.get('/purchase-orders/material-price-spread', { params: { days } });
  },
};
