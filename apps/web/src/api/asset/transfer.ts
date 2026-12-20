/**
 * Asset · 资产调拨单 API 绑定
 *
 * 后端: svc/erp/src/modules/asset_transfer.rs（表 erp.asset_transfers）
 * 路由:
 *   GET    /asset-transfers                    台账（page/page_size/status/asset_id/search/mine）
 *   POST   /asset-transfers                    提交调拨单（落 pending）
 *   GET    /asset-transfers/{id}               详情
 *   POST   /asset-transfers/{id}/approve       审批通过（回写资产部门/位置/责任人）
 *   POST   /asset-transfers/{id}/reject        驳回（必须带原因）
 *   POST   /asset-transfers/{id}/cancel        申请人撤回
 *
 * 口径与后端一致：状态机 pending → approved | rejected；pending → cancelled。
 * 三个终态不可再变，所以页面只在 pending 上显示审批/撤回按钮。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export type AssetTransferStatus = 'pending' | 'approved' | 'rejected' | 'cancelled';

export interface AssetTransfer {
  id: string;
  transfer_no: string;
  asset_id: string;
  status: AssetTransferStatus;
  from_department?: string | null;
  from_department_id?: string | null;
  from_location?: string | null;
  from_responsible_id?: string | null;
  to_department?: string | null;
  to_department_id?: string | null;
  to_location?: string | null;
  to_responsible_id?: string | null;
  /** YYYY-MM-DD */
  transfer_date: string;
  reason: string;
  description?: string | null;
  applicant_id?: string | null;
  approver_id?: string | null;
  approved_at?: string | null;
  reject_reason?: string | null;
  created_at: string;
  updated_at: string;
  /** 列表联表带出的资产名/编号（只读） */
  asset_name?: string | null;
  asset_number?: string | null;
}

export interface CreateAssetTransferRequest {
  asset_id: string;
  from_department?: string;
  from_department_id?: string;
  from_location?: string;
  from_responsible_id?: string;
  to_department?: string;
  to_department_id?: string;
  to_location?: string;
  to_responsible_id?: string;
  transfer_date: string;
  reason: string;
  description?: string;
}

export interface AssetTransferListParams {
  page?: number;
  page_size?: number;
  status?: AssetTransferStatus | 'all';
  asset_id?: string;
  search?: string;
  mine?: boolean;
}

export interface AssetTransferListResult {
  items: AssetTransfer[];
  total: number;
  page: number;
  page_size: number;
}

function toQuery(params?: AssetTransferListParams): string {
  if (!params) return '';
  const sp = new URLSearchParams();
  if (params.page) sp.set('page', String(params.page));
  if (params.page_size) sp.set('page_size', String(params.page_size));
  if (params.status && params.status !== 'all') sp.set('status', params.status);
  if (params.asset_id) sp.set('asset_id', params.asset_id);
  if (params.search?.trim()) sp.set('search', params.search.trim());
  if (params.mine) sp.set('mine', 'true');
  const qs = sp.toString();
  return qs ? `?${qs}` : '';
}

export const assetTransferApi = {
  list(params?: AssetTransferListParams): Promise<ApiResponse<AssetTransferListResult>> {
    return apiClient.erp.get(`/asset-transfers${toQuery(params)}`);
  },

  get(id: string): Promise<ApiResponse<AssetTransfer>> {
    return apiClient.erp.get(`/asset-transfers/${id}`);
  },

  create(data: CreateAssetTransferRequest): Promise<ApiResponse<AssetTransfer>> {
    return apiClient.erp.post('/asset-transfers', data);
  },

  approve(id: string): Promise<ApiResponse<AssetTransfer>> {
    return apiClient.erp.post(`/asset-transfers/${id}/approve`, {});
  },

  reject(id: string, reason: string): Promise<ApiResponse<AssetTransfer>> {
    return apiClient.erp.post(`/asset-transfers/${id}/reject`, { reason });
  },

  cancel(id: string): Promise<ApiResponse<AssetTransfer>> {
    return apiClient.erp.post(`/asset-transfers/${id}/cancel`, {});
  },
};
