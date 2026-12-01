import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商冻结与解冻管控（/api/scm/suppliers/freeze-board，T90）
 *
 * 评估分、质量预警都算出来了，但「这家先别下单」以前没有可执行的动作。
 * 这里把冻结落成记录：suspended / blacklist 期间新建采购订单会被后端拦下，
 * caution 只进台账提示、不拦单。
 */

export interface FreezeRow {
  recordId: string;
  supplierId: string;
  supplierNo?: string | null;
  supplierName: string;
  level: string;
  reason?: string | null;
  owner?: string | null;
  frozenAt: string;
  frozenDays: number;
  expectedRelease?: string | null;
  daysToRelease?: number | null;
  longFrozen: boolean;
  inflightOrders: number;
  inflightAmount: number;
  lastOrderDate?: string | null;
  riskLevel?: string | null;
  supplierStatus?: string | null;
  /** T105：manual 人工 / cert_escalation 资质催办超期升级 */
  source?: string | null;
  sourceRef?: string | null;
  /** T107：解冻条件 ready / waiting / overdue */
  openCertRequests: number;
  overdueCertRequests: number;
  releaseState: 'ready' | 'waiting' | 'overdue';
  /** T109：预计解冻日关系 */
  dueState: 'unset' | 'overdue' | 'today' | 'soon' | 'later';
  /** T110：近 30 天这家被拦下的下单次数 */
  blockedLast30: number;
  /** T114：换供回执——最近一次把单转给了谁、转了几单 */
  switchedTo?: string | null;
  switchedOrders: number;
  switchedAt?: string | null;
}

/** T106：解冻前置体检 */
export interface UnfreezeCheck {
  frozen: boolean;
  canRelease: boolean;
  openRequests: number;
  overdueRequests: number;
  earliestDue?: string | null;
  blockers: string[];
  hint: string;
}

export interface FreezeSummary {
  frozen: number;
  caution: number;
  suspended: number;
  blacklist: number;
  inflightOrders: number;
  inflightAmount: number;
  longFrozen: number;
  releasedThisMonth: number;
  readyToRelease: number;
  blockedByCert: number;
  dueOverdue: number;
  dueToday: number;
  longestOverdueDays: number;
}

export interface FreezeBoard {
  summary: FreezeSummary;
  items: FreezeRow[];
}

export interface FreezeRecord {
  id: string;
  supplierId: string;
  supplierName?: string | null;
  action: string;
  level?: string | null;
  reason?: string | null;
  owner?: string | null;
  expectedRelease?: string | null;
  releaseReason?: string | null;
  status: string;
  createdAt?: string | null;
}

export interface FreezeResult {
  record: FreezeRecord;
  supplierStatus: string;
  blocksOrder: boolean;
  inflightOrders: number;
  inflightAmount: number;
}

export interface UnfreezeResult {
  record: FreezeRecord;
  supplierStatus: string;
  frozenDays: number;
}

export interface FreezeHistory {
  supplierId: string;
  supplierName?: string | null;
  currentLevel?: string | null;
  frozen: boolean;
  items: FreezeRecord[];
}

export const supplierFreezeApi = {
  board: async (): Promise<ApiResponse<FreezeBoard>> => {
    return apiClient.scm.get('/suppliers/freeze-board');
  },

  freeze: async (
    supplierId: string,
    payload: {
      level?: string;
      reason: string;
      owner?: string;
      expectedRelease?: string | null;
    }
  ): Promise<ApiResponse<FreezeResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/freeze`, payload);
  },

  unfreeze: async (
    supplierId: string,
    payload?: { reason?: string; owner?: string; waiveReason?: string }
  ): Promise<ApiResponse<UnfreezeResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/unfreeze`, payload ?? {});
  },

  unfreezeCheck: async (supplierId: string): Promise<ApiResponse<UnfreezeCheck>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/unfreeze-check`);
  },

  history: async (supplierId: string): Promise<ApiResponse<FreezeHistory>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/freeze-history`);
  },
};
