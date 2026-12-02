import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商 360 画像（T98）
 *
 * 冻结、黑名单、证照、在途、退货扣款、换供各自有台账，但没人拼起来看。
 * 这里聚成一张表，并给"先做什么"的动作建议。
 */

export interface ProfileAction {
  key: string;
  title: string;
  why: string;
  severity: 'high' | 'medium' | 'low';
  entry: string;
  /** 下一步该打开的面板：certificate / freeze / blacklist / returns / evaluation / products / orders */
  target: string;
}

export interface ScaleBlock {
  materialCount: number;
  totalQuota: number;
  avgPrice: number;
}

export interface DeliveryBlock {
  orders180d: number;
  amount180d: number;
  deliveredOrders: number;
  onTimeRate?: number | null;
  avgDelayDays?: number | null;
  inflightCount: number;
  inflightAmount: number;
}

export interface QualityBlock {
  inspections180d: number;
  failedBatches: number;
  defectRate?: number | null;
  returns180d: number;
  openReturns: number;
  pendingClaim: number;
}

export interface RiskBlock {
  blacklisted: boolean;
  blacklistSeverity?: string | null;
  frozen: boolean;
  certsTotal: number;
  certsValid: number;
  certsExpiring: number;
  certsExpired: number;
  shortlistedSwitch: number;
  exitRecords: number;
  /** T103：在催的资质条数 */
  openRequests: number;
  /** T103：其中已过期望回传日的 */
  overdueRequests: number;
  maxOverdueDays: number;
  /** T111：近 30 天因冻结/拉黑被拦下的下单次数 */
  blockedLast30: number;
}

export interface Profile360 {
  supplierId: string;
  supplierNo?: string | null;
  supplierName?: string | null;
  status?: string | null;
  category?: string | null;
  level?: string | null;
  creditRating?: string | null;
  riskLevel?: string | null;
  leadTimeDays?: number | null;
  joinedAt?: string | null;
  score: number;
  grade: 'healthy' | 'watch' | 'risk' | 'unknown';
  verdict: string;
  scale: ScaleBlock;
  delivery: DeliveryBlock;
  quality: QualityBlock;
  risk: RiskBlock;
  actions: ProfileAction[];
}

export const supplierProfileApi = {
  profile360: async (supplierId: string): Promise<ApiResponse<Profile360>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/profile-360`);
  },
};
