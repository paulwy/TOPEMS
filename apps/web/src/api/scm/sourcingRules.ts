import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 询价规则（/api/scm/sourcing/rules，T65）
 *
 * 寻源策略里的「询价最少供应商数」以前没有落点：定标时不看报价了几家。
 * 这里把每张询价单的报价家数与最低要求对上，定标环节也按同一口径拦截。
 */

export interface InquiryQuoteRow {
  inquiryId: string;
  inquiryNo: string;
  title: string;
  status: string;
  quoteSuppliers: number;
  minSuppliers: number;
  sufficient: boolean;
  awarded: boolean;
  reason?: string | null;
}

export interface SourcingSummary {
  inquiriesTotal: number;
  sufficient: number;
  insufficient: number;
  missingQuotes: number;
}

export interface SourcingOverview {
  minSuppliersForRfq: number;
  autoConvertRequisition: boolean;
  defaultSourcingMethod: string;
  inquiries: InquiryQuoteRow[];
  summary: SourcingSummary;
}

export const sourcingRules = {
  overview: async (): Promise<ApiResponse<SourcingOverview>> => {
    return apiClient.scm.get('/sourcing/rules/overview');
  },
};
