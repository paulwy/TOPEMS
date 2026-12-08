import { apiClient } from '../client';

export const reportApi = {
  list: async (projectId: string) => {
    return apiClient.pm.get(`/projects/${projectId}/reports`);
  },

  get: async (id: string) => {
    return apiClient.pm.get(`/reports/${id}`);
  },

  create: async (
    projectId: string,
    data: {
      report_code?: string;
      report_name: string;
      report_type: string;
      report_period?: string;
      generated_by?: string;
    }
  ) => {
    return apiClient.pm.post(`/projects/${projectId}/reports`, data);
  },

  generate: async (
    projectId: string,
    data: {
      report_code?: string;
      report_name: string;
      report_type: string;
      report_period?: string;
      generated_by?: string;
    }
  ) => {
    return apiClient.pm.post(`/projects/${projectId}/reports/generate`, data);
  },
};

export default reportApi;
