/**
 * Monitor · 监控阈值 API 绑定
 *
 * 后端: svc/monitor/src/modules/monitor/alert_evaluator.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET    /thresholds
 *   POST   /thresholds
 *   GET    /thresholds/{id}
 *   PUT    /thresholds/{id}
 *   DELETE /thresholds/{id}
 *   POST   /thresholds/evaluate   无请求体，评估当前租户全部启用阈值
 *
 * 说明：后端阈值是「单指标 + 单阈值 + 运算符 + 严重度」模型
 * （metric_type / operator / threshold_value / severity），
 * 不是「warning_value + critical_value 双阈值」。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 后端 MetricType 枚举，序列化为 CamelCase */
export type MetricType =
  | 'CpuUsage'
  | 'MemoryUsage'
  | 'DiskUsage'
  | 'ResponseTime'
  | 'ErrorRate'
  | 'RequestCount'
  | 'ActiveConnections'
  | 'DatabasePoolUsage';

/** 后端 ThresholdOperator 枚举，序列化为 CamelCase */
export type ThresholdOperator =
  'GreaterThan' | 'GreaterThanOrEqual' | 'LessThan' | 'LessThanOrEqual' | 'Equal' | 'NotEqual';

export interface AlertThreshold {
  id: string;
  name: string;
  metric_type: MetricType;
  operator: ThresholdOperator;
  threshold_value: number;
  severity: string;
  service_name: string | null;
  enabled: boolean;
  description: string | null;
  created_at: string;
  updated_at: string;
  /** 归属：tenant = 本租户，platform = 平台全局阈值（全零租户） */
  scope?: 'tenant' | 'platform';
}

export interface ThresholdRequest {
  name: string;
  metric_type: MetricType;
  operator: ThresholdOperator;
  threshold_value: number;
  severity: string;
  service_name?: string | null;
  enabled?: boolean | null;
  description?: string | null;
  /** 仅创建时生效：true = 平台全局阈值，需要超管权限 */
  is_global?: boolean;
}

/** 单条阈值的评估结果（POST /thresholds/evaluate 返回数组） */
export interface AlertEvaluationResult {
  threshold_id: string;
  threshold_name: string;
  metric_type: MetricType;
  current_value: number;
  threshold_value: number;
  operator: ThresholdOperator;
  /** 是否触发告警 */
  triggered: boolean;
  severity: string;
  service_name: string | null;
}

export const thresholdApi = {
  /** 列表不返回分页包装，直接返回数组 */
  list: (): Promise<ApiResponse<AlertThreshold[]>> => {
    return apiClient.monitor.get('/thresholds');
  },

  get: (id: string): Promise<ApiResponse<AlertThreshold>> => {
    return apiClient.monitor.get(`/thresholds/${id}`);
  },

  create: (data: ThresholdRequest): Promise<ApiResponse<AlertThreshold>> => {
    return apiClient.monitor.post('/thresholds', data);
  },

  update: (id: string, data: ThresholdRequest): Promise<ApiResponse<AlertThreshold>> => {
    return apiClient.monitor.put(`/thresholds/${id}`, data);
  },

  delete: (id: string): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.monitor.delete(`/thresholds/${id}`);
  },

  /** 无请求体：后端加载全部启用阈值并对照真实采集快照评估 */
  evaluate: (): Promise<ApiResponse<AlertEvaluationResult[]>> => {
    return apiClient.monitor.post('/thresholds/evaluate');
  },
};

export default thresholdApi;
