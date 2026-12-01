import apiClient from '../client';
import type { ApiResponse } from '../client';

/** T120：草稿单提交就绪体检——提交前把每种会被拦的问题说清楚 */
export interface DraftIssue {
  level: 'block' | 'warn' | string;
  code: string;
  text: string;
}

export interface DraftRow {
  orderId: string;
  orderNo: string;
  supplierName: string;
  supplierStatus?: string | null;
  headAmount: number;
  itemAmount: number;
  itemCount: number;
  orderDate?: string | null;
  expectedDate?: string | null;
  firstCode?: string | null;
  issues: DraftIssue[];
  ready: boolean;
}

export interface DraftSummary {
  drafts: number;
  ready: number;
  blocked: number;
  warnOnly: number;
}

export interface DraftBoard {
  summary: DraftSummary;
  hint: string;
  items: DraftRow[];
}

export const draftReadinessApi = {
  board: async (): Promise<ApiResponse<DraftBoard>> => {
    return apiClient.scm.get('/purchase-orders/draft-readiness');
  },
};

/** T121：一键修——表头金额对齐明细合计、缺到货日按约定交期补上 */
export interface DraftFixReceipt {
  orderId: string;
  orderNo: string;
  fixed: string[];
  remaining: string[];
  headAmount: number;
  itemAmount: number;
  expectedDate?: string | null;
  hint: string;
}

export const draftFixApi = {
  fix: async (orderId: string): Promise<ApiResponse<DraftFixReceipt>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/fix-draft`);
  },
};

/** T122：草稿换供应商——只列当前能下单的候选，选中即改并写进备注 */
export interface DraftSupplierOption {
  supplierId: string;
  supplierName: string;
  status: string;
  quoted: boolean;
  leadDays?: number | null;
  unitPrice?: number | null;
  blockReason?: string | null;
}

export interface DraftSupplierOptions {
  orderId: string;
  orderNo: string;
  productCode?: string | null;
  currentSupplierId?: string | null;
  currentSupplierName?: string | null;
  currentBlockReason?: string | null;
  options: DraftSupplierOption[];
  othersTotal: number;
  hint: string;
}

export interface DraftSwapReceipt {
  orderId: string;
  orderNo: string;
  fromSupplier: string;
  toSupplier: string;
  hint: string;
}

export const draftSupplierSwapApi = {
  options: async (orderId: string): Promise<ApiResponse<DraftSupplierOptions>> => {
    return apiClient.scm.get(`/purchase-orders/${orderId}/supplier-options`);
  },
  swap: async (
    orderId: string,
    supplierId: string,
    reason?: string,
  ): Promise<ApiResponse<DraftSwapReceipt>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/swap-supplier`, {
      supplierId,
      reason,
    });
  },
};

/** T123：空壳草稿就地补一行明细（价格默认带最近成交价） */
export interface DraftAddLineRequest {
  productCode: string;
  productName?: string;
  specification?: string;
  unit?: string;
  quantity: number;
  unitPrice?: number;
}

export interface DraftAddLineReceipt {
  orderId: string;
  orderNo: string;
  itemId: string;
  productCode: string;
  quantity: number;
  unitPrice: number;
  lineTotal: number;
  itemAmount: number;
  headAmount: number;
  lineCount: number;
  hint: string;
}

export interface DraftExtendReceipt {
  orderId: string;
  orderNo: string;
  fromDate?: string | null;
  toDate?: string | null;
  leadDays: number;
  changed: boolean;
  hint: string;
}

export const draftLineFillApi = {
  addLine: async (
    orderId: string,
    body: DraftAddLineRequest,
  ): Promise<ApiResponse<DraftAddLineReceipt>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/add-line`, body);
  },
  extendExpected: async (orderId: string): Promise<ApiResponse<DraftExtendReceipt>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/extend-expected`, {});
  },
};

/** T124：草稿提交审批（含批量）——体检红色项一条不剩才放行 */
export interface DraftSubmitReceipt {
  orderId: string;
  orderNo: string;
  status: string;
  hint: string;
}

export interface DraftSubmitSkip {
  orderId: string;
  orderNo: string;
  reasons: string[];
}

export interface DraftBatchSubmitReceipt {
  submitted: number;
  skipped: number;
  submittedNos: string[];
  skippedDetail: DraftSubmitSkip[];
  hint: string;
}

export const draftSubmitApi = {
  submit: async (orderId: string): Promise<ApiResponse<DraftSubmitReceipt>> => {
    return apiClient.scm.post(`/purchase-orders/${orderId}/submit`, {});
  },
  submitBatch: async (orderIds?: string[]): Promise<ApiResponse<DraftBatchSubmitReceipt>> => {
    return apiClient.scm.post('/purchase-orders/submit-batch', { orderIds });
  },
};
