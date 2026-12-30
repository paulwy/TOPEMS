import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export interface FraudSignal {
  id: string;
  signal_type: string;
  score: number;
  confidence: number;
  metadata?: unknown;
  detected_at: string;
}

export interface FraudDecision {
  id: string;
  transaction_id: string;
  risk_level: string;
  action: string;
  reason: string;
  signals?: unknown;
  decided_at: string;
}

export interface DeviceProfile {
  id: string;
  device_id: string;
  fingerprint: string;
  trust_score: number;
  last_seen: string;
  ip_history?: unknown;
}

export interface FraudRule {
  id: string;
  name: string;
  signal_type: string;
  threshold: number;
  enabled: boolean;
}

export interface CreditProfile {
  id: string;
  entity_id: string;
  score: number;
  grade: string;
  factors?: unknown;
  updated_at: string;
}

export interface ScoringModel {
  id: string;
  name: string;
  version: string;
  features?: unknown;
  weights?: unknown;
  accuracy: number;
  status: string;
}

export interface ScoreFactor {
  name: string;
  weight: number;
  value: number;
  description: string;
}

export interface StressScenario {
  id: string;
  name: string;
  scenario_type: string;
  severity: string;
  assumptions?: unknown;
  created_at: string;
}

export interface StressResult {
  id: string;
  scenario_id: string;
  entity_id: string;
  impact_value: number | string;
  capital_adequacy: number;
  liquidity_ratio: number;
  pass_fail: boolean;
  details?: unknown;
}

export interface ScenarioParameter {
  name: string;
  base_value: number;
  shocked_value: number;
  shock_type: string;
}

export interface AnalyzeTransactionRequest {
  transaction_id: string;
  amount?: number;
  device_id?: string;
  location?: string;
  metadata?: unknown;
}

export interface CreateDeviceRequest {
  device_id: string;
  fingerprint: string;
  trust_score?: number;
  ip_history?: unknown;
}

export interface AddRuleRequest {
  name: string;
  signal_type: string;
  threshold?: number;
  enabled?: boolean;
}

export interface CalculateScoreRequest {
  entity_id: string;
  features?: unknown;
  model_id?: string;
}

export interface CreateModelRequest {
  name: string;
  version?: string;
  features?: unknown;
  weights?: unknown;
  accuracy?: number;
}

export interface UpdateModelRequest {
  name?: string;
  features?: unknown;
  weights?: unknown;
  accuracy?: number;
  status?: string;
}

export interface BulkScoreRequest {
  entity_ids: string[];
  model_id?: string;
}

export interface CreateScenarioRequest {
  name: string;
  scenario_type?: string;
  severity?: string;
  assumptions?: unknown;
}

export interface RunStressTestRequest {
  scenario_id: string;
  entity_id: string;
  parameters?: ScenarioParameter[];
}

const BASE = '/finance-v59';

export const riskV59Api = {
  // --- 反欺诈 ---
  analyzeTransaction: (data: AnalyzeTransactionRequest): Promise<ApiResponse<FraudDecision>> =>
    apiClient.finance.post(`${BASE}/fraud/analyze`, data),

  getFraudDecision: (id: string): Promise<ApiResponse<FraudDecision>> =>
    apiClient.finance.get(`${BASE}/fraud/decision/${id}`),

  getSignals: (params?: { signal_type?: string }): Promise<ApiResponse<FraudSignal[]>> =>
    apiClient.finance.get(`${BASE}/fraud/signals`, { params }),

  createDevice: (data: CreateDeviceRequest): Promise<ApiResponse<DeviceProfile>> =>
    apiClient.finance.post(`${BASE}/fraud/device`, data),

  getDevice: (id: string): Promise<ApiResponse<DeviceProfile>> =>
    apiClient.finance.get(`${BASE}/fraud/device/${id}`),

  listBlockedDevices: (): Promise<ApiResponse<DeviceProfile[]>> =>
    apiClient.finance.get(`${BASE}/fraud/blocked`),

  addRule: (data: AddRuleRequest): Promise<ApiResponse<FraudRule>> =>
    apiClient.finance.post(`${BASE}/fraud/rule`, data),

  getRules: (): Promise<ApiResponse<FraudRule[]>> => apiClient.finance.get(`${BASE}/fraud/rules`),

  // --- 信用评分 ---
  calculateScore: (data: CalculateScoreRequest): Promise<ApiResponse<CreditProfile>> =>
    apiClient.finance.post(`${BASE}/credit/score`, data),

  getCreditProfile: (id: string): Promise<ApiResponse<CreditProfile>> =>
    apiClient.finance.get(`${BASE}/credit/profile/${id}`),

  getModels: (): Promise<ApiResponse<ScoringModel[]>> =>
    apiClient.finance.get(`${BASE}/credit/models`),

  createModel: (data: CreateModelRequest): Promise<ApiResponse<ScoringModel>> =>
    apiClient.finance.post(`${BASE}/credit/model`, data),

  updateModel: (id: string, data: UpdateModelRequest): Promise<ApiResponse<ScoringModel>> =>
    apiClient.finance.put(`${BASE}/credit/model/${id}`, data),

  getFactors: (): Promise<ApiResponse<ScoreFactor[]>> =>
    apiClient.finance.get(`${BASE}/credit/factors`),

  compareModels: (modelIds: string[]): Promise<ApiResponse<unknown>> =>
    apiClient.finance.get(`${BASE}/credit/compare`, { params: { model_ids: modelIds } }),

  bulkScore: (data: BulkScoreRequest): Promise<ApiResponse<CreditProfile[]>> =>
    apiClient.finance.post(`${BASE}/credit/bulk`, data),

  // --- 压力测试 ---
  createScenario: (data: CreateScenarioRequest): Promise<ApiResponse<StressScenario>> =>
    apiClient.finance.post(`${BASE}/stress/scenario`, data),

  runStressTest: (data: RunStressTestRequest): Promise<ApiResponse<StressResult>> =>
    apiClient.finance.post(`${BASE}/stress/run`, data),

  getStressResult: (id: string): Promise<ApiResponse<StressResult>> =>
    apiClient.finance.get(`${BASE}/stress/result/${id}`),

  listScenarios: (): Promise<ApiResponse<StressScenario[]>> =>
    apiClient.finance.get(`${BASE}/stress/scenarios`),

  compareScenarios: (scenarioIds: string[]): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post(`${BASE}/stress/compare`, { scenario_ids: scenarioIds }),

  getScenarioParameters: (scenarioId?: string): Promise<ApiResponse<ScenarioParameter[]>> =>
    apiClient.finance.get(`${BASE}/stress/params`, {
      params: scenarioId ? { scenario_id: scenarioId } : undefined,
    }),

  getStressSummary: (): Promise<ApiResponse<unknown>> =>
    apiClient.finance.get(`${BASE}/stress/summary`),
};
