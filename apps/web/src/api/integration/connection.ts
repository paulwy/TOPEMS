/**
 * 外部 ERP 连接 API — 对应 svc/integration/src/external_erp.rs，挂载前缀 /external-erp
 *
 * 2026-12-08 修正：本文件此前调 /erp/connections、/erp/connections/test，而
 * svc/integration 只有 /erp/mappings（没有 /erp/connections），调用必定 404；
 * IntegrationConnectionsPage 的 adapter 又用硬编码假数据兜住，页面看起来"能用"。
 * 真实路由是 /api/integration/external-erp/connections…（表 integration.erp_connections）。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  ErpConnection,
  CreateErpConnectionRequest,
  UpdateErpConnectionRequest,
  TestConnectionRequest,
  TestConnectionResponse,
} from './types';

const BASE = '/external-erp/connections';

export const connectionApi = {
  listConnections: async (params?: {
    type?: string;
    status?: string;
    page?: number;
    pageSize?: number;
  }): Promise<ApiResponse<ErpConnection[]>> => {
    return apiClient.integration.get<ErpConnection[]>(BASE, { params });
  },

  getConnection: async (id: string): Promise<ApiResponse<ErpConnection>> => {
    return apiClient.integration.get<ErpConnection>(`${BASE}/${id}`);
  },

  createConnection: async (
    data: CreateErpConnectionRequest
  ): Promise<ApiResponse<ErpConnection>> => {
    return apiClient.integration.post<ErpConnection>(BASE, data);
  },

  updateConnection: async (
    id: string,
    data: UpdateErpConnectionRequest
  ): Promise<ApiResponse<ErpConnection>> => {
    return apiClient.integration.put<ErpConnection>(`${BASE}/${id}`, data);
  },

  deleteConnection: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.integration.delete<void>(`${BASE}/${id}`);
  },

  /** 真实连通性探测：后端对 api_url 发一次请求，返回 response_time_ms */
  testConnection: async (
    data: TestConnectionRequest
  ): Promise<ApiResponse<TestConnectionResponse>> => {
    return apiClient.integration.post<TestConnectionResponse>(`${BASE}/test`, data);
  },

  /** 启停连接：PUT /external-erp/connections/{id}/toggle，body {enabled} */
  toggleConnection: async (id: string, enabled: boolean): Promise<ApiResponse<ErpConnection>> => {
    return apiClient.integration.put<ErpConnection>(`${BASE}/${id}/toggle`, { enabled });
  },

  /**
   * 按实体触发同步：POST /external-erp/sync/{entity}，body {connection_id?, direction?}
   * entity 例如 customers / suppliers / orders / inventory。
   */
  syncEntity: async (
    entity: string,
    data?: { connection_id?: string; direction?: string }
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.integration.post<Record<string, unknown>>(`/external-erp/sync/${entity}`, {
      ...data,
    });
  },
};

export default connectionApi;
