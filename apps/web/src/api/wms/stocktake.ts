import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  StockTake,
  StockTakeItem,
  CreateStockTakeRequest,
  CreateStockTakeItemRequest,
  CountItemRequest,
  PaginationParams,
} from './types';

export const stockTakeApi = {
  /**
   * 盘点列表：后端 `list_stock_takes` 返回 `{ stock_takes, total, page, page_size }`
   * （不是 `PaginatedResponse` 的 `items`），此前按 `items` 取值导致列表恒空。
   */
  list: async (
    params?: PaginationParams
  ): Promise<
    ApiResponse<{ stock_takes: StockTake[]; total: number; page: number; page_size: number }>
  > => {
    return apiClient.wms.get('/stock-takes', { params });
  },

  get: async (id: string): Promise<ApiResponse<StockTake>> => {
    return apiClient.wms.get(`/stock-takes/${id}`);
  },

  create: async (data: CreateStockTakeRequest): Promise<ApiResponse<StockTake>> => {
    return apiClient.wms.post('/stock-takes', data);
  },

  update: async (id: string, data: Partial<StockTake>): Promise<ApiResponse<StockTake>> => {
    return apiClient.wms.put(`/stock-takes/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.wms.delete(`/stock-takes/${id}`);
  },

  listItems: async (
    id: string
  ): Promise<
    ApiResponse<{
      items: StockTakeItem[];
      total: number;
      completed_count: number;
      discrepancy_count: number;
    }>
  > => {
    return apiClient.wms.get(`/stock-takes/${id}/items`);
  },

  getItem: async (id: string, item_id: string): Promise<ApiResponse<StockTakeItem>> => {
    return apiClient.wms.get(`/stock-takes/${id}/items/${item_id}`);
  },

  createItem: async (
    id: string,
    data: CreateStockTakeItemRequest
  ): Promise<ApiResponse<StockTakeItem>> => {
    return apiClient.wms.post(`/stock-takes/${id}/items`, data);
  },

  updateItem: async (
    id: string,
    item_id: string,
    data: Partial<StockTakeItem>
  ): Promise<ApiResponse<StockTakeItem>> => {
    return apiClient.wms.put(`/stock-takes/${id}/items/${item_id}`, data);
  },

  deleteItem: async (id: string, item_id: string): Promise<ApiResponse<string>> => {
    return apiClient.wms.delete(`/stock-takes/${id}/items/${item_id}`);
  },

  start: async (id: string): Promise<ApiResponse<StockTake>> => {
    return apiClient.wms.post(`/stock-takes/${id}/start`);
  },

  count: async (
    id: string,
    items: CountItemRequest[]
  ): Promise<ApiResponse<{ message: string }>> => {
    return apiClient.wms.post(`/stock-takes/${id}/count`, items);
  },

  complete: async (id: string): Promise<ApiResponse<StockTake>> => {
    return apiClient.wms.post(`/stock-takes/${id}/complete`);
  },

  /**
   * 取消盘点：必须走专用端点。
   * PUT /stock-takes/{id} 明确拒绝改状态（后端返回 400「盘点单状态请使用开始/取消/完成/调整接口」），
   * 此前详情页用 update(id, {status:'cancelled'}) 是必然失败的坏调用。
   */
  cancel: async (id: string): Promise<ApiResponse<StockTake>> => {
    return apiClient.wms.post(`/stock-takes/${id}/cancel`, {});
  },

  adjust: async (id: string): Promise<ApiResponse<{ message: string }>> => {
    return apiClient.wms.post(`/stock-takes/${id}/adjust`);
  },
};

export default stockTakeApi;
