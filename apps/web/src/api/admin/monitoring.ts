import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 规则表单沿用的旧等级枚举（待规则条件构造器重做时统一） */
export type AlertSeverity = 'low' | 'medium' | 'high' | 'critical';
export type AlertStatus = 'pending' | 'acknowledged' | 'resolved' | 'escalated';

/** 告警记录等级（后端 metric 告警 severity 集合） */
export type AlertRecordSeverity = 'critical' | 'error' | 'warning' | 'info';
/** 告警记录状态（后端 public.alerts.status 契约） */
export type AlertRecordStatus = 'active' | 'acknowledged' | 'resolved' | 'suppressed';
export type AlertType =
  'security' | 'performance' | 'system' | 'business' | 'compliance' | 'integration';

/**
 * 告警记录（后端 public.alerts 投影，GET /api/monitor/alerts）
 * 字段与 svc/monitor/src/modules/monitor/alerts.rs 的 ALERT_ITEM_JSON 一致：
 * 没有 type / level / source / description / affected_* / metadata / resolution_note；
 * 等级用 severity（critical/error/warning/info），来源用 service_name，时间用 timestamp。
 */
export interface Alert {
  id: string;
  tenant_id: string;
  service_name: string;
  severity: AlertRecordSeverity | string;
  status: AlertRecordStatus | string;
  title: string;
  message: string;
  timestamp: string;
  acknowledged_at?: string | null;
  acknowledged_by?: string | null;
  resolved_at?: string | null;
  resolved_by?: string | null;
}

export interface AlertQueryParams {
  page?: number;
  page_size?: number;
  /** 支持逗号分隔多值（后端 string_to_array） */
  severity?: string;
  status?: string;
  service_name?: string;
  /** 仅导出用：excel / csv */
  format?: string;
}

interface PaginatedAlerts {
  items: Alert[];
  total: number;
  page: number;
  page_size: number;
}

/**
 * 告警统计（GET /api/monitor/alerts/statistics）
 * by_service / by_severity / by_status 是「值 → 条数」对象；
 * top_services 是数组；没有 pending_count / today_count / rule_count / byType / trend / mttr。
 */
export interface AlertStats {
  total: number;
  active: number;
  acknowledged: number;
  resolved: number;
  suppressed: number;
  critical: number;
  error: number;
  warning: number;
  info: number;
  total_alerts: number;
  active_alerts: number;
  resolved_alerts: number;
  critical_count: number;
  error_count: number;
  warning_count: number;
  info_count: number;
  avg_resolution_time_minutes: number;
  by_service: Record<string, number>;
  by_severity: Record<string, number>;
  by_status: Record<string, number>;
  top_services: Array<{ service_name: string; alert_count: number }>;
}

export interface AlertRule {
  id: string;
  name: string;
  description?: string;
  type: AlertType;
  severity: AlertSeverity;
  level: string;
  condition: string;
  threshold?: number;
  window_seconds?: number;
  notification_channels: Array<'email' | 'sms' | 'webhook' | 'system' | 'internal'>;
  notification_targets?: string[];
  enabled: boolean;
  mute_until?: string;
  created_by?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateAlertRuleRequest {
  name: string;
  description?: string;
  type: AlertType;
  severity: AlertSeverity;
  condition: string;
  threshold?: number;
  window_seconds?: number;
  notification_channels: Array<'email' | 'sms' | 'webhook' | 'system' | 'internal'>;
  notification_targets?: string[];
  enabled?: boolean;
}

export interface UpdateAlertRuleRequest {
  name?: string;
  description?: string;
  type?: AlertType;
  severity?: AlertSeverity;
  condition?: string;
  threshold?: number;
  window_seconds?: number;
  notification_channels?: Array<'email' | 'sms' | 'webhook' | 'system' | 'internal'>;
  notification_targets?: string[];
  enabled?: boolean;
  mute_until?: string;
}

interface SystemMetric {
  id: string;
  name: string;
  category: string;
  value: number;
  unit?: string;
  status: 'normal' | 'warning' | 'critical';
  threshold_warning?: number;
  threshold_critical?: number;
  timestamp: string;
}

export interface SystemHealth {
  overall_status: 'healthy' | 'degraded' | 'unhealthy';
  services: Array<{
    name: string;
    status: 'healthy' | 'degraded' | 'unhealthy';
    latency_ms?: number;
    error_rate?: number;
    uptime_percent?: number;
  }>;
  metrics: SystemMetric[];
  last_check: string;
  cpu_usage?: number;
  memory_usage?: number;
  disk_usage?: number;
  network_latency?: number;
  api_requests?: number;
  average_response_time?: number;
  error_rate?: number;
  online_users?: number;
}

export const monitoringApi = {
  listAlerts: async (params?: AlertQueryParams): Promise<ApiResponse<PaginatedAlerts>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.severity) queryParams.append('severity', params.severity);
    if (params?.status) queryParams.append('status', params.status);
    if (params?.service_name) queryParams.append('service_name', params.service_name);

