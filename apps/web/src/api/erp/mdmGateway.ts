/**
 * ERP · MDM API 网关（`svc/erp/src/modules/master_data_gateway.rs`）
 *
 * `gate: admin-only`（`erp:mdm:admin`）：
 *   POST /master-data/gateway/route    单条转发（path + method + body + headers）
 *   POST /master-data/gateway/batch    批量转发（requests[]）
 *   POST /master-data/gateway/aggregate 聚合查询（entities[] + fields?）— 后端未实现，返回 501
 *   GET  /master-data/gateway/stats    网关统计（本进程累计的转发计数）
 *
 * 后端把请求真实转发到聚合入口（`MONOLITH_SERVICE_URL`，未配置时回落本服务端口），
 * 下游状态码、响应体与耗时原样回传；统计为进程内计数器，重启清零。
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
  /** 转发目标基址（`MONOLITH_SERVICE_URL` 或本服务端口回落） */
  target_base?: string;
  /** 聚合查询是否已实现（当前恒为 false，调用 aggregate 返回 501） */
  aggregate_implemented?: boolean;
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
