import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 询价单内快速录入报价（T68）
 *
 * 缺口视图能看到「谁还没报价」，这里给那条缺失的路：按询价行填单价，
 * 一次提交即生成 submitted 报价单，不用绕到「供应商报价」页手工建单。
 */

export interface QuickQuoteLine {
  inquiryItemId: string;
  itemName: string;
  specification?: string | null;
  unit?: string | null;
  quantity: number;
  targetPrice?: number | null;
}

export interface QuickQuoteLineInput {
  inquiryItemId: string;
  unitPrice: number;
  leadTimeDays?: number;
}

export interface QuickQuotePayload {
  supplierId: string;
  items: QuickQuoteLineInput[];
  deliveryDays?: number;
  paymentTerms?: string;
  remarks?: string;
  submit?: boolean;
}

export interface QuickQuoteResult {
  quoteId: string;
  quoteNo: string;
  status: string;
  totalAmount: number;
  lineCount: number;
}

export interface QuoteDetailLine {
  inquiryItemId: string;
  unitPrice: number;
  leadTimeDays?: number | null;
}

export interface QuoteDetail {
  quoteId: string;
  quoteNo: string;
  supplierId: string;
  supplierName?: string | null;
  status: string;
  totalAmount: number;
  deliveryDays?: number | null;
  paymentTerms?: string | null;
  remarks?: string | null;
  items: QuoteDetailLine[];
}

export interface QuoteRevisionResult {
  quoteId: string;
  quoteNo: string;
  status: string;
  totalAmount: number;
  lineCount: number;
}

export const inquiryQuickQuote = {
  lines: async (inquiryId: string): Promise<ApiResponse<QuickQuoteLine[]>> => {
    return apiClient.scm.get(`/sourcing/inquiry-quotes/${inquiryId}/lines`);
  },
  create: async (
    inquiryId: string,
    payload: QuickQuotePayload
  ): Promise<ApiResponse<QuickQuoteResult>> => {
    return apiClient.scm.post(`/sourcing/inquiry-quotes/${inquiryId}/quick-quote`, payload);
  },
  detail: async (inquiryId: string, quoteId: string): Promise<ApiResponse<QuoteDetail>> => {
    return apiClient.scm.get(`/sourcing/inquiry-quotes/${inquiryId}/quotes/${quoteId}`);
  },
  replace: async (
    inquiryId: string,
    quoteId: string,
    payload: Omit<QuickQuotePayload, 'supplierId' | 'submit'>
  ): Promise<ApiResponse<QuoteRevisionResult>> => {
    return apiClient.scm.post(
      `/sourcing/inquiry-quotes/${inquiryId}/quotes/${quoteId}/replace`,
      payload
    );
  },
  withdraw: async (
    inquiryId: string,
    quoteId: string
  ): Promise<ApiResponse<QuoteRevisionResult>> => {
    return apiClient.scm.post(
      `/sourcing/inquiry-quotes/${inquiryId}/quotes/${quoteId}/withdraw`,
      {}
    );
  },
};
