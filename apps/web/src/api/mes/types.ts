// ============================================================================
// OpenAPI 生成类型迁移映射（推广阶段）
// ============================================================================
// 当前策略：保留手写类型作为主类型，生成类型待 openapi.d.ts 聚合后启用。
// 后端 svc/mes 已通过 utoipa 注册以下 Schema（work_order、work_report、production_order），
// 待运行 ./scripts/openapi/generate.sh --with-types 后可在此添加 Generated* 别名。
//
// 迁移映射（手写类型 → 生成类型 MesTypes.*）：
// - WorkOrder               → MesTypes.WorkOrderResponse
// - CreateWorkOrderRequest  → MesTypes.CreateWorkOrderRequest
// - UpdateWorkOrderRequest  → MesTypes.UpdateWorkOrderRequest
// - WorkReport              → MesTypes.WorkReportResponse
// - CreateWorkReportRequest → MesTypes.CreateWorkReportRequest
// - UpdateWorkReportRequest → MesTypes.UpdateWorkReportRequest
// - ProductionOrder         → MesTypes.ProductionOrderResponse
// - CreateProductionOrderRequest → MesTypes.CreateProductionOrderRequest
// - UpdateProductionOrderRequest → MesTypes.UpdateProductionOrderRequest
// - CreateFromErpRequest    → MesTypes.CreateFromErpRequest
//
// 已知差异（替换时需注意）：
// 1. 生成类型字段全可选（openapi-typescript 默认行为）
// 2. 手写 WorkOrder 用 order_id/order_number，后端 WorkOrderResponse 用 order_id/orderNo
// 3. 手写 WorkOrder 用 quantity/completed_quantity，后端用 plannedQuantity/completed_quantity
// 4. 手写 WorkReport 用 quantity_good/quantity_bad/quantity_total，后端字段命名可能不同
// 5. 手写 ProductionOrder 用 order_number/scheduled_start_date，后端用 orderNo/plannedStartDate
//
// 参考：apps/web/src/api/iam/types.ts 的 Generated* 别名试点模式

// ============================================================================
// OpenAPI 生成类型别名（推广阶段）
// ============================================================================

// ============================================================================
// 适配类型：将生成类型字段重映射到手写命名（任务 2）
// ============================================================================
// 手写 WorkOrder 与生成 WorkOrderResponse 字段差异：
// - order_number（手写） ↔ orderNo（生成）
// - quantity（手写） ↔ plannedQuantity（生成）
// - planned_start_time/planned_end_time（手写） ↔ planStartDate/planEndDate（生成）
// - actual_start_time/actual_end_time（手写） ↔ actualStartDate/actualEndDate（生成）

// ============================================================================
// 字段适配函数：生成类型实例 → 手写命名实例
// ============================================================================

// ============================================================================
// 手写类型（当前主类型）
// ============================================================================

export interface ListParams {
  page?: number;
  page_size?: number;
  search?: string;
  status?: string;
  order_id?: string;
  order_number?: string;
  equipment_id?: string;
  work_station_id?: string;
  process_id?: string;
  start_date?: string;
  end_date?: string;
  /** 工位名精确匹配（值域取 mes.production_processes.work_station_name） */
  work_station?: string;
  /** 计划开始日期下界 YYYY-MM-DD（后端含当天 00:00） */
  planned_from?: string;
  /** 计划开始日期上界 YYYY-MM-DD（后端含当天，< 次日） */
  planned_to?: string;
  /** keyset 游标（上一页响应 next_cursor：时间戳:uuid），传入后后端忽略 page */
  cursor?: string;
  /** 是否重算 total；缺省时续页（带 cursor）不计数，响应 total 为 null */
  with_total?: boolean;
  [key: string]: unknown;
}

export type PaginationParams = ListParams;

export type { PaginatedResult } from '@/api/client';

