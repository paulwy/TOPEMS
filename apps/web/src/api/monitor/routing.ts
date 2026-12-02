/**
 * Monitor · 告警规则高级配置 API 绑定（路由 / 升级 / 定时触发 / 高级整体）
 *
 * 后端: svc/monitor/src/modules/monitor/alerts.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET    /rules/{id}/routing
 *   PUT    /rules/{id}/routing
 *   GET    /rules/{id}/escalation
 *   PUT    /rules/{id}/escalation
 *   GET    /rules/{id}/advanced
 *   PUT    /rules/{id}/advanced
 *   GET    /rules/{id}/scheduled-trigger
 *   PUT    /rules/{id}/scheduled-trigger
 *
 * 结构与后端 Rust 类型一一对应：
 *   AlertRouting { rules: RoutingRule[] }      —— 不是扁平的路由项数组
 *   AlertEscalation { enabled, levels[] }      —— level 必须从 1 连续编号
 *   AdvancedRuleConfig = basic + 五个可选块    —— 不是 evaluation_interval 之类的独立配置
 *   ScheduledTrigger { enabled, cron_expression?, timezone?, window_start?, window_end? }
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { AlertTemplate } from './template';

/* ==================== 路由 ==================== */

export interface RouteCondition {
  field: string;
  operator: string;
  value: unknown;
}

export interface RoutingRule {
  id: string;
  name: string;
  conditions: RouteCondition[];
  /** 命中后执行的动作类型，如 notify / suppress / escalate */
  action: string;
  /** 动作目标（用户、组、webhook 地址等） */
  target: string;
  priority: number;
}

export interface AlertRouting {
  rules: RoutingRule[];
}

/* ==================== 升级 ==================== */

export interface RuleAction {
  action_type: string;
  target?: string | null;
  config?: unknown;
}

export interface EscalationLevel {
  /** 从 1 开始连续编号，后端会校验 */
  level: number;
  name: string;
  delay_minutes: number;
  actions: RuleAction[];
  notify_users?: string[] | null;
  auto_resolve?: boolean | null;
}

export interface AlertEscalation {
  enabled: boolean;
  levels: EscalationLevel[];
}

/* ==================== 定时触发 ==================== */

export interface ScheduledTrigger {
  enabled: boolean;
  cron_expression?: string | null;
  timezone?: string | null;
  window_start?: string | null;
  window_end?: string | null;
}

/* ==================== 抑制（advanced 内嵌） ==================== */

export interface SuppressionCondition {
  field: string;
  operator: string;
  value: unknown;
}

export interface SuppressionRule {
  id?: string;
  name: string;
  description?: string | null;
  conditions: SuppressionCondition[];
  duration_minutes?: number;
  enabled?: boolean;
}

/* ==================== 高级整体 ==================== */

/** 规则基础信息块（advanced 的 basic 字段） */
export interface AdvancedRuleBasic {
  id?: string;
  tenant_id?: string;
  name: string;
  description?: string | null;
  service_name?: string | null;
  severity?: string;
  condition?: RouteCondition;
  actions?: RuleAction[];
  enabled?: boolean;
  created_at?: string;
  updated_at?: string;
}

export interface AdvancedRuleConfig {
  basic: AdvancedRuleBasic;
  scheduled_trigger?: ScheduledTrigger | null;
  escalation?: AlertEscalation | null;
  routing?: AlertRouting | null;
  template?: AlertTemplate | null;
  suppression?: SuppressionRule | null;
}

const routingApi = {
  getRouting: async (ruleId: string): Promise<ApiResponse<AlertRouting>> => {
    return apiClient.monitor.get(`/rules/${ruleId}/routing`);
  },

  updateRouting: async (
    ruleId: string,
    config: AlertRouting
  ): Promise<ApiResponse<AlertRouting>> => {
    return apiClient.monitor.put(`/rules/${ruleId}/routing`, config);
  },

  getEscalation: async (ruleId: string): Promise<ApiResponse<AlertEscalation>> => {
    return apiClient.monitor.get(`/rules/${ruleId}/escalation`);
  },

  updateEscalation: async (
    ruleId: string,
    config: AlertEscalation
  ): Promise<ApiResponse<AlertEscalation>> => {
    return apiClient.monitor.put(`/rules/${ruleId}/escalation`, config);
  },

  getAdvanced: async (ruleId: string): Promise<ApiResponse<AdvancedRuleConfig>> => {
    return apiClient.monitor.get(`/rules/${ruleId}/advanced`);
  },

  updateAdvanced: async (
    ruleId: string,
    config: AdvancedRuleConfig
  ): Promise<ApiResponse<AdvancedRuleConfig>> => {
    return apiClient.monitor.put(`/rules/${ruleId}/advanced`, config);
  },

  getScheduledTrigger: async (ruleId: string): Promise<ApiResponse<ScheduledTrigger>> => {
    return apiClient.monitor.get(`/rules/${ruleId}/scheduled-trigger`);
  },

  updateScheduledTrigger: async (
    ruleId: string,
    data: ScheduledTrigger
  ): Promise<ApiResponse<ScheduledTrigger>> => {
    return apiClient.monitor.put(`/rules/${ruleId}/scheduled-trigger`, data);
  },
};

export default routingApi;
