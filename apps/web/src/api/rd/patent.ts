/**
 * RD · 专利 API（svc/rd/src/modules/patent.rs）
 *
 * 路由：
 *   GET    /patents                 列表（search / status / project_id + 分页）
 *   POST   /patents                 新建
 *   GET    /patents/{id}            详情
 *   PUT    /patents/{id}            修改
 *   DELETE /patents/{id}            删除
 *   GET    /patents/project/{pid}   按项目
 *
 * 注意：create 请求体的 created_by 在库侧是 UUID 列（`$13::uuid`），
 * 必须传用户 UUID，不能传用户名，否则插入失败。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface Patent {
  id: string;
  project_id?: string | null;
  name: string;
  patent_number?: string | null;
  application_date?: string | null;
  grant_date?: string | null;
  status: string;
  /** 后端列名 type，JSON 字段名同为 type */
  type?: string | null;
  inventors?: string[];
  assignee?: string | null;
  description?: string | null;
  /** 后端列名 abstract，JSON 字段名同为 abstract */
  abstract?: string | null;
  created_by?: string | null;
  created_at?: string;
  updated_at?: string;
}

export interface CreatePatentRequest {
  name: string;
  patent_number?: string;
  project_id?: string;
  application_date?: string;
  grant_date?: string;
  status: string;
  type?: string;
  inventors?: string[];
  assignee?: string;
  description?: string;
  abstract?: string;
  /** 用户 UUID（库列是 uuid） */
  created_by: string;
}

export interface UpdatePatentRequest {
  name?: string;
  patent_number?: string;
  application_date?: string;
  grant_date?: string;
  status?: string;
  type?: string;
  inventors?: string[];
  assignee?: string;
  description?: string;
  abstract?: string;
}

export interface ListPatentsParams {
  search?: string;
  status?: string;
  project_id?: string;
  page?: number;
  page_size?: number;
}

interface PatentListPayload {
  patents?: Patent[];
  total?: number;
  page?: number;
  page_size?: number;
}

export const patentApi = {
  listPatents: async (
    params?: ListPatentsParams
  ): Promise<ApiResponse<{ items: Patent[]; total: number }>> => {
    const searchParams = new URLSearchParams();
    if (params) {
      Object.entries(params).forEach(([key, value]) => {
        if (value !== undefined && value !== null && value !== '') {
          searchParams.append(key, String(value));
        }
      });
    }
    const qs = searchParams.toString();
    const res = await apiClient.rd.get<PatentListPayload>(`/patents${qs ? `?${qs}` : ''}`);
    return {
      ...res,
      data: {
        items: res.data?.patents ?? [],
        total: res.data?.total ?? 0,
      },
    };
  },

  getPatent: async (id: string): Promise<ApiResponse<Patent>> => {
    return apiClient.rd.get<Patent>(`/patents/${id}`);
  },

  listPatentsByProject: async (projectId: string): Promise<ApiResponse<Patent[]>> => {
    return apiClient.rd.get<Patent[]>(`/patents/project/${projectId}`);
  },

  createPatent: async (data: CreatePatentRequest): Promise<ApiResponse<Patent>> => {
    return apiClient.rd.post<Patent>('/patents', data);
  },

  updatePatent: async (id: string, data: UpdatePatentRequest): Promise<ApiResponse<Patent>> => {
    return apiClient.rd.put<Patent>(`/patents/${id}`, data);
  },

  deletePatent: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.rd.delete<unknown>(`/patents/${id}`);
  },
};

export default patentApi;
