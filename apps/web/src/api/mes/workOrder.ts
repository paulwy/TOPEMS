import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  PaginationParams,
  WorkOrder,
  CreateWorkOrderRequest,
  UpdateWorkOrderRequest,
} from './types';

export const workOrderApi = {
  async list(params?: PaginationParams): Promise<
    ApiResponse<{
      work_orders: WorkOrder[];
      /** 总数；cursor 续页默认不算（后端返回 null），由调用方沿用上一页已知值 */
      total: number | null;
      page: number;
      page_size: number;
      /** keyset 下一页游标；满页才有，末页为 null */
      next_cursor?: string | null;
    }>
  > {
    const searchParams = new URLSearchParams();
    if (params?.page) searchParams.set('page', params.page.toString());
    if (params?.page_size) searchParams.set('page_size', params.page_size.toString());
    if (params?.search) searchParams.set('search', params.search);
    if (params?.status) searchParams.set('status', params.status);
    if (params?.work_station) searchParams.set('work_station', params.work_station);
    if (params?.planned_from) searchParams.set('planned_from', params.planned_from);
    if (params?.planned_to) searchParams.set('planned_to', params.planned_to);
    if (params?.cursor) searchParams.set('cursor', params.cursor);
    if (params?.with_total) searchParams.set('with_total', 'true');

    const queryString = searchParams.toString();
    return apiClient.mes.get(`/work-orders${queryString ? `?${queryString}` : ''}`);
  },

  /** 工位值域（列表筛选下拉），与列表展示的 pp.work_station_name 同源 */
  async workStations(): Promise<ApiResponse<{ work_stations: string[] }>> {
    return apiClient.mes.get('/work-orders/work-stations');
  },

  async get(id: string): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.get(`/work-orders/${id}`);
  },

  async create(data: CreateWorkOrderRequest): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.post('/work-orders', data);
  },

  async update(id: string, data: UpdateWorkOrderRequest): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.put(`/work-orders/${id}`, data);
  },

  async delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.mes.delete(`/work-orders/${id}`);
  },

  async start(id: string): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.put(`/work-orders/${id}/start`);
  },

  async complete(id: string): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.put(`/work-orders/${id}/complete`);
  },

  async cancel(id: string): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.put(`/work-orders/${id}/cancel`);
  },

  async pause(id: string): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.put(`/work-orders/${id}/pause`);
  },

  async resume(id: string): Promise<ApiResponse<WorkOrder>> {
    return apiClient.mes.put(`/work-orders/${id}/resume`);
  },
};
