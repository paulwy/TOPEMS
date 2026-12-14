import { apiClient } from '../client';

export const budgetApi = {
  list: async (projectId: string) => {
    return apiClient.pm.get(`/projects/${projectId}/budgets`);
  },

  get: async (id: string) => {
    return apiClient.pm.get(`/budgets/${id}`);
  },

  create: async (
    projectId: string,
    data: {
      budget_code: string;
      budget_name: string;
      budget_type?: string;
      total_amount: number;
      created_by?: string;
    }
  ) => {
    return apiClient.pm.post(`/projects/${projectId}/budgets`, data);
  },

  update: async (
    id: string,
    data: {
      budget_name?: string;
      budget_type?: string;
      total_amount?: number;
      status?: string;
    }
  ) => {
    return apiClient.pm.put(`/budgets/${id}`, data);
  },

  items: async (id: string) => {
    return apiClient.pm.get(`/budgets/${id}/items`);
  },

  createItem: async (
    id: string,
    data: {
      item_code?: string;
      item_name: string;
      category?: string;
      subcategory?: string;
      budget_amount: number;
    }
  ) => {
    return apiClient.pm.post(`/budgets/${id}/items`, data);
  },

  submit: async (id: string) => {
    return apiClient.pm.post(`/budgets/${id}/submit`);
  },

  approve: async (id: string) => {
    return apiClient.pm.post(`/budgets/${id}/approve`);
  },
};

export default budgetApi;
