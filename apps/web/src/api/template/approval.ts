/**
 * Template · 模板审批流 API 绑定
 *
 * 后端: doc 服务 `governance_handlers`，真源表 `core_doc_template_approvals`。
 * 路由:
 *   GET  /templates/{id}/approvals
 *   POST /templates/{id}/approvals        （= 提交审批，等价 /submit）
 *   POST /templates/{id}/submit
 *   GET  /templates/approvals/pending
 *   GET  /templates/approvals/my-pending   （全部待审里排除本人提交的）
 *   GET  /templates/approvals/my-submitted （提交人 = 当前用户）
 *   GET  /templates/approvals/my-history   （提交人或审批人 = 当前用户）
 *   GET  /templates/approvals/{id}
 *   POST /templates/approvals/{id}/approve
 *   POST /templates/approvals/{id}/reject
 *   POST /templates/approvals/{id}/cancel  （只有提交人能撤销）
 *
 * 字段口径：审批单只记录「模板 + 版本 + 状态 + 提交人/审批人 + 备注」，
 * 没有 request_type / priority / approvers 这类路由表字段——要加要求就等于要建新表，
 * 当前不建（见 docs/audit/2026-12/待决项拍板-2026-12-13.md）。
 */

import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';

export type ApprovalStatus = 'pending' | 'approved' | 'rejected' | 'cancelled';

export interface ApprovalRequest {
  id: string;
  template_id: string;
  template_name?: string;
  /** 被提交审批的模板版本号 */
  version: number;
  status: ApprovalStatus;
  submitter?: string;
  submitter_name?: string;
  /** 提交说明 */
  comment?: string;
  reviewer?: string;
  reviewer_name?: string;
  /** 审批意见（通过或驳回都会写在这里） */
  review_comment?: string;
  created_at: string;
  decided_at?: string;
}

export interface CreateApprovalRequest {
  /** 不传 = 取该模板最新版本 */
  version?: number;
  comment?: string;
}

export interface ApproveRequest {
  comment?: string;
}

export interface RejectRequest {
  /** 驳回原因，后端写入 review_comment */
  comment?: string;
}

/** 列表端点统一只支持页码参数（按创建时间倒序）。 */
export interface ApprovalListParams {
  page?: number;
  page_size?: number;
}

export const templateApprovalApi = {
  // ==================== 审批发起 ====================

  listTemplateApprovals: async (
    templateId: string,
    params?: ApprovalListParams & { status?: ApprovalStatus }
  ): Promise<ApiResponse<PaginatedResponse<ApprovalRequest>>> => {
    return apiClient.doc.get(`/templates/${templateId}/approvals`, { params });
  },

  createApproval: async (
    templateId: string,
    data?: CreateApprovalRequest
  ): Promise<ApiResponse<ApprovalRequest>> => {
    return apiClient.doc.post(`/templates/${templateId}/approvals`, data || {});
  },

  submitTemplate: async (
    templateId: string,
    data?: CreateApprovalRequest
  ): Promise<ApiResponse<ApprovalRequest>> => {
    return apiClient.doc.post(`/templates/${templateId}/submit`, data || {});
  },

  // ==================== 审批处理 ====================

  getApproval: async (approvalId: string): Promise<ApiResponse<ApprovalRequest>> => {
    return apiClient.doc.get(`/templates/approvals/${approvalId}`);
  },

  approve: async (
    approvalId: string,
    data?: ApproveRequest
  ): Promise<ApiResponse<ApprovalRequest>> => {
    return apiClient.doc.post(`/templates/approvals/${approvalId}/approve`, data || {});
  },

  reject: async (
    approvalId: string,
    data?: RejectRequest
  ): Promise<ApiResponse<ApprovalRequest>> => {
    return apiClient.doc.post(`/templates/approvals/${approvalId}/reject`, data || {});
  },

  cancel: async (approvalId: string): Promise<ApiResponse<ApprovalRequest>> => {
    return apiClient.doc.post(`/templates/approvals/${approvalId}/cancel`);
  },

  // ==================== 审批列表 ====================

  listPending: async (
    params?: ApprovalListParams
  ): Promise<ApiResponse<PaginatedResponse<ApprovalRequest>>> => {
    return apiClient.doc.get('/templates/approvals/pending', { params });
  },

  listMyPending: async (
    params?: ApprovalListParams
  ): Promise<ApiResponse<PaginatedResponse<ApprovalRequest>>> => {
    return apiClient.doc.get('/templates/approvals/my-pending', { params });
  },

  listMySubmitted: async (
    params?: ApprovalListParams
  ): Promise<ApiResponse<PaginatedResponse<ApprovalRequest>>> => {
    return apiClient.doc.get('/templates/approvals/my-submitted', { params });
  },

  listMyHistory: async (
    params?: ApprovalListParams
  ): Promise<ApiResponse<PaginatedResponse<ApprovalRequest>>> => {
    return apiClient.doc.get('/templates/approvals/my-history', { params });
  },
};

export default templateApprovalApi;
