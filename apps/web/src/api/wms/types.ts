import type { PaginationParams as BasePaginationParams } from '../client';

export interface InventoryItem {
  id: string;
  sku: string;
  name: string;
  specification: string;
  unit: string;
  quantity: number;
  available_quantity: number;
  reserved_quantity?: number;
  location_id: string;
  warehouse_id: string;
  min_quantity?: number;
  max_quantity?: number;
  reorder_point?: number;
  status: string;
  batch_number?: string;
  lot_number?: string;
  expiry_date?: string;
  supplier_name?: string;
  supplier_code?: string;
  purchase_price?: number;
  total_value?: number;
  last_movement_date?: string;
  last_movement_type?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateInventoryItemRequest {
  warehouse_id: string;
  location_id: string;
  sku: string;
  name: string;
  specification: string;
  quantity: number;
  unit: string;
  min_quantity: number;
  max_quantity: number;
}

export interface UpdateInventoryItemRequest {
  warehouse_id?: string;
  location_id?: string;
  sku?: string;
  name?: string;
  specification?: string;
  quantity?: number;
  unit?: string;
  min_quantity?: number;
  max_quantity?: number;
  status?: string;
}

export interface InboundOrder {
  id: string;
  tenant_id?: string;
  order_number: string;
  order_type?: string;
  reference_number?: string;
  reference_type?: string;
  warehouse_id: string;
  warehouse_name?: string;
  supplier_id?: string;
  supplier_name?: string;
  supplier_code?: string;
  purchase_order_id?: string;
  purchase_order_number?: string;
  production_order_id?: string;
  production_order_number?: string;
  customer_id?: string;
  customer_name?: string;
  customer_order_number?: string;
  order_date?: string;
  expected_arrival_date?: string;
  actual_arrival_date?: string;
  received_date?: string;
  expected_date?: string;
  expected_arrival?: string;
  actual_arrival?: string;
  carrier?: string;
  carrier_code?: string;
  vehicle_number?: string;
  driver_name?: string;
  driver_phone?: string;
  total_items?: number;
  total_quantity?: number;
  received_quantity?: number;
  rejected_quantity?: number;
  total_weight?: number;
  total_volume?: number;
  total_value?: number;
  total_amount?: number;
  priority?: string;
  status: string;
  receiver?: string;
  receiver_id?: string;
  receiving_team?: string;
  inspection_required?: boolean;
  inspection_status?: string;
  inspection_result?: string;
  inspector?: string;
  inspection_date?: string;
  remarks?: string;
  notes?: string;
  quality_check_notes?: string;
  receiving_notes?: string;
  special_instructions?: string;
  created_by?: string;
  updated_by?: string;
  approved_by?: string;
  /** 审批人显示名（后端按 IAM 用户目录解析；缺失时前端回退 approved_by） */
  approved_by_name?: string;
  approved_at?: string;
  organization_id?: string;
  created_at: string;
  updated_at: string;
}

export type InboundItemQualityStatus = 'pending' | 'qualified' | 'rejected';

export type StockTakeApprovalStatus = 'pending' | 'approved' | 'rejected';

export type StockTakeItemQualityStatus = 'qualified' | 'unqualified' | 'pending';

export interface InboundOrderItem {
  id: string;
  order_id: string;
  line_number: number;
  material_code: string;
  material_name: string;
  specification?: string;
  batch_number?: string;
  location_id?: string;
  unit: string;
  expected_quantity: number;
  received_quantity: number;
  quality_status?: InboundItemQualityStatus;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateInboundOrderRequest {
  order_number: string;
  order_type: string;
  warehouse_id: string;
  supplier_id?: string;
  supplier_name?: string;
  expected_date?: string;
  items: CreateInboundOrderItemRequest[];
}

export interface CreateInboundOrderItemRequest {
  material_code: string;
  material_name: string;
  specification?: string;
  batch_number?: string;
  location_id?: string;
  unit: string;
  expected_quantity: number;
}

export interface ReceiveItemRequest {
  item_id: string;
  received_quantity: number;
  quality_status: InboundItemQualityStatus;
  remarks?: string;
}

export interface UpdateInboundOrderRequest {
  order_number?: string;
  order_type?: string;
  warehouse_id?: string;
  supplier_id?: string;
  supplier_name?: string;
  expected_date?: string;
  items?: CreateInboundOrderItemRequest[];
}

export interface OutboundOrder {
  id: string;
  tenant_id?: string;
  order_number: string;
  order_type?: string;
  reference_number?: string;
  reference_type?: string;
  warehouse_id: string;
  warehouse_name?: string;
  customer_id?: string;
  customer_name?: string;
  customer_code?: string;
  sales_order_id?: string;
  sales_order_number?: string;
  production_order_id?: string;
  production_order_number?: string;
  transfer_order_id?: string;
  transfer_order_number?: string;
  destination_warehouse_id?: string;
  destination_warehouse_name?: string;
  destination_address?: string;
  shipping_address?: string;
  order_date?: string;
  expected_ship_date?: string;
  actual_ship_date?: string;
  delivery_date?: string;
  expected_date?: string;
  expected_delivery?: string;
  actual_delivery?: string;
  carrier?: string;
  carrier_code?: string;
  vehicle_number?: string;
  driver_name?: string;
  driver_phone?: string;
  tracking_number?: string;
  total_items?: number;
  total_quantity?: number;
  total_weight?: number;
  total_volume?: number;
  total_value?: number;
  total_amount?: number;
  shipping_cost?: number;
  priority?: string;
  status: string;
  picking_status: 'pending' | 'in_progress' | 'completed';
  packing_status: 'pending' | 'in_progress' | 'completed';
  shipping_status: 'pending' | 'in_progress' | 'completed';
  picked_quantity?: number;
  packed_quantity?: number;
  shipped_quantity?: number;
  picker?: string;
  picker_id?: string;
  packer?: string;
  packer_id?: string;
  shipper?: string;
  shipper_id?: string;
  remarks?: string;
  notes?: string;
  special_instructions?: string;
  shipping_notes?: string;
  delivery_notes?: string;
  created_by?: string;
  updated_by?: string;
  approved_by?: string;
  approved_at?: string;
  organization_id?: string;
  is_synced_to_crm?: boolean;
  created_at: string;
  updated_at: string;
}

export interface OutboundOrderItem {
  id: string;
  order_id: string;
  line_number: number;
  material_code: string;
  material_name: string;
  specification?: string;
  batch_number?: string;
  location_id?: string;
  unit: string;
  requested_quantity: number;
  picked_quantity: number;
  shipped_quantity: number;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateOutboundOrderRequest {
  order_number: string;
  order_type: string;
  warehouse_id: string;
  customer_id?: string;
  customer_name?: string;
  shipping_address?: string;
  expected_date?: string;
  order_date?: string;
  expected_delivery?: string;
  total_amount?: number;
  remarks?: string;
  items: CreateOutboundOrderItemRequest[];
}

export interface UpdateOutboundOrderRequest {
  order_number?: string;
  order_type?: string;
  warehouse_id?: string;
  customer_id?: string;
  customer_name?: string;
  shipping_address?: string;
  expected_date?: string;
  order_date?: string;
  expected_delivery?: string;
  total_amount?: number;
  remarks?: string;
  items?: CreateOutboundOrderItemRequest[];
}

export interface CreateOutboundOrderItemRequest {
  material_code: string;
  material_name: string;
  specification?: string;
  batch_number?: string;
  location_id?: string;
  unit: string;
  requested_quantity: number;
}

export interface ShipItemRequest {
  item_id: string;
  shipped_quantity: number;
}

export interface StockTake {
  id: string;
  warehouse_id?: string;
  warehouse_name?: string;
  location_id?: string;
  location_code?: string;
  location_name?: string;
  stock_take_number: string;
  stock_take_type?: string;
  status: string;
  planned_date?: string;
  actual_date?: string;
  total_items?: number;
  counted_items?: number;
  discrepancy_items?: number;
  total_quantity?: number;
  counted_quantity?: number;
  discrepancy_quantity?: number;
  discrepancy_value?: number;
  accuracy_rate?: number;
  approval_status?: StockTakeApprovalStatus;
  adjustment_status?: 'pending' | 'completed';
  remarks?: string;
  created_at: string;
  updated_at: string;
  stock_adjusted?: boolean;
}

export interface StockTakeItem {
  id: string;
  stock_take_id: string;
  line_number: number;
  material_code: string;
  material_name: string;
  specification?: string;
  batch_number?: string;
  location_id?: string;
  location_code?: string;
  location_name?: string;
  system_quantity: number;
  counted_quantity?: number;
  discrepancy_quantity?: number;
  discrepancy_type?: string;
  unit: string;
  unit_price?: number;
  discrepancy_value?: number;
  quality_status?: StockTakeItemQualityStatus;
  status: 'pending' | 'completed';
  counter?: string;
  counting_time?: string;
  recount_required?: boolean;
  recount_quantity?: number;
  discrepancy_reason?: string;
  discrepancy_notes?: string;
  adjustment_required?: boolean;
  adjustment_quantity?: number;
  adjustment_status?: 'pending' | 'completed';
  remarks?: string;
  created_at?: string;
  updated_at?: string;
}

export interface CreateStockTakeRequest {
  stock_take_number: string;
  warehouse_id: string;
  location_id?: string;
  remarks?: string;
}

export interface CreateStockTakeItemRequest {
  inventory_item_id: string;
  expected_quantity: number;
  actual_quantity?: number;
  quality_status?: StockTakeItemQualityStatus;
  remarks?: string;
}

export interface CountItemRequest {
  item_id: string;
  counted_quantity: number;
  discrepancy_reason?: string;
  remarks?: string;
}

export interface PaginationParams extends BasePaginationParams {
  status?: string;
  warehouse_id?: string;
}

export interface Warehouse {
  id: string;
  name: string;
  code: string;
  address?: string;
  contact?: string;
  phone?: string;
  manager?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateWarehouseRequest {
  name: string;
  code: string;
  address?: string;
  contact?: string;
  phone?: string;
  manager?: string;
  status?: string;
}

export interface UpdateWarehouseRequest {
  name?: string;
  code?: string;
  address?: string;
  contact?: string;
  phone?: string;
  status?: string;
}

export interface InventoryAlertRule {
  id: string;
  rule_name: string;
  rule_type: string;
  warehouse_id?: string;
  warehouse_name?: string;
  sku?: string;
  material_name?: string;
  category_id?: string;
  category_name?: string;
  min_quantity?: number;
  max_quantity?: number;
  reorder_point?: number;
  expiry_days?: number;
  alertlevel: string;
  notification_channels?: string[];
  recipients?: string[];
  isactive: boolean;
  description?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateInventoryAlertRuleRequest {
  rule_name: string;
  rule_type: string;
  warehouse_id?: string;
  sku?: string;
  category_id?: string;
  min_quantity?: number;
  max_quantity?: number;
  reorder_point?: number;
  expiry_days?: number;
  alertlevel: string;
  notification_channels?: string[];
  recipients?: string[];
  isactive?: boolean;
  description?: string;
}

export interface UpdateInventoryAlertRuleRequest {
  rule_name?: string;
  rule_type?: string;
  warehouse_id?: string;
  sku?: string;
  category_id?: string;
  min_quantity?: number;
  max_quantity?: number;
  reorder_point?: number;
  expiry_days?: number;
  alertlevel?: string;
  notification_channels?: string[];
  recipients?: string[];
  isactive?: boolean;
  description?: string;
}

/** GET /wms/inventory-alerts/records 行结构（键名与后端 inventory_alert.rs 映射一致） */
export interface InventoryAlertRecord {
  id: string;
  inventory_id?: string | null;
  /** 物料编码（后端字段名 material_code，不是 sku） */
  material_code: string;
  material_name: string;
  warehouse_id?: string | null;
  warehouse_name?: string | null;
  location_id?: string | null;
  location_code?: string | null;
  alert_type: string;
  current_quantity?: number | null;
  /** 阈值（后端字段名 threshold_value，不是 threshold_quantity） */
  threshold_value?: number | null;
  deviation_quantity?: number | null;
  /** 严重级别（后端字段名 severity，不是 alertlevel） */
  severity: string;
  status: string;
  remarks?: string | null;
  created_at: string;
  updated_at: string;
}

/** 预警汇总字段（与后端 wms.inventory_alert AlertSummary 对齐） */
export interface InventoryAlertStatisticsSummary {
  total_alerts: number;
  critical_count: number;
  warning_count: number;
  info_count: number;
  below_min_count: number;
  above_max_count: number;
  reorder_count: number;
  expiry_count: number;
  out_of_stock_count: number;
}

/**
 * 预警统计：后端 GET /api/wms/inventory-alerts/statistics 返回嵌套结构
 * `{ summary, alerts_by_warehouse, alerts_by_material }`，不是扁平字段。
 */
export interface InventoryAlertStatistics {
  summary: InventoryAlertStatisticsSummary;
  alerts_by_warehouse: Array<{
    warehouse_id?: string;
    warehouse_name?: string;
    alert_count: number;
  }>;
  alerts_by_material: Array<{
    material_code: string;
    material_name: string;
    alert_count: number;
  }>;
}

export interface AlertPaginationParams extends PaginationParams {
  alert_type?: string;
  alertlevel?: string;
  status?: string;
  warehouse_id?: string;
}

export interface ReplenishmentSuggestion {
  id: string;
  suggestion_number: string;
  warehouse_id: string;
  warehouse_name?: string;
  sku: string;
  material_name: string;
  specification?: string;
  unit: string;
  current_quantity: number;
  available_quantity: number;
  reorder_point: number;
  safety_stock: number;
  max_stock: number;
  suggested_quantity: number;
  supplier_id?: string;
  supplier_name?: string;
  unit_price?: number;
  total_cost?: number;
  lead_time_days?: number;
  priority: string;
  status: string;
  source: string;
  generated_at: string;
  created_at: string;
  updated_at: string;
}

/**
 * 与后端 `/api/wms/smart-replenishment/orders` 的返回体逐字段对齐
 * （见 `svc/wms/src/modules/smart_replenishment/orders.rs::order_row_to_json`）。
 *
 * `wms.replenishment_orders` 只有 warehouse_id / warehouse_name / status /
 * total_quantity / total_amount 这几列；supplier_* / order_type / expected_date /
 * priority / remarks / created_by / approved_* 后端都不返回，声明出来只会让页面
 * 渲染出永远为空的列（#2460 已按此收敛，勿再加回）。
 */
export interface ReplenishmentOrder {
  id: string;
  order_number?: string;
  warehouse_id?: string;
  warehouse_name?: string;
  status: string;
  total_quantity?: number;
  total_amount?: number;
  created_at?: string;
  updated_at?: string;
}

export interface ReplenishmentOrderItem {
  id: string;
  order_id: string;
  line_number: number;
  sku: string;
  material_name: string;
  specification?: string;
  unit: string;
  quantity: number;
  unit_price?: number;
  total_amount?: number;
  received_quantity?: number;
  status: 'pending' | 'confirmed' | 'completed';
  created_at: string;
  updated_at: string;
}

export interface SafetyStockSetting {
  id: string;
  warehouse_id: string;
  warehouse_name?: string;
  sku: string;
  material_name: string;
  specification?: string;
  unit: string;
  safety_stock: number;
  reorder_point: number;
  max_stock?: number;
  min_order_quantity?: number;
  lead_time_days?: number;
  calculation_method?: string;
  last_calculated_at?: string;
  created_at: string;
  updated_at: string;
}

/** 服务水平可选项：与后端 SERVICE_LEVEL_Z 固定档位一一对应 */
export type ServiceLevel = 0.9 | 0.95 | 0.975 | 0.99 | 0.995;

/**
 * 安全库存试算入参：与后端 POST /smart-replenishment/safety-stock/calculate 对齐。
 * `avg_demand`、`lead_time_days` 必填，`safety_factor` 与 `service_level` 二选一
 * （同时给出时后端以 safety_factor 为准）；缺关键项后端返回 400 并列出缺哪几项。
 */
export interface CalculateSafetyStockRequest {
  material_id?: string;
  warehouse_id?: string;
  /** 日均消耗量（后端别名 avg_daily_consumption） */
  avg_demand: number;
  /** 提前期天数 */
  lead_time_days: number;
  /** 安全系数 z；与 service_level 二选一 */
  safety_factor?: number;
  /** 服务水平，仅支持 0.9 / 0.95 / 0.975 / 0.99 / 0.995 */
  service_level?: ServiceLevel;
  /** 当前可用库存（后端别名 current_stock），缺省按 0 计 */
  current_stock?: number;
  /** 覆盖天数，缺省时 max_stock 取请求里的 max_stock */
  days_of_stock?: number;
  max_stock?: number;
}

/** 安全库存试算结果：接口只试算不落库，persisted 恒为 false、updated_count 恒为 0 */
export interface SafetyStockCalculationResult {
  updated_count: number;
  persisted: false;
  computed: {
    available_stock: number;
    avg_daily_consumption: number;
    lead_time_days: number;
    safety_factor: number;
    days_of_stock: number;
    safety_stock: number;
    reorder_point: number;
    min_stock: number;
    max_stock: number;
    suggested_quantity: number;
    priority: 'urgent' | 'high' | 'medium';
    replenishment_needed: boolean;
  };
}

/**
 * 补货建议统计：后端 GET /api/wms/smart-replenishment/statistics 仅聚合建议维度，
 * 不含补货订单数量；订单总数/完成数由订单列表接口单独统计。
 */
export interface ReplenishmentStatistics {
  total_suggestions: number;
  draft_count: number;
  active_count: number;
  confirmed_count: number;
  urgent_count: number;
  high_count: number;
  total_suggested_quantity: number;
}

export interface CreateReplenishmentOrderRequest {
  warehouse_id: string;
  supplier_id?: string;
  supplier_name?: string;
  order_type?: string;
  expected_date?: string;
  priority?: string;
  remarks?: string;
  items: CreateReplenishmentOrderItemRequest[];
}

interface CreateReplenishmentOrderItemRequest {
  sku: string;
  material_name: string;
  specification?: string;
  unit: string;
  quantity: number;
  unit_price?: number;
}

// PUT /smart-replenishment/safety-stock/{id}：字段全部可选；显式传 null 表示清空该列，
// 不传表示保持不变（`min_order_quantity` 后端表里没有这一列，之前传了被静默丢弃）。
export interface UpdateSafetyStockRequest {
  safety_stock?: number | null;
  reorder_point?: number | null;
  max_stock?: number | null;
  safety_factor?: number | null;
  lead_time_days?: number | null;
  consumption_days?: number | null;
}

export interface Location {
  id: string;
  code: string;
  name: string;
  warehouse_id: string;
  warehouse_name?: string;
  zone_id?: string;
  zone_name?: string;
  aisle?: string;
  row?: string;
  column?: string;
  layer?: string;
  location_type: string;
  storage_type?: string;
  capacity?: number;
  occupied_quantity?: number;
  available_capacity?: number;
  volume?: number;
  occupied_volume?: number;
  weight_limit?: number;
  current_weight?: number;
  status: string;
  temperature_zone?: string;
  isactive: boolean;
  barcode?: string;
  rfid?: string;
  sort_order?: number;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateLocationRequest {
  code: string;
  name: string;
  warehouse_id: string;
  zone_id?: string;
  aisle?: string;
  row?: string;
  column?: string;
  layer?: string;
  location_type: string;
  storage_type?: string;
  capacity?: number;
  volume?: number;
  weight_limit?: number;
  temperature_zone?: string;
  isactive?: boolean;
  barcode?: string;
  rfid?: string;
  sort_order?: number;
  remarks?: string;
}

export interface UpdateLocationRequest {
  name?: string;
  zone_id?: string;
  aisle?: string;
  row?: string;
  column?: string;
  layer?: string;
  location_type?: string;
  storage_type?: string;
  capacity?: number;
  volume?: number;
  weight_limit?: number;
  status?: string;
  temperature_zone?: string;
  isactive?: boolean;
  barcode?: string;
  rfid?: string;
  sort_order?: number;
  remarks?: string;
}

export interface LocationStatusSummary {
  warehouse_id: string;
  total_locations: number;
  empty_locations: number;
  partially_filled: number;
  full_locations: number;
  inactive_locations: number;
}

export interface LocationPaginationParams extends PaginationParams {
  warehouse_id?: string;
  zone_id?: string;
  location_type?: string;
  storage_type?: string;
  status?: string;
  isactive?: boolean;
}

export interface TransferOrder {
  id: string;
  order_number: string;
  transfer_type: string;
  from_warehouse_id: string;
  from_warehouse_name?: string;
  from_location_id?: string;
  from_location_code?: string;
  to_warehouse_id: string;
  to_warehouse_name?: string;
  to_location_id?: string;
  to_location_code?: string;
  status: string;
  total_quantity?: number;
  total_amount?: number;
  planned_date?: string;
  actual_date?: string;
  transporter?: string;
  tracking_number?: string;
  priority?: string;
  remarks?: string;
  created_by?: string;
  approved_by?: string;
  /** 审批人显示名（后端按 IAM 用户目录解析；缺失时前端回退 approved_by） */
  approved_by_name?: string;
  approved_at?: string;
  shipped_by?: string;
  shipped_at?: string;
  received_by?: string;
  received_at?: string;
  created_at: string;
  updated_at: string;
}

export interface TransferOrderItem {
  id: string;
  transfer_id: string;
  line_number: number;
  sku: string;
  material_name: string;
  specification?: string;
  batch_number?: string;
  unit: string;
  plannedQuantity: number;
  shipped_quantity: number;
  received_quantity: number;
  unit_price?: number;
  total_amount?: number;
  from_location_id?: string;
  to_location_id?: string;
  status: string;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateTransferOrderRequest {
  transfer_type?: string;
  from_warehouse_id: string;
  from_location_id?: string;
  to_warehouse_id: string;
  to_location_id?: string;
  planned_date?: string;
  transporter?: string;
  priority?: string;
  remarks?: string;
  items: CreateTransferOrderItemRequest[];
}

interface CreateTransferOrderItemRequest {
  sku: string;
  material_name: string;
  specification?: string;
  batch_number?: string;
  unit: string;
  plannedQuantity: number;
  unit_price?: number;
  from_location_id?: string;
  to_location_id?: string;
}

/** 与后端 `svc/wms/src/modules/sync_status.rs` 的 SyncRecordStatus 对齐；completed 仅历史数据 */
export type SyncRecordStatus = 'pending' | 'running' | 'success' | 'failed' | 'completed';

export interface SyncRecord {
  id: string;
  sync_type: string;
  sync_direction: string;
  source_system: string;
  target_system: string;
  status: SyncRecordStatus;
  total_count: number;
  success_count: number;
  failed_count: number;
  skipped_count?: number;
  start_time?: string;
  end_time?: string;
  duration_seconds?: number;
  error_message?: string;
  datasize?: number;
  created_by?: string;
  created_at: string;
  updated_at: string;
}

export interface SyncRecordItem {
  id: string;
  sync_record_id: string;
  record_id: string;
  record_type: string;
  record_name?: string;
  status: string;
  error_message?: string;
  source_data?: Record<string, unknown>;
  target_data?: Record<string, unknown>;
  created_at: string;
}

export interface SyncStatistics {
  total_syncs: number;
  successful_syncs: number;
  failed_syncs: number;
  in_progress_syncs: number;
  total_records_synced: number;
  total_records_failed: number;
  last_sync_time?: string;
}

export interface SyncPaginationParams extends PaginationParams {
  sync_type?: string;
  sync_direction?: string;
  status?: SyncRecordStatus;
  source_system?: string;
  target_system?: string;
}

/** GET /wms/audit-logs 行（与后端 shared-db `AuditLog` 一一对应，原类型混入了 admin 模块字段） */
export interface AuditLog {
  id: string;
  tenant_id?: string | null;
  action: string;
  entity_type: string;
  entity_id?: string | null;
  entity_ids?: unknown;
  user_id?: string | null;
  user_name?: string | null;
  request_details?: Record<string, unknown> | null;
  response_details?: Record<string, unknown> | null;
  status: string;
  error_message?: string | null;
  ip_address?: string | null;
  user_agent?: string | null;
  created_at: string;
}

export interface AuditLogPaginationParams extends PaginationParams {
  /** 等价于 `entity_type`，两者同时传时以 `entity_type` 为准 */
  module?: string;
  entity_type?: string;
  entity_id?: string;
  /** 等价于 `action`，两者同时传时以 `action` 为准 */
  operation_type?: string;
  action?: string;
  status?: string;
  user_id?: string;
  start_date?: string;
  end_date?: string;
}

/** GET /wms/inventory/statistics 响应（键名与后端 `get_inventory_statistics` 一一对应） */
export interface InventoryStatistics {
  /** 库存行数 */
  total_items: number;
  /** 物料去重数量 */
  total_sku_count: number;
  warehouse_count: number;
  location_count: number;
  total_quantity: number;
  total_available: number;
  total_reserved: number;
  total_value: number;
  /** 0 < quantity <= min_quantity，不含缺货 */
  low_stock_count: number;
  /** quantity <= 0 */
  out_of_stock_count: number;
  /** quantity > max_quantity */
  over_stock_count: number;
  /** 近 12 个月出库量 / 期间平均库存量，年化次数 */
  turnover_rate: number;
  /** 365 / turnover_rate，无可算数据时为 0 */
  average_turnover_days: number;
  warehouse_id?: string | null;
}

export interface ABCAnalysisItem {
  category: string;
  sku_count: number;
  sku_percentage: number;
  total_value: number;
  value_percentage: number;
  cumulative_value_percentage: number;
}

export interface InventoryTurnoverData {
  period: string;
  turnover_rate: number;
  turnover_days: number;
  cost_of_goods_sold: number;
  average_inventory_value: number;
  outbound_count?: number;
}

export interface InventoryValueByWarehouse {
  warehouse_id: string;
  warehouse_name: string;
  total_quantity: number;
  total_value: number;
  sku_count: number;
}

export interface InventoryStatisticsParams {
  warehouse_id?: string;
  category_id?: string;
  start_date?: string;
  end_date?: string;
}

export interface WavePick {
  id: string;
  wave_pick_number: string;
  wave_pick_type: string;
  warehouse_id: string;
  warehouse_name?: string;
  status: string;
  priority?: string;
  assigned_to?: string;
  assigned_user_name?: string;
  batch_id?: string;
  start_time?: string;
  end_time?: string;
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
  status: string;
  remarks?: string;
  created_at: string;
  updated_at: string;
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

export interface Batch {
  id: string;
  batch_no: string;
  sku: string;
  material_name: string;
  specification?: string;
  unit?: string;
  quantity: number;
  available_quantity: number;
  warehouse_id: string;
  warehouse_name?: string;
  location_id?: string;
  location_code?: string;
  supplier_id?: string;
  supplier_name?: string;
  production_date?: string;
  expiry_date?: string;
  receipt_date?: string;
  quality_status: string;
  status: string;
  manufacture_date?: string;
  shelf_life_days?: number;
  remaining_days?: number;
  unit_price?: number;
  total_value?: number;
  remark?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateBatchRequest {
  batch_no: string;
  sku: string;
  material_name: string;
  specification?: string;
  unit?: string;
  quantity: number;
  warehouse_id: string;
  location_id?: string;
  supplier_id?: string;
  production_date?: string;
  expiry_date?: string;
  receipt_date?: string;
  quality_status?: string;
  manufacture_date?: string;
  shelf_life_days?: number;
  unit_price?: number;
  remark?: string;
}

export interface UpdateBatchRequest {
  quantity?: number;
  location_id?: string;
  quality_status?: string;
  status?: string;
  expiry_date?: string;
  remark?: string;
}

export interface BatchQueryParams extends PaginationParams {
  warehouse_id?: string;
  sku?: string;
  batch_no?: string;
  supplier_id?: string;
  quality_status?: string;
  status?: string;
  expiry_warning?: boolean;
  expired?: boolean;
}

export interface BatchStatistics {
  total_batches: number;
  total_quantity: number;
  total_value: number;
  expiring_soon_count: number;
  expired_count: number;
  quality_pending_count: number;
}

export interface SerialNumber {
  id: string;
  serial_no: string;
  sku: string;
  material_name: string;
  specification?: string;
  unit?: string;
  warehouse_id: string;
  warehouse_name?: string;
  location_id?: string;
  location_code?: string;
  supplier_id?: string;
  supplier_name?: string;
  batch_no?: string;
  production_date?: string;
  expiry_date?: string;
  quality_status: string;
  status: string;
  warranty_start_date?: string;
  warranty_end_date?: string;
  inbound_order_no?: string;
  outbound_order_no?: string;
  current_owner?: string;
  unit_price?: number;
  remark?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateSerialNumberRequest {
  serial_no: string;
  sku: string;
  material_name: string;
  specification?: string;
  unit?: string;
  warehouse_id: string;
  location_id?: string;
  supplier_id?: string;
  batch_no?: string;
  production_date?: string;
  expiry_date?: string;
  quality_status?: string;
  warranty_start_date?: string;
  warranty_end_date?: string;
  unit_price?: number;
  remark?: string;
}

export interface UpdateSerialNumberRequest {
  location_id?: string;
  quality_status?: string;
  status?: string;
  warranty_start_date?: string;
  warranty_end_date?: string;
  current_owner?: string;
  remark?: string;
}

export interface SerialNumberQueryParams extends PaginationParams {
  warehouse_id?: string;
  sku?: string;
  serial_no?: string;
  supplier_id?: string;
  batch_no?: string;
  quality_status?: string;
  status?: string;
  expiry_warning?: boolean;
  warranty_warning?: boolean;
}

export interface SerialNumberStatistics {
  total_serials: number;
  in_stock_count: number;
  out_stock_count: number;
  quality_pending_count: number;
  warranty_expiring_soon_count: number;
}

// ============================================================================
// FSM 状态枚举常量导出（从 types/wms.ts 重导出）
// ============================================================================

export type {
  InboundOrderState,
  OutboundOrderState,
  StockTakeState,
  TransferOrderState,
  WavePickState,
  InventoryMovementState,
  SerialNumberState,
} from '@/types/wms';

// ============================================================================
// 审批 DTO（与 7 FSM 的 requires_approval gate 对应）
// ============================================================================
// 对齐 svc/wms ApprovalRequest：{ operator, comment? }（操作人 + 审批备注/驳回原因）
export interface ApprovalActionRequest {
  operator: string;
  comment?: string;
}

// ============================================================================
// 6 BI 聚合数据类型
