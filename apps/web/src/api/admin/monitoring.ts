import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 告警 severity 集合（告警记录与规则共用，后端 AlertRuleRequest.severity 为 string） */
export type AlertRecordSeverity = 'critical' | 'error' | 'warning' | 'info';
/** 告警记录状态（后端 public.alerts.status 契约） */
export type AlertRecordStatus = 'active' | 'acknowledged' | 'resolved' | 'suppressed';

/** 规则等级下拉项 */
export const ALERT_RULE_SEVERITIES: AlertRecordSeverity[] = [
  'critical',
  'error',
  'warning',
  'info',
];

/** 规则条件字段建议值，对齐 alert_evaluator::MetricType 的 snake_case 形式 */
export const ALERT_RULE_FIELDS = [
  'cpu_usage',
  'memory_usage',
  'disk_usage',
  'response_time',
  'error_rate',
  'request_count',
  'active_connections',
  'database_pool_usage',
] as const;

/** 规则条件比较符（后端为自由字符串，这里给评估器常用集合） */
export const ALERT_RULE_OPERATORS = ['>', '>=', '<', '<=', '==', '!='] as const;

/** 通知动作类型（后端 action_type 为自由字符串） */
export const ALERT_RULE_ACTION_TYPES = ['internal', 'email', 'sms', 'webhook'] as const;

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
  /** platform = 平台级全局告警（所有租户只读可见），tenant = 本租户告警 */
  scope?: 'tenant' | 'platform';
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

export interface AlertRuleCondition {
  /** 指标字段，如 cpu_usage / error_rate */
  field: string;
  /** 比较符，如 > / >= / < / <= / == / != */
  operator: string;
  value: string | number | boolean;
  comparison_type?: string | null;
}

export interface AlertRuleAction {
  action_type: string;
  target?: string | null;
  config?: Record<string, unknown>;
}

/** 规则（monitor.alert_rules，RULE_ITEM_JSON 投影） */
export interface AlertRule {
  id: string;
  tenant_id?: string;
  name: string;
  description?: string | null;
  service_name?: string | null;
  severity: AlertRecordSeverity | string;
  condition: AlertRuleCondition;
  actions: AlertRuleAction[];
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

/** POST /rules 与 PUT /rules/{id} 同一结构（后端 AlertRuleRequest） */
export interface CreateAlertRuleRequest {
  name: string;
  description?: string | null;
  service_name?: string | null;
  severity: AlertRecordSeverity | string;
  condition: AlertRuleCondition;
  actions: AlertRuleAction[];
  enabled?: boolean;
}

export type UpdateAlertRuleRequest = CreateAlertRuleRequest;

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

  /** 后端返回裸数组（无分页参数） */
  listAlertRules: async (): Promise<ApiResponse<AlertRule[]>> => {
    return apiClient.monitor.get('/rules');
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

  deleteAlertRule: async (id: string): Promise<ApiResponse<{ id: string }>> => {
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

  /** 后端 TestAlertRequest：severity 仅认 info|warning|error|critical */
  triggerTestAlert: async (data: {
    service_name?: string;
    severity?: AlertRecordSeverity;
    title?: string;
    message?: string;
    channel?: string;
  }): Promise<ApiResponse<Alert>> => {
    return apiClient.monitor.post('/alerts/test', data);
  },
};

export default monitoringApi;
