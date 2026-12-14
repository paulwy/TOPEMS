/**
 * RD · AI 分析（/ai/analyses）
 *
 * 后端 `svc/rd/src/modules/ai_integration.rs`：
 * - `GET /ai/analyses?page&page_size` → 分页列表（`rs.ai_analyses`）；
 * - `POST /ai/analyses` → 调 `AI_SERVICE_URL` 生成分析并落库，`created_by` 留空时取当前登录用户。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface RdAiAnalysis {
  id: string;
  entity_type: string;
  entity_id: string;
  analysis_type: string;
  prompt: string;
  response: string;
  ai_service_url?: string | null;
  created_by: string;
  created_at: string;
}

export interface RdAiAnalysisPage {
  items: RdAiAnalysis[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface CreateRdAiAnalysisInput {
  entity_type: string;
  entity_id: string;
  analysis_type: string;
  prompt: string;
  /** 留空由服务端取当前登录用户 */
  created_by?: string;
}

export const rdAiAnalysisApi = {
  list: (page = 1, pageSize = 20): Promise<ApiResponse<RdAiAnalysisPage>> =>
    apiClient.rd.get('/ai/analyses', { params: { page, page_size: pageSize } }),

  create: (input: CreateRdAiAnalysisInput): Promise<ApiResponse<RdAiAnalysis>> =>
    apiClient.rd.post('/ai/analyses', input),
};

export default rdAiAnalysisApi;
