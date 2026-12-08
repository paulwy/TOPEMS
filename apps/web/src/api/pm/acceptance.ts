import apiClient from '../client';
import type {
  AcceptanceItem,
  AcceptancePlan,
  AcceptanceRecord,
  CreateAcceptanceItemInput,
  CreateAcceptancePlanInput,
  CreateAcceptanceRecordInput,
  UpdateAcceptanceItemInput,
  UpdateAcceptancePlanInput,
  UpdateAcceptanceRecordInput,
} from './types';

/**
 * 项目验收（计划 / 条目 / 记录）。
 * 计划状态机：pending→in_progress/cancelled，in_progress→completed/cancelled；completed/cancelled 终态冻结。
 * 记录状态机：pending→passed/failed，failed→pending；passed 终态冻结。
 * 注意：记录只有项目级列表（GET /projects/{id}/acceptance-records），没有按计划列举的端点。
 */
export const acceptanceApi = {
  listPlans: (projectId: string) =>
    apiClient.pm.get<AcceptancePlan[]>(`/projects/${projectId}/acceptance-plans`),
  createPlan: (projectId: string, data: CreateAcceptancePlanInput) =>
    apiClient.pm.post<AcceptancePlan>(`/projects/${projectId}/acceptance-plans`, data),
  getPlan: (id: string) => apiClient.pm.get<AcceptancePlan>(`/acceptance-plans/${id}`),
  updatePlan: (id: string, data: UpdateAcceptancePlanInput) =>
    apiClient.pm.put<AcceptancePlan>(`/acceptance-plans/${id}`, data),

  listItems: (planId: string) =>
    apiClient.pm.get<AcceptanceItem[]>(`/acceptance-plans/${planId}/items`),
  createItem: (planId: string, data: CreateAcceptanceItemInput) =>
    apiClient.pm.post<AcceptanceItem>(`/acceptance-plans/${planId}/items`, data),
  updateItem: (id: string, data: UpdateAcceptanceItemInput) =>
    apiClient.pm.put<AcceptanceItem>(`/acceptance-items/${id}`, data),
  deleteItem: (id: string) => apiClient.pm.delete(`/acceptance-items/${id}`),

  listRecords: (projectId: string) =>
    apiClient.pm.get<AcceptanceRecord[]>(`/projects/${projectId}/acceptance-records`),
  getRecord: (id: string) => apiClient.pm.get<AcceptanceRecord>(`/acceptance-records/${id}`),
  createRecord: (planId: string, data: CreateAcceptanceRecordInput) =>
    apiClient.pm.post<AcceptanceRecord>(`/acceptance-plans/${planId}/records`, data),
  updateRecord: (id: string, data: UpdateAcceptanceRecordInput) =>
    apiClient.pm.put<AcceptanceRecord>(`/acceptance-records/${id}`, data),
};

export default acceptanceApi;
