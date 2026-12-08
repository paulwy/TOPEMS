/**
 * QMS · 质量告警（/alert-rules、/alert-messages）
 *
 * 后端 `svc/qms/src/modules/quality_dashboard.rs`：
 * - 规则（qa_alert_rules）：GET 列表（`{alert_type,status,page,page_size}`，data 直接是数组、无 total）、
 *   POST（rule_name/alert_type/metric/condition/threshold 必填，status 默认 active）、PUT（全字段可选）、
 *   DELETE（软删 `deleted_at = NOW()`）；
 * - 消息（qa_alert_messages）：GET 列表（{severity,status,page,page_size}）、POST（手工登记，status=active）、
 *   POST `/{id}/acknowledge`（仅对 active 生效；库 CHECK 只允许 active/inactive/archived，
 *   所以后端确认后置 `archived` 并写 acknowledged_by / acknowledged_at）。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface QmsAlertRule {
  id: string;
  tenant_id: string;
  rule_name: string;
  alert_type: string;
  metric: string;
  condition: string;
  threshold: number | string;
  duration?: number | null;
  severity?: string | null;
  status?: string | null;
  notification_type?: string | null;
  recipients?: string | null;
  description?: string | null;
  created_by?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
}

export interface QmsAlertRuleQuery {
  page?: number;
  page_size?: number;
  alert_type?: string;
  status?: string;
}

export interface QmsAlertRuleInput {
  rule_name: string;
  alert_type: string;
  metric: string;
  condition: string;
  threshold: number;
  duration?: number;
  severity?: string;
  notification_type?: string;
  recipients?: string;
  description?: string;
  created_by?: string;
}

export type QmsAlertRuleUpdateInput = Partial<Omit<QmsAlertRuleInput, 'created_by'>> & {
  status?: string;
};

export interface QmsAlertMessage {
  id: string;
  tenant_id: string;
  rule_id?: string | null;
  rule_name?: string | null;
  alert_type: string;
  severity?: string | null;
  title: string;
  message?: string | null;
  metric_value?: number | string | null;
  threshold?: number | string | null;
  status?: string | null;
  acknowledged_by?: string | null;
  acknowledged_at?: string | null;
  created_at?: string | null;
}

export interface QmsAlertMessageQuery {
  page?: number;
  page_size?: number;
  severity?: string;
  status?: string;
  rule_id?: string;
}

export interface QmsAlertMessageInput {
  rule_id?: string;
  rule_name?: string;
  alert_type: string;
  severity?: string;
  title: string;
  message?: string;
  metric_value?: number;
  threshold?: number;
}

export const alertApi = {
  listRules: (query?: QmsAlertRuleQuery): Promise<ApiResponse<QmsAlertRule[]>> =>
    apiClient.qms.get<QmsAlertRule[]>('/alert-rules', { params: query }),

  createRule: (data: QmsAlertRuleInput): Promise<ApiResponse<QmsAlertRule>> =>
    apiClient.qms.post<QmsAlertRule>('/alert-rules', data),

  updateRule: (id: string, data: QmsAlertRuleUpdateInput): Promise<ApiResponse<QmsAlertRule>> =>
    apiClient.qms.put<QmsAlertRule>(`/alert-rules/${id}`, data),

  removeRule: (id: string): Promise<ApiResponse<QmsAlertRule>> =>
    apiClient.qms.delete<QmsAlertRule>(`/alert-rules/${id}`),

  listMessages: (query?: QmsAlertMessageQuery): Promise<ApiResponse<QmsAlertMessage[]>> =>
    apiClient.qms.get<QmsAlertMessage[]>('/alert-messages', { params: query }),

  createMessage: (data: QmsAlertMessageInput): Promise<ApiResponse<QmsAlertMessage>> =>
    apiClient.qms.post<QmsAlertMessage>('/alert-messages', data),

  acknowledge: (id: string): Promise<ApiResponse<QmsAlertMessage>> =>
    apiClient.qms.post<QmsAlertMessage>(`/alert-messages/${id}/acknowledge`, {}),
};

export default alertApi;
