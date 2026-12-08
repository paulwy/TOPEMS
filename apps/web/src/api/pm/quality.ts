import apiClient from '../client';
import type {
  CreateDefectInput,
  CreateQualityCheckInput,
  Defect,
  QualityCheck,
  UpdateDefectInput,
  UpdateQualityCheckInput,
} from './types';

/**
 * 项目缺陷（pm.defects）。
 * 状态由后端 defect_status 状态机校验：open→in_progress/resolved/closed，
 * in_progress→resolved/closed，resolved→closed，closed 终态。
 * delete 为软删（deleted_at），列表按 deleted_at IS NULL 过滤。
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

/**
 * 项目质量检查（pm.quality_checks）。
 * create 的 check_criteria 落 issues、created_by 落 checker，result/status 初始 pending；
 * update 可写 result（2026-12 补字段）与 status（后端无枚举校验，按 create 默认值约定四态）。
 */
export const qualityCheckApi = {
  list: (projectId: string) =>
    apiClient.pm.get<QualityCheck[]>(`/projects/${projectId}/quality-checks`),
  create: (projectId: string, data: CreateQualityCheckInput) =>
    apiClient.pm.post<QualityCheck>(`/projects/${projectId}/quality-checks`, data),
  get: (id: string) => apiClient.pm.get<QualityCheck>(`/quality-checks/${id}`),
  update: (id: string, data: UpdateQualityCheckInput) =>
    apiClient.pm.put<QualityCheck>(`/quality-checks/${id}`, data),
};
