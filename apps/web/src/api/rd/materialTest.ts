/**
 * RD · 材料试验 API（svc/rd/src/modules/material.rs）
 *
 * 路由：
 *   GET    /material-tests                     列表（分页 + project_id / search）
 *   POST   /material-tests                     新建
 *   GET    /material-tests/{id}                详情
 *   PUT    /material-tests/{id}                修改
 *   DELETE /material-tests/{id}                删除
 *   GET    /material-tests/project/{pid}       按项目
 *   GET    /material-tests/experiment/{eid}    按实验
 *
 * 请求体注意：
 * - `tested_by` 库侧是 uuid（`$9::uuid`）且不能为空字符串，必须传用户 UUID；
 * - `test_results` 是 JSONB，类型 `serde_json::Value`，必须传对象（不能传字符串）。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export type MaterialTestResults = Record<string, unknown>;

export interface MaterialTest {
  id: string;
  project_id?: string | null;
  experiment_id?: string | null;
  material_name: string;
  supplier?: string | null;
  batch_number?: string | null;
  test_results?: MaterialTestResults | null;
  conclusion?: string | null;
  tested_by?: string | null;
  tested_at?: string;
  created_at?: string;
}

export interface CreateMaterialTestRequest {
  project_id?: string;
  experiment_id?: string;
  material_name: string;
  supplier?: string;
  batch_number?: string;
  test_results: MaterialTestResults;
  conclusion?: string;
  /** 用户 UUID（库列是 uuid，且不能为空） */
  tested_by: string;
}

export interface UpdateMaterialTestRequest {
  material_name?: string;
  supplier?: string;
  batch_number?: string;
  test_results?: MaterialTestResults;
  conclusion?: string;
}

export interface ListMaterialTestsParams {
  search?: string;
  project_id?: string;
  page?: number;
  page_size?: number;
}

interface MaterialTestListPayload {
  material_tests?: MaterialTest[];
  total?: number;
  page?: number;
  page_size?: number;
}

export const materialTestApi = {
  list: async (
    params?: ListMaterialTestsParams
  ): Promise<ApiResponse<{ items: MaterialTest[]; total: number }>> => {
    const searchParams = new URLSearchParams();
    if (params) {
      Object.entries(params).forEach(([key, value]) => {
        if (value !== undefined && value !== null && value !== '') {
          searchParams.append(key, String(value));
        }
      });
    }
    const qs = searchParams.toString();
    const res = await apiClient.rd.get<MaterialTestListPayload>(
      `/material-tests${qs ? `?${qs}` : ''}`
    );
    return {
      ...res,
      data: {
        items: res.data?.material_tests ?? [],
        total: res.data?.total ?? 0,
      },
    };
  },

  get: async (id: string): Promise<ApiResponse<MaterialTest>> =>
    apiClient.rd.get<MaterialTest>(`/material-tests/${id}`),

  listByProject: async (projectId: string): Promise<ApiResponse<MaterialTest[]>> =>
    apiClient.rd.get<MaterialTest[]>(`/material-tests/project/${projectId}`),

  listByExperiment: async (experimentId: string): Promise<ApiResponse<MaterialTest[]>> =>
    apiClient.rd.get<MaterialTest[]>(`/material-tests/experiment/${experimentId}`),

  create: async (data: CreateMaterialTestRequest): Promise<ApiResponse<MaterialTest>> =>
    apiClient.rd.post<MaterialTest>('/material-tests', data),

  update: async (id: string, data: UpdateMaterialTestRequest): Promise<ApiResponse<MaterialTest>> =>
    apiClient.rd.put<MaterialTest>(`/material-tests/${id}`, data),

  delete: async (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.rd.delete<unknown>(`/material-tests/${id}`),
};

export default materialTestApi;
