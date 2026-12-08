import apiClient from '../client';
import type {
  CreateSettlementAdjustmentInput,
  CreateSettlementInput,
  CreateSettlementItemInput,
  Settlement,
  SettlementAdjustment,
  SettlementItem,
  UpdateSettlementInput,
  UpdateSettlementItemInput,
} from './types';

/**
 * 项目决算。
 * 写口径：create 的 settlement_code→settlement_no、description→remarks；update 的 actual_amount→amount，
 * status 仅 draft↔pending / rejected→draft；注意后端不接受 approved 回退。
 */
export const settlementApi = {
  list: (projectId: string) => apiClient.pm.get<Settlement[]>(`/projects/${projectId}/settlements`),
  create: (projectId: string, data: CreateSettlementInput) =>
    apiClient.pm.post<Settlement>(`/projects/${projectId}/settlements`, data),
  get: (id: string) => apiClient.pm.get<Settlement>(`/settlements/${id}`),
  update: (id: string, data: UpdateSettlementInput) =>
    apiClient.pm.put<Settlement>(`/settlements/${id}`, data),
  /** 审批：后端仅接受 draft/pending，成功后置 approved 并回写项目 settled_amount；scope pm:settlement:write。 */
  approve: (id: string) => apiClient.pm.post<Settlement>(`/settlements/${id}/approve`),
  items: (settlementId: string) =>
    apiClient.pm.get<SettlementItem[]>(`/settlements/${settlementId}/items`),
  createItem: (settlementId: string, data: CreateSettlementItemInput) =>
    apiClient.pm.post<SettlementItem>(`/settlements/${settlementId}/items`, data),
  updateItem: (id: string, data: UpdateSettlementItemInput) =>
    apiClient.pm.put<SettlementItem>(`/settlement-items/${id}`, data),
  deleteItem: (id: string) => apiClient.pm.delete(`/settlement-items/${id}`),
  adjustments: (settlementId: string) =>
    apiClient.pm.get<SettlementAdjustment[]>(`/settlements/${settlementId}/adjustments`),
  createAdjustment: (settlementId: string, data: CreateSettlementAdjustmentInput) =>
    apiClient.pm.post<SettlementAdjustment>(`/settlements/${settlementId}/adjustments`, data),
};

export default settlementApi;
