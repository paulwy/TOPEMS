import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单明细体检（T71）
 *
 * 申请没录明细就转单，会落出一张只有表头金额的空壳订单：明细页空白，
 * 转入库单只能按 1 个到货单位兜底，收货数量和成本全错。这里把这类订单摆出来。
 */

export interface IntegrityItem {
  id: string;
  poNo: string;
  status: string;
  /** 金额出网形态是字符串（契约 §3.3：金额不用 float） */
  totalAmount: string;
  lineCount: number;
  lineSum: string;
  delta: string;
  receivedInbounds: number;
  hasRequisition: boolean;
  /** shell = 一行明细都没有；mismatch = 明细合计与表头金额不一致 */
  issue: 'shell' | 'mismatch';
  advice: string;
}

export interface IntegrityOverview {
  summary: {
    totalOrders: number;
    shellOrders: number;
    mismatchOrders: number;
  };
  items: IntegrityItem[];
}

export interface RecalcResult {
  orderId: string;
  poNo: string;
  beforeTotal: string;
  afterTotal: string;
  lineCount: number;
}

export interface PlaceholderLineResult {
  orderId: string;
  poNo: string;
  lineNo: number;
  itemName: string;
  quantity: number;
  unitPrice: string;
  totalAmount: string;
}

export interface BatchPlaceholderSkip {
  orderId: string;
  poNo: string;
  reason: string;
}

export interface BatchPlaceholderResult {
  processed: number;
  skipped: BatchPlaceholderSkip[];
  dryRun: boolean;
}

export interface PurgeShellSkip {
  orderId: string;
  poNo: string;
  reason: string;
}

export interface PurgeShellResult {
  purged: number;
  skipped: PurgeShellSkip[];
  dryRun: boolean;
}

export const purchaseOrderIntegrity = {
  overview: async (): Promise<ApiResponse<IntegrityOverview>> =>
    apiClient.scm.get('/purchase-orders/integrity/overview'),
  recalcTotal: async (orderId: string): Promise<ApiResponse<RecalcResult>> =>
    apiClient.scm.post(`/purchase-orders/${orderId}/recalc-total`, {}),
  /** 按表头金额生成一条「待补全」占位明细，先让订单具备可执行结构 */
  placeholderLine: async (orderId: string): Promise<ApiResponse<PlaceholderLineResult>> =>
    apiClient.scm.post(`/purchase-orders/${orderId}/placeholder-line`, {}),
  /** 批量生成占位明细：orderIds 为空表示处理全部可处理的空壳单；dryRun 只预览 */
  placeholderLines: async (
    orderIds: string[] = [],
    dryRun = false
  ): Promise<ApiResponse<BatchPlaceholderResult>> =>
    apiClient.scm.post('/purchase-orders/integrity/placeholder-lines', { orderIds, dryRun }),
  /** 批量软删「空草稿单」：草稿 + 无明细 + 表头金额为 0；orderIds 为空表示全部 */
  purgeShellDrafts: async (
    orderIds: string[] = [],
    dryRun = false
  ): Promise<ApiResponse<PurgeShellResult>> =>
    apiClient.scm.post('/purchase-orders/integrity/purge-shell-drafts', { orderIds, dryRun }),
};
