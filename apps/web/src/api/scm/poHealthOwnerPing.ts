import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 整改提醒定向到人（T189）
 */

export interface PingRow {
  id: string;
  ownerName: string;
  poCount: number;
  poNos: string[];
  message: string;
  status: string;
  statusLabel: string;
  ackedName: string | null;
  ackedAt: string | null;
  ackedNote: string | null;
  createdAt: string;
}

export interface PingCandidate {
  ownerName: string;
  openCount: number;
  nearestDue: string | null;
  poNos: string[];
  preview: string;
}

export interface PingBoard {
  rows: PingRow[];
  pending: number;
  acked: number;
  hint: string;
  candidates: PingCandidate[];
}

export const poHealthOwnerPingApi = {
  board: async (): Promise<ApiResponse<PingBoard>> => {
    return apiClient.scm.get('/purchase-orders/health-owner-pings');
  },
  send: async (
    owners: string[]
  ): Promise<ApiResponse<{ sent: number; skipped: string[] } & Omit<PingBoard, 'candidates'>>> => {
    return apiClient.scm.post('/purchase-orders/health-owner-pings', { owners });
  },
  ack: async (id: string): Promise<ApiResponse<Omit<PingBoard, 'candidates'>>> => {
    return apiClient.scm.post('/purchase-orders/health-owner-pings/ack', { id });
  },
};
