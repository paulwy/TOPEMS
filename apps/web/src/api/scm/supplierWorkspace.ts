import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商工作台明细（T100）
 *
 * 画像只给数字，这里给"到底是哪几笔"。
 */

export interface WorkspaceOrderLine {
  poNo?: string | null;
  orderDate?: string | null;
  expectedDate?: string | null;
  totalAmount: number;
  status?: string | null;
  daysLeft?: number | null;
}

export interface WorkspaceReturnLine {
  returnNumber?: string | null;
  materialCode?: string | null;
  materialName?: string | null;
  returnQuantity: number;
  reason?: string | null;
  status?: string | null;
  created_at?: string | null;
}

export interface WorkspaceCertLine {
  certName?: string | null;
  certNo?: string | null;
  validTo?: string | null;
  daysLeft?: number | null;
  status?: string | null;
}

export interface WorkspaceClaimLine {
  followupNumber?: string | null;
  returnNumber?: string | null;
  followupType?: string | null;
  amount: number;
  status?: string | null;
  created_at?: string | null;
}

export interface WorkspaceCertRequestLine {
  requestId: string;
  certType?: string | null;
  certName?: string | null;
  owner?: string | null;
  dueDate?: string | null;
  daysLeft?: number | null;
  overdueDays: number;
}

export interface SupplierWorkspace {
  supplierId: string;
  supplierNo?: string | null;
  supplierName?: string | null;
  status?: string | null;
  inflightOrders: WorkspaceOrderLine[];
  openReturns: WorkspaceReturnLine[];
  certificates: WorkspaceCertLine[];
  claims: WorkspaceClaimLine[];
  certRequests: WorkspaceCertRequestLine[];
}

export const supplierWorkspaceApi = {
  get: async (supplierId: string): Promise<ApiResponse<SupplierWorkspace>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/workspace`);
  },
};
