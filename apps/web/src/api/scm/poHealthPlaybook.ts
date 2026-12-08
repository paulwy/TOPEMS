import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改复盘知识库（T197）
 */

export interface PlaybookSample {
  poNo: string;
  /** 责任人姓名；数据缺失时为 null。 */
  ownerName: string | null;
  note: string;
  closedOn: string | null;
}

export interface PlaybookCard {
  flag: string;
  label: string;
  closedCount: number;
  openCount: number;
  recurring: boolean;
  avgCloseDays: number | null;
  tip: string;
  samples: PlaybookSample[];
  lastClosedOn: string | null;
}

export interface PlaybookBoard {
  asOf: string;
  actionCount: number;
  cardCount: number;
  recurringCount: number;
  closedCount: number;
  documentedCount: number;
  documentedRate: number;
  severity: string;
  hint: string;
  cards: PlaybookCard[];
}

export const poHealthPlaybookApi = {
  board: async (): Promise<ApiResponse<PlaybookBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-playbooks');
  },
};
