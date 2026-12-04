/**
 * 银行账户 API（B2-3 归属归位：财务资金档案 → finance 模块）
 *
 * 过渡说明：后端 bank_account 服务与 `erp.bank_accounts` 表尚未随 DDL 批次迁移，
 * 端点仍挂 svc/erp 路由（`/api/erp/bank-accounts`）。本文件为 finance 命名空间包装，
 * 底层暂复用 erp 客户端；待服务/表归属批次落地后切换到 finance 客户端。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface BankAccount {
  id: string;
  bank_name: string;
  account_number: string;
  account_name: string;
  branch_name?: string;
  currency?: string;
  balance?: number;
  is_default: boolean;
  status: string;
  created_at?: string;
  updated_at?: string;
}

interface BankAccountListResponse {
  items: BankAccount[];
  total: number;
  [key: string]: unknown;
}

interface PaginationParams {
  page?: number;
  page_size?: number;
  status?: string;
  keyword?: string;
  [key: string]: unknown;
}

export const bankAccountApi = {
  list: (params?: PaginationParams): Promise<ApiResponse<BankAccountListResponse>> => {
    const { page, page_size: pageSize, ...rest } = params || {};
    const searchParams: Record<string, unknown> = { ...rest };
    if (page !== undefined) searchParams.page = page;
    if (pageSize !== undefined) searchParams.page_size = pageSize;
    return apiClient.erp.get('/bank-accounts', { params: searchParams });
  },

  get: (id: string): Promise<ApiResponse<BankAccount>> => {
    return apiClient.erp.get(`/bank-accounts/${id}`);
  },

  create: (data: Partial<BankAccount>): Promise<ApiResponse<BankAccount>> => {
    return apiClient.erp.post('/bank-accounts', data);
  },

  update: (id: string, data: Partial<BankAccount>): Promise<ApiResponse<BankAccount>> => {
    return apiClient.erp.put(`/bank-accounts/${id}`, data);
  },

  delete: (id: string): Promise<ApiResponse<string>> => {
    return apiClient.erp.delete(`/bank-accounts/${id}`);
  },
};

export default bankAccountApi;
