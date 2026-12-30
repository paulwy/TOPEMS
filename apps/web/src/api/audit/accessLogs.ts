/**
 * 访问审计日志 API（`/api/core/audit/access-logs`）。
 *
 * 只声明后端 `AccessLogQuery` / `AuditLogEntry`（`public.audit_logs`）真实支持的键：
 * `operation` / `resource_type` / `resource_id` / `success` / `search` /
 * `start_time` / `end_time` / `page` / `page_size`；导出额外支持 `format=csv|json`。
 *
 * 目录归属：审计路由挂在 unified-core 服务（客户端 `core`）下，但服务对象是
 * monitor / admin / system 等多个模块的只读查询面，因此在
 * `scripts/check-api-domain-uniqueness.mjs` 的 ALLOWLIST 里登记为横切目录。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 审计日志统一条目（与后端 `AuditLogEntry` 1:1）。 */
export interface AuditLogEntry {
  id: string;
  source: string;
  tenant_id?: string | null;
  user_id?: string | null;
  username?: string | null;
  action: string;
  entity_type?: string | null;
  entity_id?: string | null;
  resource?: string | null;
  ip_address?: string | null;
  user_agent?: string | null;
  status?: string | null;
  success?: boolean | null;
  error_message?: string | null;
  details?: Record<string, unknown> | null;
  created_at: string;
}

export interface AuditLogQuery {
  page?: number;
  page_size?: number;
  user_id?: string;
  user_name?: string;
  operation?: string;
  resource_type?: string;
  resource_id?: string;
  success?: boolean;
  search?: string;
  start_time?: string;
  end_time?: string;
  /** 仅导出使用：csv（默认）/ json */
  format?: 'csv' | 'json';
}

export interface AuditLogPage {
  items: AuditLogEntry[];
  total: number;
  page: number;
  page_size: number;
}

/** 访问审计统计（`/api/core/audit/access-logs/stats`）。 */
export interface AuditLogStats {
  total_logs: number;
  today_total: number;
  login_count: number;
  allowed: number;
  denied: number;
  success_rate: number;
  by_action: Array<{ action: string; count: number }>;
  by_user: Array<{ user: string; count: number }>;
  trend: Array<{ date: string; count: number }>;
}

function buildQuery(params?: AuditLogQuery, withFormat = false): string {
  const query = new URLSearchParams();
  if (!params) return '';
  if (params.page) query.append('page', String(params.page));
  if (params.page_size) query.append('page_size', String(params.page_size));
  if (params.user_id) query.append('user_id', params.user_id);
  if (params.user_name) query.append('user_name', params.user_name);
  if (params.operation) query.append('operation', params.operation);
  if (params.resource_type) query.append('resource_type', params.resource_type);
  if (params.resource_id) query.append('resource_id', params.resource_id);
  if (params.success !== undefined) query.append('success', String(params.success));
  if (params.search) query.append('search', params.search);
  if (params.start_time) query.append('start_time', params.start_time);
  if (params.end_time) query.append('end_time', params.end_time);
  if (withFormat) query.append('format', params.format ?? 'csv');
  return query.toString();
}

export const accessLogsApi = {
  list: async (params?: AuditLogQuery): Promise<ApiResponse<AuditLogPage>> =>
    apiClient.core.get<AuditLogPage>(`/audit/access-logs?${buildQuery(params)}`),

  get: async (id: string): Promise<ApiResponse<AuditLogEntry>> =>
    apiClient.core.get<AuditLogEntry>(`/audit/access-logs/${id}`),

  stats: async (params?: {
    start_time?: string;
    end_time?: string;
  }): Promise<ApiResponse<AuditLogStats>> => {
    const query = new URLSearchParams();
    if (params?.start_time) query.append('start_time', params.start_time);
    if (params?.end_time) query.append('end_time', params.end_time);
    return apiClient.core.get<AuditLogStats>(`/audit/access-logs/stats?${query.toString()}`);
  },

  exportCsv: async (params?: AuditLogQuery): Promise<Blob> => {
    const response = await apiClient.core.get(
      `/audit/access-logs/export?${buildQuery(params, true)}`,
      { responseType: 'blob' }
    );
    return response.data as unknown as Blob;
  },
};

export default accessLogsApi;
