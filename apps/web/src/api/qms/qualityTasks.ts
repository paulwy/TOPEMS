/**
 * QMS · 质检任务（/quality-tasks）
 *
 * 后端 `svc/qms/src/modules/quality_task.rs`，数据源 `qms.qa_quality_inspections`（质检单即任务）。
 * - 列表 `{items,total,page,page_size}`；支持 page/page_size/status/search；
 * - PUT `/quality-tasks/{id}/status` 只改 status（`QualityTaskStatusRequest{status}`），
 *   行不存在或已被改走时后端回 409；
 * - 状态取值后端不校验枚举，库默认 'pending'，前端按 pending/in_progress/completed/cancelled 约定。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface QmsQualityTask {
  id: string;
  inspection_no: string;
  inspection_type: string;
  product_name?: string | null;
  quantity: string;
  qualified_quantity?: string | null;
  unqualified_quantity?: string | null;
  qualification_rate?: string | null;
  status?: string | null;
  inspector?: string | null;
  assignee?: string | null;
  inspected_at?: string | null;
  result?: string | null;
  created_at: string;
  tenant_id: string;
}

export interface QmsQualityTaskQuery {
  page?: number;
  page_size?: number;
  status?: string;
  search?: string;
}

export interface QmsQualityTaskListResponse {
  items: QmsQualityTask[];
  total: number;
  page: number;
  page_size: number;
}

export const qualityTaskApi = {
  list: (query?: QmsQualityTaskQuery): Promise<ApiResponse<QmsQualityTaskListResponse>> =>
    apiClient.qms.get<QmsQualityTaskListResponse>('/quality-tasks', { params: query }),

  get: (id: string): Promise<ApiResponse<QmsQualityTask>> =>
    apiClient.qms.get<QmsQualityTask>(`/quality-tasks/${id}`),

  updateStatus: (
    id: string,
    status: string
  ): Promise<ApiResponse<{ id: string; status: string }>> =>
    apiClient.qms.put<{ id: string; status: string }>(`/quality-tasks/${id}/status`, { status }),
};

export default qualityTaskApi;
