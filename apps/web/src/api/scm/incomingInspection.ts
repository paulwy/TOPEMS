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

  /** T74 不合格处置预览：可处置性、不合格数量、可选方式 */
  dispositionPreview: async (id: string): Promise<ApiResponse<DispositionPreview>> => {
    return apiClient.scm.get(`/incoming-inspections/${id}/disposition-preview`);
  },

  /** T74 提交不合格处置：return 退货 / scrap 报废 / accept 让步接收 */
  applyDisposition: async (
    id: string,
    data: DispositionRequest
  ): Promise<ApiResponse<DispositionResult>> => {
    return apiClient.scm.post(`/incoming-inspections/${id}/disposition`, data);
  },

  /** T75 检验单一致性体检：数量/状态/处置/入库单互相矛盾的单据 */
  consistency: async (): Promise<ApiResponse<InspectionConsistencyOverview>> => {
    return apiClient.scm.get('/incoming-inspections/consistency');
  },

  /** T75 自动修复（只处理能安全自愈的数量与状态矛盾，涉库存的会拒绝） */
  consistencyFix: async (id: string): Promise<ApiResponse<InspectionConsistencyFix>> => {
    return apiClient.scm.post(`/incoming-inspections/${id}/consistency-fix`, {});
  },

  /** T73 到货通知闭环摘要：到货 / 检验 / 入库进度与下一步 */
  noticeClosure: async (id: string): Promise<ApiResponse<NoticeClosure>> => {
    return apiClient.scm.get(`/incoming-notices/${id}/closure`);
  },

  /** T73 确认到货：pending -> arrived */
  confirmNoticeArrival: async (id: string): Promise<ApiResponse<ConfirmArrivalResult>> => {
    return apiClient.scm.post(`/incoming-notices/${id}/confirm-arrival`, {});
  },

  /** T73 指定收货仓库（已入库的通知后端会拒绝） */
  assignNoticeWarehouse: async (
    id: string,
    data: AssignWarehouseRequest
  ): Promise<ApiResponse<AssignWarehouseResult>> => {
    return apiClient.scm.post(`/incoming-notices/${id}/assign-warehouse`, data);
  },
};

/** T73 到货通知闭环摘要 */
export interface NoticeClosure {
  noticeId: string;
  noticeNumber: string;
  status: string;
  warehouseId?: string | null;
  warehouseName?: string | null;
  totalQuantity: number;
  inspectionCount: number;
  passedCount: number;
  inboundCount: number;
  inboundNumbers: string[];
  nextActions: string[];
}

export interface ConfirmArrivalResult {
  noticeId: string;
  noticeNumber: string;
  status: string;
  changed: boolean;
}

export interface AssignWarehouseRequest {
  warehouseId: string;
  warehouseName?: string;
}

export interface AssignWarehouseResult {
  noticeId: string;
  noticeNumber: string;
  warehouseId?: string | null;
  warehouseName?: string | null;
}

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

/** T74 不合格处置预览 */
export interface DispositionOption {
  value: string;
  label: string;
}

export interface DispositionPreview {
  inspectionId: string;
  inspectionNumber: string;
  status: string;
  failedQuantity: number;
  passedQuantity: number;
  hasDisposition: boolean;
  dispositionType?: string | null;
  dispositionReason?: string | null;
  warehouseId?: string | null;
  warehouseName?: string | null;
  options: DispositionOption[];
  blockReason?: string | null;
}

export interface DispositionRequest {
  action: 'return' | 'scrap' | 'accept';
  reason?: string;
}

export interface DispositionResult {
  inspectionId: string;
  inspectionNumber: string;
  dispositionType: string;
  dispositionLabel: string;
  failedQuantity: number;
  inboundOrderNumber?: string | null;
  /** T76 退货时生成：来料退货单（RET-*） */
  returnOrderNumber?: string | null;
  movementNo?: string | null;
  quantity?: number | null;
}

/** T75 一致性体检 */
export interface InspectionConsistencySummary {
  totalInspections: number;
  issueInspections: number;
  issueCount: number;
  highSeverity: number;
  fixable: number;
}

export interface InspectionConsistencyItem {
  id: string;
  inspectionNumber: string;
  materialCode?: string | null;
  materialName?: string | null;
  status: string;
  inspectedQuantity: number;
  passedQuantity: number;
  failedQuantity: number;
  dispositionType?: string | null;
  inboundOrderNumber?: string | null;
  inboundQuantity?: number | null;
  issueCode: string;
  issueLabel: string;
  severity: 'high' | 'medium' | string;
  fixable: boolean;
  fixHint?: string | null;
  message: string;
}

export interface InspectionConsistencyOverview {
  summary: InspectionConsistencySummary;
  items: InspectionConsistencyItem[];
}

export interface InspectionConsistencyFix {
  inspectionId: string;
  inspectionNumber: string;
  beforeStatus: string;
  afterStatus: string;
  beforePassed: number;
  afterPassed: number;
  beforeFailed: number;
  afterFailed: number;
  fixed: string[];
  message: string;
}
