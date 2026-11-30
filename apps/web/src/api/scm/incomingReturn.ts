import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';

/** 退货单状态：pending 待发运 / shipped 已发运 / completed 已办结 */
export type ReturnOrderStatus = 'pending' | 'shipped' | 'completed';

export interface ReturnOrder {
  id: string;
  return_number: string;
  inspection_number?: string | null;
  notice_number?: string | null;
  purchase_order_number?: string | null;
  supplier_id?: string | null;
  supplier_name?: string | null;
  warehouse_name?: string | null;
  material_code?: string | null;
  material_name?: string | null;
  specification?: string | null;
  unit?: string | null;
  batch_number?: string | null;
  return_quantity: number;
  reason?: string | null;
  status: ReturnOrderStatus;
  status_label: string;
  shipped_at?: string | null;
  completed_at?: string | null;
  created_at?: string | null;
}

export interface ReturnStatusBucket {
  status: ReturnOrderStatus;
  label: string;
  count: number;
  quantity: number;
}

export interface ReturnOrderSummary {
  total: number;
  pending: number;
  shipped: number;
  completed: number;
  total_quantity: number;
  buckets: ReturnStatusBucket[];
}

export interface ReturnOrderListData {
  items: ReturnOrder[];
  total: number;
  page: number;
  page_size: number;
  summary: ReturnOrderSummary;
}

export interface ReturnOrderQueryParams {
  page?: number;
  page_size?: number;
  status?: string;
  keyword?: string;
}

export interface ReturnActionResult {
  id: string;
  return_number: string;
  status: ReturnOrderStatus;
  status_label: string;
  changed: boolean;
}

export const incomingReturnApi = {
  list: async (
    params?: ReturnOrderQueryParams
  ): Promise<ApiResponse<ReturnOrderListData & PaginatedResponse<ReturnOrder>>> => {
    return apiClient.scm.get('/incoming-returns', { params });
  },

  /** 确认发运：待发运 → 已发运 */
  ship: async (id: string, remark?: string): Promise<ApiResponse<ReturnActionResult>> => {
    return apiClient.scm.post(`/incoming-returns/${id}/ship`, { remark });
  },

  /** 办结：已发运 → 已办结 */
  complete: async (id: string, remark?: string): Promise<ApiResponse<ReturnActionResult>> => {
    return apiClient.scm.post(`/incoming-returns/${id}/complete`, { remark });
  },
};

export default incomingReturnApi;
