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

  // 取消必须走专用接口：PUT /outbound-orders/{id} 带 status 会被后端拒绝
  cancel: async (id: string): Promise<ApiResponse<{ id: string; status: string }>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/cancel`);
  },

  // 审批状态无法从单据字段推出（packing + in_progress 既可能是「待提交」也可能是「审批中」），
  // 由后端按审批事件派生
  getApproval: async (
    id: string
  ): Promise<
    ApiResponse<{
      order_id: string;
      approval_state: 'none' | 'pending';
      /** 最近一次提交审批的操作人（迁移 20261224150300 之前的历史事件为空） */
      submitted_by?: string | null;
      submitted_at?: string | null;
    }>
  > => {
    return apiClient.wms.get(`/outbound-orders/${id}/approval`);
  },

  // packing → shipping 是审批迁移，只能经审批接口，不能直接改状态
  startApproval: async (
    id: string,
    data: { operator: string; comment?: string }
  ): Promise<ApiResponse<{ status: string; approval_state: string }>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/approval/start`, data);
  },

  approve: async (
    id: string,
    data: { operator: string; comment?: string }
  ): Promise<ApiResponse<{ id: string; status: string }>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/approval/approve`, data);
  },

  reject: async (
    id: string,
    data: { operator: string; comment?: string }
  ): Promise<ApiResponse<{ id: string; status: string }>> => {
    return apiClient.wms.post(`/outbound-orders/${id}/approval/reject`, data);
  },
};

export async function listOutboundOrders(
  params?: PaginationParams
): Promise<ApiResponse<PaginatedResponse<OutboundOrder>>> {
  return outboundOrderApi.list(params);
}

export { wavePickApi } from './wavePick';

export default outboundOrderApi;
