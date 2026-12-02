import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商准入 → 供应商档案（/api/scm/supplier-onboarding，T61）
 *
 * 准入页原来的「激活供应商」只把准入单状态改成 active，`scm.suppliers` 里不会多出
 * 供应商 —— 准入走完采购下单选不到这家，等于白走。这三个端点把最后一环接上：
 * 看漏斗 → 看建档预览（含同名/同税号冲突）→ 真正建档案或关联已有。
 */

export interface PendingProfileItem {
  id: string;
  admissionNo: string;
  supplierName: string;
  status: string;
  supplierCategory?: string | null;
  applicant?: string | null;
  approvedAt?: string | null;
  waitingDays: number;
}

export interface OnboardingOverview {
  total: number;
  draft: number;
  pending: number;
  approved: number;
  rejected: number;
  active: number;
  awaitingProfile: number;
  materialized: number;
  materializationRate: number;
  recent: PendingProfileItem[];
}

export interface AdmissionView {
  id: string;
  admissionNo: string;
  supplierName: string;
  shortName?: string | null;
  contactPerson?: string | null;
  contactPhone?: string | null;
  contactEmail?: string | null;
  address?: string | null;
  taxRegistration?: string | null;
  businessLicense?: string | null;
  legalRepresentative?: string | null;
  supplierCategory?: string | null;
  riskLevel?: string | null;
  status: string;
  applicant?: string | null;
  approvedAt?: string | null;
  remarks?: string | null;
}

export interface ProposedSupplier {
  code: string;
  name: string;
  legalName?: string | null;
  category?: string | null;
  status: string;
  riskLevel: string;
  taxId?: string | null;
  address?: string | null;
  contactPerson?: string | null;
  phone?: string | null;
  email?: string | null;
  remarks?: string | null;
}

export interface LinkedSupplier {
  id: string;
  code?: string | null;
  name: string;
  status: string;
}

export interface SupplierConflict {
  supplierId: string;
  supplierCode?: string | null;
  supplierName: string;
  reason: string;
}

export interface OnboardingProfile {
  admission: AdmissionView;
  proposed: ProposedSupplier;
  alreadyMaterialized: boolean;
  supplier?: LinkedSupplier | null;
  conflicts: SupplierConflict[];
  canMaterialize: boolean;
  blockReason?: string | null;
}

export interface MaterializeResult {
  created: boolean;
  linkedExisting: boolean;
  admissionId: string;
  admissionNo: string;
  supplier: LinkedSupplier;
  message: string;
}

export const supplierOnboardingApi = {
  overview: async (): Promise<ApiResponse<OnboardingOverview>> => {
    return apiClient.scm.get('/supplier-onboarding/overview');
  },

  profile: async (admissionId: string): Promise<ApiResponse<OnboardingProfile>> => {
    return apiClient.scm.get(`/supplier-onboarding/${admissionId}/profile`);
  },

  materialize: async (
    admissionId: string,
    payload?: {
      existingSupplierId?: string;
      code?: string;
      level?: string;
      remarks?: string;
    }
  ): Promise<ApiResponse<MaterializeResult>> => {
    return apiClient.scm.post(`/supplier-onboarding/${admissionId}/materialize`, payload ?? {});
  },
};
