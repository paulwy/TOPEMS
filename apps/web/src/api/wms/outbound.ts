import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  OutboundOrder,
  OutboundOrderItem,
  CreateOutboundOrderRequest,
  CreateOutboundOrderItemRequest,
  ShipItemRequest,
  PaginationParams,
} from './types';

export const outboundOrderApi = {
  list: async (
    params?: PaginationParams
  ): Promise<ApiResponse<PaginatedResponse<OutboundOrder>>> => {
    return apiClient.wms.get('/outbound-orders', { params });
  },

  get: async (id: string): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.get(`/outbound-orders/${id}`);
  },

  create: async (data: CreateOutboundOrderRequest): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.post('/outbound-orders', data);
  },

  update: async (id: string, data: Partial<OutboundOrder>): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.put(`/outbound-orders/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.wms.delete(`/outbound-orders/${id}`);
  },

  listItems: async (
    order_id: string
  ): Promise<ApiResponse<{ items: OutboundOrderItem[]; total: number }>> => {
    return apiClient.wms.get(`/outbound-orders/${order_id}/items`);
  },

  createItem: async (
    order_id: string,
    data: CreateOutboundOrderItemRequest
  ): Promise<ApiResponse<OutboundOrderItem>> => {
    return apiClient.wms.post(`/outbound-orders/${order_id}/items`, data);
  },

  updateItem: async (
    order_id: string,
    item_id: string,
    data: Partial<OutboundOrderItem>
  ): Promise<ApiResponse<OutboundOrderItem>> => {
    return apiClient.wms.put(`/outbound-orders/${order_id}/items/${item_id}`, data);
  },

  deleteItem: async (order_id: string, item_id: string): Promise<ApiResponse<string>> => {
    return apiClient.wms.delete(`/outbound-orders/${order_id}/items/${item_id}`);
  },

  confirm: async (id: string): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/confirm`);
  },

  pick: async (id: string): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/pick`);
  },

  pack: async (id: string): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/pack`);
  },

  ship: async (id: string, items: ShipItemRequest[]): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/ship`, items);
  },

  complete: async (id: string): Promise<ApiResponse<OutboundOrder>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/complete`);
  },
};

export async function listOutboundOrders(
  params?: PaginationParams
): Promise<ApiResponse<PaginatedResponse<OutboundOrder>>> {
  return outboundOrderApi.list(params);
}

export async function confirmOutboundOrder(id: string): Promise<ApiResponse<OutboundOrder>> {
  return outboundOrderApi.confirm(id);
}

export { wavePickApi } from './wavePick';
export {
  listWavePicks,
  getWavePick,
  createWavePick,
  updateWavePick,
  deleteWavePick,
  listWavePickItems,
  assignWavePick,
  startWavePick,
  completeWavePick,
  cancelWavePick,
} from './wavePick';

export default outboundOrderApi;
