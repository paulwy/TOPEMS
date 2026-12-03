import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 退货后续处置类型：供应商补发 / 质量扣款 */
export type FollowupType = 'replacement' | 'deduction';
export type FollowupStatus = 'pending' | 'done' | 'waived';

export interface ReturnFollowup {
  id: string;
  followupNumber: string;
  returnOrderId: string;
  returnNumber: string;
  followupType: FollowupType;
  followupTypeLabel: string;
  status: FollowupStatus;
  statusLabel: string;
  quantity: number;
  amount: number;
  receivedQuantity: number;
  varianceQuantity: number;
  noticeId?: string | null;
  noticeNumber?: string | null;
  remark?: string | null;
  completedAt?: string | null;
  createdAt: string;
}

export interface ReturnFollowupSummary {
  replacements: number;
  deductedAmount: number;
  pending: number;
}

export interface ReturnFollowupListData {
  items: ReturnFollowup[];
  total: number;
  summary: ReturnFollowupSummary;
}

export interface CreateFollowupRequest {
  followup_type: FollowupType;
  quantity?: number;
  amount?: number;
  remark?: string;
}

export interface CreateFollowupResult {
  id: string;
  followupNumber: string;
  followupType: FollowupType;
  status: FollowupStatus;
  noticeNumber?: string | null;
  created: boolean;
}

/** 补发闭环体检（T80）：一张补发现在卡在哪一步 */
export interface ClosureRow {
  id: string;
  followupNumber: string;
  returnNumber: string;
  returnOrderId: string;
  supplierName?: string | null;
  materialCode?: string | null;
  materialName?: string | null;
  quantity: number;
  noticeNumber?: string | null;
  noticeStatus?: string | null;
  arrivalDate?: string | null;
  inspectionNumber?: string | null;
  inspectionStatus?: string | null;
  dispositionType?: string | null;
  receivedQuantity?: number | null;
  state: 'waiting' | 'stale' | 'arrived' | 'inspecting' | 'closable' | 'rejected' | 'missing';
  stateLabel: string;
  action: string;
  waitingDays: number;
  canClose: boolean;
}

export interface ClosureSummary {
  pending: number;
  waiting: number;
  arrived: number;
  inspecting: number;
  closable: number;
  rejected: number;
  stale: number;
}

export interface ClosureOverview {
  days: number;
  staleDays: number;
  summary: ClosureSummary;
  items: ClosureRow[];
}

export interface CompleteFollowupResult {
  id: string;
  followupNumber: string;
  quantity: number;
  receivedQuantity: number;
  varianceQuantity: number;
}

export interface CloseReadyResult {
  closed: number;
  numbers: string[];
  skipped: number;
}

export const returnFollowupApi = {
  /** 某张退货单的后续处置 */
  listByReturn: async (returnOrderId: string): Promise<ApiResponse<ReturnFollowup[]>> => {
    return apiClient.scm.get(`/incoming-returns/${returnOrderId}/followups`);
  },

  /** 全部后续处置（用于列表页标注与台账） */
  list: async (params?: {
    status?: string;
    followup_type?: string;
    keyword?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<ReturnFollowupListData>> => {
    return apiClient.scm.get('/return-followups', { params });
  },

  /** 登记补发（自动生成到货通知）或扣款 */
  create: async (
    returnOrderId: string,
    body: CreateFollowupRequest
  ): Promise<ApiResponse<CreateFollowupResult>> => {
    return apiClient.scm.post(`/incoming-returns/${returnOrderId}/followups`, body);
  },

  /** 补发闭环体检：待收货 / 待检验 / 检验中 / 可闭环 / 补发不合格 */
  closureOverview: async (days = 180): Promise<ApiResponse<ClosureOverview>> => {
    return apiClient.scm.get('/return-followups/closure-overview', { params: { days } });
  },

  /** 手动闭环补发（可回填实收数量） */
  complete: async (
    followupId: string,
    body?: { received_quantity?: number; remark?: string }
  ): Promise<ApiResponse<CompleteFollowupResult>> => {
    return apiClient.scm.post(`/return-followups/${followupId}/complete`, body ?? {});
  },

  /** 一键闭环所有「检验合格 / 让步接收」的补发 */
  closeReady: async (days = 180): Promise<ApiResponse<CloseReadyResult>> => {
    return apiClient.scm.post('/return-followups/close-ready', { days });
  },

  /** 放弃处置（供应商已用别的方式赔付） */
  waive: async (
    followupId: string,
    remark?: string
  ): Promise<ApiResponse<CreateFollowupResult>> => {
    return apiClient.scm.post(`/return-followups/${followupId}/waive`, { remark });
  },
};

export default returnFollowupApi;
