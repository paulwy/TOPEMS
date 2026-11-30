import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应链配置策略（/api/scm/settings/policy，T62）
 *
 * 四个设置页（寻源策略 / 配额模板 / 采购阈值 / 供应商分级）原来只是把 key-value
 * 写进 module_settings，没有任何业务代码读它。这里改成带校验、带影响面、并在
 * 业务里真正生效的策略接口：采购订单确认会按「需审批阈值」拦截。
 */

export type PolicyScope =
  | 'sourcing_strategy'
  | 'quota_template'
  | 'purchase_threshold'
  | 'supplier_tier';

export interface SourcingPolicy {
  defaultSourcingMethod: string;
  autoConvertRequisition: boolean;
  minSuppliersForRfq: number;
  defaultQuoteValidityDays: number;
}

export interface QuotaPolicy {
  defaultAllocationMethod: string;
  minQuotaPercentage: number;
  autoBalanceQuota: boolean;
}

export interface ThresholdPolicy {
  minPurchaseAmount: number;
  maxAmountPerOrder: number;
  requireApprovalAbove: number;
  autoApproveBelow: number;
}

export interface TierPolicy {
  tierAScoreMin: number;
  tierBScoreMin: number;
  tierCScoreMin: number;
  autoEvaluate: boolean;
  evaluationPeriodDays: number;
}

export interface PolicyImpact {
  ordersTotal: number;
  ordersAboveApproval: number;
  ordersAutoConfirmable: number;
  ordersAboveAmount: number;
  ordersPendingAboveApproval: number;
  suppliersTotal: number;
  evaluatedSuppliers: number;
  tierA: number;
  tierB: number;
  tierC: number;
  tierD: number;
  tierUnrated: number;
  inquiriesTotal: number;
  inquiriesBelowMinSuppliers: number;
  supplierProductsTotal: number;
}

export interface PolicyBundle {
  sourcing: SourcingPolicy;
  quota: QuotaPolicy;
  threshold: ThresholdPolicy;
  tier: TierPolicy;
  impact: PolicyImpact;
  persisted: string[];
}

export interface SupplierTierRow {
  supplierId: string;
  supplierCode?: string | null;
  supplierName: string;
  score?: number | null;
  tier: string;
  evaluationDate?: string | null;
}

export const settingsPolicyApi = {
  get: async (): Promise<ApiResponse<PolicyBundle>> => {
    return apiClient.scm.get('/settings/policy');
  },

  update: async (
    scope: PolicyScope,
    values: Record<string, string>
  ): Promise<ApiResponse<{ scope: string; saved: number; effective: Record<string, string> }>> => {
    return apiClient.scm.put(`/settings/policy/${scope}`, { values });
  },

  supplierTiers: async (): Promise<ApiResponse<SupplierTierRow[]>> => {
    return apiClient.scm.get('/settings/policy/supplier-tiers');
  },
};
