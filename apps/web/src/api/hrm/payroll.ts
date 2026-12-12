import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  PayrollRun,
  PayrollItem,
  PayrollDetail,
  CreatePayrollDetailRequest,
  SalaryAdjustment,
  PayrollRunSummary,
  ListParams,
  PaginatedResult,
} from './types';
import { buildQueryString } from './types';

export const payrollApi = {
  /** 租户级统计（首页统计卡口径），不随列表分页/筛选变化 */
  summary(): Promise<ApiResponse<PayrollRunSummary>> {
    return apiClient.hrm.get('/payroll-runs/summary');
  },

  list(params?: ListParams): Promise<ApiResponse<PaginatedResult<PayrollRun>>> {
    const queryString = buildQueryString(params);
    return apiClient.hrm.get(`/payroll-runs${queryString}`);
  },

  get(id: string): Promise<ApiResponse<{ run: PayrollRun; items: PayrollItem[] }>> {
    return apiClient.hrm.get(`/payroll-runs/${id}`);
  },

  create(data: { pay_period: string }): Promise<ApiResponse<PayrollRun>> {
    return apiClient.hrm.post('/payroll-runs', data);
  },

  delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.hrm.delete(`/payroll-runs/${id}`);
  },

  calculate(id: string): Promise<ApiResponse<PayrollRun>> {
    return apiClient.hrm.put(`/payroll-runs/${id}/calculate`);
  },

  pay(id: string): Promise<ApiResponse<PayrollRun>> {
    return apiClient.hrm.put(`/payroll-runs/${id}/pay`);
  },
};

export const payrollItemApi = {
  list(params?: ListParams): Promise<ApiResponse<PaginatedResult<PayrollItem>>> {
    const queryString = buildQueryString(params);
    return apiClient.hrm.get(`/payroll-items${queryString}`);
  },

  get(id: string): Promise<ApiResponse<{ item: PayrollItem; details: PayrollDetail[] }>> {
    return apiClient.hrm.get(`/payroll-items/${id}`);
  },
};

export const payrollDetailApi = {
  /** 明细列表；payroll_item_id 缺省返回全部（后端接受空过滤） */
  list(params?: ListParams): Promise<ApiResponse<PaginatedResult<PayrollDetail>>> {
    const queryString = buildQueryString(params);
    return apiClient.hrm.get(`/payroll-details${queryString}`);
  },

  /** 新增明细行：id / created_at 由服务端生成，请求体只带业务字段 */
  create(data: CreatePayrollDetailRequest): Promise<ApiResponse<PayrollDetail>> {
    return apiClient.hrm.post('/payroll-details', data);
  },
};

export const salaryAdjustmentApi = {
  list: async (params?: ListParams): Promise<ApiResponse<PaginatedResult<SalaryAdjustment>>> => {
    const queryString = buildQueryString(params);
    return apiClient.hrm.get(`/salary-adjustments${queryString}`);
  },
  get: async (id: string): Promise<ApiResponse<SalaryAdjustment>> => {
    return apiClient.hrm.get(`/salary-adjustments/${id}`);
  },
  create: async (data: Partial<SalaryAdjustment>): Promise<ApiResponse<SalaryAdjustment>> => {
    return apiClient.hrm.post('/salary-adjustments', data);
  },
  update: async (
    id: string,
    data: Partial<SalaryAdjustment>
  ): Promise<ApiResponse<SalaryAdjustment>> => {
    return apiClient.hrm.put(`/salary-adjustments/${id}`, data);
  },
  delete: async (id: string): Promise<ApiResponse<string>> => {
    // 后端 /salary-adjustments/{id} 仅注册 GET+PUT，无 DELETE；对齐为 PUT（后端已注册的变更方法）以消除 405（真删除待后端补 DELETE 路由）。
    return apiClient.hrm.put(`/salary-adjustments/${id}`, {});
  },
  /**
   * 审批人由后端按登录态兜底（缺省取 claims.sub）；只有代审批时才显式传 approverId，
   * 切勿传用户名/占位符，否则后端按 UUID 解析报 400。
   */
  approve: async (id: string, approverId?: string): Promise<ApiResponse<SalaryAdjustment>> => {
    return apiClient.hrm.put(
      `/salary-adjustments/${id}/approve`,
      approverId ? { approver_id: approverId } : {}
    );
  },
  reject: async (
    id: string,
    reason: string,
    approverId?: string
  ): Promise<ApiResponse<SalaryAdjustment>> => {
    return apiClient.hrm.put(`/salary-adjustments/${id}/reject`, {
      ...(approverId ? { approver_id: approverId } : {}),
      reason,
    });
  },
};

export default payrollApi;
