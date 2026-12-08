import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 问题复发雷达（T192）
 */

export interface RecurrenceToken {
  flag: string;
  label: string;
  closedCount: number;
  openCount: number;
  recurring: boolean;
  openPos: string[];
  closedPos: string[];
  lastClosedPo: string | null;
  lastClosedOn: string | null;
}

export interface ClosedWithoutNote {
  poNo: string;
  /** 责任人姓名；数据缺失时为 null。 */
  ownerName: string | null;
  closedOn: string | null;
}

export interface SupplierRelapse {
  supplierName: string;
  score: number;
  closedActions: number;
  openActions: number;
  lastClosedOn: string | null;
}

export interface RecurrenceBoard {
  asOf: string;
  actionCount: number;
  tokenCount: number;
  recurringCount: number;
  closedCount: number;
  closedWithoutNote: number;
  severity: string;
  hint: string;
  tokens: RecurrenceToken[];
  noNoteList: ClosedWithoutNote[];
  supplierRelapses: SupplierRelapse[];
  supplierRelapseCount: number;
  supplierReviewExpired: number;
  supplierReviewExpiredNames: string[];
  supplierReviewExpiredMaxDays: number | null;
}

export const poHealthRecurrenceApi = {
  board: async (): Promise<ApiResponse<RecurrenceBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-recurrence');
  },
};
