import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购申请「能不能转单」体检与补价（/api/scm/purchase-requisitions/integrity，T84）
 *
 * MRP 建议转出来的申请常常「有明细、没单价、没供应商」：金额 0 也能转成 0 元订单。
 * 这里把 pending/draft/approved 但有问题的申请列出来，并支持按
 * 供应商报价 → 任意报价 → 最近成交价 三级回退补价。
 */

export type RequisitionIssue = 'no_items' | 'no_supplier' | 'missing_price' | 'zero_amount';

export interface RequisitionIntegrityRow {
  id: string;
  requisitionNo: string;
  title: string;
  status: string;
  supplierName?: string | null;
  itemCount: number;
  pricedItems: number;
  /** 金额出网是字符串（契约 §3.3） */
  totalAmount: string;
  issues: RequisitionIssue[] | string[];
  advice: string;
  fixable: boolean;
}

export interface RequisitionIntegritySummary {
  openRequisitions: number;
  problemRequisitions: number;
  noItems: number;
  noSupplier: number;
  missingPrice: number;
  zeroAmount: number;
}

export interface RequisitionIntegrityOverview {
  summary: RequisitionIntegritySummary;
  items: RequisitionIntegrityRow[];
}

export interface BackfillLine {
  lineNo: number;
  itemName: string;
  quantity: string;
  unitPrice?: string | null;
  totalPrice?: string | null;
  /** supplier_product / any_quote / last_purchase / kept / skipped */
  source: string;
}

export interface BackfillResult {
  requisitionId: string;
  requisitionNo: string;
  supplierFilled: boolean;
  supplierName?: string | null;
  amountBefore: string;
  amountAfter: string;
  lines: BackfillLine[];
  changed: boolean;
}

export interface BackfillBatchResult {
  attempted: number;
  changed: number;
  amountBefore: string;
  amountAfter: string;
  results: BackfillResult[];
  failures: string[];
}

export const requisitionIntegrityApi = {
  overview: async (): Promise<ApiResponse<RequisitionIntegrityOverview>> => {
    return apiClient.scm.get('/purchase-requisitions/integrity');
  },

  backfill: async (id: string): Promise<ApiResponse<BackfillResult>> => {
    return apiClient.scm.post(`/purchase-requisitions/${id}/backfill`);
  },

  backfillBatch: async (ids?: string[]): Promise<ApiResponse<BackfillBatchResult>> => {
    return apiClient.scm.post('/purchase-requisitions/backfill-batch', ids ? { ids } : {});
  },
};
