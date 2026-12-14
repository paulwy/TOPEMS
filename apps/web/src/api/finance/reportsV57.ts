import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export interface ReportTemplate {
  id: string;
  name: string;
  report_type: string;
  layout: string;
  parameters?: unknown;
  schedule?: string;
  created_at: string;
  updated_at: string;
}

export interface GeneratedReport {
  id: string;
  template_id?: string;
  period_start: string;
  period_end: string;
  data?: unknown;
  generated_at: string;
  status: string;
  format: string;
}

export interface AnalysisDimension {
  id: string;
  name: string;
  hierarchy?: string[];
  filters?: unknown;
}

export interface AnalysisResult {
  id: string;
  dimensions: string[];
  measures: string[];
  data?: unknown;
  aggregations?: unknown;
  created_at: string;
}

export interface ForecastModel {
  id: string;
  model_type: string;
  target_metric: string;
  features?: string[];
  accuracy?: number;
  trained_at?: string;
}

export interface Insight {
  id: string;
  insight_type: string;
  description: string;
  confidence?: number;
  data?: unknown;
  created_at: string;
}

const BASE = '/finance-v57';

export const reportsV57Api = {
  createTemplate: (data: {
    name: string;
    report_type?: string;
    layout?: string;
    parameters?: unknown;
    schedule?: string;
  }): Promise<ApiResponse<ReportTemplate>> =>
    apiClient.finance.post(`${BASE}/report/template`, data),

  listTemplates: (): Promise<ApiResponse<ReportTemplate[]>> =>
    apiClient.finance.get(`${BASE}/report/templates`),

  generateReport: (data: {
    template_id?: string;
    report_type?: string;
    period_start: string;
    period_end: string;
    format?: string;
  }): Promise<ApiResponse<GeneratedReport>> =>
    apiClient.finance.post(`${BASE}/report/generate`, data),

  listReports: (params?: { status?: string }): Promise<ApiResponse<GeneratedReport[]>> =>
    apiClient.finance.get(`${BASE}/reports`, { params }),

  getReport: (id: string): Promise<ApiResponse<GeneratedReport>> =>
    apiClient.finance.get(`${BASE}/report/${id}`),

  downloadReport: (id: string): Promise<ApiResponse<Blob>> =>
    apiClient.finance.get(`${BASE}/report/${id}/download`, { responseType: 'blob' }),

  deleteReport: (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.finance.delete(`${BASE}/report/${id}`),

  scheduleReport: (data: {
    template_id: string;
    schedule: string;
  }): Promise<ApiResponse<ReportTemplate>> =>
    apiClient.finance.post(`${BASE}/report/schedule`, data),

  analyze: (data: {
    dimensions: string[];
    measures: string[];
    filters?: unknown;
  }): Promise<ApiResponse<AnalysisResult>> => apiClient.finance.post(`${BASE}/analysis`, data),

  pivot: (data: {
    result_id?: string;
    row_dimension: string;
    col_dimension: string;
    measure: string;
  }): Promise<ApiResponse<unknown>> => apiClient.finance.post(`${BASE}/analysis/pivot`, data),

  drillDown: (data: {
    result_id: string;
    dimension: string;
    value: string;
  }): Promise<ApiResponse<unknown>> => apiClient.finance.post(`${BASE}/analysis/drill-down`, data),

  rollUp: (data: { result_id: string; dimension: string }): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post(`${BASE}/analysis/roll-up`, data),

  slice: (data: {
    result_id: string;
    dimension: string;
    value: string;
  }): Promise<ApiResponse<unknown>> => apiClient.finance.post(`${BASE}/analysis/slice`, data),

  dice: (data: { result_id: string; filters: unknown }): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post(`${BASE}/analysis/dice`, data),

  getAnalysisHistory: (): Promise<ApiResponse<AnalysisResult[]>> =>
    apiClient.finance.get(`${BASE}/analysis/history`),

  saveAnalysis: (data: {
    dimensions: string[];
    measures: string[];
    filters?: unknown;
  }): Promise<ApiResponse<AnalysisResult>> => apiClient.finance.post(`${BASE}/analysis`, data),

  generateForecast: (data: {
    target_metric: string;
    model_type?: string;
    periods?: number;
    features?: string[];
  }): Promise<ApiResponse<unknown>> => apiClient.finance.post(`${BASE}/forecast`, data),

  detectAnomalies: (data: { metric: string; threshold?: number }): Promise<ApiResponse<unknown>> =>
    apiClient.finance.post(`${BASE}/anomaly/detect`, data),

  listInsights: (): Promise<ApiResponse<Insight[]>> => apiClient.finance.get(`${BASE}/insights`),

  trainModel: (data: {
    target_metric: string;
    model_type?: string;
    features?: string[];
  }): Promise<ApiResponse<ForecastModel>> => apiClient.finance.post(`${BASE}/model/train`, data),

  listModels: (): Promise<ApiResponse<ForecastModel[]>> => apiClient.finance.get(`${BASE}/models`),

  getTrend: (params?: { metric?: string }): Promise<ApiResponse<unknown>> =>
    apiClient.finance.get(`${BASE}/trend`, { params }),
};

export default reportsV57Api;
