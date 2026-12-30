import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export interface DecisionScenario {
  id: string;
  name: string;
  scenario_type: string;
  parameters?: unknown;
  objectives?: unknown;
  constraints?: unknown;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface DecisionResult {
  id: string;
  scenario_id: string;
  recommended_action: string;
  alternatives?: unknown;
  expected_impact?: unknown;
  risk_level: string;
  confidence: number;
  decided_at: string;
}

export interface AlertRule {
  id: string;
  name: string;
  metric_name: string;
  condition: string;
  threshold: number;
  severity: string;
  enabled: boolean;
}

export interface AlertV60 {
  id: string;
  rule_id: string;
  metric_name: string;
  current_value: number | string;
  threshold: number;
  severity: string;
  status: string;
  created_at: string;
}

export interface AlertChannel {
  id: string;
  name: string;
  channel_type: string;
  config?: unknown;
  enabled: boolean;
}

export interface ScheduleTask {
  id: string;
  name: string;
  task_type: string;
  cron_expression?: string;
  action?: unknown;
  priority: number;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface ScheduleExecution {
  id: string;
  task_id: string;
  scheduled_at?: string;
  started_at?: string;
  completed_at?: string;
  duration_ms?: number;
  status: string;
  output?: unknown;
}

const BASE = '/finance-v60';

export const decisionV60Api = {
  // --- 决策 ---
  createScenario: (data: {
    name: string;
    scenario_type?: string;
    parameters?: unknown;
    objectives?: unknown;
    constraints?: unknown;
  }): Promise<ApiResponse<DecisionScenario>> =>
    apiClient.finance.post(`${BASE}/decision/scenario`, data),

  evaluateScenario: (
    id: string,
    data?: { parameters?: unknown }
  ): Promise<ApiResponse<DecisionResult>> =>
    apiClient.finance.post(`${BASE}/decision/evaluate/${id}`, data ?? {}),

  getDecision: (id: string): Promise<ApiResponse<DecisionResult>> =>
    apiClient.finance.get(`${BASE}/decision/${id}`),

  listScenarios: (): Promise<ApiResponse<DecisionScenario[]>> =>
    apiClient.finance.get(`${BASE}/decision/scenarios`),

  getAlternatives: (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.finance.get(`${BASE}/decision/${id}/alternatives`),

  compareScenarios: (scenarioIds: string[]): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post(`${BASE}/decision/compare`, { scenario_ids: scenarioIds }),

  getDecisionHistory: (): Promise<ApiResponse<DecisionResult[]>> =>
    apiClient.finance.get(`${BASE}/decision/history`),

  sensitivityAnalysis: (
    id: string,
    data?: { parameter_name?: string; variation?: number }
  ): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post(`${BASE}/decision/sensitivity/${id}`, data ?? {}),

  // --- 预警 ---
  createAlertRule: (data: {
    name: string;
    metric_name: string;
    condition?: string;
    threshold?: number;
    severity?: string;
    enabled?: boolean;
  }): Promise<ApiResponse<AlertRule>> => apiClient.finance.post(`${BASE}/alert/rule`, data),

  listAlertRules: (): Promise<ApiResponse<AlertRule[]>> =>
    apiClient.finance.get(`${BASE}/alert/rules`),

  evaluateAlerts: (
    alerts: Array<{ metric_name: string; current_value: number }>
  ): Promise<ApiResponse<AlertV60[]>> =>
    apiClient.finance.post(`${BASE}/alert/evaluate`, { alerts }),

  getActiveAlerts: (params?: {
    status?: string;
    severity?: string;
    metric_name?: string;
  }): Promise<ApiResponse<AlertV60[]>> =>
    apiClient.finance.get(`${BASE}/alerts/active`, { params }),

  acknowledgeAlert: (id: string): Promise<ApiResponse<AlertV60>> =>
    apiClient.finance.post(`${BASE}/alert/${id}/acknowledge`, {}),

  resolveAlert: (id: string): Promise<ApiResponse<AlertV60>> =>
    apiClient.finance.post(`${BASE}/alert/${id}/resolve`, {}),

  getAlertHistory: (params?: {
    status?: string;
    severity?: string;
    metric_name?: string;
  }): Promise<ApiResponse<AlertV60[]>> =>
    apiClient.finance.get(`${BASE}/alert/history`, { params }),

  configureChannel: (data: {
    name: string;
    channel_type?: string;
    config?: unknown;
    enabled?: boolean;
  }): Promise<ApiResponse<AlertChannel>> => apiClient.finance.post(`${BASE}/alert/channel`, data),

  // --- 调度 ---
  createTask: (data: {
    name: string;
    task_type?: string;
    cron_expression?: string;
    action?: unknown;
    priority?: number;
  }): Promise<ApiResponse<ScheduleTask>> => apiClient.finance.post(`${BASE}/schedule/task`, data),

  listTasks: (params?: {
    task_type?: string;
    status?: string;
  }): Promise<ApiResponse<ScheduleTask[]>> =>
    apiClient.finance.get(`${BASE}/schedule/tasks`, { params }),

  executeTask: (id: string): Promise<ApiResponse<ScheduleExecution>> =>
    apiClient.finance.post(`${BASE}/schedule/${id}/run`, {}),

  getExecution: (id: string): Promise<ApiResponse<ScheduleExecution>> =>
    apiClient.finance.get(`${BASE}/schedule/execution/${id}`),

  listExecutions: (params?: {
    task_id?: string;
    status?: string;
  }): Promise<ApiResponse<ScheduleExecution[]>> =>
    apiClient.finance.get(`${BASE}/schedule/executions`, { params }),

  updateTask: (
    id: string,
    data: {
      name?: string;
      cron_expression?: string;
      action?: unknown;
      priority?: number;
      status?: string;
    }
  ): Promise<ApiResponse<ScheduleTask>> =>
    apiClient.finance.put(`${BASE}/schedule/task/${id}`, data),

  pauseTask: (id: string): Promise<ApiResponse<ScheduleTask>> =>
    apiClient.finance.post(`${BASE}/schedule/${id}/pause`, {}),

  resumeTask: (id: string): Promise<ApiResponse<ScheduleTask>> =>
    apiClient.finance.post(`${BASE}/schedule/${id}/resume`, {}),
};

export default decisionV60Api;
