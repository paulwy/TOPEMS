import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改逾期预警分级（/api/scm/purchase-orders/health-actions/escalation，T176）
 *
 * 「逾期」原来只是布尔值，逾期 1 天和逾期 20 天长得一样。
 * 这里按逾期天数分档（红 ≥8 天 / 黄 1–7 天 / 蓝 临期 / 无承诺日），
 * 并给出失控红线日（承诺日 + 14 天）与距红线天数，催办按严重程度排序。
 */

export type EscalationTier = 'red' | 'yellow' | 'blue' | 'normal' | 'none';

export interface EscalationRow {
  poNo: string;
  supplierName?: string | null;
  totalAmount: number;
  riskScore: number;
  risk: string;
  ownerName?: string | null;
  status: string;
  statusLabel: string;
  dueDate?: string | null;
  daysPast?: number | null;
  tier: EscalationTier;
  tierLabel: string;
  flagLabels: string[];
  redlineDate?: string | null;
  daysToRedline?: number | null;
  advice: string;
}

export interface EscalationBoard {
  rows: EscalationRow[];
  total: number;
  red: number;
  yellow: number;
  blue: number;
  none: number;
  alertedOnly: boolean;
  hint: string;
}

export const poHealthEscalationApi = {
  board: async (alertedOnly = true): Promise<ApiResponse<EscalationBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/escalation', {
      params: { alertedOnly },
    });
  },
};
