import apiClient from '../client';
import type { ApiResponse, PaginatedResponse, PaginationParams } from '../client';
import type {
  IncomingInspection,
  CreateIncomingInspectionRequest,
  UpdateIncomingInspectionRequest,
  IncomingInspectionQueryParams,
  InspectionResultRequest,
  IncomingNotice,
  CreateIncomingNoticeRequest,
  UpdateIncomingNoticeRequest,
} from './types';

export const incomingInspectionApi = {
  list: async (
    params?: IncomingInspectionQueryParams
  ): Promise<ApiResponse<PaginatedResponse<IncomingInspection>>> => {
    return apiClient.scm.get('/incoming-inspections', { params });
  },

  create: async (
    data: CreateIncomingInspectionRequest
  ): Promise<ApiResponse<IncomingInspection>> => {
    return apiClient.scm.post('/incoming-inspections', data);
  },

  get: async (id: string): Promise<ApiResponse<IncomingInspection>> => {
    return apiClient.scm.get(`/incoming-inspections/${id}`);
  },

  update: async (
    id: string,
    data: UpdateIncomingInspectionRequest
  ): Promise<ApiResponse<IncomingInspection>> => {
    return apiClient.scm.put(`/incoming-inspections/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.scm.delete(`/incoming-inspections/${id}`);
  },

  pass: async (
    id: string,
    data: InspectionResultRequest
  ): Promise<ApiResponse<IncomingInspection>> => {
    return apiClient.scm.post(`/incoming-inspections/${id}/pass`, data);
  },

  reject: async (
    id: string,
    data: InspectionResultRequest
  ): Promise<ApiResponse<IncomingInspection>> => {
    return apiClient.scm.post(`/incoming-inspections/${id}/reject`, data);
  },

  /** T72：入库前预览——能不能入库、按多少合格数入、入库单号会是哪个 */
  inboundPreview: async (id: string): Promise<ApiResponse<InspectionInboundPreview>> => {
    return apiClient.scm.get(`/incoming-inspections/${id}/inbound-preview`);
  },

  /** T72：按合格数量生成质检入库单，并写库存流水、累加结存 */
  toInbound: async (id: string): Promise<ApiResponse<InspectionInboundResult>> => {
    return apiClient.scm.post(`/incoming-inspections/${id}/to-inbound`, {});
  },

  // ── 到货通知（/incoming-notices）──
  listNotices: async (
    params?: PaginationParams
  ): Promise<ApiResponse<PaginatedResponse<IncomingNotice>>> => {
    return apiClient.scm.get('/incoming-notices', { params });
  },

  createNotice: async (data: CreateIncomingNoticeRequest): Promise<ApiResponse<IncomingNotice>> => {
    return apiClient.scm.post('/incoming-notices', data);
  },

  getNotice: async (id: string): Promise<ApiResponse<IncomingNotice>> => {
    return apiClient.scm.get(`/incoming-notices/${id}`);
  },

  updateNotice: async (
    id: string,
    data: UpdateIncomingNoticeRequest
  ): Promise<ApiResponse<IncomingNotice>> => {
    return apiClient.scm.put(`/incoming-notices/${id}`, data);
  },

  deleteNotice: async (id: string): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.scm.delete(`/incoming-notices/${id}`);
  },
};

/** T72 质检入库预览 */
export interface InspectionInboundPreview {
  inspectionId: string;
  inspectionNumber: string;
  noticeNumber?: string | null;
  materialCode?: string | null;
  materialName?: string | null;
  unit?: string | null;
  passedQuantity: number;
  warehouseId?: string | null;
  warehouseName?: string | null;
  inboundNumber: string;
  blockReason?: string | null;
  alreadyInbound: boolean;
  existingInboundNumber?: string | null;
}

/** T72 质检入库结果 */
export interface InspectionInboundResult {
  inspectionId: string;
  inspectionNumber: string;
  inboundOrderId: string;
  inboundOrderNumber: string;
  movementNo: string;
  quantity: number;
  warehouseId?: string | null;
  warehouseName?: string | null;
}
