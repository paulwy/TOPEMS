/**
 * Monitor · 监控仪表盘 API 绑定
 *
 * 后端: svc/monitor/src/modules/monitor/metrics.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET    /performance/summary
 *   GET    /performance/trend
 *   GET    /performance/services
 *   GET    /performance/slow-queries
 *   POST   /performance/export
 *   GET    /metrics/realtime
 *
 * 说明：
 * - /performance/summary 不接受查询参数，返回汇总 + 内嵌 services/slow_queries/trends；
 * - 性能类端点当前在接入 Prometheus 聚合前返回空集（后端不再伪造正弦曲线），
 *   前端需按空态渲染；
 * - 导出返回 { format, content, filename, record_count }，不支持格式时返回
 *   { format, error, supported_formats }。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface PerformanceTrendPoint {
  timestamp: string;
  /** 时延无采集源（未接入 APM/Prometheus），后端返回 null */
  avg_response_time: number | null;
  request_count: number;
  error_rate: number;
  p95_response_time: number | null;
  p99_response_time: number | null;
}

export interface ServicePerformance {
  service_name: string;
  /** 时延无采集源，后端返回 null */
  avg_response_time: number | null;
  request_count: number;
  error_count: number;
  error_rate: number;
  p95_response_time: number | null;
  p99_response_time: number | null;
  /** 可用率百分比 */
  availability: number;
  status: string;
}

export interface SlowQuery {
  id: string;
  tenant_id: string;
  query: string;
  duration_ms: number;
  service_name: string;
  timestamp: string;
  row_count: number;
  called_count: number;
}

export interface PerformanceSummary {
  total_requests: number;
  total_errors: number;
  /** 时延无采集源，后端返回 null */
  overall_avg_response_time: number | null;
  overall_p95_response_time: number | null;
  overall_p99_response_time: number | null;
  error_rate: number;
  services: ServicePerformance[];
  slow_queries: SlowQuery[];
  trends: PerformanceTrendPoint[];
}

/** /performance/trend 与 /performance/slow-queries 共用查询参数 */
export interface PerformanceQuery {
  service_name?: string;
  start_time?: string;
  end_time?: string;
  period?: string;
}

export interface ExportPerformanceRequest {
  /** csv / json / parquet */
  format: string;
  start_time?: string;
  end_time?: string;
}

export interface ExportPerformanceResult {
  format: string;
  content?: unknown;
  filename?: string;
  record_count?: number;
  /** 格式不受支持时返回 */
  error?: string;
  supported_formats?: string[];
}

export interface RealtimeMetrics {
  timestamp: string;
  cpu: {
    usage_percent: number;
    load_1m: number;
    load_5m: number;
    load_15m: number;
  };
  memory: {
    total_mb: number;
    used_mb: number;
    free_mb: number;
    usage_percent: number;
  };
  network: {
    inbound_bps: number;
    outbound_bps: number;
    connections: number;
  };
  database: {
    active_connections: number;
    idle_connections: number;
    queries_per_second: number;
    slow_queries_per_minute: number;
  };
  requests: {
    per_second: number;
    error_rate: number;
    avg_response_time: number;
  };
  alerts: {
    active: number;
    critical: number;
    warning: number;
  };
}

export const dashboardApi = {
  /** 后端无查询参数 */
  getPerformanceSummary: async (): Promise<ApiResponse<PerformanceSummary>> => {
    return apiClient.monitor.get('/performance/summary');
  },

  getPerformanceTrend: async (
    params?: PerformanceQuery
  ): Promise<ApiResponse<PerformanceTrendPoint[]>> => {
    return apiClient.monitor.get('/performance/trend', { params });
  },

  getServicePerformance: async (): Promise<ApiResponse<ServicePerformance[]>> => {
    return apiClient.monitor.get('/performance/services');
  },

  getSlowQueries: async (params?: PerformanceQuery): Promise<ApiResponse<SlowQuery[]>> => {
    return apiClient.monitor.get('/performance/slow-queries', { params });
  },

  exportPerformance: async (
    data: ExportPerformanceRequest
  ): Promise<ApiResponse<ExportPerformanceResult>> => {
    return apiClient.monitor.post('/performance/export', data);
  },

  getRealtimeMetrics: async (): Promise<ApiResponse<RealtimeMetrics>> => {
    return apiClient.monitor.get('/metrics/realtime');
  },
};

export default dashboardApi;
