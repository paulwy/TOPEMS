import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 供应商资质催办（T102）
 *
 * "30 家一条资质都没登记"只是一个数：谁在催、催到哪天、催了几回没回音，
 * 原来全在采购的聊天记录里。这里把它变成可查、可分派的待办。
 */

export interface CertRequest {
  id: string;
  supplierId: string;
  supplierNo?: string | null;
  supplierName?: string | null;
  certType: string;
  certName: string;
  owner?: string | null;
  dueDate?: string | null;
  daysLeft?: number | null;
  overdueDays: number;
  status: string;
  note?: string | null;
  requestedAt: string;
  closedAt?: string | null;
  closeNote?: string | null;
  certificateId?: string | null;
}

export interface CertRequestBoard {
  items: CertRequest[];
  openCount: number;
  overdueCount: number;
  doneCount: number;
  dueDays: number;
}

export interface CreateCertRequestResult {
  id: string;
  supplierId: string;
  certType: string;
  dueDate?: string | null;
  reused: boolean;
}

export const supplierCertificateRequestApi = {
  board: async (status?: string): Promise<ApiResponse<CertRequestBoard>> => {
    return apiClient.scm.get('/suppliers/certificate-requests', {
      params: status ? { status } : undefined,
    });
  },

  create: async (
    supplierId: string,
    payload: {
      certType?: string;
      certName?: string;
      owner?: string;
      dueDate?: string;
      note?: string;
    }
  ): Promise<ApiResponse<CreateCertRequestResult>> => {
    return apiClient.scm.post(`/suppliers/${supplierId}/certificate-requests`, payload);
  },

  close: async (
    requestId: string,
    payload: { status: 'done' | 'waived'; note?: string; certificateId?: string }
  ): Promise<ApiResponse<CertRequest>> => {
    return apiClient.scm.post(`/suppliers/certificate-requests/${requestId}/close`, payload);
  },
};
