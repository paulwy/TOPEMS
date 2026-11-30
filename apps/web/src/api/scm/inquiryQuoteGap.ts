import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 询价报价缺口（/api/scm/sourcing/inquiry-quotes/{id}/gap，T67）
 *
 * T65 让定标按最低供应商数拦截之后，这张单还差谁、能补邀谁，需要一处能回答。
 */

export interface GapInvited {
  supplierId: string;
  supplierName: string;
  invitationStatus: string;
  submitted: boolean;
}

export interface GapCandidate {
  supplierId: string;
  supplierName: string;
  supplierCode?: string | null;
  hasQuoteHistory: boolean;
}

export interface QuoteGap {
  inquiryId: string;
  inquiryNo: string;
  title: string;
  status: string;
  minSuppliers: number;
  submittedSuppliers: number;
  missing: number;
  invited: GapInvited[];
  candidates: GapCandidate[];
}

export const inquiryQuoteGap = {
  get: async (inquiryId: string): Promise<ApiResponse<QuoteGap>> => {
    return apiClient.scm.get(`/sourcing/inquiry-quotes/${inquiryId}/gap`);
  },
};
