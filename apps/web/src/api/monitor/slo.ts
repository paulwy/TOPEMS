/**
 * Monitor · SLO (服务等级目标) API 绑定
 *
 * 后端: svc/monitor/src/modules/monitor/slo.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET    /slos                       列表（{ items, total }）
 *   POST   /slos                       创建
 *   GET    /slos/{id}                  详情
 *   PUT    /slos/{id}                  更新（只改配置，保留评估快照）
 *   DELETE /slos/{id}                  软删（{ id }）
 *   GET    /slos/summary               摘要
 *   GET    /slos/budget                错误预算（数组）
 *   GET    /slos/trend                 趋势点（数组）
 *   GET    /slos/violations            违规列表（分页）
 *   POST   /slos/violations/{id}/resolve 处理违规（无请求体）
 *
 * 说明：后端字段是 target（数值目标）+ window（统计窗口，DB 列 time_window）；
 * 没有 target_percentage / direction / tags；status 取 healthy / warning / critical / unknown。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

export type SloType = 'availability' | 'latency' | 'throughput' | 'error_rate';

/** 后端由评估任务写入：未评估过为 unknown */
export type SloStatus = 'healthy' | 'warning' | 'critical' | 'unknown';

export interface Slo {
  id: string;
  tenant_id: string;
  name: string;
  description?: string | null;
  service_name: string;
  slo_type: SloType;
  /** 目标值：availability 为百分比（99.95），latency 为毫秒阈值，error_rate 为百分比 */
  target: number;
  /** 统计窗口：30d / 7d / 24h（对应后端 time_window 列） */
  window: string;
  current_value: number;
  compliance_rate: number;
  error_budget_total: number;
  error_budget_consumed: number;
  error_budget_remaining: number;
  burn_rate: number;
  status: SloStatus;
  owner?: string | null;
  created_at: string;
  updated_at: string;
}

/** 创建/更新 SLO 的请求体 */
export interface SloRequest {
  name: string;
  description?: string | null;
  service_name: string;
  slo_type: SloType;
  target: number;
  window: string;
  owner?: string | null;
}

export type SloViolationType = 'budget_exhausted' | 'target_breach' | 'fast_burn';

export interface SloViolation {
  id: string;
  slo_id: string;
  slo_name: string;
  service_name: string;
  violation_type: SloViolationType | string;
  severity: string;
  start_time: string;
  end_time?: string | null;
  duration_minutes: number;
  current_value: number;
  target_value: number;
  description: string;
  resolved: boolean;
}

export interface SloBudget {
  slo_id: string;
  slo_name: string;
  service_name: string;
  window: string;
  total_budget: number;
  consumed: number;
  remaining: number;
  remaining_percent: number;
  burn_rate_1h: number;
  burn_rate_6h: number;
  burn_rate_24h: number;
  /** 按 24h 燃烧率外推的耗尽时间，null 表示预算未在消耗 */
  projected_exhaustion?: string | null;
  status: SloStatus;
}

export interface SloSummary {
  total_slos: number;
  healthy_count: number;
  warning_count: number;
  critical_count: number;
  avg_compliance: number;
  slos: Slo[];
  recent_violations: SloViolation[];
}

export interface SloTrendPoint {
  timestamp: string;
  compliance_rate: number;
  error_budget_remaining: number;
  current_value: number;
  target_value: number;
}

export interface SloListQuery {
  service_name?: string;
  slo_type?: SloType;
  status?: SloStatus;
  keyword?: string;
}

export type SloTrendPeriod = '1h' | '6h' | '24h' | '7d' | '30d';

export interface SloViolationListQuery {
  slo_id?: string;
  service_name?: string;
  resolved?: boolean;
  page?: number;
  page_size?: number;
}

export interface SloViolationPage {
  items: SloViolation[];
  total: number;
  page: number;
  page_size: number;
}

const sloApi = {
  listSlos: async (
    params?: SloListQuery
  ): Promise<ApiResponse<{ items: Slo[]; total: number }>> => {
    return apiClient.monitor.get('/slos', { params });
  },

  getSlo: async (id: string): Promise<ApiResponse<Slo>> => {
    return apiClient.monitor.get(`/slos/${id}`);
  },

  createSlo: async (data: SloRequest): Promise<ApiResponse<Slo>> => {
    return apiClient.monitor.post('/slos', data);
  },

  updateSlo: async (id: string, data: SloRequest): Promise<ApiResponse<Slo>> => {
    return apiClient.monitor.put(`/slos/${id}`, data);
  },

  deleteSlo: async (id: string): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.monitor.delete(`/slos/${id}`);
  },

  getSummary: async (): Promise<ApiResponse<SloSummary>> => {
    return apiClient.monitor.get('/slos/summary');
  },

  getBudget: async (): Promise<ApiResponse<SloBudget[]>> => {
    return apiClient.monitor.get('/slos/budget');
  },

  getTrend: async (params: {
    slo_id: string;
    period?: SloTrendPeriod;
  }): Promise<ApiResponse<SloTrendPoint[]>> => {
    return apiClient.monitor.get('/slos/trend', { params });
  },

  listViolations: async (
    params?: SloViolationListQuery
  ): Promise<ApiResponse<SloViolationPage>> => {
    return apiClient.monitor.get('/slos/violations', { params });
  },

  /** 后端不接受请求体；重复处理返回 404 */
  resolveViolation: async (
    violationId: string
  ): Promise<ApiResponse<{ id: string; resolved: boolean; resolved_at: string }>> => {
    return apiClient.monitor.post(`/slos/violations/${violationId}/resolve`);
  },
};

export default sloApi;
