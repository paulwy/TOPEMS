import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';

export interface ExpenseLimit {
  id?: string;
  employee_id?: string | null;
  category: string;
  period_type: string;
  effective_from: string;
  effective_to?: string | null;
  limit_amount: number | string;
  currency: string;
  enabled: boolean;
  created_at?: string;
  updated_at?: string;
}

export interface ExpenseLimitQueryParams {
  page?: number;
  page_size?: number;
  employee_id?: string;
  category?: string;
  enabled?: string;
}

export type ExpenseLimitUpsert = Omit<ExpenseLimit, 'id' | 'created_at' | 'updated_at'>;

export const expenseLimitApi = {
  list: async (
    params?: ExpenseLimitQueryParams
  ): Promise<ApiResponse<PaginatedResponse<ExpenseLimit>>> => {
    return apiClient.finance.get('/expense-limits', { params });
  },

  create: async (data: ExpenseLimitUpsert): Promise<ApiResponse<ExpenseLimit>> => {
    return apiClient.finance.post('/expense-limits', data);
  },

  update: async (id: string, data: ExpenseLimitUpsert): Promise<ApiResponse<ExpenseLimit>> => {
    return apiClient.finance.put(`/expense-limits/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.finance.delete(`/expense-limits/${id}`);
  },
};

export default expenseLimitApi;
