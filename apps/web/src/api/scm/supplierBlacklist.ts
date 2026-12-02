import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商黑名单与恢复（T97）
 *
 * 冻结是临时的、退出是终局的，中间这层"明确禁止合作"以前没有记录：
 * 拉了黑下单入口照样放行。这里补上台账 + 下单拦截 + 解除留痕。
 */

export type BlacklistSeverity = 'hard' | 'soft';
export type BlacklistStatus = 'active' | 'released' | 'expired';

export interface BlacklistEntry {
  id: string;
  supplierId: string;
  supplierNo?: string | null;
  supplierName?: string | null;
  category: string;
  severity: BlacklistSeverity;
  reason?: string | null;
  status: BlacklistStatus;
  effectiveFrom?: string | null;
  effectiveTo?: string | null;
  daysLeft?: number | null;
  needsReview: boolean;
  blocking: boolean;
  releasedAt?: string | null;
  releasedBy?: string | null;
  releaseReason?: string | null;
  createdAt?: string | null;
}

export interface BlacklistSummary {
  active: number;
  hard: number;
  soft: number;
  released: number;
  expiring: number;
}

export interface BlacklistBoard {
  items: BlacklistEntry[];
  summary: BlacklistSummary;
}

export interface EvidenceItem {
  key: string;
  label: string;
  value: number;
  available: boolean;
  unit: string;
  level: 'ok' | 'warn' | 'bad';
  detail?: string | null;
}

export interface BlacklistPrecheck {
  supplierId: string;
  supplierNo?: string | null;
  supplierName?: string | null;
  supplierStatus?: string | null;
  alreadyBlocked: boolean;
  activeEntry?: BlacklistEntry | null;
  evidence: EvidenceItem[];
  suggestedSeverity: BlacklistSeverity;
  suggestedCategory: string;
}

export interface BlacklistCreateResult {
  id: string;
  supplierId: string;
  severity: BlacklistSeverity;
  effectiveTo?: string | null;
}

export interface BlacklistReleaseResult {
  id: string;
  supplierStatus: string;
  remainingActive: number;
}

export const supplierBlacklistApi = {
  board: async (params?: {
    keyword?: string;
    status?: string;
  }): Promise<ApiResponse<BlacklistBoard>> => {
    return apiClient.scm.get('/suppliers/blacklist-board', { params });
  },

  precheck: async (supplierId: string): Promise<ApiResponse<BlacklistPrecheck>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/blacklist-precheck`);
  },

  create: async (
    supplierId: string,
    payload: {
      category: string;
      severity: BlacklistSeverity;
      reason: string;
      effectiveTo?: string;
      owner?: string;
    }
  ): Promise<ApiResponse<BlacklistCreateResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/blacklist`, payload);
  },

  release: async (
    supplierId: string,
    recordId: string,
    payload: { reason?: string; owner?: string }
  ): Promise<ApiResponse<BlacklistReleaseResult>> => {
    return apiClient.scm.post(
      `/suppliers/${supplierId}/blacklist/${recordId}/release`,
      payload
    );
  },
};
