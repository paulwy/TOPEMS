import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 物料价格异常监控 + 议价任务闭环（/api/scm/price-anomalies，T88）
 *
 * 同一种物料最近一笔成交价 vs 之前成交的数量加权均价，涨幅超阈值就算异常；
 * 异常可以一键立成议价任务，谈完登记成交价（同时回写供应商物料报价）。
 */

export interface PriceAnomalyRow {
  itemName: string;
  unit?: string | null;
  /** 金额出网是字符串（契约 §3.3） */
  baselinePrice: string;
  currentPrice: string;
  deviationPct: number;
  lastQuantity: number;
  impactAmount: string;
  supplierId?: string | null;
  supplierName?: string | null;
  lastOrderNo?: string | null;
  lastDealDate?: string | null;
  dealCount: number;
  level: string;
  taskId?: string | null;
  taskNo?: string | null;
  taskStatus?: string | null;
}

export interface PriceAnomalySummary {
  materials: number;
  highCases: number;
  watchCases: number;
  impactAmount: string;
  avgDeviationPct: number;
  worstItem?: string | null;
  worstDeviationPct?: number | null;
}

export interface PriceAnomalyLedger {
  windowDays: number;
  thresholdPct: number;
  summary: PriceAnomalySummary;
  items: PriceAnomalyRow[];
}

export interface NegotiationTask {
  id: string;
  taskNo: string;
  itemName: string;
  supplierId?: string | null;
  supplierName?: string | null;
  baselinePrice: string;
  currentPrice: string;
  targetPrice?: string | null;
  achievedPrice?: string | null;
  deviationPct: number;
  impactAmount: string;
  lastQuantity: number;
  status: string;
  owner?: string | null;
  remark?: string | null;
  resolvedAt?: string | null;
  createdAt?: string | null;
  savedAmount?: string | null;
}

export interface NegotiationTaskSummary {
  total: number;
  openCount: number;
  resolvedCount: number;
  waivedCount: number;
  openImpactAmount: string;
  savedAmount: string;
}

export interface NegotiationTaskLedger {
  summary: NegotiationTaskSummary;
  items: NegotiationTask[];
}

export interface CreateTasksPayload {
  itemNames?: string[];
  days?: number;
  threshold?: number;
  owner?: string;
  remark?: string;
}

export interface CreateTasksResult {
  created: number;
  skipped: number;
  tasks: NegotiationTask[];
}

export const priceAnomalyApi = {
  anomalies: async (params?: {
    days?: number;
    threshold?: number;
    limit?: number;
  }): Promise<ApiResponse<PriceAnomalyLedger>> => {
    return apiClient.scm.get('/price-anomalies', { params });
  },

  tasks: async (params?: { status?: string }): Promise<ApiResponse<NegotiationTaskLedger>> => {
    return apiClient.scm.get('/price-anomalies/tasks', { params });
  },

  createTasks: async (payload: CreateTasksPayload): Promise<ApiResponse<CreateTasksResult>> => {
    return apiClient.scm.post('/price-anomalies/tasks', payload);
  },

  resolve: async (
    id: string,
    payload: { achievedPrice?: string | number; remark?: string; owner?: string }
  ): Promise<ApiResponse<NegotiationTask>> => {
    return apiClient.scm.post(`/price-anomalies/tasks/${id}/resolve`, payload);
  },

  waive: async (
    id: string,
    payload?: { remark?: string; owner?: string }
  ): Promise<ApiResponse<NegotiationTask>> => {
    return apiClient.scm.post(`/price-anomalies/tasks/${id}/waive`, payload ?? {});
  },
};
