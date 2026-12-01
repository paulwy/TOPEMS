import apiClient from '../client';
import type { ApiResponse } from '../client';

/** T117：物料采购台账——同一颗料的历史采购画像 */
export interface CatalogSummary {
  materials: number;
  orders: number;
  totalAmount: number;
  wideCount: number;
  singleSourceCount: number;
  widestMaterial?: string | null;
  widestSpread: number;
}

export interface CatalogRow {
  productCode: string;
  productName: string;
  specification?: string | null;
  unit?: string | null;
  orderCount: number;
  totalQty: number;
  totalAmount: number;
  avgPrice: number;
  minPrice: number;
  maxPrice: number;
  lastPrice: number;
  lastOrderDate?: string | null;
  supplierCount: number;
  inflightQty: number;
  priceSpread: number;
  priceState: 'single' | 'stable' | 'watch' | 'wide' | string;
  hint: string;
}

export interface CatalogBoard {
  summary: CatalogSummary;
  items: CatalogRow[];
}

export const materialCatalogApi = {
  board: async (keyword?: string): Promise<ApiResponse<CatalogBoard>> => {
    return apiClient.scm.get('/purchase-items/catalog', {
      params: keyword ? { keyword } : undefined,
    });
  },
};

/** T118：同一颗料由谁供过——价格、交期、可用性一次看清 */
export interface MaterialSupplierRow {
  supplierId: string;
  supplierName: string;
  supplierStatus?: string | null;
  selectable: boolean;
  orders: number;
  qty: number;
  avgPrice: number;
  minPrice: number;
  lastPrice: number;
  lastDate?: string | null;
  leadTimeDays?: number | null;
  score: number;
  best: boolean;
  reason: string;
}

export interface MaterialSupplierBoard {
  productCode: string;
  productName: string;
  suppliers: number;
  selectableSuppliers: number;
  basePrice: number;
  items: MaterialSupplierRow[];
}

export const materialSupplierApi = {
  board: async (code: string): Promise<ApiResponse<MaterialSupplierBoard>> => {
    return apiClient.scm.get(
      `/purchase-items/catalog/${encodeURIComponent(code)}/suppliers`,
    );
  },
};

/** T119：一颗料、一张单——算出该找谁之后直接落草稿单 */
export interface QuickOrderRequest {
  supplierId: string;
  productCode: string;
  productName?: string;
  specification?: string;
  unit?: string;
  quantity: number;
  unitPrice?: number;
  leadDays?: number;
  remarks?: string;
}

export interface QuickOrderReceipt {
  orderId: string;
  orderNo: string;
  supplierId: string;
  supplierName: string;
  productCode: string;
  productName: string;
  quantity: number;
  unitPrice: number;
  totalAmount: number;
  expectedDate: string;
  status: string;
  hint: string;
}

export const quickOrderApi = {
  submit: async (req: QuickOrderRequest): Promise<ApiResponse<QuickOrderReceipt>> => {
    return apiClient.scm.post('/purchase-items/quick-order', req);
  },
};
