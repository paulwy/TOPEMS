import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  SupplierDeliveryAppointment,
  CreateSupplierDeliveryAppointmentRequest,
  UpdateSupplierDeliveryAppointmentRequest,
  DeliveryAppointmentQueryParams,
  DeliveryAppointmentApprovalRequest,
  DeliveryAppointmentArrivalRequest,
  DeliveryAppointmentCompleteRequest,
  DeliveryAppointmentCancelRequest,
  DeliveryAppointmentStats,
} from './types';

export const deliveryAppointmentApi = {
  list: async (
    params?: DeliveryAppointmentQueryParams
  ): Promise<ApiResponse<PaginatedResponse<SupplierDeliveryAppointment>>> => {
    return apiClient.scm.get('/delivery-appointments', { params });
  },

  create: async (
    data: CreateSupplierDeliveryAppointmentRequest
  ): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.post('/delivery-appointments', data);
  },

  get: async (id: string): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.get(`/delivery-appointments/${id}`);
  },

  update: async (
    id: string,
    data: UpdateSupplierDeliveryAppointmentRequest
  ): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.put(`/delivery-appointments/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.scm.delete(`/delivery-appointments/${id}`);
  },

  approve: async (
    id: string,
    data?: DeliveryAppointmentApprovalRequest
  ): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.post(`/delivery-appointments/${id}/approve`, data || {});
  },

  reject: async (
    id: string,
    data?: DeliveryAppointmentApprovalRequest
  ): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.post(`/delivery-appointments/${id}/reject`, data || {});
  },

  confirmArrival: async (
    id: string,
    data?: DeliveryAppointmentArrivalRequest
  ): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.post(`/delivery-appointments/${id}/confirm-arrival`, data || {});
  },

  complete: async (
    id: string,
    data?: DeliveryAppointmentCompleteRequest
  ): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.post(`/delivery-appointments/${id}/complete`, data || {});
  },

  cancel: async (
    id: string,
    data?: DeliveryAppointmentCancelRequest
  ): Promise<ApiResponse<SupplierDeliveryAppointment>> => {
    return apiClient.scm.post(`/delivery-appointments/${id}/cancel`, data || {});
  },

  stats: async (): Promise<ApiResponse<DeliveryAppointmentStats>> => {
    return apiClient.scm.get('/delivery-appointments/stats');
  },

  /**
   * 概览统计（T55）：所有计数都排除软删，与列表 total 同口径。
   * 原来的 /stats 漏了 `deleted_at IS NULL`，会出现"概览 4 条 / 列表 2 条"。
   */
  overview: async (): Promise<ApiResponse<DeliveryOverview>> => {
    return apiClient.scm.get('/delivery-appointments/overview');
  },
};

/** 排期分布：未完结预约按「距预约日」切桶。 */
export interface DeliveryScheduleBucket {
  /** 送货日期已过、仍未报到 */
  overdue: number;
  /** 送货日期就是今天 */
  today: number;
  /** 未来 7 天内（不含今天） */
  next_7_days: number;
  /** 7 天以后 */
  later: number;
}

export interface DeliveryOverview {
  total: number;
  by_status: Record<string, number>;
  schedule: DeliveryScheduleBucket;
  pending_approval: number;
  awaiting_arrival: number;
  in_progress: number;
  completed: number;
  canceled: number;
  /** 完成率：分母剔除取消单 */
  completion_rate: number;
  /** 准点率：已完成且实际到货不晚于预约日 */
  on_time_rate: number;
  late: number;
}
