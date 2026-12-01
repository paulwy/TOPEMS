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
