import apiClient from '../client';
import type { ApiResponse } from '../client';
import type { LeaveRequest, LeaveSummary, ListParams } from './types';
import { buildQueryString } from './types';

export const leaveApi = {
  /** 租户级统计（统计卡口径），不随列表分页/筛选变化 */
  summary(): Promise<ApiResponse<LeaveSummary>> {
    return apiClient.hrm.get('/leaves/summary');
  },

  list: async (params?: ListParams) => {
    const queryString = buildQueryString(params);
    return await apiClient.hrm.get(`/leaves${queryString}`);
  },

  get: (id: string) => {
    return apiClient.hrm.get(`/leaves/${id}`);
  },

  create: (data: Partial<LeaveRequest>) => {
    return apiClient.hrm.post('/leaves', data);
  },

  update: (id: string, data: Partial<LeaveRequest>) => {
    return apiClient.hrm.put(`/leaves/${id}`, data);
  },

  delete: (id: string) => {
    return apiClient.hrm.delete(`/leaves/${id}`);
  },

  /**
   * 审批人由后端按登录态兜底（缺省取 claims.sub）；
   * 只有需要代审批时才显式传 approverId，切勿传用户名，否则后端解析 UUID 失败。
   */
  approve(id: string, approverId?: string): Promise<ApiResponse<LeaveRequest>> {
    return apiClient.hrm.put(
      `/leaves/${id}/approve`,
      approverId ? { approver_id: approverId } : {}
    );
  },

  reject(id: string, reason: string, approverId?: string): Promise<ApiResponse<LeaveRequest>> {
    return apiClient.hrm.put(`/leaves/${id}/reject`, {
      ...(approverId ? { approver_id: approverId } : {}),
      reason,
    });
  },
};

export default leaveApi;
