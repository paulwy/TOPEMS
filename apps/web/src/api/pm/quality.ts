import apiClient from '../client';
import type { CreateDefectInput, Defect, UpdateDefectInput } from './types';

/**
 * 项目缺陷（pm.defects）。
 * 状态由后端 defect_status 状态机校验：open→in_progress/resolved/closed，
 * in_progress→resolved/closed，resolved→closed，closed 终态。
 * delete 为软删（deleted_at），列表按 deleted_at IS NULL 过滤。
 * 质量检查（quality-checks）单独接入，见 PmQualityPanel 批次。
 */
export const defectApi = {
  list: (projectId: string) => apiClient.pm.get<Defect[]>(`/projects/${projectId}/defects`),
  create: (projectId: string, data: CreateDefectInput) =>
    apiClient.pm.post<Defect>(`/projects/${projectId}/defects`, data),
  get: (id: string) => apiClient.pm.get<Defect>(`/defects/${id}`),
  update: (id: string, data: UpdateDefectInput) => apiClient.pm.put<Defect>(`/defects/${id}`, data),
  remove: (id: string) => apiClient.pm.delete(`/defects/${id}`),
};

export default defectApi;
