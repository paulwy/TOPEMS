import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改时间线（/api/scm/purchase-orders/health-actions/timeline，T178）
 *
 * 处置、催办、复核、升级散在四张表里，各自都能查，但拼不出「这单到底被追了几轮」。
 * 这里按单号拉成一条按时间倒序的事件流，末尾补一条「当前」体检结果。
 */

export type TimelineTone = 'info' | 'success' | 'warning' | 'error';

export interface TimelineEvent {
  kind: string;
  kindLabel: string;
  at?: string | null;
  title: string;
  detail?: string | null;
  operator?: string | null;
  flags: string[];
  tone: TimelineTone;
}

export interface PoHealthTimeline {
  poNo: string;
  supplierName?: string | null;
  riskScore: number;
  status: string;
  statusLabel: string;
  ownerName?: string | null;
  dueDate?: string | null;
  daysPast?: number | null;
  tier: string;
  tierLabel: string;
  flagsNow: string[];
  events: TimelineEvent[];
  hint: string;
}

export const poHealthTimelineApi = {
  get: async (poNo: string): Promise<ApiResponse<PoHealthTimeline>> => {
    return apiClient.scm.get('/purchase-orders/health-actions/timeline', {
      params: { po_no: poNo },
    });
  },
};
