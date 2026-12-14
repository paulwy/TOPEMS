/**
 * Ticket · 知识库文章（/knowledge-articles）
 *
 * 后端语义：
 * - 列表 `SELECT ... FROM ticket.ticket_knowledge_articles ORDER BY updated_at DESC`，`data` 直接是数组；
 * - POST / PUT / DELETE 需 `ticket:knowledge:create` / `ticket:knowledge:update`；
 * - PUT 是 COALESCE 更新（title/content/category/keywords 都可选）；
 * - DELETE 是物理删除（`DELETE FROM ticket.ticket_knowledge_articles`），不是软删。
 */
import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export interface TicketKnowledgeArticle {
  id: string;
  tenant_id: string;
  title: string;
  content: string;
  category?: string | null;
  keywords?: string[] | null;
  created_at: string;
  updated_at: string;
}

export interface CreateTicketKnowledgeArticleInput {
  title: string;
  content: string;
  category?: string;
  keywords?: string[];
}

export type UpdateTicketKnowledgeArticleInput = Partial<CreateTicketKnowledgeArticleInput>;

export const knowledgeArticleApi = {
  list: (): Promise<ApiResponse<TicketKnowledgeArticle[]>> =>
    apiClient.ticket.get<TicketKnowledgeArticle[]>('/knowledge-articles'),

  create: (data: CreateTicketKnowledgeArticleInput): Promise<ApiResponse<TicketKnowledgeArticle>> =>
    apiClient.ticket.post<TicketKnowledgeArticle>('/knowledge-articles', data),

  update: (
    id: string,
    data: UpdateTicketKnowledgeArticleInput
  ): Promise<ApiResponse<TicketKnowledgeArticle>> =>
    apiClient.ticket.put<TicketKnowledgeArticle>(`/knowledge-articles/${id}`, data),

  remove: (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.ticket.delete<unknown>(`/knowledge-articles/${id}`),
};

export default knowledgeArticleApi;
