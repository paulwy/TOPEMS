/**
 * AI · Copilot FAQ 管理端（/dsh/copilot/admin/faqs）
 *
 * 后端四条：GET 列表（module / q 过滤）、POST 新建、PUT 部分更新、DELETE 软删。
 * 权限统一 `ai:admin`；超管写入落全局行（tenant_id 全零），普通管理员落本租户行。
 * DELETE 返回 204 无响应体，调用方不要读 data。
 *
 * 旧 `api/ai/readOps2.ts` 里的 `listAdminFaqs` 是 v74 占位（无任何页面调用），
 * 这里用真实管理页替换它，避免「字符串存在但界面没有入口」的假绑定。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface AdminFaq {
  id: string;
  tenant_id: string;
  module: string;
  question: string;
  answer: string;
  keywords: string[];
  category: string;
  status: string;
  created_at: string;
}

export interface AdminFaqQuery {
  module?: string;
  q?: string;
}

export interface CreateAdminFaqRequest {
  module: string;
  question: string;
  answer: string;
  keywords?: string[];
  category?: string;
}

export interface UpdateAdminFaqRequest {
  module?: string;
  question?: string;
  answer?: string;
  keywords?: string[];
  category?: string;
  /** 仅 active / disabled；缺省表示不改 */
  status?: 'active' | 'disabled';
}

const BASE = '/dsh/copilot/admin/faqs';

export const adminFaqApi = {
  list: async (params?: AdminFaqQuery): Promise<ApiResponse<AdminFaq[]>> =>
    apiClient.ai.get(BASE, { params }),

  create: async (data: CreateAdminFaqRequest): Promise<ApiResponse<AdminFaq>> =>
    apiClient.ai.post(BASE, data),

  update: async (id: string, data: UpdateAdminFaqRequest): Promise<ApiResponse<AdminFaq>> =>
    apiClient.ai.put(`${BASE}/${id}`, data),

  /** 204 No Content；成功与否看 HTTP 状态，不读 body */
  remove: async (id: string): Promise<void> => {
    await apiClient.ai.delete<void>(`${BASE}/${id}`);
  },
};

export default adminFaqApi;
