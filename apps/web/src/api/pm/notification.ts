import { apiClient } from '../client';

export const notificationApi = {
  list: async (projectId: string) => {
    return apiClient.pm.get(`/projects/${projectId}/notifications`);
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
