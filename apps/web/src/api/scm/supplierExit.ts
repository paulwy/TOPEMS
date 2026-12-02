import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商退出交接（T96）
 *
 * 停用/归档前先体检：在途单、待收货预约、未闭环退货、未办结扣款没清干净就不许退。
 */

export interface ExitCheck {
  key: string;
  label: string;
  severity: 'blocker' | 'warning' | 'ok';
  hits: number;
  amount?: number | null;
  detail?: string | null;
}

export interface ExitRecord {
  id: string;
  action: string;
  fromStatus?: string | null;
  toStatus?: string | null;
  blockers: number;
  warnings: number;
  note?: string | null;
  owner?: string | null;
  createdAt?: string | null;
}

export interface ExitReview {
  supplierId: string;
  supplierName?: string | null;
  supplierStatus?: string | null;
  items: ExitCheck[];
  blockerCount: number;
  warningCount: number;
  canExit: boolean;
  inflightAmount: number;
  recentExits: ExitRecord[];
}

export interface ExitResult {
  exitId: string;
  supplierId: string;
  toStatus: string;
  warnings: number;
}

export const supplierExitApi = {
  review: async (supplierId: string): Promise<ApiResponse<ExitReview>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/exit-review`);
  },

  exit: async (
    supplierId: string,
    payload: { action: 'archive' | 'deactivate'; note?: string; owner?: string }
  ): Promise<ApiResponse<ExitResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/exit`, payload);
  },
};
