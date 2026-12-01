import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商资质到期预警（T95）
 *
 * 营业执照、体系认证、安全生产许可证都有有效期。这里按剩余天数排序，
 * 红/橙/黄三级预警，续证时旧记录保留、新记录接上。
 */

export interface CertRow {
  id: string;
  supplierId: string;
  supplierName?: string | null;
  supplierStatus?: string | null;
  certType: string;
  certName: string;
  certNo?: string | null;
  issuer?: string | null;
  validFrom?: string | null;
  validTo: string;
  daysLeft: number;
  status: string;
  alertLevel?: string | null;
  freezeLevel?: string | null;
  owner?: string | null;
  note?: string | null;
}

export interface NoCertSupplier {
  supplierId: string;
  supplierName?: string | null;
  supplierStatus?: string | null;
  /** T102：这家最近一条在催的资质催办，用于在名单上直接显示"已在催、等到哪天" */
  requestId?: string | null;
  requestOwner?: string | null;
  requestDueDate?: string | null;
  requestOverdueDays: number;
}

export interface CertBoard {
  rows: CertRow[];
  validCount: number;
  expiringCount: number;
  expiredCount: number;
  urgentCount: number;
  missing: NoCertSupplier[];
  /** 未登记资质供应商的真实总数（missing 只带前 30 家做名单） */
  missingTotal: number;
  daysWindow: number;
}

export const supplierCertificateApi = {
  board: async (): Promise<ApiResponse<CertBoard>> => {
    return apiClient.scm.get('/suppliers/certificate-board');
  },

  register: async (
    supplierId: string,
    payload: {
      certType?: string;
      certName?: string;
      certNo?: string;
      issuer?: string;
      validFrom?: string;
      validTo: string;
      owner?: string;
      note?: string;
      supersedesId?: string;
    }
  ): Promise<ApiResponse<{ certificate: CertRow }>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/certificates`, payload);
  },
};
