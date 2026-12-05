import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 升级记录的供应商维度汇总（T180）
 *
 * 台账是按「次」看的，看不出哪家供应商在反复拖单。这里按供应商聚合：
 * 被升级几次、同一单重复升几次、还有几次没人认、确认平均要多久。
 */

export interface EscalationSupplierRow {
  supplierName: string;
  notices: number;
  pos: number;
  repeatExtra: number;
  pending: number;
  acked: number;
  auto: number;
  red: number;
  daysPastMax?: number | null;
  avgAckHours?: number | null;
  lastAt?: string | null;
  risk: string;
  riskLabel: string;
}

export interface EscalationSupplierBoard {
  rows: EscalationSupplierRow[];
  totalSuppliers: number;
  totalNotices: number;
  pending: number;
  auto: number;
  avgAckHours?: number | null;
  worstSupplier?: string | null;
  hint: string;
}

export const poHealthEscalationSupplierApi = {
  list: async (params?: {
    only_risk?: boolean;
  }): Promise<ApiResponse<EscalationSupplierBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/escalation-suppliers', {
      params,
    });
  },
};
