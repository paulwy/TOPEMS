import apiClient from '../client';
import type { Settlement, SettlementAdjustment, SettlementItem } from './types';

/**
 * 项目决算（读接口）。
 * 写接口在 S2 批次接入；后端 DTO 字段名与响应体不同，写时注意 settlement_code/actual_amount。
 */
export const settlementApi = {
  list: (projectId: string) => apiClient.pm.get<Settlement[]>(`/projects/${projectId}/settlements`),
  get: (id: string) => apiClient.pm.get<Settlement>(`/settlements/${id}`),
  items: (settlementId: string) =>
    apiClient.pm.get<SettlementItem[]>(`/settlements/${settlementId}/items`),
  adjustments: (settlementId: string) =>
    apiClient.pm.get<SettlementAdjustment[]>(`/settlements/${settlementId}/adjustments`),
};

export default settlementApi;
