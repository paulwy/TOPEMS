import { apiClient } from '@/api/client';

/** 后端 `routes/business_tools/permission_api.rs` 的 TenantPermission / ToolPermission */
export interface ToolPermission {
  tool: string;
  /** read / write / admin */
  max_permission: string;
  allowed_operations: string[];
}

export interface TenantPermission {
  tenant_id: string;
  user_id: string;
  /** owner / admin / member / viewer */
  role: string;
  active: boolean;
  tool_permissions: ToolPermission[];
}

export interface RetentionPolicy {
  retention_days: number;
  archive_enabled: boolean;
  archive_path?: string | null;
  batch_size: number;
  cleanup_interval_hours: number;
}

export interface ImportItem {
  tenant_id: string;
  user_id: string;
  role?: string;
  active?: boolean;
  tool_permissions?: ToolPermission[];
}

export interface ImportPermissionsPayload {
  /** create / update / upsert */
  mode: string;
  permissions: ImportItem[];
}

const BASE = '/business-tools';

/**
 * 业务工具权限管理（`/api/core/business-tools/*`）。
 * 权限门：读 `system:permission:read`，写 `system:permission:write`；
 * 审计保留策略另用 `system:audit-log:read|write`。
 * 注：`/permissions/batch` 系列（permission_batch_api）与 `/permissions/bulk` 载荷同构、动作相同，
 * 属同能力的两套实现，前端只用 bulk 一套，避免同一操作两条路径。
 */
export const businessToolsApi = {
  getPermission: (tenantId: string, userId: string): Promise<TenantPermission> =>
    apiClient.core.get(
      `${BASE}/permissions/${tenantId}/${userId}`
    ) as unknown as Promise<TenantPermission>,

  listTenantPermissions: (tenantId: string): Promise<TenantPermission[]> =>
    apiClient.core.get(`${BASE}/permissions/tenant/${tenantId}`) as unknown as Promise<
      TenantPermission[]
    >,

  updatePermission: (
    tenantId: string,
    userId: string,
    payload: TenantPermission
  ): Promise<TenantPermission> =>
    apiClient.core.put(
      `${BASE}/permissions/${tenantId}/${userId}`,
      payload
    ) as unknown as Promise<TenantPermission>,

  bulkCreate: (permissions: ImportItem[]): Promise<unknown> =>
    apiClient.core.post(`${BASE}/permissions/bulk`, { permissions }),

  importPermissions: (payload: ImportPermissionsPayload): Promise<unknown> =>
    apiClient.core.post(`${BASE}/permissions/import`, payload),

  /** 后端返回 `{ policy: {...} }`，此处解包成 policy 本体 */
  getRetentionPolicy: async (): Promise<RetentionPolicy> => {
    const res = (await apiClient.core.get(`${BASE}/audit-logs/retention/policy`)) as unknown as
      { policy?: RetentionPolicy } | RetentionPolicy;
    if (res && 'policy' in res && res.policy) return res.policy;
    return res as RetentionPolicy;
  },

  updateRetentionPolicy: async (payload: RetentionPolicy): Promise<RetentionPolicy> => {
    const res = (await apiClient.core.put(
      `${BASE}/audit-logs/retention/policy`,
      payload
    )) as unknown as { policy?: RetentionPolicy } | RetentionPolicy;
    if (res && 'policy' in res && res.policy) return res.policy;
    return res as RetentionPolicy;
  },
};
