/**
 * Monitor · 业务指标 API 绑定
 *
 * 后端: svc/monitor/src/modules/monitor/business_metrics.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET    /business-metrics                 列表（{ items, total }）
 *   POST   /business-metrics                 创建
 *   GET    /business-metrics/summary         摘要
 *   GET    /business-metrics/trend           趋势点（数组）
 *   GET    /business-metrics/kpi             KPI 看板（数组）
 *   GET    /business-metrics/{id}            详情
 *   PUT    /business-metrics/{id}            更新
 *   DELETE /business-metrics/{id}            删除（{ id }）
 *
 * 说明：后端指标定义是 name / code / category / unit + 最近观测值，
 * 没有 metric_type、aggregation、source_table、formula、tags、is_active；
 * 观测值与环比由采集任务写入表，接口只读展示。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 环比方向（后端 trend_direction 列，up / down / flat） */
export type TrendDirection = 'up' | 'down' | 'flat';

/** 指标健康度（后端按目标达成率或环比变化推导，不落库） */
export type MetricHealth = 'healthy' | 'warning' | 'critical';

export interface BusinessMetric {
  id: string;
  tenant_id: string;
  name: string;
  /** 指标唯一编码，租户内唯一（未删除记录范围内） */
  code: string;
  category: string;
  unit: string;
  current_value: number;
  target_value: number | null;
  previous_value: number | null;
  /** 环比变化百分比，null 表示无可比基期 */
  change_percent: number | null;
  trend_direction: TrendDirection;
  service_name: string | null;
  description: string | null;
  last_updated: string;
}

/** 创建/更新指标的请求体（后端 create 校验 code 唯一） */
export interface BusinessMetricRequest {
  name: string;
  code: string;
  category: string;
  unit: string;
  target_value?: number | null;
  service_name?: string | null;
  description?: string | null;
}

export interface BusinessMetricCategory {
  code: string;
  name: string;
  metric_count: number;
  healthy_count: number;
  warning_count: number;
  critical_count: number;
}

export interface BusinessMetricSummary {
  total_metrics: number;
  healthy_count: number;
  warning_count: number;
  critical_count: number;
  categories: BusinessMetricCategory[];
  top_metrics: BusinessMetric[];
}

export interface BusinessMetricTrend {
  metric_code: string;
  metric_name: string;
  unit: string;
  timestamp: string;
  value: number;
  target_value: number | null;
}

export interface BusinessMetricKpi {
  code: string;
  name: string;
  value: number;
  unit: string;
  target: number;
  /** 达成率百分比（current / target * 100） */
  achievement_rate: number;
  period: string;
  service_name: string | null;
}

/** 趋势/看板的统计周期 */
export type MetricPeriod = '1h' | '6h' | '24h' | '7d' | '30d';

export interface BusinessMetricListQuery {
  category?: string;
  service_name?: string;
  /** healthy / warning / critical / all（在服务端按推导结果过滤） */
  status?: MetricHealth | 'all';
  keyword?: string;
}

const businessMetricApi = {
  listMetrics: async (
    params?: BusinessMetricListQuery
  ): Promise<ApiResponse<{ items: BusinessMetric[]; total: number }>> => {
    return apiClient.monitor.get('/business-metrics', { params });
  },

  getMetric: async (id: string): Promise<ApiResponse<BusinessMetric>> => {
    return apiClient.monitor.get(`/business-metrics/${id}`);
  },

  createMetric: async (data: BusinessMetricRequest): Promise<ApiResponse<BusinessMetric>> => {
    return apiClient.monitor.post('/business-metrics', data);
  },

  updateMetric: async (
    id: string,
    data: BusinessMetricRequest
  ): Promise<ApiResponse<BusinessMetric>> => {
    return apiClient.monitor.put(`/business-metrics/${id}`, data);
  },

  deleteMetric: async (id: string): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.monitor.delete(`/business-metrics/${id}`);
  },

  getSummary: async (): Promise<ApiResponse<BusinessMetricSummary>> => {
    return apiClient.monitor.get('/business-metrics/summary');
  },

  getTrend: async (params: {
    metric_code: string;
    period?: MetricPeriod;
  }): Promise<ApiResponse<BusinessMetricTrend[]>> => {
    return apiClient.monitor.get('/business-metrics/trend', { params });
  },

  getKpi: async (params?: {
    period?: MetricPeriod;
    service_name?: string;
  }): Promise<ApiResponse<BusinessMetricKpi[]>> => {
    return apiClient.monitor.get('/business-metrics/kpi', { params });
  },
};

export default businessMetricApi;
