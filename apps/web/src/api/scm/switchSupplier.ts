import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 换供候选推荐（T93）
 *
 * 冻结/复盘之后要换供应商，先看「换成谁」：按物料匹配出能接手的候选，
 * 给出覆盖度、价差、交期和综合分；供不齐的物料单独列缺口。
 */

export interface TargetMaterial {
  materialCode: string;
  materialName?: string | null;
  unitPrice?: number | null;
  leadTimeDays?: number | null;
  quotaPercentage?: number | null;
}

export interface SwitchCandidate {
  supplierId: string;
  supplierName?: string | null;
  supplierNo?: string | null;
  supplierStatus?: string | null;
  freezeLevel?: string | null;
  enabled: boolean;
  sharedMaterials: number;
  coveragePct: number;
  avgPrice?: number | null;
  avgLeadDays?: number | null;
  quotaTotal?: number | null;
  priceEdgePct: number;
  leadEdgePct: number;
  /** T112：候选自己近 30 天被拦几次，已计入扣分 */
  blockedLast30: number;
  /** T210：复评定级为 backup 时进入备选池并加分 */
  reviewVerdict?: string | null;
  score: number;
  sharedCodes: string[];
}

export interface SwitchGap {
  materialCode: string;
  materialName?: string | null;
  reason: string;
}

export interface SwitchShortlist {
  id: string;
  targetSupplierId: string;
  targetSupplierName?: string | null;
  sharedMaterials: number;
  coveragePct: number;
  score: number;
  note?: string | null;
  owner?: string | null;
  status: string;
  createdAt?: string | null;
}

/** T112：原供应商的需求压力，决定换供急不急 */
export interface SwitchDemand {
  blockedLast30: number;
  blockedAmount30: number;
  inflightCount: number;
  inflightAmount: number;
  pressure: 'none' | 'watch' | 'high';
  hint: string;
}

export interface SwitchBoard {
  supplierId: string;
  supplierName?: string | null;
  materials: TargetMaterial[];
  candidates: SwitchCandidate[];
  demand: SwitchDemand;
  gaps: SwitchGap[];
  shortlists: SwitchShortlist[];
}

export const switchSupplierApi = {
  board: async (supplierId: string): Promise<ApiResponse<SwitchBoard>> => {
    return apiClient.scm.get(`/suppliers/${supplierId}/switch-candidates`);
  },

  shortlist: async (
    supplierId: string,
    targetSupplierId: string,
    payload: {
      note?: string;
      owner?: string;
      sharedMaterials?: number;
      coveragePct?: number;
      score?: number;
    }
  ): Promise<ApiResponse<{ shortlist: SwitchShortlist }>> => {
    return apiClient.scm.post(
      `/suppliers/${supplierId}/switch-candidates/${targetSupplierId}/shortlist`,
      payload
    );
  },
};
