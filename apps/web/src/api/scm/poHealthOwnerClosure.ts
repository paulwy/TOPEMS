import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改闭环率按责任人聚合（/api/scm/purchase-orders/health-actions/owners，T175）
 *
 * 闭环率只有一个总数时，主管看板上写着 5.6%，却不知道该催谁。
 * 这里按责任人拆开：应闭环、已闭环、逾期未闭环、平均关闭天数，未指派的单单独成桶。
 */

export interface OwnerRow {
  /** 责任人姓名；没有责任人时为 null。 */
  owner: string | null;
  /** 聚合键：有责任人时为姓名，没有则为 unassigned。 */
  ownerKey: string;
  total: number;
  closed: number;
  notified: number;
  open: number;
  overdue: number;
  highUnclosed: number;
  closureRate: number;
  avgCloseDays?: number | null;
  poNos: string[];
  hint: string;
}

export interface OwnerBoard {
  rows: OwnerRow[];
  owners: number;
  total: number;
  closed: number;
  overdue: number;
  unassigned: number;
  closureRate: number;
  hint: string;
}

export const poHealthOwnerClosureApi = {
  board: async (): Promise<ApiResponse<OwnerBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/owners');
  },
};
