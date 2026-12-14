import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export interface AuditRule {
  id: string;
  tenant_id: string;
  name: string;
  category: string;
  condition: unknown;
  severity: string;
  schedule: string;
  is_active: boolean;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface AuditRuleInput {
  name: string;
  category: string;
  condition: Record<string, unknown>;
  severity: string;
  schedule: string;
  is_active?: boolean;
}

export interface AuditFinding {
  id: string;
  tenant_id: string;
  rule_id: string;
  entity_type: string;
  entity_id: string;
  finding_type: string;
  severity: string;
  description: string;
  evidence: unknown;
  status: string;
  detected_at: string;
  resolved_at?: string;
  resolved_by?: string;
}

export interface AnomalyAlert {
  id: string;
  tenant_id: string;
  detection_type: string;
  entity_type: string;
  entity_id: string;
  metric_value: number;
  expected_range: string;
  confidence: number;
  severity: string;
  description: string;
  is_resolved: boolean;
  created_at: string;
}

export interface DetectionSummary {
  total_alerts: number;
  critical_count: number;
  high_count: number;
  medium_count: number;
  low_count: number;
  by_type: Record<string, number>;
  resolved_count: number;
}

export interface AlertConfig {
  id: string;
  tenant_id: string;
  channel: string;
  threshold: string;
  cooldown: number;
  recipients: unknown;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface AlertConfigInput {
  channel: string;
  threshold: string;
  cooldown?: number;
  recipients: Record<string, unknown>;
  is_active?: boolean;
}

export interface AlertHistory {
  id: string;
  tenant_id: string;
  channel: string;
  alert_type: string;
  entity_id: string;
  severity: string;
  message: string;
  is_delivered: boolean;
  is_acknowledged: boolean;
  acknowledged_by?: string;
  created_at: string;
}

export interface Paginated<T> {
  items: T[];
  total?: number;
  page?: number;
  page_size?: number;
}

export const auditV52Api = {
  // A. 审计规则
  createRule: (data: AuditRuleInput): Promise<ApiResponse<AuditRule>> =>
    apiClient.finance.post('/audit-v52/rules', data),
  listRules: (params?: {
    category?: string;
    is_active?: boolean;
  }): Promise<ApiResponse<AuditRule[]>> => apiClient.finance.get('/audit-v52/rules', { params }),
  updateRule: (id: string, data: Partial<AuditRuleInput>): Promise<ApiResponse<AuditRule>> =>
    apiClient.finance.put(`/audit-v52/rules/${id}`, data),
  deleteRule: (id: string): Promise<ApiResponse<null>> =>
    apiClient.finance.delete(`/audit-v52/rules/${id}`),

  // B. 审计发现
  listFindings: (params?: {
    status?: string;
    severity?: string;
    entity_type?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<Paginated<AuditFinding>>> =>
    apiClient.finance.get('/audit-v52/findings', { params }),
  resolveFinding: (id: string, resolution: string): Promise<ApiResponse<AuditFinding>> =>
    apiClient.finance.post(`/audit-v52/findings/${id}/resolve`, { resolution }),

  // C. 运行审计
  runAudit: (ruleIds?: string[]): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post('/audit-v52/run', ruleIds ? { rule_ids: ruleIds } : {}),

  // D. 异常检测
  detectAnomalies: (data?: {
    detection_type?: string;
    entity_type?: string;
    start_date?: string;
    end_date?: string;
  }): Promise<ApiResponse<AnomalyAlert[]>> =>
    apiClient.finance.post('/audit-v52/anomaly/detect', data ?? {}),
  listAnomalyAlerts: (params?: {
    detection_type?: string;
    severity?: string;
    is_resolved?: boolean;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<Paginated<AnomalyAlert>>> =>
    apiClient.finance.get('/audit-v52/anomaly/alerts', { params }),
  getAnomalySummary: (params?: {
    detection_type?: string;
  }): Promise<ApiResponse<DetectionSummary>> =>
    apiClient.finance.get('/audit-v52/anomaly/summary', { params }),
  configureDetection: (data: Record<string, unknown>): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post('/audit-v52/anomaly/config', data),

  // E. 实时预警
  listAlerts: (params?: {
    channel?: string;
    is_delivered?: boolean;
    is_acknowledged?: boolean;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<Paginated<AlertHistory>>> =>
    apiClient.finance.get('/audit-v52/alerts', { params }),
  createAlertConfig: (data: AlertConfigInput): Promise<ApiResponse<AlertConfig>> =>
    apiClient.finance.post('/audit-v52/alerts/config', data),
  listAlertConfigs: (): Promise<ApiResponse<AlertConfig[]>> =>
    apiClient.finance.get('/audit-v52/alerts/config/list'),
  acknowledgeAlert: (id: string, acknowledgedBy: string): Promise<ApiResponse<AlertHistory>> =>
    apiClient.finance.post(`/audit-v52/alerts/${id}/acknowledge`, {
      acknowledged_by: acknowledgedBy,
    }),
};
