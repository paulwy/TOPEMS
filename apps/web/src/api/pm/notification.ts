import { apiClient } from '../client';
import type {
  CreateNotificationSettingInput,
  NotificationSetting,
  NotificationType,
  UpdateNotificationSettingInput,
} from './types';

export const notificationApi = {
  list: async (projectId: string) => {
    return apiClient.pm.get(`/projects/${projectId}/notifications`);
  },

  settings: async (projectId: string) => {
    return apiClient.pm.get<NotificationSetting[]>(`/projects/${projectId}/notification-settings`);
  },

  createSetting: async (projectId: string, data: CreateNotificationSettingInput) => {
    return apiClient.pm.post(`/projects/${projectId}/notification-settings`, data);
  },

  updateSetting: async (id: string, data: UpdateNotificationSettingInput) => {
    return apiClient.pm.put(`/notification-settings/${id}`, data);
  },

  types: async () => {
    return apiClient.pm.get<NotificationType[]>('/notification-types');
  },

  create: async (data: {
    project_id: string;
    user_id?: string;
    notification_type: string;
    title: string;
    message: string;
    priority?: string;
    metadata?: Record<string, unknown>;
    due_date?: string;
  }) => {
    return apiClient.pm.post(`/projects/${data.project_id}/notifications`, data);
  },
};

export default notificationApi;
