import apiClient from '../client';
import type { ListParams } from './types';

/** 流程设置条目（后端 `flow.core_flow_settings`，值为任意 jsonb）。 */
export interface WorkflowSettingItem {
  id: string;
  key: string;
  value: unknown;
  description?: string | null;
  updated_by?: string | null;
  created_at?: string | null;
  updated_at?: string | null;
}

export interface WorkflowSettingList {
  items: WorkflowSettingItem[];
  total: number;
}

/**
 * 批量写入入参。后端两种形态都接受：
 * `{ settings: { key: value } }` 或 `{ items: [{ key, value }] }`。
 */
export type BatchUpdateSettingsPayload =
  { settings: Record<string, unknown> } | { items: { key: string; value: unknown }[] };

export const settingApi = {
  listSettings: (params?: ListParams) => {
    return apiClient.workflow.get<WorkflowSettingList>('/settings', { params });
  },

  getSetting: (id: string) => {
    return apiClient.workflow.get<WorkflowSettingItem>(`/settings/${id}`);
  },

  updateSetting: (id: string, data: { value?: unknown; description?: string }) => {
    return apiClient.workflow.put<WorkflowSettingItem>(`/settings/${id}`, data);
  },

  getSettingByKey: (key: string) => {
    return apiClient.workflow.get<WorkflowSettingItem>(`/settings/key/${encodeURIComponent(key)}`);
  },

  batchUpdateSettings: (data: BatchUpdateSettingsPayload) => {
    return apiClient.workflow.post<{ items: WorkflowSettingItem[]; total: number }>(
      '/settings/batch',
      data
    );
  },

  resetSetting: (id: string) => {
    return apiClient.workflow.post<WorkflowSettingItem>(`/settings/${id}/reset`);
  },
};