export interface ProductionOrder {
  id: string;
  order_no: string;
  product_id?: string;
  product_name: string;
  product_code?: string;
  quantity: number;
  completed_quantity?: number;
  source?: string;
  source_order_id?: string;
  source_order_number?: string;
  planned_start_date?: string;
  planned_end_date?: string;
  actual_start_date?: string;
  actual_end_date?: string;
  workshop_id?: string;
  notes?: string;
  approval_id?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateProductionOrderRequest {
  product_name: string;
  product_code: string;
  quantity: number;
  planned_start_date?: string;
  planned_end_date?: string;
  workshop_id?: string;
  notes?: string;
}

export interface UpdateProductionOrderRequest {
  product_name?: string;
  product_code?: string;
  quantity?: number;
  planned_start_date?: string;
  planned_end_date?: string;
  workshop_id?: string;
  notes?: string;
}

export interface CreateFromErpRequest {
  erp_order_ids?: string[];
  sync_all?: boolean;
}

export interface ProductionProcess {
  id: string;
  name: string;
  code?: string;
  description?: string;
  sequence: number;
  standard_time?: number;
  work_station_id?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateProductionProcessRequest {
  name: string;
  code?: string;
  description?: string;
  sequence: number;
  standard_time?: number;
  work_station_id?: string;
}

export interface UpdateProductionProcessRequest {
  name?: string;
  code?: string;
  description?: string;
  sequence?: number;
  standard_time?: number;
  work_station_id?: string;
  status?: string;
}

/**
 * 工位：与 `svc/mes/src/modules/work_station.rs::WorkStationResponse` 对齐。
 * 编码字段后端叫 `station_no`（历史上前端写成 `code`，导致列表编码列恒空、
 * 新建时编码被静默丢弃）；`supervisor` 后端没有该列，已移除。
 */
export interface WorkStation {
  id: string;
  /** 工位编码 */
  station_no?: string;
  name: string;
  workshop_id?: string;
  workshop_name?: string;
  /** @deprecated 后端不返回 code；读编码请用 station_no（保留仅为兼容旧调用方） */
  code?: string;
  location?: string;
  capacity?: number;
  /** 生命周期态，取值集合见 WORK_STATION_STATUSES */
  status: WorkStationStatus;
  equipment_id?: string;
  equipment_name?: string;
  process_id?: string;
  process_name?: string;
  description?: string;
  created_at: string;
  updated_at: string;
}

/**
 * `mes.work_stations.status` 的唯一取值集合（库上有 CHECK 约束锁死，
 * 历史的前端 active/idle/maintenance/offline 是另一套，写入即违反约束）。
 * 运行时数组见 `@/api/mes/workStation` 的 WORK_STATION_STATUSES。
 */
export type WorkStationStatus = 'available' | 'active' | 'inactive';

export interface CreateWorkStationRequest {
  /** 留空由后端生成 WS+日期+4 位 */
  station_no?: string;
  name: string;
  /** 初始状态；缺省后端取 active */
  status?: WorkStationStatus;
  workshop_id?: string;
  location?: string;
  capacity?: number;
  equipment_id?: string;
  process_id?: string;
  description?: string;
}

/** 工位号创建后不可改（后端 update 不接收 station_no） */
export interface UpdateWorkStationRequest {
  name?: string;
  location?: string;
  capacity?: number;
  status?: WorkStationStatus;
  workshop_id?: string;
  equipment_id?: string;
  process_id?: string;
  description?: string;
}

export interface ProductionRecord {
  id: string;
  order_id: string;
  process_id?: string;
  work_station_id?: string;
  operator: string;
  quantity_completed: number;
  quantity_rejected?: number;
  start_time: string;
  end_time?: string;
  status: string;
  notes?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateProductionRecordRequest {
  order_id: string;
  process_id?: string;
  work_station_id?: string;
  operator: string;
  quantity_completed: number;
  quantity_rejected?: number;
  start_time: string;
}

export interface UpdateProductionRecordRequest {
  quantity_completed?: number;
  quantity_rejected?: number;
  end_time?: string;
  status?: string;
  notes?: string;
}

export interface CompleteRecordRequest {
  end_time: string;
  quantity_completed: number;
  quantity_rejected?: number;
  notes?: string;
}

export interface Equipment {
  id: string;
  code: string;
  name: string;
  type?: string;
  model?: string;
  manufacturer?: string;
  purchase_date?: string;
  location?: string;
  status: string;
  value?: number;
  description?: string;
  // 后端实际返回的扩展字段（列表/详情均有）
  equipment_no?: string;
  maintenance_frequency_days?: number;
  warranty_expiry_date?: string | null;
  last_maintenance_date?: string | null;
  next_maintenance_date?: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateEquipmentRequest {
  code: string;
  name: string;
  type?: string;
  model?: string;
  manufacturer?: string;
  purchase_date?: string;
  location?: string;
  status?: string;
  value?: number;
  description?: string;
}

export interface UpdateEquipmentRequest {
  name?: string;
  type?: string;
  model?: string;
  manufacturer?: string;
  purchase_date?: string;
  location?: string;
  status?: string;
  value?: number;
  description?: string;
}

export interface MaintenanceEquipmentRequest {
  maintenance_type: string;
  description: string;
  maintainer: string;
  start_time: string;
  end_time?: string;
  cost?: number;
  parts_replaced?: Array<{
    part_id: string;
    part_name: string;
    quantity: number;
    unit_price?: number;
  }>;
  result?: string;
  remarks?: string;
}

export interface InspectionRecord {
  id: string;
  equipment_id: string;
  equipment_code: string;
  equipment_name: string;
  inspector: string;
  inspection_date: string;
  location?: string;
  temperature?: number;
  vibration?: number;
  noiselevel?: number;
  status: string;
  items?: Array<{
    name: string;
    value: string | number;
    status?: string;
    remark?: string;
  }>;
  abnormalities?: string;
  remarks?: string;
  created_at: string;
}

export interface CreateInspectionRecord {
  equipment_id: string;
  inspector: string;
  inspection_date: string;
  location?: string;
  temperature?: number;
  vibration?: number;
  noiselevel?: number;
  status: string;
  items?: Array<{
    name: string;
    value: string | number;
    status?: string;
    remark?: string;
  }>;
  abnormalities?: string;
  remarks?: string;
}

export interface MaintenanceRecord {
  id: string;
  equipment_id: string;
  equipment_code: string;
  equipment_name: string;
  maintenance_type: string;
  description: string;
  maintainer: string;
  start_time: string;
  end_time?: string;
  cost?: number;
  parts_replaced?: Array<{
    part_id: string;
    part_name: string;
    quantity: number;
    unit_price?: number;
  }>;
  result?: string;
  status: string;
  remarks?: string;
  created_at: string;
}

export interface CreateMaintenanceRecord {
  equipment_id: string;
  maintenance_type: string;
  description: string;
  maintainer: string;
  start_time: string;
  end_time?: string;
  cost?: number;
  parts_replaced?: Array<{
    part_id: string;
    part_name: string;
    quantity: number;
    unit_price?: number;
  }>;
  result?: string;
  status?: string;
  remarks?: string;
}

export interface UpdateMaintenanceStatus {
  status: string;
  result?: string;
}

export interface EquipmentStatistics {
  total: number;
  in_use: number;
  idle: number;
  maintenance: number;
  scrapped: number;
  total_value: number;
  monthly_inspections: number;
  monthly_maintenances: number;
  pending_repairs: number;
}

export interface ProductionSchedule {
  id: string;
  order_id: string;
  order_number?: string;
  process_id?: string;
  process_name?: string;
  work_station_id?: string;
  work_station_name?: string;
  planned_start_time: string;
  planned_end_time: string;
  actual_start_time?: string;
  actual_end_time?: string;
  quantity: number;
  priority?: string;
  status: string;
  notes?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateProductionScheduleRequest {
  order_id: string;
  process_id?: string;
  work_station_id?: string;
  planned_start_time: string;
  planned_end_time: string;
  quantity: number;
  priority?: string;
  notes?: string;
}

export interface UpdateProductionScheduleRequest {
  process_id?: string;
  work_station_id?: string;
  planned_start_time?: string;
  planned_end_time?: string;
  actual_start_time?: string;
  actual_end_time?: string;
  quantity?: number;
  priority?: string;
  status?: string;
  notes?: string;
}

export interface AdjustScheduleRequest {
  planned_start_time?: string;
  planned_end_time?: string;
  work_station_id?: string;
  reason?: string;
}

interface GanttTask {
  id: string;
  name: string;
  order_id: string;
  order_number: string;
  work_station_id?: string;
  work_station_name?: string;
  start_time: string;
  end_time: string;
  progress?: number;
  status: string;
}

export interface GanttData {
  tasks: GanttTask[];
  work_stations: Array<{ id: string; name: string }>;
  date_range: { start: string; end: string };
}

export interface MaterialBom {
  id: string;
  product_code: string;
  product_name: string;
  version?: string;
  status: string;
  description?: string;
  items?: MaterialBomItem[];
  created_at: string;
  updated_at: string;
}

export interface MaterialBomItem {
  id: string;
  bom_id: string;
  material_code: string;
  material_name: string;
  quantity: number;
  unit?: string;
  sequence?: number;
  remark?: string;
}

export interface CreateMaterialBomRequest {
  product_code: string;
  product_name: string;
  version?: string;
  status?: string;
  description?: string;
  items?: Array<{
    material_code: string;
    material_name: string;
    quantity: number;
    unit?: string;
    sequence?: number;
    remark?: string;
  }>;
}

export interface UpdateMaterialBomRequest {
  product_name?: string;
  version?: string;
  status?: string;
  description?: string;
  items?: Array<{
    id?: string;
    material_code: string;
    material_name: string;
    quantity: number;
    unit?: string;
    sequence?: number;
    remark?: string;
  }>;
}

export interface MaterialIssue {
  id: string;
  issue_no: string;
  order_id: string;
  order_number?: string;
  work_station_id?: string;
  operator: string;
  issue_time: string;
  status: string;
  remark?: string;
  items?: MaterialIssueItem[];
  created_at: string;
}

export interface MaterialIssueItem {
  id: string;
  issue_id: string;
  material_code: string;
  material_name: string;
  quantity: number;
  unit?: string;
  batch_no?: string;
}

export interface CreateMaterialIssueRequest {
  order_id: string;
  work_station_id?: string;
  operator: string;
  items: Array<{
    material_code: string;
    material_name: string;
    quantity: number;
    unit?: string;
    batch_no?: string;
  }>;
  remark?: string;
}

export interface UpdateMaterialIssueRequest {
  status?: string;
  operator?: string;
  remark?: string;
  items?: Array<{
    material_code: string;
    material_name: string;
    quantity: number;
    unit?: string;
    batch_no?: string;
  }>;
}

export interface MaterialReturn {
  id: string;
  return_no: string;
  order_id: string;
  order_number?: string;
  work_station_id?: string;
  operator: string;
  return_time: string;
  status: string;
  reason?: string;
  items?: MaterialReturnItem[];
  created_at: string;
}

export interface MaterialReturnItem {
  id: string;
  return_id: string;
  material_code: string;
  material_name: string;
  quantity: number;
  unit?: string;
  batch_no?: string;
}

export interface CreateMaterialReturnRequest {
  order_id: string;
  work_station_id?: string;
  operator: string;
  reason?: string;
  items: Array<{
    material_code: string;
    material_name: string;
    quantity: number;
    unit?: string;
    batch_no?: string;
  }>;
}

export interface UpdateMaterialReturnRequest {
  status?: string;
  operator?: string;
  reason?: string;
  items?: Array<{
    material_code: string;
    material_name: string;
    quantity: number;
    unit?: string;
    batch_no?: string;
  }>;
}

interface TraceNode {
  id: string;
  type: string;
  name: string;
  code: string;
  batch_no?: string;
  quantity?: number;
  timestamp?: string;
}

interface TraceLink {
  from_id: string;
  to_id: string;
  relation_type: string;
}

export interface TraceChain {
  nodes: TraceNode[];
  links: TraceLink[];
  root_id: string;
  direction: 'forward' | 'backward';
}

export interface QualityRecord {
  id: string;
  batch_no: string;
  product_code: string;
  product_name: string;
  inspection_type: string;
  quantity: number;
  qualified_quantity: number;
  unqualified_quantity: number;
  qualification_rate: number;
  status: string;
  inspector?: string;
  inspection_time?: string;
  result?: string;
  memo?: string;
  created_at: string;
}

export interface OeeRecord {
  id: string;
  equipment_id: string;
  equipment_code: string;
  equipment_name: string;
  record_date: string;
  shift?: string;
  planned_production_time: number;
  run_time: number;
  downtime: number;
  ideal_cycle_time: number;
  total_count: number;
  good_count: number;
  reject_count: number;
  availability: number;
  performance: number;
  quality: number;
  oee: number;
  created_at: string;
  updated_at: string;
}

export interface CreateOeeRecordRequest {
  equipment_id: string;
  record_date: string;
  shift?: string;
  planned_production_time: number;
  run_time: number;
  downtime: number;
  ideal_cycle_time: number;
  total_count: number;
  good_count: number;
  reject_count: number;
}

export interface UpdateOeeRecordRequest {
  shift?: string;
  planned_production_time?: number;
  run_time?: number;
  downtime?: number;
  ideal_cycle_time?: number;
  total_count?: number;
  good_count?: number;
  reject_count?: number;
}

export interface OeeStatistics {
  total_records: number;
  avg_availability: number;
  avg_performance: number;
  avg_quality: number;
  avg_oee: number;
  trend: Array<{
    date: string;
    availability: number;
    performance: number;
    quality: number;
    oee: number;
  }>;
  by_equipment: Array<{
    equipment_id: string;
    equipment_code: string;
    equipment_name: string;
    availability: number;
    performance: number;
    quality: number;
    oee: number;
  }>;
}

export interface EquipmentEfficiencyAnalysis {
  equipment_id: string;
  equipment_code: string;
  equipment_name: string;
  period: string;
  total_run_time: number;
  total_downtime: number;
  total_output: number;
  avg_oee: number;
  availability: number;
  performance: number;
  quality: number;
  downtime_reasons: Array<{
    reason: string;
    duration: number;
    percentage: number;
  }>;
  production_trend: Array<{
    date: string;
    output: number;
    oee: number;
  }>;
}

/**
 * 在制品。字段与后端 `WipResponse` 逐项对齐：
 * 后端返回 `wip_no / order_no / current_process_* / current_work_station_* / start_time /
 * last_transfer_time / notes`，此前前端写的是 `order_number / process_name /
 * work_station_name / inbound_time / outbound_time / remarks`，列表里工序、工位、
 * 订单号三列一直是空，备注也读不到。
 */
export interface Wip {
  id: string;
  wip_no: string;
  order_id?: string;
  order_no?: string;
  product_id?: string;
  product_name?: string;
  product_code?: string;
  quantity: number;
  current_process_id?: string;
  current_process_name?: string;
  current_work_station_id?: string;
  current_work_station_name?: string;
  status: string;
  batch_no?: string;
  start_time?: string;
  last_transfer_time?: string;
  operator?: string;
  notes?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateWipRequest {
  order_id: string;
  process_id?: string;
  work_station_id?: string;
  quantity: number;
  unit?: string;
  batch_no?: string;
  operator?: string;
  notes?: string;
}

/** 后端 `UpdateWipRequest` 只接受这四个字段，其余列不可改 */
export interface UpdateWipRequest {
  quantity?: number;
  status?: string;
  batch_no?: string;
  notes?: string;
}

/** 与后端 `WipTransferResponse` 对齐（后端无 unit/status/created_at） */
export interface WipTransfer {
  id: string;
  transfer_no: string;
  wip_id: string;
  from_process_id?: string;
  from_process_name?: string;
  from_work_station_id?: string;
  from_work_station_name?: string;
  to_process_id?: string;
  to_process_name?: string;
  to_work_station_id?: string;
  to_work_station_name?: string;
  quantity: number;
  transfer_time: string;
  operator?: string;
  transfer_type: string;
  notes?: string;
}

/**
 * 与后端 `CreateWipTransferRequest` 对齐。
 * - 目标工序/工位至少填一个，且不能与当前位置完全相同；
 * - `quantity` 必须等于 WIP 当前数量（整批转移），拆批请先拆分 WIP；
 * - `from_*` 传入即做乐观并发校验（不一致返回 409）。
 */
export interface TransferWipRequest {
  wip_id: string;
  from_process_id?: string;
  from_work_station_id?: string;
  to_process_id?: string;
  to_work_station_id?: string;
  quantity: number;
  transfer_type?: string;
  operator?: string;
  notes?: string;
}

export interface WipStatistics {
  total_wip: number;
  total_quantity: number;
  by_process: Array<{
    process_id: string;
    process_name: string;
    wip_count: number;
    quantity: number;
  }>;
  by_work_station: Array<{
    work_station_id: string;
    work_station_name: string;
    wip_count: number;
    quantity: number;
  }>;
  by_status: Array<{
    status: string;
    wip_count: number;
    quantity: number;
  }>;
}

export interface WorkReport {
  id: string;
  report_no: string;
  order_id: string;
  order_number?: string;
  process_id?: string;
  process_name?: string;
  work_station_id?: string;
  work_station_name?: string;
  team_id?: string;
  team_name?: string;
  worker_id?: string;
  worker_name: string;
  quantity_good: number;
  quantity_bad: number;
  quantity_total: number;
  start_time: string;
  end_time: string;
  actual_duration?: number;
  standard_duration?: number;
  status: string;
  report_type?: string;
  remark?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateWorkReportRequest {
  order_id: string;
  process_id?: string;
  work_station_id?: string;
  team_id?: string;
  worker_id?: string;
  worker_name: string;
  quantity_good: number;
  quantity_bad?: number;
  start_time: string;
  end_time: string;
  report_type?: string;
  remark?: string;
}

export interface UpdateWorkReportRequest {
  quantity_good?: number;
  quantity_bad?: number;
  start_time?: string;
  end_time?: string;
  status?: string;
  remark?: string;
}

export interface WorkOrder {
  id: string;
  work_order_no: string;
  order_id: string;
  order_number?: string;
  process_id?: string;
  process_name?: string;
  work_station_id?: string;
  work_station_name?: string;
  team_id?: string;
  team_name?: string;
  operator?: string;
  product_code?: string;
  product_name?: string;
  quantity: number;
  completed_quantity?: number;
  good_quantity?: number;
  bad_quantity?: number;
  planned_start_time?: string;
  planned_end_time?: string;
  actual_start_time?: string;
  actual_end_time?: string;
  priority?: string;
  status: string;
  remark?: string;
  created_at: string;
  updated_at: string;
}

/**
 * 创建工单入参：与 `svc/mes/src/modules/work_order.rs::CreateWorkOrderRequest`
 * 逐字段一致（2026-12-18 对齐；此前这里按已废弃的 models 副本写成
 * `order_id + quantity`，真实 handler 要 `work_order_no + planned_quantity`，
 * 按旧类型提交必 400）。
 */
export interface CreateWorkOrderRequest {
  /** 工单号，租户内唯一 */
  work_order_no: string;
  /** 上游生产订单 id（可空，不是必填外键） */
  order_id?: string;
  order_no?: string;
  product_code: string;
  product_name: string;
  work_station_id?: string;
  process_id?: string;
  planned_quantity: number;
  plan_start_date?: string;
  plan_end_date?: string;
  team_id?: string;
  operator?: string;
  /** 整数字符串：0=常规 1=高 2=低 */
  priority?: string;
  remark?: string;
}

export interface UpdateWorkOrderRequest {
  work_order_no?: string;
  order_id?: string;
  order_no?: string;
  product_code?: string;
  product_name?: string;
  work_station_id?: string;
  process_id?: string;
  planned_quantity?: number;
  completed_quantity?: number;
  plan_start_date?: string;
  plan_end_date?: string;
  team_id?: string;
  operator?: string;
  priority?: string;
  remark?: string;
}

export interface Team {
  id: string;
  team_code: string;
  team_name: string;
  team_type?: string;
  work_station_id?: string;
  work_station_name?: string;
  leader_id?: string;
  leader_name?: string;
  member_count?: number;
  status: string;
  description?: string;
  created_at: string;
  updated_at: string;
}

export interface TeamMember {
  id: string;
  team_id: string;
  employee_id: string;
  employee_name: string;
  employee_code?: string;
  position?: string;
  join_date?: string;
  status: string;
}

export interface CreateTeamRequest {
  team_code: string;
  team_name: string;
  team_type?: string;
  work_station_id?: string;
  leader_id?: string;
  description?: string;
  members?: Array<{
    employee_id: string;
    employee_name: string;
    position?: string;
  }>;
}

export interface UpdateTeamRequest {
  team_name?: string;
  team_type?: string;
  work_station_id?: string;
  leader_id?: string;
  status?: string;
  description?: string;
}

export interface MaterialRequirement {
  id: string;
  mrp_no: string;
  order_id?: string;
  order_number?: string;
  product_code: string;
  product_name: string;
  material_code: string;
  material_name: string;
  specification?: string;
  unit?: string;
  required_quantity: number;
  available_quantity?: number;
  shortfall_quantity?: number;
  required_date: string;
  priority?: string;
  status: string;
  source_type?: string;
  remark?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateMaterialRequirementRequest {
  order_id?: string;
  product_code: string;
  product_name: string;
  material_code: string;
  material_name: string;
  specification?: string;
  unit?: string;
  required_quantity: number;
  required_date: string;
  priority?: string;
  source_type?: string;
  remark?: string;
}

export interface UpdateMaterialRequirementRequest {
  required_quantity?: number;
  available_quantity?: number;
  required_date?: string;
  priority?: string;
  status?: string;
  remark?: string;
}

export interface ProductionKanbanData {
  summary: {
    total_orders: number;
    in_progress_orders: number;
    completed_orders: number;
    today_output: number;
    pass_rate: number;
    oee: number;
  };
  order_progress: Array<{
    order_id: string;
    order_number: string;
    product_name: string;
    plannedQuantity: number;
    completed_quantity: number;
    progress: number;
    status: string;
  }>;
  workstation_status: Array<{
    work_station_id: string;
    work_station_name: string;
    status: string;
    current_order?: string;
    current_product?: string;
    output_today?: number;
    operator?: string;
  }>;
  quality_trend: Array<{
    date: string;
    pass_rate: number;
    total_quantity: number;
    good_quantity: number;
  }>;
  equipment_status: Array<{
    equipment_id: string;
    equipment_name: string;
    equipment_code: string;
    status: string;
    oee?: number;
  }>;
}

// ==================== FSM 状态枚举（与 svc/mes/src/shared/fsm.rs 1:1） ====================
export type { ProductionOrderStatus, WorkOrderStatus, WorkReportStatus } from '@/types/mes';
export type { QualityInspectionResult, TraceabilityStatus, EquipmentStatus } from '@/types/mes';
export type { AnomalyStatus, AnomalySeverity } from '@/types/mes';

// ==================== 审批 DTO ====================

export interface ApprovalResponse {
  approval_id: string;
  entity_id: string;
  entity_type: string;
  status: 'pending' | 'approved' | 'rejected';
  current_level: number;
  max_level: number;
  approver_chain: string[];
  created_at: string;
  decided_at: string | null;
}

// ==================== BI 聚合类型 ====================
