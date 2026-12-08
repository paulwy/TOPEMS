import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改责任人对账（T186）
 *
 * 按责任人摊开未闭环、超期、已闭环、平均耗时与被催次数。
 */

export interface OwnerRow {
  /** 责任人姓名；没有责任人时为 null。 */
  owner: string | null;
  /** 聚合键：有责任人时为姓名，没有则为 unassigned。 */
  ownerKey: string;
  open: number;
  overdue: number;
  closed: number;
  avgCloseDays: number | null;
  nextDue: string | null;
  reminded: number;
  severity: 'alert' | 'watch' | 'ok';
  hint: string;
}

export interface OwnerLedger {
  rows: OwnerRow[];
  owners: number;
  open: number;
  overdue: number;
  hint: string;
}

export const poHealthOwnerLedgerApi = {
  get: async (): Promise<ApiResponse<OwnerLedger>> => {
    return apiClient.scm.get('/purchase-orders/health-owner-ledger');
  },
};
