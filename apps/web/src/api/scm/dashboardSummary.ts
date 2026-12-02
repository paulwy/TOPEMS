import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 库存/供应商等结构性分组的一格（同一分类、同一仓库等） */
export interface SupplyGroupBucket {
  key: string;
  skus: number;
  quantity: number;
  value: number;
  /** 金额占比，后端已按一位小数四舍五入 */
  value_pct: number;
}

export interface SupplyInventorySummary {
  total_skus: number;
  total_quantity: number;
  total_value: number;
  low_stock_count: number;
  zero_stock_count: number;
  by_category: SupplyGroupBucket[];
  by_warehouse: SupplyGroupBucket[];
}

export interface SupplySupplierSummary {
  total: number;
  active: number;
  with_material_relations: number;
  avg_lead_time_days: number;
}

export interface SupplyDeliverySummary {
  total: number;
  pending_approval: number;
  overdue: number;
  due_next_7_days: number;
}

export interface SupplyEvaluationSummary {
  total: number;
  draft: number;
  avg_score: number;
}

export interface SupplyPurchaseSummary {
  orders_30d: number;
  pending_30d: number;
  value_30d: number;
}

/** 采购总览聚合：库存结构 + 供应商覆盖 + 送货风险 + 评估进度 + 近 30 天采购 */
export interface SupplySummary {
  inventory: SupplyInventorySummary;
  suppliers: SupplySupplierSummary;
  delivery: SupplyDeliverySummary;
  evaluation: SupplyEvaluationSummary;
  purchase: SupplyPurchaseSummary;
}

/**
 * 采购总览聚合数据（只读）。
 *
 * 总览页此前只有 /dashboard/overview 的「近 N 天总量」，没有库存按分类/仓库的
 * 结构分布，导致页面上的结构图只能空着。该端点把结构统计一次返回。
 */
export const dashboardSummaryApi = {
  supplySummary: async (): Promise<ApiResponse<SupplySummary>> => {
    return apiClient.scm.get('/dashboard/supply-summary');
  },
};

export default dashboardSummaryApi;
