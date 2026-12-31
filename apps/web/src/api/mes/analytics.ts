import { apiClient } from '@/lib/apiClient';

// ==================== 类型定义 ====================

interface CapacityUtilizationItem {
  equipment: string;
  date: string;
  shift: string;
  /** 后端 `Decimal`（列 numeric(5,2)，刻度 0–100），出网为 JSON 字符串 */
  utilization: string | number;
}

export interface CapacityUtilizationResponse {
  heatmap: CapacityUtilizationItem[];
  /** 热力点 utilization 的平均值，`Decimal` 出网字符串；刻度 0–100 */
  avg_utilization: string | number;
  total_equipment: number;
}

// 金额字段（cost / kwh_per_unit / total_cost）后端按 Decimal 计算、出参为 JSON 字符串，
// 前端一律声明成 `Money` 并过 `parseMoney()`；`percentage` 是无量纲占比，仍是 number。
import type { Money } from '@/utils/money';

interface EnergyMixItem {
  energy_type: string;
  percentage: number;
  cost: Money;
}

interface EnergyTrendItem {
  date: string;
  kwh_per_unit: Money;
}

export interface WorkshopCostItem {
  workshop: string;
  cost: Money;
}

interface EnergyCostResponse {
  per_unit_trend: EnergyTrendItem[];
  energy_mix: EnergyMixItem[];
  workshop_top_n: WorkshopCostItem[];
  total_cost: Money;
}

interface EquipmentMtbfItem {
  equipment_type: string;
  mtbf_hours: number;
  mttr_hours: number;
}

interface FaultReasonItem {
  reason: string;
  frequency: number;
}

interface MtbfScatterItem {
  mtbf: number;
  oee: number;
  label: string;
}

interface EquipmentMtbfResponse {
  by_equipment_type: EquipmentMtbfItem[];
  fault_reasons: FaultReasonItem[];
  scatter: MtbfScatterItem[];
  avg_mtbf: number;
}

interface DeliveryTrendItem {
  date: string;
  planned: number;
  delivered: number;
  on_time_rate: number;
}

interface DeliveryAnalyticsResponse {
  trend: DeliveryTrendItem[];
  on_time_rate: number;
  total_orders: number;
  delayed_orders: number;
}

interface OeeDashboardItem {
  equipment_name: string;
  oee: number;
  availability: number;
  performance: number;
  quality_rate: number;
}

export interface OeeTrendItem {
  date: string;
  oee: number;
  availability: number;
  performance: number;
  quality_rate: number;
}

export interface OeeDashboardResponse {
  avg_oee: number;
  avg_availability: number;
  avg_performance: number;
  avg_quality_rate: number;
  by_equipment: OeeDashboardItem[];
  trend: OeeTrendItem[];
}

interface QualityParetoItem {
  defect_type: string;
  count: number;
  percentage: number;
  cumulative_percentage: number;
}

interface QualityParetoResponse {
  pareto: QualityParetoItem[];
  total_defects: number;
  pass_rate: number;
}

export interface AnalyticsQueryParams {
  days?: number;
  workshop?: string;
}

// ==================== API 封装 ====================

const buildQuery = (params?: AnalyticsQueryParams): string => {
  if (!params) return '';
  const search = new URLSearchParams();
  if (params.days !== undefined) search.set('days', String(params.days));
  if (params.workshop) search.set('workshop', params.workshop);
  const qs = search.toString();
  return qs ? `?${qs}` : '';
};

export const mesAnalyticsApi = {
  /** 产能利用率热力图 */
  getCapacityUtilization: async (
    params?: AnalyticsQueryParams
  ): Promise<CapacityUtilizationResponse> => {
    const res = await apiClient.mes.get<CapacityUtilizationResponse>(
      `/analytics/capacity-utilization${buildQuery(params)}`
    );
    return res.data;
  },

  /** 能源成本分析 */
  getEnergyCost: async (params?: AnalyticsQueryParams): Promise<EnergyCostResponse> => {
    const res = await apiClient.mes.get<EnergyCostResponse>(
      `/analytics/energy-cost${buildQuery(params)}`
    );
    return res.data;
  },

  /** 设备 MTBF 分析 */
  getEquipmentMtbf: async (params?: AnalyticsQueryParams): Promise<EquipmentMtbfResponse> => {
    const res = await apiClient.mes.get<EquipmentMtbfResponse>(
      `/analytics/equipment-mtbf${buildQuery(params)}`
    );
    return res.data;
  },

  /** 交付分析 */
  getDeliveryAnalytics: async (
    params?: AnalyticsQueryParams
  ): Promise<DeliveryAnalyticsResponse> => {
    const res = await apiClient.mes.get<DeliveryAnalyticsResponse>(
      `/analytics/delivery-analytics${buildQuery(params)}`
    );
    // mes analytics 端点直接返回业务对象（无 ApiResponse 包装）
    return res as unknown as DeliveryAnalyticsResponse;
  },

  /** OEE 仪表盘 */
  getOeeDashboard: async (params?: AnalyticsQueryParams): Promise<OeeDashboardResponse> => {
    const res = await apiClient.mes.get<OeeDashboardResponse>(
      `/analytics/oee-dashboard${buildQuery(params)}`
    );
    // mes /analytics/oee-dashboard 直接返回业务对象（无 ApiResponse 包装）
    return res as unknown as OeeDashboardResponse;
  },

  /** 质量帕累托 */
  getQualityPareto: async (params?: AnalyticsQueryParams): Promise<QualityParetoResponse> => {
    const res = await apiClient.mes.get<QualityParetoResponse>(
      `/analytics/quality-pareto${buildQuery(params)}`
    );
    // mes analytics 端点直接返回业务对象（无 ApiResponse 包装）
    return res as unknown as QualityParetoResponse;
  },
};
