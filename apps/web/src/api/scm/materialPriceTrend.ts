import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 物料价格走势（/api/scm/purchase-orders/price-trend，T169）
 *
 * 同一个物料的历史成交价串成序列，回答“这个料最近是不是在涨、涨了几轮”。
 * 与 T165 同料价差互补：那边看横向供应商差价，这边看纵向时间走势。
 */

export interface PricePoint {
  orderNo: string;
  orderDate?: string | null;
  unitPrice: number;
  quantity: number;
  supplierName: string;
  changedPct?: number | null;
}

export interface TrendRow {
  itemName: string;
  points: PricePoint[];
  lastPrice: number;
  prevPrice?: number | null;
  changePct?: number | null;
  firstPrice: number;
  minPrice: number;
  maxPrice: number;
  amplitudePct: number;
  streak: number;
  trend: 'up' | 'down' | 'flat';
  orderCount: number;
  totalQuantity: number;
  lastSupplier: string;
  lastDate?: string | null;
  hint: string;
}

export interface TrendBoard {
  rows: TrendRow[];
  totalItems: number;
  rising: number;
  falling: number;
  flat: number;
  maxChangePct: number;
  days: number;
  hint: string;
}

export const materialPriceTrendApi = {
  board: async (days = 365, item?: string): Promise<ApiResponse<TrendBoard>> => {
    return apiClient.scm.get('/purchase-orders/price-trend', { params: { days, item } });
  },
};
