import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 送货预约到货闭环（T60）。
 *
 * 原来的「完成」只是把状态改成 completed，不生成入库单也不动库存；
 * 这里接上「到货入库」：生成入库单 → 收货 → 写库存流水 → 库存快照加数量
 * → 采购订单与预约双双闭环。
 */

export interface DeliveryBoardSupplier {
  supplier_name: string;
  count: number;
}

export interface DeliveryBoardDay {
  date: string;
  count: number;
}

export interface DeliveryBoard {
  total: number;
  pending_approval: number;
  awaiting_arrival: number;
  arrived: number;
  completed: number;
  overdue: number;
  today_arrivals: number;
  completed_this_month: number;
  on_time_this_month: number;
  on_time_rate: number;
  suppliers: DeliveryBoardSupplier[];
  upcoming: DeliveryBoardDay[];
}

export interface ReceivePreviewItem {
  line_no: number;
  item_name: string | null;
  specification: string | null;
  unit: string | null;
  quantity: number;
  unit_price: number;
  total_price: number;
}

export interface ReceivePreviewPurchaseOrder {
  id: string;
  po_no: string;
  status: string;
  total_amount: number;
  supplier_name: string;
  expected_date: string | null;
}

export interface ReceivePreviewInbound {
  id: string;
  order_number: string;
  status: string;
  total_quantity: number;
}

export interface ReceiveCandidateOrder {
  id: string;
  po_no: string;
  status: string;
  total_amount: number;
  supplier_name: string;
  expected_date: string | null;
}

export interface ReceivePreview {
  appointment_no: string;
  status: string;
  delivery_date: string;
  supplier_name: string | null;
  destination_warehouse: string | null;
  purchase_order: ReceivePreviewPurchaseOrder | null;
  items: ReceivePreviewItem[];
  total_quantity: number;
  existing_inbound: ReceivePreviewInbound | null;
  candidates: ReceiveCandidateOrder[];
  can_receive: boolean;
  block_reason: string | null;
}

export interface LinkOrderRequest {
  purchase_order_id: string;
}

export interface LinkOrderResult {
  appointment_no: string;
  purchase_order_no: string;
  total_quantity: number;
}

export interface ReceiveByAppointmentRequest {
  purchase_order_id?: string;
  warehouse_id?: string;
  remarks?: string;
}

export interface ReceiveByAppointmentResult {
  appointment_no: string;
  appointment_status: string;
  purchase_order_no: string;
  inbound_order_id: string;
  inbound_order_no: string;
  inbound_reused: boolean;
  movement_no: string;
  total_quantity: number;
  purchase_order_completed: boolean;
  stock_lines_updated: number;
  stock_lines_skipped: number;
}

export const deliveryReceiptApi = {
  /** 到货看板：逾期 / 今日到货 / 本月准点率 / 近 7 天排期 */
  board: async (): Promise<ApiResponse<DeliveryBoard>> => {
    return apiClient.scm.get('/delivery/board');
  },

  /** 入库预览：采购明细、已有入库单、待关联订单候选 */
  preview: async (id: string): Promise<ApiResponse<ReceivePreview>> => {
    return apiClient.scm.get(`/delivery-appointments/${id}/receive-preview`);
  },

  /** 把预约挂到采购订单 */
  linkOrder: async (id: string, data: LinkOrderRequest): Promise<ApiResponse<LinkOrderResult>> => {
    return apiClient.scm.post(`/delivery-appointments/${id}/link-order`, data);
  },

  /** 到货入库：生成入库单 + 收货 + 库存入账 + 单据闭环 */
  receive: async (
    id: string,
    data?: ReceiveByAppointmentRequest
  ): Promise<ApiResponse<ReceiveByAppointmentResult>> => {
    return apiClient.scm.post(`/delivery-appointments/${id}/receive`, data || {});
  },
};