    return apiClient.monitor.get<PaginatedAlerts>(`/alerts?${queryParams.toString()}`);
  },

  getAlert: async (id: string): Promise<ApiResponse<Alert>> => {
    return apiClient.monitor.get<Alert>(`/alerts/${id}`);
  },

  acknowledgeAlert: async (id: string, data?: { note?: string }): Promise<ApiResponse<Alert>> => {
    return apiClient.monitor.post(`/alerts/acknowledge`, {
      alert_ids: [id],
      ...data,
    });
  },

  resolveAlert: async (id: string, data?: { note?: string }): Promise<ApiResponse<Alert>> => {
    return apiClient.monitor.post(`/alerts/resolve`, {
      alert_ids: [id],
      ...data,
    });
  },

  escalateAlert: async (
    id: string,
    data?: { reason?: string; target_users?: string[] }
  ): Promise<ApiResponse<Alert>> => {
    return apiClient.monitor.post(`/alerts/${id}/escalate`, data);
  },

  dismissAlert: async (id: string, data?: { reason?: string }): Promise<ApiResponse<Alert>> => {
    return apiClient.monitor.post(`/alerts/${id}/dismiss`, data);
  },

  /** 统计接口不接受筛选参数（后端按整租户汇总） */
  getAlertStats: async (): Promise<ApiResponse<AlertStats>> => {
    return apiClient.monitor.get<AlertStats>('/alerts/statistics');
  },

  exportAlerts: async (params?: AlertQueryParams): Promise<Blob> => {
    const queryParams = new URLSearchParams();
    if (params?.severity) queryParams.append('severity', params.severity);
    if (params?.status) queryParams.append('status', params.status);
    if (params?.service_name) queryParams.append('service_name', params.service_name);

    const response = await apiClient.monitor.get(`/alerts/export?${queryParams.toString()}`, {
      responseType: 'blob',
    });
    return response.data as unknown as Blob;
  },

  listAlertRules: async (params?: {
    page?: number;
    page_size?: number;
    type?: AlertType;
    enabled?: boolean;
    search?: string;
  }): Promise<
    ApiResponse<{ items: AlertRule[]; total: number; page: number; page_size: number }>
  > => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.type) queryParams.append('type', params.type);
    if (params?.enabled !== undefined) queryParams.append('enabled', params.enabled.toString());
    if (params?.search) queryParams.append('search', params.search);

    return apiClient.monitor.get(`/rules?${queryParams.toString()}`);
  },

  getAlertRule: async (id: string): Promise<ApiResponse<AlertRule>> => {
    return apiClient.monitor.get<AlertRule>(`/rules/${id}`);
  },

  createAlertRule: async (data: CreateAlertRuleRequest): Promise<ApiResponse<AlertRule>> => {
    return apiClient.monitor.post('/rules', data);
  },

  updateAlertRule: async (
    id: string,
    data: UpdateAlertRuleRequest
  ): Promise<ApiResponse<AlertRule>> => {
    return apiClient.monitor.put(`/rules/${id}`, data);
  },

  deleteAlertRule: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.monitor.delete(`/rules/${id}`);
  },

  enableAlertRule: async (id: string): Promise<ApiResponse<AlertRule>> => {
    return apiClient.monitor.post(`/rules/${id}/enable`);
  },

  disableAlertRule: async (id: string): Promise<ApiResponse<AlertRule>> => {
    return apiClient.monitor.post(`/rules/${id}/disable`);
  },

  getSystemHealth: async (): Promise<ApiResponse<SystemHealth>> => {
    return apiClient.monitor.get('/health');
  },

  getSystemMetrics: async (params?: {
    category?: string;
    limit?: number;
  }): Promise<ApiResponse<SystemMetric[]>> => {
    const queryParams = new URLSearchParams();
    if (params?.category) queryParams.append('category', params.category);
    if (params?.limit) queryParams.append('limit', params.limit.toString());

    return apiClient.monitor.get(`/metrics?${queryParams.toString()}`);
  },

  triggerTestAlert: async (data: {
    type: AlertType;
    severity: AlertSeverity;
    title: string;
    description: string;
  }): Promise<ApiResponse<Alert>> => {
    return apiClient.monitor.post('/alerts/test', data);
  },
};

export default monitoringApi;
