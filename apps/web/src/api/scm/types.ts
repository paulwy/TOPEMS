import type { PaginationParams } from '../client';

/**
 * 供应商
 */
export interface Supplier {
  id: string;
  name: string;
  short_name?: string;
  contact_name?: string;
  contact_phone?: string;
  email?: string;
  address?: string;
  bank_account?: string;
  tax_number?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface CreateSupplierRequest {
  name: string;
  short_name?: string;
  contact_name?: string;
  contact_phone?: string;
  email?: string;
  address?: string;
  bank_account?: string;
  tax_number?: string;
  status?: string;
}

export interface UpdateSupplierRequest {
  name?: string;
  short_name?: string;
  contact_name?: string;
  contact_phone?: string;
  email?: string;
  address?: string;
  bank_account?: string;
  tax_number?: string;
  status?: string;
}

/**
 * 采购订单
 */
export interface PurchaseOrder {
  id: string;
  order_number: string;
  supplier_id?: string;
  order_date: string;
  delivery_date?: string;
  total_amount?: number;
  status: string;
  remarks?: string;
  created_at: string;
  updated_at: string;
  /** 明细行数（T33：后端按 order_id 聚合下发） */
  item_count?: number;
  itemCount?: number;
  /** 关联采购合同（T50：订单出自哪份合同的履约） */
  contract_id?: string | null;
  contract_no?: string | null;
  /** 来源询价单（定标下单生成时写入） */
  inquiry_id?: string | null;
  inquiryId?: string | null;
  inquiry_no?: string | null;
  inquiryNo?: string | null;
  quote_id?: string | null;
  quoteId?: string | null;
  /** 转单结果（T57）：转单成功后由后端回写 */
  inbound_order_id?: string | null;
  inbound_order_number?: string | null;
  is_synced_to_wms?: boolean | null;
}

/** 采购订单转单概况（T57，GET /purchase-orders/inbound-overview） */
export interface InboundTransferLine {
  id: string;
  po_no: string;
  status: string;
  inbound_order_number: string | null;
  inbound_at: string | null;
  total_amount: number;
}

export interface PurchaseInboundOverview {
  transferable_count: number;
  transferable_amount: number;
  transferred_count: number;
  /** 已确认待收货（转单后状态回写 confirmed） */
  awaiting_receipt_count: number;
  failed_count: number;
  pending_count: number;
  draft_count: number;
  order_total: number;
  recent: InboundTransferLine[];
}

/** 采购订单明细行写入参数（T34：手工维护） */
export interface PurchaseOrderItemInput {
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unit_price?: number | null;
  lead_time_days?: number | null;
  remarks?: string | null;
}

/** 明细行新增/更新返回：单行 + 重算后的订单总额 */
export interface PurchaseOrderItemMutationResult {
  item: PurchaseOrderItem;
  orderId?: string;
  orderTotal?: number;
  order_id?: string;
  order_total?: number;
}

/** 明细行删除返回 */
export interface PurchaseOrderItemDeleteResult {
  deleted: boolean;
  itemId?: string;
  orderId?: string;
  orderTotal?: number;
  item_id?: string;
  order_id?: string;
  order_total?: number;
}

/** 采购订单明细行（scm.purchase_order_items） */
export interface PurchaseOrderItem {
  id: string;
  line_no: number;
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unit_price?: number | null;
  total_price?: number | null;
  lead_time_days?: number | null;
  inquiry_item_id?: string | null;
  remarks?: string | null;
  /** T43：行来源。order=订单内新增/询价转单（可维护）；purchase=采购明细页写入（此处只读） */
  source?: 'order' | 'purchase';
  /** 后端给出的可维护标记，缺省按 source 判断 */
  editable?: boolean;
  /** 采购明细页行号（scm.purchase_items.item_no），仅 source=purchase 有值 */
  item_no?: string | null;
}

export interface PurchaseOrderItemsResult {
  orderId: string;
  items: PurchaseOrderItem[];
  total: number;
}

/** 询价单已生成的采购订单摘要 */
export interface InquiryOrderSummary {
  id: string;
  po_no: string;
  status: string;
  total_amount?: number | null;
  order_date: string;
  expected_date?: string | null;
  item_count: number;
  supplier_name?: string | null;
}

export interface InquiryOrderListResult {
  inquiryId: string;
  items: InquiryOrderSummary[];
  total: number;
}

/** 由定标报价生成采购订单的结果 */
export interface CreateInquiryOrderResult {
  inquiryId: string;
  inquiryNo?: string;
  orderId: string;
  orderNo: string;
  quoteId?: string;
  supplierId?: string;
  supplierName?: string | null;
  status?: string;
  itemCount?: number;
  totalAmount?: number;
  created: boolean;
}

export interface CreatePurchaseOrderRequest {
  order_number: string;
  supplier_id?: string;
  order_date: string;
  delivery_date?: string;
  total_amount?: number;
  remarks?: string;
  /** 关联采购合同（T50，可选） */
  contract_id?: string;
}

export interface UpdatePurchaseOrderRequest {
  supplier_id?: string;
  delivery_date?: string;
  total_amount?: number;
  status?: string;
  remarks?: string;
  /** 关联采购合同（T50，可选；传值即改关联） */
  contract_id?: string;
}

/**
 * 采购明细
 */
export interface PurchaseItem {
  id: string;
  order_id: string;
  /** 所属采购订单号，后端 JOIN 带出，列表直接展示订单号而非 UUID */
  purchase_order_no?: string | null;
  product_code?: string;
  product_name: string;
  specification?: string;
  unit?: string;
  quantity: number;
  unit_price?: number;
  amount?: number;
  created_at: string;
  updated_at: string;
}

export interface CreatePurchaseItemRequest {
  order_id: string;
  product_code?: string;
  product_name: string;
  specification?: string;
  unit?: string;
  quantity: number;
  unit_price?: number;
  amount?: number;
}

export interface UpdatePurchaseItemRequest {
  product_code?: string;
  product_name?: string;
  specification?: string;
  unit?: string;
  quantity?: number;
  unit_price?: number;
  amount?: number;
}

export interface PurchaseItemQueryParams extends PaginationParams {
  order_id?: string;
}

/**
 * 供应商评估
 */
export interface SupplierEvaluation {
  id: string;
  supplier_id: string;
  evaluation_date: string;
  quality_score?: number;
  delivery_score?: number;
  service_score?: number;
  price_score?: number;
  overall_score?: number;
  comments?: string;
  evaluator?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateSupplierEvaluationRequest {
  supplier_id: string;
  evaluation_date: string;
  quality_score?: number;
  delivery_score?: number;
  service_score?: number;
  price_score?: number;
  overall_score?: number;
  comments?: string;
  evaluator?: string;
}

export interface UpdateSupplierEvaluationRequest {
  quality_score?: number;
  delivery_score?: number;
  service_score?: number;
  price_score?: number;
  overall_score?: number;
  comments?: string;
  evaluator?: string;
}

export interface SupplierEvaluationQueryParams extends PaginationParams {
  supplier_id?: string;
}

/**
 * MRP 物料需求计划
 */
export interface MrpPlan {
  id: string;
  /** 计划号，形如 MP-20261201-0001（后端生成，前端只读） */
  plan_no: string;
  plan_name: string;
  start_date: string;
  end_date: string;
  status: 'draft' | 'calculated' | 'cancelled' | string;
  /** 运算参数快照：forecast_days / safety_stock_factor / include_sales_orders / include_forecast */
  parameters?: Record<string, unknown> | null;
  /** 最近一次运算生成的建议条数 */
  suggestion_count: number;
  calculated_at?: string | null;
  description?: string;
  created_by?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateMrpPlanRequest {
  plan_name: string;
  start_date?: string;
  end_date?: string;
  forecast_days?: number;
  safety_stock_factor?: number;
  include_sales_orders?: boolean;
  include_forecast?: boolean;
  description?: string;
}

export interface UpdateMrpPlanRequest {
  plan_name?: string;
  start_date?: string;
  end_date?: string;
  description?: string;
  forecast_days?: number;
  safety_stock_factor?: number;
  include_sales_orders?: boolean;
  include_forecast?: boolean;
}

export interface MrpPlanQueryParams extends PaginationParams {
  status?: string;
  search?: string;
}

/** 计划详情：计划头 + 该计划名下的建议 + 状态分布 */
export interface MrpPlanDetail {
  plan: MrpPlan;
  suggestions: MrpSuggestion[];
  total: number;
  stats: {
    total: number;
    pending: number;
    confirmed: number;
  };
}

/** 计划运算结果 */
export interface MrpPlanCalculateResult {
  plan: MrpPlan;
  generated_count: number;
  suggestions: MrpSuggestion[];
  batch_no: string;
  message?: string;
}

export interface MrpSuggestion {
  id: string;
  suggestion_number?: string;
  material_code: string;
  material_name: string;
  specification?: string;
  unit?: string;
  current_stock: number;
  required_quantity: number;
  suggested_quantity: number;
  supplier_id?: string;
  supplier_name?: string;
  lead_time_days?: number;
  suggested_order_date?: string;
  suggested_delivery_date?: string;
  status: string;
  source_type?: string;
  remarks?: string;
  created_at: string;
  updated_at?: string;
  /** 后端当前未生成建议类型，保留供既有行操作判断使用 */
  suggestion_type?: string;
}

export interface MrpSuggestionQueryParams extends PaginationParams {
  plan_id?: string;
  status?: string;
}

export interface MrpSuggestionListResponse {
  suggestions: MrpSuggestion[];
  total: number;
  page: number;
  page_size: number;
}

export interface MrpCalculationResult {
  plan_id: string;
  totalitems: number;
  total_suggestions: number;
  purchase_suggestions: number;
  production_suggestions: number;
  calculated_at: string;
  message?: string;
}

export interface MrpMaterialSummary {
  material_code: string;
  material_name: string;
  specification?: string;
  unit?: string;
  total_required: number;
  current_stock: number;
  shortage: number;
  suggestion_count: number;
  suggested_total: number;
}

export interface MrpMaterialSummaryQueryParams {
  plan_id?: string;
}

export interface MrpMaterialSummaryListResponse {
  summaries: MrpMaterialSummary[];
  total: number;
  page: number;
  page_size: number;
}

/**
 * 到货检验（GET /incoming-inspections）
 * 字段对齐后端 inspection_row_to_json 实际返回（以远端契约为准）
 */
export interface IncomingInspection {
  id: string;
  inspection_number: string;
  notice_id?: string;
  notice_number?: string;
  material_code?: string;
  material_name?: string;
  specification?: string;
  unit?: string;
  batch_number?: string;
  inspected_quantity?: number;
  passed_quantity?: number;
  failed_quantity?: number;
  sampling_quantity?: number;
  inspection_result?: string;
  inspection_date?: string;
  inspector_id?: string;
  inspector_name?: string;
  inbound_order_id?: string;
  inbound_order_number?: string;
  disposition_type?: string | null;
  disposition_reason?: string | null;
  disposition_at?: string | null;
  status: string;
  inspection_items?: unknown;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

/** POST /incoming-inspections（对齐后端 CreateInspectionRequest） */
export interface CreateIncomingInspectionRequest {
  notice_id: string;
  material_code: string;
  material_name: string;
  specification?: string;
  unit?: string;
  batch_number?: string;
  inspected_quantity: number;
  sampling_quantity?: number;
  inspection_items?: unknown;
  remarks?: string;
}

/** PUT /incoming-inspections/{id}（对齐后端 UpdateInspectionRequest） */
export interface UpdateIncomingInspectionRequest {
  passed_quantity?: number;
  failed_quantity?: number;
  inspection_items?: unknown;
  remarks?: string;
}

export interface IncomingInspectionQueryParams extends PaginationParams {
  status?: string;
  supplier_id?: string;
}

/**
 * 检验处置（POST /incoming-inspections/{id}/pass、/reject）
 * 对齐后端 InspectionResultRequest
 */
export interface InspectionResultRequest {
  passed_quantity: number;
  failed_quantity?: number;
  inspector_name?: string;
  remarks?: string;
}

/**
 * 到货通知（GET /incoming-notices）
 */
export interface IncomingNotice {
  id: string;
  notice_number: string;
  purchase_order_id?: string;
  purchase_order_number?: string;
  supplier_id?: string;
  supplier_name?: string;
  warehouse_id?: string;
  warehouse_name?: string;
  expected_arrival_date?: string;
  actual_arrival_date?: string;
  status: string;
  total_quantity: number;
  inspection_required?: boolean;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateIncomingNoticeRequest {
  purchase_order_id?: string;
  purchase_order_number?: string;
  supplier_id?: string;
  supplier_name?: string;
  warehouse_id?: string;
  warehouse_name?: string;
  expected_arrival_date?: string;
  /** 到货数量；关联采购订单时可省略，由后端按订单明细汇总 */
  total_quantity?: number;
  inspection_required?: boolean;
  remarks?: string;
}

export interface UpdateIncomingNoticeRequest {
  status?: string;
  actual_arrival_date?: string;
  remarks?: string;
}

export interface InspectionRecord {
  id: string;
  inspection_id: string;
  item_code?: string;
  item_name: string;
  specification?: string;
  unit?: string;
  batch_no?: string;
  quantity: number;
  samplesize?: number;
  inspectionitems?: string;
  inspection_method?: string;
  inspection_standard?: string;
  result: string;
  defect_details?: string;
  created_at: string;
}

export interface CreateInspectionRecordRequest {
  inspection_id: string;
  item_code?: string;
  item_name: string;
  specification?: string;
  unit?: string;
  batch_no?: string;
  quantity: number;
  samplesize?: number;
  inspectionitems?: string;
  inspection_method?: string;
  inspection_standard?: string;
  result: string;
  defect_details?: string;
}

export interface UpdateInspectionRecordRequest {
  item_code?: string;
  item_name?: string;
  specification?: string;
  unit?: string;
  batch_no?: string;
  quantity?: number;
  samplesize?: number;
  inspectionitems?: string;
  inspection_method?: string;
  inspection_standard?: string;
  result?: string;
  defect_details?: string;
}

/** @deprecated 由 InspectionResultRequest 取代（pass/reject 对齐后端 InspectionResultRequest） */
export type { InspectionResultRequest as InspectionResultRequestAlias };

/**
 * 库存周转分析
 */
/**
 * GET /inventory-turnover 单条明细
 * 契约（svc/scm/src/modules/inventory_turnover.rs InventoryTurnoverItem）：
 * 该接口按物料×仓库聚合，没有 id 与 abc_category，前端按 material_code 标识行。
 */
export interface InventoryTurnoverStat {
  material_code: string;
  material_name: string;
  specification?: string | null;
  unit?: string | null;
  category?: string | null;
  warehouse_id?: string | null;
  warehouse_name?: string | null;
  /** 期初 = 期末 - 期间入库 + 期间出库 */
  beginning_inventory: number;
  ending_inventory: number;
  average_inventory: number;
  /** 期间出库金额，即周转率公式里的 COGS */
  cost_of_goods_sold: number;
  turnover_rate: number;
  /** 期间无出库时后端给 999，表示「不动销」而非真实天数 */
  turnover_days: number;
  inventory_value: number;
}

export interface InventoryTurnoverQueryParams extends PaginationParams {
  start_date?: string;
  end_date?: string;
  warehouse_id?: string;
  category?: string;
}

/** ABC 分类分析的行，按 abc_category 聚合，不按单品 */
export interface AbcAnalysisItem {
  category: string;
  sku_count: number;
  sku_percentage: number;
  inventory_value: number;
  value_percentage: number;
  avg_turnover_rate: number;
  avg_turnover_days: number;
}

/** GET /inventory-turnover/abc-analysis 的真实包络 */
export interface AbcAnalysisResponse {
  abc_analysis: AbcAnalysisItem[];
  start_date: string;
  end_date: string;
}

/** 趋势按月聚合，字段名与后端一致（month / *_value） */
export interface TurnoverTrendPoint {
  month?: string | null;
  outbound_value: number;
  inbound_value: number;
  avg_inventory_value: number;
  turnover_rate: number;
  turnover_days: number;
}

/** GET /inventory-turnover/trend 的真实包络 */
export interface TurnoverTrendResponse {
  trend: TurnoverTrendPoint[];
  start_date: string;
  end_date: string;
}

/** 周转分析四个只读端点共用同一组查询条件 */
export interface TurnoverAnalysisQueryParams {
  start_date?: string;
  end_date?: string;
  warehouse_id?: string;
  category?: string;
}

/**
 * GET /inventory-turnover/days 整体库存周转统计
 * 契约（svc/scm/src/modules/inventory_turnover.rs turnover_days）：
 * overall_turnover_rate / overall_turnover_days / total_inventory_value /
 * total_outbound_value / sku_count / active_skus / start_date / end_date
 */
export interface InventoryTurnoverDaysStat {
  overall_turnover_rate: number;
  overall_turnover_days: number;
  total_inventory_value: number;
  total_outbound_value: number;
  sku_count: number;
  active_skus: number;
  start_date: string;
  end_date: string;
}

export type TurnoverDaysQueryParams = TurnoverAnalysisQueryParams;

/**
 * 库存预警（GET /inventory-alerts）
 * 契约（svc/scm/src/modules/inventory_alert.rs InventoryAlertItem）
 */
export type InventoryAlertType = 'slow_moving' | 'overstock' | 'stockout';

export interface InventoryAlertItem {
  material_code: string;
  material_name: string;
  specification?: string | null;
  unit?: string | null;
  category?: string | null;
  warehouse_id?: string | null;
  warehouse_name?: string | null;
  inventory_qty: number;
  inventory_value: number;
  outbound_qty: number;
  outbound_value: number;
  /** 库存可支撑天数；期间零出库为 null */
  coverage_days?: number | null;
  /** 金额口径周转天数；期间零出库为 null */
  turnover_days?: number | null;
  alert_type: InventoryAlertType;
  severity: 'high' | 'medium';
}

export interface InventoryAlertStats {
  slow_moving: number;
  overstock: number;
  stockout: number;
  slow_moving_value: number;
  overstock_value: number;
  total_risk_value: number;
}

export interface InventoryAlertResponse {
  items: InventoryAlertItem[];
  total: number;
  page: number;
  page_size: number;
  start_date: string;
  end_date: string;
  slow_days: number;
  overstock_days: number;
  stats: InventoryAlertStats;
}

export interface InventoryAlertQueryParams extends PaginationParams {
  start_date?: string;
  end_date?: string;
  warehouse_id?: string;
  category?: string;
  /** all 或缺省表示全部 */
  alert_type?: InventoryAlertType | 'all';
  slow_days?: number;
  overstock_days?: number;
}

/**
 * 供应链看板
 */
export interface SupplyChainOverview {
  total_suppliers: number;
  active_suppliers: number;
  total_purchase_orders: number;
  pending_orders: number;
  total_inventory_value: number;
  inventory_turnover_rate: number;
  on_time_delivery_rate: number;
  quality_pass_rate: number;
  pending_inspection_count: number;
  total_amount_month: number;
  order_completion_rate: number;
}

export interface SupplyChainFullLinkStat {
  procurement_cycle_avg: number;
  inspection_cycle_avg: number;
  inventory_cycle_avg: number;
  total_cycle_avg: number;
  bottleneck_stage?: string;
  improvement_suggestions?: string[];
}

export interface SupplierPerformance {
  supplier_id: string;
  supplier_name: string;
  order_count: number;
  on_time_delivery_rate: number;
  quality_pass_rate: number;
  price_stability_score: number;
  service_score: number;
  overall_score: number;
  grade?: string;
  rank?: number;
}

export interface SupplierPerformanceQueryParams extends PaginationParams {
  period?: string;
  grade?: string;
}

/**
 * 供应链实时状态（GET /dashboard/real-time-status）
 */
export interface SupplyChainRealTimeStatus {
  pending_purchase_orders: number;
  pending_inbound_orders: number;
  pending_outbound_orders: number;
  low_stock_items: number;
  pending_inspections: number;
  pending_replenishment_suggestions: number;
  pending_mrp_suggestions: number;
  timestamp: string;
}

/**
 * 价格比价
 *
 * T49：原类型（title / product_code / quantity / result_*）与后端 scm.price_comparisons
 * 完全不是一套字段，页面靠 schema 名字侥幸对上几个列，详情/评分字段全是空的。
 * 这里对齐 `svc/scm/src/modules/price_comparison.rs` 的 ComparisonListRecord。
 */
export interface PriceComparison {
  id: string;
  inquiry_id?: string | null;
  comparison_no: string;
  compared_at?: string | null;
  recommended_supplier_id?: string | null;
  recommended_quote_id?: string | null;
  total_score?: number | null;
  quality_score?: number | null;
  price_score?: number | null;
  delivery_score?: number | null;
  service_score?: number | null;
  remarks?: string | null;
  /** T49：draft 待审批 / approved 已通过 */
  status: 'draft' | 'approved' | string;
  recommended_supplier_name?: string | null;
  inquiry_title?: string | null;
  created_at: string;
  updated_at: string;
}

/** 比价明细（单个供应商的评分与排名） */
export interface PriceComparisonItem {
  id: string;
  supplier_id: string;
  supplier_name?: string | null;
  quote_id: string;
  quote_no?: string | null;
  quote_total_amount?: number | string | null;
  quote_delivery_days?: number | null;
  quality_score?: number | null;
  price_score?: number | null;
  delivery_score?: number | null;
  service_score?: number | null;
  total_score?: number | null;
  rank?: number | null;
  remarks?: string | null;
}

/** 详情：顶层平铺合同头字段 + items（后端 load_comparison_detail_json） */
export interface PriceComparisonDetail extends PriceComparison {
  items: PriceComparisonItem[];
  items_count: number;
  items_empty: boolean;
  comparison?: PriceComparison;
}

/** 比价候选报价（GET /comparisons/candidates?inquiry_id=） */
export interface PriceComparisonCandidate {
  quote_id: string;
  quote_no: string;
  supplier_id: string;
  supplier_name?: string | null;
  total_amount?: number | string | null;
  currency?: string | null;
  delivery_days?: number | null;
  status?: string;
  items_count?: number;
  /** 后端按最低价折算（最低价 = 100） */
  price_score: number;
  /** 后端按最短交期折算（最短 = 100） */
  delivery_score: number;
}

export interface PriceComparisonCandidatesResult {
  inquiry_id: string;
  inquiry_no: string;
  inquiry_title?: string | null;
  candidates: PriceComparisonCandidate[];
  count: number;
}

export interface PriceComparisonSupplierScore {
  supplier_id: string;
  quote_id: string;
  quality_score: number;
  price_score: number;
  delivery_score: number;
  service_score: number;
  remarks?: string;
}

export interface CreatePriceComparisonRequest {
  inquiry_id?: string | null;
  recommended_supplier_id: string;
  recommended_quote_id?: string | null;
  quality_score?: number;
  price_score?: number;
  delivery_score?: number;
  service_score?: number;
  remarks?: string;
  supplier_scores?: PriceComparisonSupplierScore[];
}

export interface UpdatePriceComparisonRequest {
  compared_at?: string;
  recommended_supplier_id?: string;
  recommended_quote_id?: string;
  quality_score?: number;
  price_score?: number;
  delivery_score?: number;
  service_score?: number;
  remarks?: string;
}

export interface PriceComparisonQueryParams extends PaginationParams {
  status?: string;
  inquiry_id?: string;
}

export interface SupplierQuoteItem {
  id: string;
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity?: number | string | null;
  target_price?: number | string | null;
  unit_price?: number | string | null;
  total_price?: number | string | null;
  lead_time_days?: number | null;
}

export interface SupplierQuote {
  id: string;
  inquiry_id?: string | null;
  inquiry_no?: string | null;
  supplier_id: string;
  supplier_name?: string | null;
  quote_no: string;
  quote_date?: string | null;
  total_amount?: number | string | null;
  currency?: string | null;
  delivery_days?: number | null;
  valid_until?: string | null;
  payment_terms?: string | null;
  status: string;
  remarks?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
  item_count?: number | null;
}

export interface CreateSupplierQuoteItemRequest {
  inquiry_item_id: string;
  unit_price: number;
  lead_time_days?: number | null;
  remarks?: string | null;
}

export interface CreateSupplierQuoteRequest {
  inquiry_id?: string | null;
  supplier_id: string;
  delivery_days?: number | null;
  valid_until?: string | null;
  payment_terms?: string | null;
  remarks?: string | null;
  items?: CreateSupplierQuoteItemRequest[];
}

export type UpdateSupplierQuoteRequest = CreateSupplierQuoteRequest;

export interface SupplierQuoteQueryParams extends PaginationParams {
  inquiry_id?: string;
  status?: string;
}

export interface SupplierQuoteListResult {
  quotes: SupplierQuote[];
  total: number;
  page?: number;
  page_size?: number;
}

export interface SupplierQuoteDetail {
  quote: SupplierQuote;
  items: SupplierQuoteItem[];
}

/**
 * 询价单（scm.purchase_inquiries）
 */
export interface PurchaseInquiryItem {
  id: string;
  inquiry_id?: string | null;
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity?: number | string | null;
  target_price?: number | string | null;
  remarks?: string | null;
}

export interface PurchaseInquiry {
  id: string;
  inquiry_no: string;
  title: string;
  description?: string | null;
  inquiry_date?: string | null;
  deadline?: string | null;
  status: string;
  created_by?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
  item_count?: number | null;
  quote_count?: number | null;
  /** 已邀请（未撤销）的供应商家数，由后端统计 */
  supplier_count?: number | null;
  /** 定标结果（后端 /inquiries/{id} 下发，列表不下发） */
  award?: InquiryAwardInfo | null;
  items?: PurchaseInquiryItem[];
}

/** 询价单受邀供应商（scm.purchase_inquiry_suppliers） */
export interface InquirySupplier {
  id: string;
  supplierId: string;
  supplierName: string;
  supplierCode?: string | null;
  /** invited | quoted | declined */
  status: string;
  quoted?: boolean;
  quoteId?: string | null;
  remarks?: string | null;
  invitedAt?: string | null;
}

export interface InquirySupplierListResult {
  items: InquirySupplier[];
  total: number;
  invitedCount: number;
  quotedCount: number;
}

export interface InviteInquirySuppliersRequest {
  supplierIds: string[];
  remarks?: string | null;
}

/** 定标结果（scm.purchase_inquiries.awarded_*） */
export interface InquiryAwardInfo {
  quoteId: string;
  quoteNo?: string | null;
  supplierId: string;
  supplierName?: string | null;
  totalAmount?: number | null;
  awardedAt?: string | null;
}

/** 比价矩阵中的一个报价单元格 */
export interface InquiryQuoteCell {
  quoteId: string;
  supplierId: string;
  supplierName?: string | null;
  unitPrice: number;
  totalPrice: number;
  leadTimeDays?: number | null;
  /** 该行单价是否为已提交报价中的最低价（并列都为 true） */
  lowest: boolean;
  /** 相对目标价的节省额（单价 × 数量），正数为省钱 */
  savingVsTarget?: number | null;
}

/** 比价矩阵的一行（一条询价明细） */
export interface InquiryQuoteComparisonItem {
  inquiryItemId: string;
  itemName: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  targetPrice?: number | null;
  minUnitPrice?: number | null;
  quotedCount: number;
  quotes: InquiryQuoteCell[];
}

/** 某家供应商在该询价下的报价汇总 */
export interface InquiryQuoteSummary {
  quoteId: string;
  quoteNo: string;
  supplierId: string;
  supplierName?: string | null;
  /** draft | submitted */
  status: string;
  submitted: boolean;
  totalAmount?: number | null;
  deliveryDays?: number | null;
  validUntil?: string | null;
  paymentTerms?: string | null;
  createdAt?: string | null;
  itemCount: number;
  missingItemCount: number;
  lowestItemCount: number;
  lowestTotal: boolean;
  savingVsTarget?: number | null;
}

export interface InquiryQuoteComparison {
  inquiryId: string;
  inquiryNo: string;
  title: string;
  status: string;
  deadline?: string | null;
  itemCount: number;
  quoteCount: number;
  submittedQuoteCount: number;
  quotes: InquiryQuoteSummary[];
  items: InquiryQuoteComparisonItem[];
  award?: InquiryAwardInfo | null;
}

export interface CreatePurchaseInquiryItemRequest {
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  target_price?: number | null;
  remarks?: string | null;
}

export interface CreatePurchaseInquiryRequest {
  title: string;
  description?: string | null;
  deadline?: string | null;
  items?: CreatePurchaseInquiryItemRequest[];
}

export interface UpdatePurchaseInquiryRequest {
  title?: string;
  description?: string | null;
  deadline?: string | null;
  items?: CreatePurchaseInquiryItemRequest[];
}

export interface PurchaseInquiryQueryParams extends PaginationParams {
  status?: string;
}

export interface PurchaseInquiryListResult {
  items: PurchaseInquiry[];
  total: number;
  page?: number;
  page_size?: number;
}

export interface PriceComparisonResult {
  comparison_id: string;
  total_quotes: number;
  lowest_price: number;
  highest_price: number;
  average_price: number;
  recommended_supplier_id?: string;
  recommended_supplier_name?: string;
  price_difference_percentage: number;
  quotes: SupplierQuote[];
}

/**
 * 数据同步
 */
/** 与后端 `svc/scm/src/modules/sync_status.rs` 的 SyncRecordStatus 对齐 */
export type SyncRecordStatus = 'pending' | 'running' | 'completed' | 'failed';

export interface SyncRecord {
  id: string;
  sync_no: string;
  source_system: string;
  target_system: string;
  sync_type: string;
  sync_direction: string;
  status: SyncRecordStatus;
  total_count?: number;
  success_count?: number;
  failed_count?: number;
  started_at?: string;
  completed_at?: string;
  duration_seconds?: number;
  error_message?: string;
  operator?: string;
  created_at: string;
}

export interface CreateSyncRecordRequest {
  source_system: string;
  target_system: string;
  sync_type: string;
  sync_direction: string;
}

export interface SyncRecordQueryParams extends PaginationParams {
  source_system?: string;
  target_system?: string;
  sync_type?: string;
  status?: SyncRecordStatus;
}

export interface SyncResult {
  sync_id: string;
  status: string;
  total_count: number;
  success_count: number;
  failed_count: number;
  message?: string;
  started_at: string;
  completed_at?: string;
}

export interface SyncDetailRecord {
  id: string;
  sync_id: string;
  record_id?: string;
  record_name?: string;
  status: string;
  error_message?: string;
  created_at: string;
}

/**
 * 供应商送货预约
 */
type DeliveryAppointmentStatus =
  'pending' | 'approved' | 'rejected' | 'arrived' | 'completed' | 'cancelled';

export interface SupplierDeliveryAppointment {
  id: string;
  appointment_no: string;
  purchase_order_id?: string;
  purchase_order_no?: string;
  supplier_id: string;
  supplier_name?: string;
  delivery_date: string;
  delivery_time?: string;
  delivery_method: string;
  vehicle_no?: string;
  driver_name?: string;
  driver_phone?: string;
  cargo_description?: string;
  total_quantity?: number;
  total_weight?: number;
  destination_warehouse?: string;
  expected_arrival_time?: string;
  actual_arrival_time?: string;
  status: DeliveryAppointmentStatus;
  applicant?: string;
  approver?: string;
  approved_at?: string;
  rejection_reason?: string;
  remarks?: string;
  created_by?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateSupplierDeliveryAppointmentRequest {
  purchase_order_id?: string;
  purchase_order_no?: string;
  supplier_id: string;
  supplier_name?: string;
  delivery_date: string;
  delivery_time?: string;
  delivery_method: string;
  vehicle_no?: string;
  driver_name?: string;
  driver_phone?: string;
  cargo_description?: string;
  total_quantity?: number;
  total_weight?: number;
  destination_warehouse?: string;
  expected_arrival_time?: string;
  applicant?: string;
  remarks?: string;
}

export interface UpdateSupplierDeliveryAppointmentRequest {
  purchase_order_id?: string;
  purchase_order_no?: string;
  delivery_date?: string;
  delivery_time?: string;
  delivery_method?: string;
  vehicle_no?: string;
  driver_name?: string;
  driver_phone?: string;
  cargo_description?: string;
  total_quantity?: number;
  total_weight?: number;
  destination_warehouse?: string;
  expected_arrival_time?: string;
  status?: DeliveryAppointmentStatus;
  remarks?: string;
}

export interface DeliveryAppointmentQueryParams extends PaginationParams {
  status?: DeliveryAppointmentStatus;
  supplier_id?: string;
  start_date?: string;
  end_date?: string;
}

export interface DeliveryAppointmentApprovalRequest {
  approver_name?: string;
  remarks?: string;
}

export interface DeliveryAppointmentArrivalRequest {
  actual_arrival_time?: string;
  remarks?: string;
}

export interface DeliveryAppointmentCompleteRequest {
  remarks?: string;
}

export interface DeliveryAppointmentCancelRequest {
  reason?: string;
}

export interface DeliveryAppointmentStats {
  total: number;
  upcoming: number;
  overdue: number;
  by_status: Record<string, number>;
}

/**
 * 审计日志
 */
export interface AuditLog {
  id: string;
  module: string;
  action: string;
  target_id?: string;
  target_name?: string;
  operator_id?: string;
  operator_name: string;
  ip_address?: string;
  user_agent?: string;
  request_method?: string;
  request_url?: string;
  request_params?: string;
  old_value?: string;
  new_value?: string;
  status: string;
  error_message?: string;
  created_at: string;
}

export interface AuditLogQueryParams extends PaginationParams {
  module?: string;
  action?: string;
  operator_id?: string;
  target_id?: string;
  start_date?: string;
  end_date?: string;
  status?: string;
}

export interface AuditLogDetail {
  id: string;
  module: string;
  action: string;
  target_id?: string;
  target_name?: string;
  operator_id?: string;
  operator_name: string;
  ip_address?: string;
  user_agent?: string;
  request_method?: string;
  request_url?: string;
  request_params?: Record<string, unknown>;
  old_value?: Record<string, unknown>;
  new_value?: Record<string, unknown>;
  status: string;
  error_message?: string;
  created_at: string;
  change_fields?: Array<{
    field: string;
    old_value: unknown;
    new_value: unknown;
  }>;
}

export interface PurchaseRequisition {
  id: string;
  requisition_no: string;
  title: string;
  applicant_id?: string;
  applicant_name?: string;
  department_id?: string;
  department_name?: string;
  request_date: string;
  required_date?: string;
  total_amount?: number;
  currency?: string;
  status: string;
  priority?: string;
  supplier_id?: string;
  supplier_name?: string;
  approval_status?: string;
  approver?: string;
  approved_at?: string;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

export interface CreatePurchaseRequisitionRequest {
  requisition_no: string;
  title: string;
  applicant_id?: string;
  department_id?: string;
  request_date: string;
  required_date?: string;
  priority?: string;
  supplier_id?: string;
  remarks?: string;
  items?: CreatePurchaseRequisitionItemRequest[];
}

interface CreatePurchaseRequisitionItemRequest {
  product_code?: string;
  product_name: string;
  specification?: string;
  unit?: string;
  quantity: number;
  unit_price?: number;
  remarks?: string;
}

export interface UpdatePurchaseRequisitionRequest {
  title?: string;
  required_date?: string;
  priority?: string;
  supplier_id?: string;
  status?: string;
  remarks?: string;
  items?: CreatePurchaseRequisitionItemRequest[];
}

export interface PurchaseRequisitionQueryParams extends PaginationParams {
  status?: string;
  applicant_id?: string;
  department_id?: string;
  start_date?: string;
  end_date?: string;
}

export interface PurchaseContract {
  id: string;
  contract_no: string;
  title: string;
  contract_type: string;
  supplier_id: string;
  supplier_name?: string;
  sign_date?: string;
  effective_date?: string;
  expiry_date?: string;
  total_amount?: number;
  currency?: string;
  payment_terms?: string;
  delivery_terms?: string;
  status: string;
  approval_status?: string;
  approver?: string;
  approved_at?: string;
  signed_by?: string;
  contract_file?: string;
  remarks?: string;
  created_at: string;
  updated_at: string;
}

export interface CreatePurchaseContractRequest {
  contractNo: string;
  title: string;
  contract_type: string;
  supplier_id: string;
  sign_date?: string;
  effective_date?: string;
  expiry_date?: string;
  total_amount?: number;
  currency?: string;
  payment_terms?: string;
  delivery_terms?: string;
  signed_by?: string;
  remarks?: string;
  items?: CreatePurchaseContractItemRequest[];
}

interface CreatePurchaseContractItemRequest {
  product_code?: string;
  product_name: string;
  specification?: string;
  unit?: string;
  quantity: number;
  unit_price?: number;
  delivery_date?: string;
  remarks?: string;
}

export interface UpdatePurchaseContractRequest {
  title?: string;
  contract_type?: string;
  supplier_id?: string;
  sign_date?: string;
  effective_date?: string;
  expiry_date?: string;
  total_amount?: number;
  currency?: string;
  payment_terms?: string;
  delivery_terms?: string;
  status?: string;
  remarks?: string;
  items?: CreatePurchaseContractItemRequest[];
}

export interface PurchaseContractQueryParams extends PaginationParams {
  status?: string;
  supplier_id?: string;
  contract_type?: string;
  start_date?: string;
  end_date?: string;
}

/** 合同明细行（后端 scm.purchase_contract_items） */
export interface PurchaseContractItem {
  id: string;
  contract_id: string;
  line_number: number;
  product_code?: string | null;
  product_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unit_price?: number | null;
  amount?: number | null;
  delivery_date?: string | null;
  remarks?: string | null;
  created_at?: string;
}

/**
 * 合同详情：T48 起后端把合同头字段平铺到顶层（详情弹窗/编辑按字段取值），
 * 明细放 items；contract 键保留向后兼容。
 */
export interface PurchaseContractDetail extends PurchaseContract {
  items?: PurchaseContractItem[];
  items_count?: number;
  items_empty?: boolean;
  contract?: PurchaseContract;
}

export interface RenewPurchaseContractRequest {
  effective_date?: string;
  expiry_date?: string;
}

export interface SupplierAdmission {
  id: string;
  admission_no: string;
  supplier_name: string;
  short_name?: string;
  contact_person?: string;
  contact_phone?: string;
  contact_email?: string;
  address?: string;
  business_license?: string;
  tax_registration?: string;
  organization_code?: string;
  legal_representative?: string;
  registered_capital?: string;
  established_date?: string;
  business_scope?: string;
  supplier_category?: string;
  risk_level?: string;
  status: string;
  approval_status?: string;
  approver?: string;
  approved_at?: string;
  applicant?: string;
  application_date?: string;
  audit_items?: SupplierAdmissionAuditItem[];
  remarks?: string;
  created_at: string;
  updated_at: string;
}

interface SupplierAdmissionAuditItem {
  id: string;
  admission_id: string;
  audit_item: string;
  audit_result?: string;
  auditor?: string;
  audit_date?: string;
  remarks?: string;
  created_at: string;
}

export interface CreateSupplierAdmissionRequest {
  admission_no: string;
  supplier_name: string;
  short_name?: string;
  contact_person?: string;
  contact_phone?: string;
  contact_email?: string;
  address?: string;
  business_license?: string;
  tax_registration?: string;
  organization_code?: string;
  legal_representative?: string;
  registered_capital?: string;
  established_date?: string;
  business_scope?: string;
  supplier_category?: string;
  applicant?: string;
  remarks?: string;
}

export interface UpdateSupplierAdmissionRequest {
  supplier_name?: string;
  short_name?: string;
  contact_person?: string;
  contact_phone?: string;
  contact_email?: string;
  address?: string;
  business_license?: string;
  tax_registration?: string;
  organization_code?: string;
  legal_representative?: string;
  registered_capital?: string;
  established_date?: string;
  business_scope?: string;
  supplier_category?: string;
  risk_level?: string;
  status?: string;
  remarks?: string;
}

export interface SupplierAdmissionQueryParams extends PaginationParams {
  status?: string;
  approval_status?: string;
  supplier_category?: string;
  start_date?: string;
  end_date?: string;
}

/** 采购申请明细行（scm.purchase_requisition_items，T36） */
export interface PurchaseRequisitionItem {
  id: string;
  line_no: number;
  product_code?: string | null;
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unit_price?: number | null;
  total_price?: number | null;
  remarks?: string | null;
}

export interface PurchaseRequisitionItemInput {
  product_code?: string | null;
  item_name: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  unit_price?: number | null;
  remarks?: string | null;
}

/** 明细行新增/更新返回：单行 + 重算后的申请总额 */
export interface PurchaseRequisitionItemMutationResult {
  item: PurchaseRequisitionItem;
  requisitionId?: string;
  requisitionTotal?: number;
  requisition_id?: string;
  requisition_total?: number;
}

export interface PurchaseRequisitionItemDeleteResult {
  deleted: string;
  requisitionId?: string;
  requisitionTotal?: number;
}

export interface PurchaseRequisitionItemsResult {
  requisitionId: string;
  items: PurchaseRequisitionItem[];
  total: number;
}

/** 入库单行（scm.wms_inbound_order_snapshots，T58 收货闭环） */
export interface InboundReceiptLine {
  id: string;
  order_number: string;
  order_type: string;
  status: string;
  supplier_id?: string | null;
  supplier_name?: string | null;
  purchase_order_number?: string | null;
  quantity: number;
  amount: number;
  created_at?: string | null;
  received_at?: string | null;
}

export interface InboundReceiptListResult {
  items: InboundReceiptLine[];
  total: number;
  page: number;
  page_size: number;
}

/** 收货概况：待收货 / 已收货 / 今日收货 / 最久等待天数 */
export interface InboundReceiptSummary {
  pending_count: number;
  pending_quantity: number;
  pending_amount: number;
  received_count: number;
  received_quantity: number;
  received_amount: number;
  today_received_count: number;
  oldest_pending_days: number;
}

export interface ReceiveInboundResult {
  id: string;
  order_number: string;
  received_at: string;
  movement_no: string;
  purchase_order_completed: boolean;
}

/** 库存台账（T59）：快照、流水与账实差异 */
export interface InventoryOverview {
  sku_count: number;
  total_quantity: number;
  total_value: number;
  zero_stock_count: number;
  below_min_count: number;
  below_min_value: number;
  month_movement_count: number;
  month_inbound_quantity: number;
  month_outbound_quantity: number;
  unlinked_count: number;
  variance_count: number;
}

export interface InventoryStockLine {
  item_code?: string | null;
  item_name?: string | null;
  warehouse_name?: string | null;
  quantity: number;
  available_quantity: number;
  min_quantity: number;
  total_value: number;
  unit?: string | null;
  snapshot_date?: string | null;
  flow_net: number;
  variance: number;
  below_min: boolean;
}

export interface InventoryStockResult {
  items: InventoryStockLine[];
  total: number;
}

export interface InventoryMovementLine {
  movement_no: string;
  movement_type: string;
  quantity: number;
  unit?: string | null;
  item_code?: string | null;
  item_name?: string | null;
  reference_type?: string | null;
  total_value: number;
  movement_at?: string | null;
}

export interface InventoryMovementResult {
  items: InventoryMovementLine[];
  total: number;
  page: number;
  page_size: number;
}
