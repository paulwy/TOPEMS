import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 换供执行（T94）
 *
 * 锁定的候选真正接手：在途订单批量转过去，配额一起交接。
 */

export interface PlanOrder {
  id: string;
  poNo: string;
  amount: number;
  status: string;
  orderDate?: string | null;
  expectedDate?: string | null;
}

export interface PlanQuota {
  materialCode: string;
  materialName?: string | null;
  fromQuota: number;
  toQuota: number;
  afterFrom: number;
  afterTo: number;
}

export interface SwitchPlan {
  supplierId: string;
  supplierName?: string | null;
  targetSupplierId: string;
  targetSupplierName?: string | null;
  shortlisted: boolean;
  orders: PlanOrder[];
  openAmount: number;
  quotas: PlanQuota[];
  blockedReason?: string | null;
}

export interface ExecuteResult {
  executionId: string;
  transferredOrders: number;
  transferredAmount: number;
  quotaMaterials: number;
  skippedOrders: string[];
}

/** T113：执行前置体检——候选是否还可用、有没有缺口物料、配额会不会一起动 */
export interface SwitchCheck {
  supplierId: string;
  targetSupplierId: string;
  ready: boolean;
  blockers: string[];
  warnings: string[];
  hint: string;
}

/** T114：换供执行回执 */
export interface ExecutionRow {
  id: string;
  supplierId: string;
  supplierName?: string | null;
  targetSupplierId: string;
  targetSupplierName?: string | null;
  transferredOrders: number;
  transferredAmount: number;
  quotaMaterials: number;
  handoverQuota: boolean;
  note?: string | null;
  owner?: string | null;
  status: string;
  createdAt?: string | null;
  orderNos: string[];
  receipt: string;
}

export interface ExecutionBoard {
  supplierId: string;
  items: ExecutionRow[];
  totalOrders: number;
  totalAmount: number;
  lastAt?: string | null;
}

export const switchExecuteApi = {
  plan: async (supplierId: string, targetId: string): Promise<ApiResponse<SwitchPlan>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/switch-plan/${targetId}`);
  },

  check: async (supplierId: string, targetId: string): Promise<ApiResponse<SwitchCheck>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/switch-check/${targetId}`);
  },

  executions: async (supplierId: string): Promise<ApiResponse<ExecutionBoard>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/switch-executions`);
  },

  execute: async (
    supplierId: string,
    payload: {
      targetSupplierId: string;
      orderIds: string[];
      handoverQuota: boolean;
      note?: string;
      owner?: string;
    }
  ): Promise<ApiResponse<ExecuteResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/switch-executions`, payload);
  },
};
