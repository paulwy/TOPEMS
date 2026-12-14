import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';
import type {
  SupplyChainOverview,
  SupplyChainFullLinkStat,
  SupplierPerformance,
  SupplierPerformanceQueryParams,
  SupplyChainRealTimeStatus,
} from './types';

/** 供应链概览 KPI（/dashboard/kpi-summary 的真实口径，T54 新增） */
export interface DashboardKpiSummary {
  purchase: {
    month_orders: number;
    month_amount: number;
    total_orders: number;
    draft_orders: number;
    pending_orders: number;
    completed_orders: number;
    completion_rate: number;
  };
  quality: {
    inspected: number;
    passed: number;
    failed: number;
    pending: number;
    pass_rate: number;
  };
  delivery: {
    total: number;
    delivered: number;
    on_time: number;
    late: number;
    on_time_rate: number;
    pending_approval: number;
    overdue: number;
  };
  inventory: {
    turnover_rate: number;
    turnover_days: number;
    total_value: number;
    total_skus: number;
    low_stock: number;
    zero_stock: number;
    outbound_value_90d: number;
  };
  supplier: { total: number; active: number };
}

export const supplyChainDashboardApi = {
  /** 概览 KPI：采购/质检/交付/库存/供应商五组真实指标 */
  kpiSummary: async (): Promise<ApiResponse<DashboardKpiSummary>> => {
    return apiClient.scm.get('/dashboard/kpi-summary');
  },

  overview: async (): Promise<ApiResponse<SupplyChainOverview>> => {
    return apiClient.scm.get('/dashboard/overview');
  },

  fullLinkStats: async (): Promise<ApiResponse<SupplyChainFullLinkStat>> => {
    return apiClient.scm.get('/dashboard/purchase-inbound-outbound');
  },

  supplierPerformance: async (
    params?: SupplierPerformanceQueryParams
  ): Promise<ApiResponse<PaginatedResponse<SupplierPerformance>>> => {
    return apiClient.scm.get('/dashboard/supplier-performance', { params });
  },

  realTimeStatus: async (): Promise<ApiResponse<SupplyChainRealTimeStatus>> => {
    return apiClient.scm.get('/dashboard/real-time-status');
  },

  /**
   * 按最新库存快照生成当日补货建议草稿（幂等：同一天重复调用会先清掉当日 draft 再重建）。
   * 权限 `scm:dashboard:write`；返回 `{ generated }` 为本次写入的行数。
   */
  generateReplenishmentSnapshots: async (): Promise<ApiResponse<{ generated: number }>> => {
    return apiClient.scm.post('/dashboard/replenishment-snapshots');
  },
};
