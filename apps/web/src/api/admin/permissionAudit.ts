import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 审计日志统一条目（与后端 `AuditLogEntry` 1:1）。
 *
 * 三张来源表（audit_logs / permission_audit_logs / core_login_logs）后端统一收敛成
 * 这一形态；此前的 `PermissionChange` / `AccessControlLog` 是按臆造字段写的，页面
 * 读 `change_type` / `access_time` / `response_time` 等后端从未返回的键，列表恒空。
 */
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

export type PermissionChange = AuditLogEntry;

/** 审计列表/导出查询参数（只包含后端真实支持的键）。 */
export interface AuditLogQueryParams {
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
  /** 仅导出端点使用：csv（默认）/ json。 */
  format?: 'csv' | 'json';
}

type PermissionAuditQueryParams = AuditLogQueryParams;

interface PaginatedPermissionChanges {
  items: PermissionChange[];
  total: number;
  page: number;
  page_size: number;
}

export interface PermissionChangeStats {
  total_changes: number;
  today_changes: number;
  role_changes: number;
  permission_changes: number;
  grants: number;
  revokes: number;
  updates: number;
  success_rate: number;
  by_role: Array<{ role_id: string; role_name: string; count: number }>;
  by_user: Array<{ user_id: string; username: string; count: number }>;
  by_operator: Array<{ operator_id: string; operator_name: string; count: number }>;
  trend: Array<{ date: string; count: number }>;
}

export type AccessControlLog = AuditLogEntry;

type AccessControlQueryParams = AuditLogQueryParams;

interface PaginatedAccessLogs {
  items: AccessControlLog[];
  total: number;
  page: number;
  page_size: number;
}

/**
 * 访问审计统计（`/audit/access-logs/stats` 真实返回）。
 *
 * 后端同时输出历史别名（total_access / denied / denied_count ...），此处按实际
 * 契约收敛，避免页面继续读 top_resources 等从未返回的键。
 */
export interface AccessControlStats {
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

/** 拼装审计列表/导出查询串：只发后端真实支持的键。 */
function buildAuditQuery(params?: AuditLogQueryParams, withFormat = false): string {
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

async function fetchBlob(path: string): Promise<Blob> {
  const response = await apiClient.core.get(path, { responseType: 'blob' });
  return response.data as unknown as Blob;
}

export const permissionAuditApi = {
  listPermissionChanges: async (
    params?: PermissionAuditQueryParams
  ): Promise<ApiResponse<PaginatedPermissionChanges>> => {
    return apiClient.core.get<PaginatedPermissionChanges>(
      `/audit/permission-changes?${buildAuditQuery(params)}`
    );
  },

  getPermissionChange: async (id: string): Promise<ApiResponse<PermissionChange>> => {
    return apiClient.core.get<PermissionChange>(`/audit/permission-changes/${id}`);
  },

  getPermissionChangeStats: async (params?: {
    start_time?: string;
    end_time?: string;
  }): Promise<ApiResponse<PermissionChangeStats>> => {
    const queryParams = new URLSearchParams();
    if (params?.start_time) queryParams.append('start_time', params.start_time);
    if (params?.end_time) queryParams.append('end_time', params.end_time);

    return apiClient.core.get<PermissionChangeStats>(
      `/audit/permission-changes/stats?${queryParams.toString()}`
    );
  },

  exportPermissionChanges: async (params?: PermissionAuditQueryParams): Promise<Blob> =>
    fetchBlob(`/audit/permission-changes/export?${buildAuditQuery(params, true)}`),

  listAccessLogs: async (
    params?: AccessControlQueryParams
  ): Promise<ApiResponse<PaginatedAccessLogs>> => {
    return apiClient.core.get<PaginatedAccessLogs>(`/audit/access-logs?${buildAuditQuery(params)}`);
  },

  getAccessLog: async (id: string): Promise<ApiResponse<AccessControlLog>> => {
    return apiClient.core.get<AccessControlLog>(`/audit/access-logs/${id}`);
  },

  getAccessControlStats: async (params?: {
    start_time?: string;
    end_time?: string;
  }): Promise<ApiResponse<AccessControlStats>> => {
    const queryParams = new URLSearchParams();
    if (params?.start_time) queryParams.append('start_time', params.start_time);
    if (params?.end_time) queryParams.append('end_time', params.end_time);

    return apiClient.core.get<AccessControlStats>(
      `/audit/access-logs/stats?${queryParams.toString()}`
    );
  },

  exportAccessLogs: async (params?: AccessControlQueryParams): Promise<Blob> =>
    fetchBlob(`/audit/access-logs/export?${buildAuditQuery(params, true)}`),
};

export default permissionAuditApi;
