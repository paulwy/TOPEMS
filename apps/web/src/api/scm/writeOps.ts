import apiClient from '../client';
import type { ApiResponse } from '../client';
// 2026-11-26：此文件是 v74「端点绑定」占位（页面未接入）。动作型接口按后端实际方法对齐为 POST，
// 之前用 GET 只会拿到 405。详见 docs/developer/api-contract-audit-20261126.md

// ── v74 下线候选分流·批2（scm 写端点补绑，2026-10-29）──
export const scmWriteApi = {
  // T57：原来 URL 里的 `{id}` 是字面量，从来没被替换成真实订单 id，
  // 请求必然 404。改为一参数必填、二参数可选的插值形式。
  createInboundFromPurchase: async (
    orderId: string,
    data?: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    apiClient.scm.post(`/sync/purchase-order/${orderId}/to-inbound`, data ?? {}),
  syncSupplierFromSrm: async (
    data?: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    apiClient.scm.post('/sync/supplier-from-srm', data ?? {}),
  getSyncLogs: async (
    data?: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    apiClient.scm.post('/sync/sync-logs', data ?? {}),
  getSyncStatistics: async (
    data?: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    apiClient.scm.post('/sync/statistics', data ?? {}),
};
