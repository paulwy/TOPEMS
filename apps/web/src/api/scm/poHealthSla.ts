import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改处置 SLA 看板（T181）
 *
 * 前面的模块都在数「发生了多少次」，这里回答「处理得够不够快」：
 * 登记后多久有人动（≤24h 达标）、闭环平均几天（≤3 天达标）、超承诺日未闭环压在谁手上。
 */

export interface SlaOwnerRow {
  /** 责任人姓名；没有责任人时为 null。 */
  owner: string | null;
  /** 聚合键：有责任人时为姓名，没有则为 unassigned。 */
  ownerKey: string;
  orders: number;
  open: number;
  closed: number;
  overdueOpen: number;
  overdueRate: number;
  avgRespondHours?: number | null;
  avgCloseDays?: number | null;
  respondOk: boolean;
  closeOk: boolean;
  status: string;
  statusLabel: string;
}

export interface SlaBoard {
  rows: SlaOwnerRow[];
  owners: number;
  orders: number;
  open: number;
  overdueOpen: number;
  avgRespondHours?: number | null;
  avgCloseDays?: number | null;
  behind: number;
  hint: string;
}

export const poHealthSlaApi = {
  list: async (params?: { behind_only?: boolean }): Promise<ApiResponse<SlaBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/sla', { params });
  },
};
