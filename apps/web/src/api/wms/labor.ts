/**
 * WMS · 劳动力与效率分析 (Labor) API 绑定
 *
 * 后端: svc/wms/src/modules/labor.rs
 * 路由（openapi 前缀 /api/wms）:
 *   GET    /labor/efficiency              → LaborEfficiency[]
 *   GET    /labor/efficiency/{userId}      → LaborEfficiency[]
 *   GET    /labor/productivity             → ProductivityStats
 *   GET    /labor/workload                 → WorkloadItem[]
 *   GET    /labor/performance-dashboard    → PerformanceDashboard
 *   GET    /labor/shifts                   → PaginatedResponse<LaborShift>
 *   POST   /labor/shifts                   → LaborShift
 *
 * 口径说明（与后端一致）：
 * - 数据源是 wms.wave_picks 按 assigned_to 聚合，**没有「日期/班次」维度**，
 *   时间范围只能用 date_from/date_to（按 created_at 日期）。
 * - completion_rate = picked_items / total_items × 100（百分比）。
 * - efficiency = 件/小时 = picked_items ÷ hours_worked（工时为 0 时为 0）。
 * - productivity 返回单个汇总对象，不是按日期的数组。
 * - workload 按**日期**聚合（WorkloadItem），不是按人。
 */

import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';

/** 员工拣货效率（后端 LaborEfficiencyRow） */
export interface LaborEfficiency {
  user_id: string | null;
  user_name: string | null;
  total_lists: number;
  completed_lists: number;
  total_items: number;
  picked_items: number;
  total_quantity: number;
  picked_quantity: number;
  /** 完成率（%）= picked_items / total_items × 100 */
  completion_rate: number;
  avg_duration_minutes: number;
  /** 累计工时（小时），只统计 start_time / end_time 都齐的波次 */
  hours_worked: number;
  /** 拣货效率（件/小时） */
  efficiency: number;
}

/** 生产率汇总（后端 ProductivityStats，单个对象） */
export interface ProductivityStats {
  total_workers: number;
  total_lists: number;
  completed_lists: number;
  total_items: number;
  picked_items: number;
  avg_items_per_worker: number;
  /** 整体完成率（%）= picked_items / total_items × 100 */
  overall_completion_rate: number;
  avg_lists_per_worker: number;
}

/** 每日工作量（后端 WorkloadItem，按日期聚合，最多 30 天） */
export interface WorkloadItem {
  date: string;
  total_lists: number;
  completed_lists: number;
  total_items: number;
  picked_items: number;
  active_workers: number;
}

/** 绩效仪表盘（后端 PerformanceDashboard） */
export interface PerformanceDashboard {
  total_workers: number;
  total_lists: number;
  completed_lists: number;
  /** 待处理 = created + assigned 状态的波次 */
  pending_lists: number;
  /** 执行中 = picking 状态的波次 */
  in_progress_lists: number;
  total_items: number;
  picked_items: number;
  overall_completion_rate: number;
  top_workers: LaborEfficiency[];
}

/** 班次状态（与库表/后端白名单一致） */
export type ShiftStatus = 'scheduled' | 'checked_in' | 'completed' | 'absent';

/** 班次（后端 LaborShift） */
export interface LaborShift {
  id: string;
  organization_id: string;
  tenant_id: string;
  user_id: string;
  user_name: string | null;
  /** yyyy-MM-dd */
  shift_date: string;
  start_time: string | null;
  end_time: string | null;
  warehouse_id: string | null;
  zone: string | null;
  status: ShiftStatus;
  tasks_assigned: number;
  tasks_completed: number;
  created_at: string;
}

/** 效率类接口的公共时间/仓库过滤 */
export interface LaborQuery {
  date_from?: string;
  date_to?: string;
  warehouse_id?: string;
}

/** 班次列表筛选（全部由后端生效） */
export interface ShiftQuery {
  page?: number;
  page_size?: number;
  status?: ShiftStatus;
  /** yyyy-MM-dd，按 shift_date 精确匹配 */
  date?: string;
  warehouse_id?: string;
}

/** 新建班次（tenant_id / organization_id 由后端按登录态写入，不要传） */
export interface CreateShiftRequest {
  user_id: string;
  user_name?: string;
  shift_date: string;
  start_time?: string;
  end_time?: string;
  warehouse_id?: string;
  zone?: string;
  status?: ShiftStatus;
}

/**
 * @deprecated 后端返回的是单个汇总对象 ProductivityStats，不是数组。
 */
export type ProductivityMetric = ProductivityStats;
/**
 * @deprecated 后端按日期聚合，叫 WorkloadItem；按人的维度没有对应字段。
 */
export type Workload = WorkloadItem;
/**
 * @deprecated 键名稳定，但类型已统一为 LaborShift，分页信封为 PaginatedResponse。
 */
export type Shift = LaborShift;

export const laborApi = {
  /** 全员拣货效率列表 */
  listEfficiency: async (params?: LaborQuery): Promise<ApiResponse<LaborEfficiency[]>> => {
    return apiClient.wms.get('/labor/efficiency', { params });
  },

  /** 单个员工拣货效率（返回数组，按员工过滤） */
  getUserEfficiency: async (
    userId: string,
    params?: Omit<LaborQuery, 'warehouse_id'>
  ): Promise<ApiResponse<LaborEfficiency[]>> => {
    return apiClient.wms.get(`/labor/efficiency/${userId}`, { params });
  },

  /** 生产率汇总（单个对象） */
  getProductivity: async (params?: LaborQuery): Promise<ApiResponse<ProductivityStats>> => {
    return apiClient.wms.get('/labor/productivity', { params });
  },

  /** 每日工作量（按日期，最多 30 天） */
  getWorkload: async (params?: LaborQuery): Promise<ApiResponse<WorkloadItem[]>> => {
    return apiClient.wms.get('/labor/workload', { params });
  },

  /** 绩效仪表盘 */
  getPerformanceDashboard: async (
    params?: LaborQuery
  ): Promise<ApiResponse<PerformanceDashboard>> => {
    return apiClient.wms.get('/labor/performance-dashboard', { params });
  },

  /** 班次列表（分页信封） */
  listShifts: async (params?: ShiftQuery): Promise<ApiResponse<PaginatedResponse<LaborShift>>> => {
    return apiClient.wms.get('/labor/shifts', { params });
  },

  /** 新建班次 */
  createShift: async (data: CreateShiftRequest): Promise<ApiResponse<LaborShift>> => {
    return apiClient.wms.post('/labor/shifts', data);
  },
};

export default laborApi;
