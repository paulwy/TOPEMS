/**
 * Ticket · 客户反馈（`svc/ticket/src/feedback_compat.rs`）
 *
 * 反馈以 `ticket_type = 'customer_feedback'` 落 `ticket.core_tickets`，
 * 满意度 / 截图 / 回复等特有字段存在 `metadata` JSON 里。
 *
 * 路由（网关 `/api/ticket` 前缀，客户端走 ticket 服务根）：
 *   GET    /feedbacks            列表（非超管只返回自己提交的）
 *   POST   /feedbacks            提交反馈
 *   GET    /feedbacks/{id}       详情
 *   PUT    /feedbacks/{id}       回复（后端 is_superuser 限定，回复后 status → resolved）
 *   DELETE /feedbacks/{id}       取消（本人或超管；置 status = cancelled）
 */

import { apiClient } from '../client';

export interface FeedbackItem {
  id: string;
  user_id: string;
  type: string;
  title: string;
  description: string;
  screenshots: string[];
  satisfaction: number;
  status: string;
  response: string;
  responded_by?: string | null;
  responded_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface FeedbackListResponse {
  items: FeedbackItem[];
  total: number;
  page: number;
  page_size: number;
}

export interface FeedbackQuery {
  page?: number;
  pageSize?: number;
  type?: string;
  status?: string;
}

export interface CreateFeedbackRequest {
  type: string;
  title: string;
  description: string;
  screenshots?: string[];
  satisfaction?: number;
}

export const feedbackApi = {
  list: (query?: FeedbackQuery) =>
    apiClient.ticket.get<FeedbackListResponse>('/feedbacks', { params: query }),

  get: (id: string) => apiClient.ticket.get<FeedbackItem>(`/feedbacks/${id}`),

  create: (data: CreateFeedbackRequest) => apiClient.ticket.post<FeedbackItem>('/feedbacks', data),

  /** 后端 PUT 只接受 `{ response }`，并把 status 置为 resolved */
  respond: (id: string, response: string) =>
    apiClient.ticket.put<boolean>(`/feedbacks/${id}`, { response }),

  remove: (id: string) => apiClient.ticket.delete<boolean>(`/feedbacks/${id}`),
};
