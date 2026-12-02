import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 审批后自动转单预检（/api/scm/sourcing/requisition-convert/preview，T66）
 *
 * 寻源策略的「审批通过后自动转采购订单」开关会影响哪些申请：可直接转的、
 * 缺供应商转不了的、已经转过的，逐单列出，开关不再是盲开。
 */

export interface ConvertCandidate {
  requisitionId: string;
  requisitionNo: string;
  title: string;
  totalAmount?: number | null;
  state: 'convertible' | 'missing_supplier' | 'converted' | string;
  reason?: string | null;
}

export interface ConvertPreviewSummary {
  convertible: number;
  missingSupplier: number;
  converted: number;
}

export interface ConvertPreview {
  autoConvertEnabled: boolean;
  summary: ConvertPreviewSummary;
  candidates: ConvertCandidate[];
}

export const requisitionAutoConvert = {
  preview: async (): Promise<ApiResponse<ConvertPreview>> => {
    return apiClient.scm.get('/sourcing/requisition-convert/preview');
  },
};
