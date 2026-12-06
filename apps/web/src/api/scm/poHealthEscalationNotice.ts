import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改升级台账（/api/scm/purchase-orders/health-actions/escalation-notices，T177）
 *
 * T176 分出了红黄蓝档，但「升级给主管」只是一行建议文案：
 * 谁在什么时候把哪张单升级给了谁、主管认没认，事后一句都查不到。
 * 这里把升级动作落成台账，可筛、可确认、可导出。
 */

export interface EscalationNoticeRow {
  id: string;
  poNo: string;
  tier: string;
  tierLabel: string;
  daysPast?: number | null;
  ownerName?: string | null;
  escalateTo: string;
  channel: string;
  channelLabel: string;
  note?: string | null;
  status: string;
  statusLabel: string;
  ackedAt?: string | null;
  ackedNote?: string | null;
  operatorName?: string | null;
  createdAt?: string | null;
  /** 系统 48 小时未确认自动升级产生的记录 */
  auto?: boolean;
}

export interface EscalationNoticeBoard {
  rows: EscalationNoticeRow[];
  total: number;
  pending: number;
  acked: number;
  today: number;
  red: number;
  /** 本次打开台账时兜底扫描自动升级的条数 */
  autoCreated: number;
  hint: string;
}

export interface RaiseEscalationParams {
  poNos: string[];
  escalateTo?: string;
  channel?: 'in_app' | 'email' | 'meeting';
  note?: string;
}

export interface RaiseEscalationResult {
  created: number;
  skipped: number;
  skippedDetail: string[];
  hint: string;
}

export const poHealthEscalationNoticeApi = {
  list: async (params?: {
    status?: string;
    tier?: string;
    keyword?: string;
  }): Promise<ApiResponse<EscalationNoticeBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/escalation-notices', {
      params,
    });
  },

  raise: async (payload: RaiseEscalationParams): Promise<ApiResponse<RaiseEscalationResult>> => {
    return apiClient.scm.post('/purchase-orders/health-actions/escalation-notices', payload);
  },

  sweep: async (): Promise<ApiResponse<RaiseEscalationResult>> => {
    return apiClient.scm.post('/purchase-orders/health-actions/escalation-notices/sweep');
  },

  ack: async (id: string, note?: string): Promise<ApiResponse<{ hint: string }>> => {
    return apiClient.scm.post(`/purchase-orders/health-actions/escalation-notices/${id}/ack`, {
      note,
    });
  },

  exportCsv: async (params?: {
    status?: string;
    tier?: string;
    keyword?: string;
  }): Promise<Blob> => {
    const res = await apiClient.scm.get(
      '/purchase-orders/health-actions/escalation-notices/export',
      {
        params,
        responseType: 'blob' as never,
      }
    );
    return res as unknown as Blob;
  },
};
