import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { InventoryAlertQueryParams, InventoryAlertResponse } from './types';

/**
 * 库存预警（只读）：滞销 / 超储 / 缺货三类风险的识别清单与汇总。
 *
 * 判定口径与库存周转页共用同一套库存数据，差别是按「覆盖天数」给出处置判断，
 * 而不是周转率排名。阈值可通过 slow_days / overstock_days 现场调整。
 */
export const inventoryAlertApi = {
  list: async (
    params?: InventoryAlertQueryParams
  ): Promise<ApiResponse<InventoryAlertResponse>> => {
    return apiClient.scm.get('/inventory-alerts', { params });
  },
};

export default inventoryAlertApi;
