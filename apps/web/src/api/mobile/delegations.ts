/**
 * Mobile · 审批委托 API（独立于 `approvalEnhanced.ts`）
 *
 * 后端: svc/mobile/src/modules/approval_enhanced.rs
 *   GET    /approvals/delegations            (mobile:approvals:write)
 *   POST   /approvals/delegations            (mobile:approvals:write)
 *   PUT    /approvals/delegations/{id}       (mobile:approvals:write)
 *   DELETE /approvals/delegations/{id}       (mobile:approvals:write)
 *
 * 特意不从 `approvalEnhanced.ts` 里 import：那份文件整份无人引用，里面十几个函数只写了 URL
 * 却没有任何调用点，会让池把对应端点误判成「已绑定」。委托这组端点单独收敛在这里。
 *
 * 后端语义要点：
 * - `GET` 返回的是**数组**（不是分页），每条带 `direction`（given / received，按 delegator 是否本人算出）；
 * - `DELETE` 是软删：置 `deleted_at`、`status='revoked'`，且只允许委托发起人本人操作；
 * - `PUT` 的 `status` 只接受 `revoked`（撤回委托），恢复请新建一条。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export type DelegationStatus = 'active' | 'expired' | 'revoked';
export type DelegationScope = 'all' | 'specific_types';

export interface Delegation {
  id: string;
  delegator_id: string;
  delegator_name?: string | null;
  delegate_id: string;
  delegate_name?: string | null;
  reason?: string | null;
  status: DelegationStatus;
  scope: DelegationScope;
  approval_types?: string[];
  start_date: string;
  end_date?: string | null;
  revoked_at?: string | null;
  created_at: string;
  /** 后端按「当前用户是否为发起人」算出，前端只读展示 */
  direction?: 'given' | 'received';
}

export interface CreateDelegationRequest {
  delegate_id: string;
  reason?: string;
  scope?: DelegationScope;
  approval_types?: string[];
  start_date?: string;
  end_date?: string;
}

export interface UpdateDelegationRequest {
  reason?: string;
  scope?: DelegationScope;
  approval_types?: string[];
  start_date?: string;
  end_date?: string;
  /** 只允许 'revoked' */
  status?: 'revoked';
}

export const delegationApi = {
  list: async (params?: { status?: DelegationStatus }): Promise<ApiResponse<Delegation[]>> =>
    apiClient.mobile.get('/approvals/delegations', { params }),

  create: async (data: CreateDelegationRequest): Promise<ApiResponse<Delegation>> =>
    apiClient.mobile.post('/approvals/delegations', data),

  update: async (id: string, data: UpdateDelegationRequest): Promise<ApiResponse<Delegation>> =>
    apiClient.mobile.put(`/approvals/delegations/${id}`, data),

  remove: async (id: string): Promise<ApiResponse<{ id: string; deleted: boolean }>> =>
    apiClient.mobile.delete(`/approvals/delegations/${id}`),
};

export default delegationApi;
