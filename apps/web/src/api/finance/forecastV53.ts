import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export interface CashFlowPrediction {
  id: string;
  entity_id: string;
  period: string;
  predicted_inflow: number;
  predicted_outflow: number;
  predicted_net: number;
  confidence: number;
  scenario: string;
  model_version: string;
  created_at: string;
  updated_at: string;
}

export interface PredictionAccuracy {
  model_type: string;
  overall_accuracy: number;
  inflow_accuracy: number;
  outflow_accuracy: number;
  mean_absolute_error: number;
  sample_count: number;
  last_trained?: string;
}

export interface PredictionResult {
  prediction: CashFlowPrediction;
  confidence_interval_lower: number;
  confidence_interval_upper: number;
}

export interface BudgetVariance {
  id: string;
  budget_item_id: string;
  period: string;
  budget_amount: number;
  actual_amount: number;
  variance_amount: number;
  variance_percentage: number;
  classification: string;
  trend: string;
}

export interface VarianceReport {
  id: string;
  period: string;
  summary: string;
  line_items: unknown;
  trends: unknown;
  recommendations: unknown;
  alerts: unknown;
  created_at: string;
}

export interface AnomalyDetection {
  item_id: string;
  item_name: string;
  anomaly_type: string;
  severity: string;
  description: string;
  expected_range: string;
  actual_value: number;
}

export interface VarianceTrendAnalysis {
  points: Array<{
    period: string;
    variance_amount: number;
    variance_percentage: number;
    classification: string;
  }>;
  overall_trend: string;
  average_variance: number;
  trend_direction: string;
  recommendations: string[];
}

export interface BudgetItemInput {
  item_id: string;
  item_name: string;
  budget_amount: number;
  actual_amount: number;
}

// 2026-12-08 修正：后端 finance 服务实际挂载 /api/finance/forecasting/...（见
// svc/finance/src/modules/forecasting.rs::create_routes），此前前端用 /forecast-v53，
// 现金预测/准确率等请求全部 404。其余预算类方法后端尚未提供路由，路径按同一前缀保留。
const BASE = '/forecasting';

export const forecastV53Api = {
  predictCashFlow: (data: {
    entity_id: string;
    period: string;
    model?: string;
    scenario?: string;
    horizon_months?: number;
  }): Promise<ApiResponse<PredictionResult>> =>
    apiClient.finance.post(`${BASE}/cash-flow/predict`, data),

  listPredictions: (params?: {
    entity_id?: string;
    period?: string;
    scenario?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<{ items: CashFlowPrediction[]; total: number }>> =>
    apiClient.finance.get(`${BASE}/cash-flow/predictions`, { params }),

  retrainModel: (data?: { model?: string }): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post(`${BASE}/cash-flow/retrain`, data ?? {}),

  getAccuracy: (params?: { model?: string }): Promise<ApiResponse<PredictionAccuracy>> =>
    apiClient.finance.get(`${BASE}/cash-flow/accuracy`, { params }),

  analyzeBudget: (data: {
    entity_id: string;
    period: string;
    budget_items: BudgetItemInput[];
  }): Promise<ApiResponse<unknown>> => apiClient.finance.post(`${BASE}/budget/analyze`, data),

  getVariance: (params?: {
    entity_id?: string;
    period?: string;
    classification?: string;
  }): Promise<ApiResponse<BudgetVariance[]>> =>
    apiClient.finance.get(`${BASE}/budget/variance`, { params }),

  getVarianceReport: (params?: {
    entity_id?: string;
    period?: string;
  }): Promise<ApiResponse<VarianceReport>> =>
    apiClient.finance.get(`${BASE}/budget/report`, { params }),

  detectAnomalies: (params?: {
    entity_id?: string;
    period?: string;
  }): Promise<ApiResponse<AnomalyDetection[]>> =>
    apiClient.finance.get(`${BASE}/budget/anomalies`, { params }),

  getTrends: (params?: {
    entity_id?: string;
    period?: string;
  }): Promise<ApiResponse<VarianceTrendAnalysis>> =>
    apiClient.finance.get(`${BASE}/budget/trends`, { params }),
};

export default forecastV53Api;
