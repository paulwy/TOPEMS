import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';

export type LoanStatus =
  | 'draft'
  | 'pending'
  | 'approved'
  | 'disbursed'
  | 'repaying'
  | 'closed'
  | 'rejected'
  | 'cancelled';

export interface LoanRepayment {
  id?: string;
  loan_id?: string;
  repayment_date: string;
  amount: number | string;
  method: string;
  voucher_no?: string | null;
  note?: string | null;
  created_by?: string | null;
  created_at?: string;
}

export interface Loan {
  id?: string;
  loan_no?: string;
  employee_id: string;
  employee_name?: string | null;
  department?: string | null;
  amount: number | string;
  repaid_amount?: number | string;
  outstanding_amount?: number | string;
  purpose?: string | null;
  expected_repayment_date?: string | null;
  status: LoanStatus;
  applied_at?: string | null;
  approved_at?: string | null;
  approved_by?: string | null;
  disbursed_at?: string | null;
  disbursed_by?: string | null;
  disburse_date?: string | null;
  closed_at?: string | null;
  reject_reason?: string | null;
  voucher_no?: string | null;
  note?: string | null;
  repayments?: LoanRepayment[];
  created_at?: string;
  updated_at?: string;
}

export type LoanUpsert = Omit<
  Loan,
  | 'id'
  | 'loan_no'
  | 'repaid_amount'
  | 'outstanding_amount'
  | 'status'
  | 'applied_at'
  | 'approved_at'
  | 'approved_by'
  | 'disbursed_at'
  | 'disbursed_by'
  | 'disburse_date'
  | 'closed_at'
  | 'reject_reason'
  | 'voucher_no'
  | 'repayments'
  | 'created_at'
  | 'updated_at'
>;

export interface LoanQueryParams {
  page?: number;
  page_size?: number;
  search?: string;
  keyword?: string;
  employee_id?: string;
  status?: string;
}

export const loanApi = {
  list: async (params?: LoanQueryParams): Promise<ApiResponse<PaginatedResponse<Loan>>> => {
    return apiClient.finance.get('/loans', { params });
  },

  get: async (id: string): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.get(`/loans/${id}`);
  },

  create: async (data: LoanUpsert): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.post('/loans', data);
  },

  update: async (id: string, data: LoanUpsert): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.put(`/loans/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.finance.delete(`/loans/${id}`);
  },

  submit: async (id: string): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.post(`/loans/${id}/submit`, {});
  },

  approve: async (id: string): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.post(`/loans/${id}/approve`, {});
  },

  reject: async (id: string, reason: string): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.post(`/loans/${id}/reject`, { reason });
  },

  cancel: async (id: string): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.post(`/loans/${id}/cancel`, {});
  },

  disburse: async (
    id: string,
    data: { disburse_date?: string; voucher_no?: string }
  ): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.post(`/loans/${id}/disburse`, data);
  },

  repay: async (
    id: string,
    data: {
      repayment_date?: string;
      amount: number;
      method?: string;
      voucher_no?: string;
      note?: string;
    }
  ): Promise<ApiResponse<Loan>> => {
    return apiClient.finance.post(`/loans/${id}/repayments`, data);
  },
};

export default loanApi;
