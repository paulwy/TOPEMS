import apiClient from '@/api/client';
import type { ApiResponse } from '../client';

/**
 * MRP 建议转采购草稿单（T126）。
 * 建议运算出来后只有列表、没有去处；这里按物料聚成"一料一单"再落草稿。
 */
export interface MrpOrderBoardItem {
  materialCode: string;
  materialName: string;
  specification: string | null;
  unit: string | null;
  totalQuantity: number;
  suggestionCount: number;
  supplierId: string | null;
  supplierName: string | null;
  supplierStatus: string | null;
  earliestDelivery: string | null;
  ready: boolean;
  reason: string | null;
  suggestionIds: string[];
}

export interface MrpOrderBoard {
  summary: { materials: number; ready: number; blocked: number; suggestions: number };
  items: MrpOrderBoardItem[];
  hint: string;
}

export interface MrpCreatedOrder {
  orderId: string;
  orderNo: string;
  materialCode: string;
  quantity: number;
  unitPrice: number;
  amount: number;
  expectedDate: string;
  suggestionCount: number;
}

export interface MrpToOrdersReceipt {
  created: MrpCreatedOrder[];
  skipped: { materialCode: string; reason: string }[];
  hint: string;
}

export const mrpSuggestionOrderApi = {
  board: (): Promise<ApiResponse<MrpOrderBoard>> =>
    apiClient.scm.get('/mrp-suggestions/order-board'),
  toOrders: (materialCodes?: string[]): Promise<ApiResponse<MrpToOrdersReceipt>> =>
    apiClient.scm.post('/mrp-suggestions/to-orders', {
      material_codes: materialCodes,
    }),
};
