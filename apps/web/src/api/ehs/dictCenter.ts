import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 统一字典类型（后端 /api/ehs/dicts/{kind} 的 kind 白名单）。 */
export type EhsDictKind = 'monitor-types' | 'regulation-categories' | 'plan-categories';

/** 字典项（三张字典共用同一列形状）。 */
export interface EhsDictItem {
  id: string;
  code: string;
  name: string;
  description?: string | null;
  sort_order: number;
  status: 'active' | 'inactive';
  created_at?: string | null;
  updated_at?: string | null;
}

export interface EhsDictItemPayload {
  code?: string;
  name?: string;
  description?: string | null;
  sort_order?: number;
  status?: string;
}

export interface EhsDictMeta {
  kind: EhsDictKind;
  label: string;
  table: string;
}

export const dictCenterApi = {
  listKinds: async (): Promise<ApiResponse<EhsDictMeta[]>> => {
    return apiClient.ehs.get<EhsDictMeta[]>('/dicts');
  },

  list: async (kind: EhsDictKind): Promise<ApiResponse<EhsDictItem[]>> => {
    return apiClient.ehs.get<EhsDictItem[]>(`/dicts/${kind}`);
  },

  create: async (
    kind: EhsDictKind,
    data: EhsDictItemPayload
  ): Promise<ApiResponse<EhsDictItem>> => {
    return apiClient.ehs.post<EhsDictItem>(`/dicts/${kind}`, data);
  },

  update: async (
    kind: EhsDictKind,
    id: string,
    data: EhsDictItemPayload
  ): Promise<ApiResponse<EhsDictItem>> => {
    return apiClient.ehs.put<EhsDictItem>(`/dicts/${kind}/${id}`, data);
  },

  remove: async (kind: EhsDictKind, id: string): Promise<ApiResponse<null>> => {
    return apiClient.ehs.delete<null>(`/dicts/${kind}/${id}`);
  },
};

export default dictCenterApi;
