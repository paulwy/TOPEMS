/**
 * WMS · 库存移动 API 绑定
 *
 * 后端: svc/wms/src/modules/inventory_movement.rs
 * 路由:
 *   GET    /wms/inventory-movements
 *   POST   /wms/inventory-movements
 *   GET    /wms/inventory-movements/{id}
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 与后端 `svc/wms/src/modules/inventory_movement.rs` 的 ALLOWED_MOVEMENT_TYPES 对齐。
 * 原值（putaway / pick / scrap / count）与库内实际写入的 movement_type 完全不同，
 * 用它做筛选/提交都会被后端判为非法或查不到数据。
 */
type MovementType =
  | 'inbound'
  | 'outbound'
  | 'transfer'
  | 'return'
  | 'adjustment'
  | 'adjustment_in'
  | 'adjustment_out';
// 不含 'cycle_count_adjustment'：流水表 movement_type 是 varchar(20)，该值 22 字符，
// 提交必被 PG 以 22001 拒绝。它只出现在 inventory.last_movement_type（varchar(50)）。

type MovementStatus = 'pending' | 'completed' | 'cancelled';

export interface InventoryMovement {
  id: string;
  movement_no: string;
  tenant_id: string;
  movement_type: MovementType;
  reference_id?: string;
  reference_type?: string;
  material_id?: string;
  // 后端 material_code / material_name 可空（与 material_id 二者至少其一），不能写成必填 string。
  material_code?: string | null;
  material_name?: string | null;
  quantity: number;
  from_location_id?: string;
  to_location_id?: string;
  from_warehouse_id?: string;
  to_warehouse_id?: string;
  status: MovementStatus;
  performed_by?: string;
  performed_at?: string;
  notes?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateInventoryMovementRequest {
  movement_type: MovementType;
  reference_id?: string;
  reference_type?: string;
  material_id?: string;
  // 后端 material_code / material_name 可空（与 material_id 二者至少其一），不能写成必填 string。
  material_code?: string | null;
  material_name?: string | null;
  quantity: number;
  from_location_id?: string;
  to_location_id?: string;
  from_warehouse_id?: string;
  to_warehouse_id?: string;
  notes?: string;
}

export interface InventoryMovementQueryParams {
  page?: number;
  page_size?: number;
  movement_type?: MovementType;
  status?: MovementStatus;
  ref_id?: string;
  ref_type?: string;
  reference_id?: string;
  reference_type?: string;
  material_id?: string;
  start_date?: string;
  end_date?: string;
}

interface InventoryMovementListResponse {
  items: InventoryMovement[];
  total: number;
  page: number;
  page_size: number;
}

export const inventoryMovementApi = {
  listMovements: async (
    params?: InventoryMovementQueryParams
  ): Promise<ApiResponse<InventoryMovementListResponse>> => {
    return apiClient.wms.get('/inventory-movements', { params });
  },

  createMovement: async (
    data: CreateInventoryMovementRequest
  ): Promise<ApiResponse<InventoryMovement>> => {
    return apiClient.wms.post('/inventory-movements', data);
  },

  getMovement: async (id: string): Promise<ApiResponse<InventoryMovement>> => {
    return apiClient.wms.get(`/inventory-movements/${id}`);
  },

  listByMaterial: async (
    materialId: string,
    params?: Omit<InventoryMovementQueryParams, 'material_id'>
  ): Promise<ApiResponse<InventoryMovementListResponse>> => {
    return apiClient.wms.get('/inventory-movements', {
      params: { ...params, material_id: materialId },
    });
  },

  listByType: async (
    movementType: MovementType,
    params?: Omit<InventoryMovementQueryParams, 'movement_type'>
  ): Promise<ApiResponse<InventoryMovementListResponse>> => {
    return apiClient.wms.get('/inventory-movements', {
      params: { ...params, movement_type: movementType },
    });
  },

  listByReference: async (
    referenceId: string,
    referenceType?: string
  ): Promise<ApiResponse<InventoryMovementListResponse>> => {
    const params: Record<string, string> = { ref_id: referenceId };
    if (referenceType) params.ref_type = referenceType;
    return apiClient.wms.get('/inventory-movements', { params });
  },
};

export default inventoryMovementApi;
