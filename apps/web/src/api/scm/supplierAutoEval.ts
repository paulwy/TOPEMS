import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商自动评估（/api/scm/supplier-eval，T64）
 *
 * 分级配置里的「自动评估」「评估周期」以前只是两个参数，没有任何地方按周期
 * 生成评估记录。这里按质量/交付/价格/服务四个维度用现有业务数据打分并落库，
 * 结果直接决定供应商档位。
 */

export interface EvalScores {
  quality: number;
  delivery: number;
  price: number;
  service: number;
  total: number;
}

export interface EvalLastRun {
  evaluationDate?: string | null;
  count: number;
  avgScore?: number | null;
}

export interface EvalOverview {
  autoEvaluate: boolean;
  evaluationPeriodDays: number;
  suppliersTotal: number;
  evaluatedTotal: number;
  dueTotal: number;
  neverEvaluated: number;
  avgScore?: number | null;
  tierA: number;
  tierB: number;
  tierC: number;
  tierD: number;
  tierUnrated: number;
  lastRun?: EvalLastRun | null;
}

export interface EvalResultRow {
  supplierId: string;
  supplierName: string;
  evaluationNo: string;
  scores: EvalScores;
  tier: string;
  basis: string;
  skippedReason?: string | null;
}

export interface EvalRunResult {
  evaluated: number;
  skipped: number;
  avgScore?: number | null;
  rows: EvalResultRow[];
  periodDays: number;
}

export const supplierAutoEvalApi = {
  overview: async (): Promise<ApiResponse<EvalOverview>> => {
    return apiClient.scm.get('/supplier-eval/overview');
  },

  run: async (force = false): Promise<ApiResponse<EvalRunResult>> => {
    return apiClient.scm.post('/supplier-eval/run', { force });
  },
};
