import { apiClient } from '@/api/client';

/** 后端 svc/unified-core `modules/audit/login_log_models.rs` 的 LoginLog 结构 */
export interface LoginLog {
  id: string;
  tenant_id: string;
  user_id?: string | null;
  username: string;
  ip_address: string;
  user_agent?: string | null;
  status: string;
  error_message?: string | null;
  login_time: string;
  created_at: string;
}

export interface LoginLogQuery {
  username?: string;
  status?: string;
  user_id?: string;
  ip_address?: string;
  start_time?: string;
  end_time?: string;
  page?: number;
  page_size?: number;
}

export interface LoginLogListResponse {
  items: LoginLog[];
  total: number;
  page: number;
  page_size: number;
}

type ApiEnvelope<T> = { success?: boolean; message?: string; data?: T } & Partial<T>;

/**
 * 登录日志（unified-core `/api/core/login-log/*`，整棵路由树受 `system:audit` 权限保护）。
 * 注意 `record_login`（POST /login-log/logs）是服务端登录流程内部记账接口，前端不调用。
 */
export const loginLogApi = {
  list: async (params: LoginLogQuery = {}): Promise<LoginLogListResponse> => {
    const res = (await apiClient.core.get('/login-log/logs', {
      params,
    })) as unknown as ApiEnvelope<LoginLogListResponse>;
    const payload = res?.data ?? res;
    return {
      items: payload?.items ?? [],
      total: payload?.total ?? 0,
      page: payload?.page ?? params.page ?? 1,
      page_size: payload?.page_size ?? params.page_size ?? 10,
    };
  },

  get: async (id: string): Promise<LoginLog | null> => {
    const res = (await apiClient.core.get(
      `/login-log/logs/${id}`
    )) as unknown as ApiEnvelope<LoginLog>;
    const wrapped = res?.data;
    if (wrapped && typeof wrapped.id === 'string') return wrapped;
    if (typeof res?.id === 'string') return res as LoginLog;
    return null;
  },

  remove: async (id: string): Promise<void> => {
    await apiClient.core.delete(`/login-log/logs/${id}`);
  },

  batchRemove: async (ids: string[]): Promise<void> => {
    await apiClient.core.post('/login-log/logs/batch-delete', { ids });
  },
};
