import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 询价落地漏斗（/api/scm/sourcing/inquiry-funnel，T137）
 *
 * 询价链路每一步都有人做，却没人看整条链：库里就有「已经定标、一张采购单都没出」的询价，
 * 前面的邀请、报价、定标全白做。这里把每份询价卡在哪一档摆出来，已定标的直接批量转成采购单。
 */
export type FunnelStage =
  | 'draft'
  | 'awaitingQuotes'
  | 'readyToAward'
  | 'awardedNoOrder'
  | 'ordered'
  | 'closedNoAward'
  | 'cancelled';

export interface FunnelRow {
  inquiryId: string;
  inquiryNo: string;
  title: string;
  status: string;
  stage: FunnelStage;
  stuck: boolean;
  deadline?: string | null;
  daysLeft?: number | null;
  itemCount: number;
  invited: number;
  quotes: number;
  submitted: number;
  lowestAmount?: number | null;
  lowestSupplier?: string | null;
  awardedSupplier?: string | null;
  orders: number;
  orderNo?: string | null;
  hint: string;
}

export interface FunnelBoard {
  rows: FunnelRow[];
  total: number;
  stuck: number;
  awaitingQuotes: number;
  readyToAward: number;
  awardedNoOrder: number;
  awardedAmount: number;
  hint: string;
}

export interface CreateOrderResult {
  inquiryId: string;
  inquiryNo: string;
  ok: boolean;
  orderId?: string | null;
  orderNo?: string | null;
  supplierName?: string | null;
  itemCount: number;
  totalAmount: number;
  reason: string;
}

export interface CreateOrdersSummary {
  requested: number;
  created: number;
  skipped: number;
  dryRun: boolean;
  results: CreateOrderResult[];
  hint: string;
}

export const inquiryFunnelApi = {
  board(only?: 'stuck' | 'all'): Promise<ApiResponse<FunnelBoard>> {
    const suffix = only ? `?only=${only}` : '';
    return apiClient.scm.get<FunnelBoard>(`/sourcing/inquiry-funnel${suffix}`);
  },
  createOrders(payload: {
    inquiryIds?: string[];
    dryRun?: boolean;
  }): Promise<ApiResponse<CreateOrdersSummary>> {
    return apiClient.scm.post<CreateOrdersSummary>(
      '/sourcing/inquiry-funnel/create-orders',
      payload
    );
  },
};
