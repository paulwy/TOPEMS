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

  /** 放弃处置（供应商已用别的方式赔付） */
  waive: async (followupId: string, remark?: string): Promise<ApiResponse<CreateFollowupResult>> => {
    return apiClient.scm.post(`/return-followups/${followupId}/waive`, { remark });
  },
};

export default returnFollowupApi;
