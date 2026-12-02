import apiClient from '../client';
import type { ApiResponse, PaginationParams } from '../client';
import type {
  InventoryMovementResult,
  InventoryOverview,
  InventoryStockResult,
} from './types';

export interface InventoryMovementQuery extends PaginationParams {
  movement_type?: string;
  keyword?: string;
}

/**
 * 库存台账（T59）。
 *
 * 快照表与流水表一直有数据，但 SCM 里没有任何入口能看到，
 * 收货/出库产生的流水只能查数据库。这三个接口把账摊开。
 */
export const inventoryLedgerApi = {
  overview: async (): Promise<ApiResponse<InventoryOverview>> => {
    return apiClient.scm.get('/inventory/overview');
  },

  stock: async (): Promise<ApiResponse<InventoryStockResult>> => {
    return apiClient.scm.get('/inventory/stock');
  },

  movements: async (
    params?: InventoryMovementQuery
  ): Promise<ApiResponse<InventoryMovementResult>> => {
    return apiClient.scm.get('/inventory/movements', { params });
  },
};
