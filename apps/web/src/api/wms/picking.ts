/**
 * WMS · 拣货 API 绑定
 *
 * 后端实现分两处：
 *   - `svc/wms/src/modules/picking.rs`：只读聚合视图，4 个接口
 *       GET /picking/lists            拣货单列表（同一张 wave_picks 表）
 *       GET /picking/lists/{id}       拣货单详情（信封 {pick, items}）
 *       GET /picking/statistics       拣货统计（period / warehouse_id 可选）
 *       GET /picking/strategies       内置策略清单（不可编辑）
 *   - `svc/wms/src/modules/wave_pick.rs`：写路径，全部落在 /wave-picks/*
 *       POST /wave-picks、/{id}/start、/{id}/complete、/{id}/cancel、/{id}/assign
 *       GET  /wave-picks/{id}/items（信封 {items, total}）
 *       POST /picking/tasks/{task_id}/lines/{line_id}/pick、.../short-pick
 *
 * 2026-12-28 契约对齐（此前多处类型与后端不符，调用会静默失效或 400）：
 * - 状态枚举原写 `draft / confirmed / in_progress`，后端不认识 → 列表直接 400；
 *   真实值是 `created / assigned / picking / completed / cancelled`（旧 `pending` 只读兼容）。
 * - `pickLine` 原发 `picked_quantity`，后端入参字段是 `quantity`，被 serde 静默丢弃后
 *   `COALESCE($3, planned_quantity)` 按计划量全量拣货——用户少拣的输入被忽略。
 * - `listTaskLines` 原声明返回数组，后端返回 `{items, total}` 信封；`getList`/`getStatistics`
 *   的字段名与后端也不是一套（task_no vs wave_pick_number 等）。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 库内状态：`created → assigned → picking → completed`，`created/assigned/picking → cancelled` */
export type WavePickStatus = 'created' | 'assigned' | 'picking' | 'completed' | 'cancelled';

/** 查询过滤可用旧初始态 `pending`（读侧映射为 created），写入不再产生该值 */
export type WavePickStatusFilter = WavePickStatus | 'pending';

/** 明细状态：`pending → picked | short_picked` */
export type WavePickItemStatus = 'pending' | 'picked' | 'short_picked';

export type StatisticsPeriod = 'day' | 'week' | 'month';

