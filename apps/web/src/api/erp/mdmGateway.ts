/**
 * ERP · MDM API 网关（`svc/erp/src/modules/master_data_gateway.rs`）
 *
 * `gate: admin-only`（`erp:mdm:admin`）：
 *   POST /master-data/gateway/route    单条路由（path + method + body + headers）
 *   POST /master-data/gateway/batch    批量路由（requests[]）
 *   POST /master-data/gateway/aggregate 聚合查询（entities[] + fields?）
 *   GET  /master-data/gateway/stats    网关统计（request_count / error_count / avg_latency）
 *
 * 后端实现是进程内内存态网关（`lazy_static` 的 `ApiGatewayStore`）：路由表硬编码、
 * 响应不落库也不真正转发下游，因此前端页面按「联调/自测台」定位，并明确标注这一点。
 */

import apiClient from '../client';

export interface GatewayRouteRequest {
  path: string;
  method: string;
  body?: unknown;
  headers?: Record<string, string>;
}

export interface GatewayResponse {
  status: number;
  body?: unknown;
  headers: Record<string, string>;
  latency_ms: number;
}

export interface GatewayRoute {
  path: string;
  target_service: string;
  methods: string[];
  transformations: string[];
  rate_limit: number;
}

/** GET /master-data/gateway/stats 返回体（后端 mdm_gateway_stats 的内存计数） */
export interface GatewayStats {
  total_requests: number;
  error_count: number;
  error_rate: number;
  avg_latency_ms: number;
  routes_count: number;
  routes: GatewayRoute[];
}

export interface GatewayAggregateRequest {
  entities: string[];
  fields?: string[];
}

export const mdmGatewayApi = {
  route: (data: GatewayRouteRequest) =>
    apiClient.erp.post<GatewayResponse>('/master-data/gateway/route', data),

  batch: (requests: GatewayRouteRequest[]) =>
    apiClient.erp.post<GatewayResponse[]>('/master-data/gateway/batch', { requests }),

  aggregate: (data: GatewayAggregateRequest) =>
    apiClient.erp.post<Record<string, unknown>>('/master-data/gateway/aggregate', data),

  stats: () => apiClient.erp.get<GatewayStats>('/master-data/gateway/stats'),
};
