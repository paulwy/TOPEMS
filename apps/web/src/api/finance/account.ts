import type {
  Account,
  AccountBalance,
  AccountOpeningBalance,
  PaginatedResult,
  ApiResponse,
} from '../../types/finance';
import { apiClient } from '../client';
import {
  toOpenApiParams,
  toOpenApiRequestBody,
  type AdaptedRequestBody,
  type TypedApiResponse,
  type TypedPaginatedResponse,
} from '@topems/shared-types';

/**
 * 后端科目出参为生成命名（`account_type` / `is_enabled`），前端手写模型用
 * `category` / `isactive`。逐条重映射字段名；幂等兜底——目标键已存在时不覆盖，
 * 二次适配（缓存/重试）不会丢值。
 */
const adaptAccountRecord = (record: unknown): Account => {
  if (record === null || typeof record !== 'object') return record as Account;
  const r = record as Record<string, unknown>;
  return {
    ...r,
    category: (r.account_type ?? r.category) as Account['category'],
    isactive:
      typeof r.is_enabled === 'boolean' ? r.is_enabled : (r.isactive as boolean | undefined),
  } as unknown as Account;
};

/** 兼容裸数组与 `{ items }` 信封两种 data 形状，逐条适配。 */
const adaptAccountList = (data: unknown): unknown => {
  if (Array.isArray(data)) return data.map(adaptAccountRecord);
  if (data && typeof data === 'object' && Array.isArray((data as { items: unknown[] }).items)) {
    const envelope = data as Record<string, unknown>;
    return { ...envelope, items: (envelope.items as unknown[]).map(adaptAccountRecord) };
  }
  return data;
};

export const accountApi = {
  /**
   * GET /finance/accounts：后端返回 `PaginatedResponse<Account>`
   * （items / total / page / page_size / total_pages），参数与 `AccountQueryParams` 一一对应。
   *
   * 字段口径（别再混）：
   * - `accountType` → 库里的 `account_type` 枚举列（asset / liability / equity / cost / income / expense），
   *   前端 `Account.category` 由它适配而来，所以界面上的「科目类别」筛选走这个；
   * - `category` → 库里独立的 `category` 文本列；
   * - `isDetail` → `is_detail`（明细/汇总）。
   * 未传 `page_size` 时后端按 1000 条返回（科目表规模小，避免默认分页截断）。
   */
  list: async (params?: {
    accountType?: string;
    category?: string;
    parentId?: string;
    level?: number;
    status?: string;
    isDetail?: boolean;
    keyword?: string;
    page?: number;
    page_size?: number;
  }): Promise<TypedPaginatedResponse<Account>> => {
    const response = await apiClient.finance.get('/accounts', {
      params: params ? toOpenApiParams(params as Record<string, unknown>) : undefined,
    });
    if (response?.data) {
      response.data = adaptAccountList(response.data) as TypedPaginatedResponse<Account>['data'];
    }
    return response;
  },

  getTree: async (params?: {
    category?: string;
    status?: string;
    include_disabled?: boolean;
  }): Promise<ApiResponse<Account[]>> => {
    const response = await apiClient.finance.get('/accounts/tree', { params });
    if (response?.data) {
      response.data = adaptAccountList(response.data) as Account[];
    }
    return response;
  },

  /**
   * 新租户财务基础数据补播（默认科目 + 当前月会计期间，幂等）。
   * 后端 POST /api/finance/bootstrap，按会话租户补播。
   */
  bootstrap: async (): Promise<ApiResponse<{ backfilled_tenants: number; target: string }>> => {
    return apiClient.finance.post('/bootstrap', {});
  },

  /**
   * V72.5 第二批 绑定样板：get_account operation（openapi: GET /finance/accounts/{account_id}）
   */
  get: async (id: string): Promise<TypedApiResponse<Account>> => {
    const response = await apiClient.finance.get(`/accounts/${id}`);
    if (response?.data) {
      response.data = adaptAccountRecord(response.data) as Account;
    }
    return response;
  },

  /**
   * V72.5 第二批 绑定样板：create_account operation（openapi: POST /finance/accounts）
   * Request Body 经 AdaptedRequestBody<'create_account'> 适配，运行时 adaptReverse → snake_case
   */
  create: async (
    data: AdaptedRequestBody<'create_account'> | Partial<Account>
  ): Promise<TypedApiResponse<Account>> => {
    return apiClient.finance.post(
      '/accounts',
      toOpenApiRequestBody(data as Record<string, unknown>)
    );
  },

  update: (id: string, data: Partial<Account>): Promise<ApiResponse<Account>> => {
    return apiClient.finance.put(`/accounts/${id}`, data);
  },

  delete: (id: string): Promise<ApiResponse<void>> => {
    return apiClient.finance.delete(`/accounts/${id}`);
  },

  batchCreateChildren: (
    parentId: string,
    accounts: Partial<Account>[]
  ): Promise<ApiResponse<Account[]>> => {
    return apiClient.finance.post(`/accounts/${parentId}/children-batch`, { accounts });
  },

  getBalances: (params: {
    account_ids?: string[];
    period: string;
    company_id?: string;
    department_id?: string;
    project_id?: string;
  }): Promise<ApiResponse<AccountBalance[]>> => {
    return apiClient.finance.get('/accounts/balances', {
      params,
    });
  },

  getOpeningBalances: (params: {
    period: string;
    account_ids?: string[];
    company_id?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<PaginatedResult<AccountOpeningBalance>>> => {
    return apiClient.finance.get('/accounts/opening-balances', {
      params,
    });
  },

  setOpeningBalance: (
    accountId: string,
    data: Partial<AccountOpeningBalance>
  ): Promise<ApiResponse<AccountOpeningBalance>> => {
    return apiClient.finance.post(`/accounts/${accountId}/opening-balance`, data);
  },

  carryForwardOpeningBalance: (params: {
    from_period: string;
    to_period: string;
    company_id?: string;
  }): Promise<ApiResponse<void>> => {
    return apiClient.finance.post('/accounts/opening-balances/carry-forward', params);
  },
};

export default accountApi;