export interface WavePick {
  id: string;
  wave_pick_number: string;
  wave_pick_type: string;
  warehouse_id: string;
  warehouse_name?: string;
  status: WavePickStatus;
  priority?: string;
  assigned_to?: string;
  assigned_user_name?: string;
  batch_id?: string;
  start_time?: string;
  /** 实际完成时间，只在 complete 时写入，不是计划完成时间 */
  end_time?: string;
  /** 按明细实时聚合（后端读路径算，不依赖只在完成时回写的列） */
  total_items: number;
  picked_items: number;
  total_quantity: number;
  picked_quantity: number;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

export interface WavePickItem {
  id: string;
  wave_pick_id: string;
  outbound_order_id?: string;
  outbound_order_number?: string;
  material_code: string;
  material_name: string;
  location_id?: string;
  location_code?: string;
  planned_quantity: number;
  picked_quantity: number;
  status: WavePickItemStatus;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

export interface PaginatedWavePicks {
  items: WavePick[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface WavePickDetail {
  pick: WavePick;
  items: WavePickItem[];
}

export interface WavePickItemList {
  items: WavePickItem[];
  total: number;
}

export interface CreateWavePickRequest {
  wave_pick_number: string;
  wave_pick_type: string;
  warehouse_id: string;
  priority?: string;
  batch_id?: string;
  remarks?: string;
}

export interface AssignWavePickRequest {
  assigned_to: string;
}

/**
 * 行级拣货入参。`quantity` 缺省按计划数量拣满，超出 `(0, planned_quantity]` 会被后端拒。
 * 与后端 `PickLineRequest` 同名同义，缺量拣货用同一结构（`quantity` 必须小于计划量）。
 */
export interface PickLineRequest {
  quantity?: number;
  remarks?: string;
}

export interface PickLineResult {
  id: string;
  task_id: string;
  outbound_order_id?: string;
  outbound_order_no?: string;
  material_code: string;
  material_name: string;
  location_id?: string;
  location_name?: string;
  required_quantity: number;
  picked_quantity: number;
  short_picked_quantity: number;
  status: WavePickItemStatus;
  remark?: string;
  pick_sequence: number;
  picked_at: string;
}

export interface PickingStatistics {
  /** 实际生效的统计口径 */
  period: 'all' | StatisticsPeriod;
  /** 实际生效的仓库过滤，undefined 表示全仓 */
  warehouse_id?: string;
  total_lists: number;
  pending: number;
  in_progress: number;
  completed: number;
  overdue: number;
  total_items: number;
  picked_items: number;
  /** 缺量拣货行数，含在 picked_items 内 */
  short_picked_items: number;
  total_quantity: number;
  picked_quantity: number;
  /** 数量口径完成率（picked_quantity / total_quantity），缺量行不会被算成已完成 */
  completion_rate: number;
  overdue_threshold_hours: number;
}

/** 内置拣货策略：没有数据表，`editable` 恒为 false，不要当配置开关用 */
export interface PickingStrategy {
  code: string;
  name: string;
  description: string;
  enabled: boolean;
  editable: boolean;
}

export interface WavePickQueryParams {
  page?: number;
  page_size?: number;
  search?: string;
  status?: WavePickStatusFilter;
  warehouse_id?: string;
  assigned_to?: string;
}

export interface PickingStatisticsParams {
  period?: StatisticsPeriod;
  warehouse_id?: string;
}

export const pickingApi = {
  // ===== picking.rs：只读聚合视图 =====
  listPicks: async (params?: WavePickQueryParams): Promise<ApiResponse<PaginatedWavePicks>> => {
    return apiClient.wms.get('/picking/lists', { params });
  },

  getPick: async (id: string): Promise<ApiResponse<WavePickDetail>> => {
    return apiClient.wms.get(`/picking/lists/${id}`);
  },

  getStatistics: async (
    params?: PickingStatisticsParams
  ): Promise<ApiResponse<PickingStatistics>> => {
    return apiClient.wms.get('/picking/statistics', { params });
  },

  listStrategies: async (): Promise<ApiResponse<PickingStrategy[]>> => {
    return apiClient.wms.get('/picking/strategies');
  },

  // ===== wave_pick.rs：写路径与明细 =====
  listWavePicks: async (params?: WavePickQueryParams): Promise<ApiResponse<PaginatedWavePicks>> => {
    return apiClient.wms.get('/wave-picks', { params });
  },

  getWavePick: async (id: string): Promise<ApiResponse<WavePick>> => {
    return apiClient.wms.get(`/wave-picks/${id}`);
  },

  createWavePick: async (data: CreateWavePickRequest): Promise<ApiResponse<WavePick>> => {
    return apiClient.wms.post('/wave-picks', data);
  },

  assignWavePick: async (
    id: string,
    data: AssignWavePickRequest
  ): Promise<ApiResponse<WavePick>> => {
    return apiClient.wms.post(`/wave-picks/${id}/assign`, data);
  },

  startWavePick: async (id: string): Promise<ApiResponse<WavePick>> => {
    return apiClient.wms.post(`/wave-picks/${id}/start`);
  },

  completeWavePick: async (id: string): Promise<ApiResponse<WavePick>> => {
    return apiClient.wms.post(`/wave-picks/${id}/complete`);
  },

  cancelWavePick: async (id: string): Promise<ApiResponse<WavePick>> => {
    return apiClient.wms.post(`/wave-picks/${id}/cancel`);
  },

  listWavePickItems: async (taskId: string): Promise<ApiResponse<WavePickItemList>> => {
    return apiClient.wms.get(`/wave-picks/${taskId}/items`);
  },

  pickLine: async (
    taskId: string,
    lineId: string,
    data: PickLineRequest
  ): Promise<ApiResponse<PickLineResult>> => {
    return apiClient.wms.post(`/picking/tasks/${taskId}/lines/${lineId}/pick`, data);
  },

  shortPickLine: async (
    taskId: string,
    lineId: string,
    data: PickLineRequest
  ): Promise<ApiResponse<PickLineResult>> => {
    return apiClient.wms.post(`/picking/tasks/${taskId}/lines/${lineId}/short-pick`, data);
  },
};

export default pickingApi;
