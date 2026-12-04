import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购订单合同挂接体检（/api/scm/purchase-orders/contract-link-audit，T158）
 *
 * T153 只管「挂了合同必须可下单」，反过来不管「该挂没挂」「挂错供应商」
 * 「挂到过期/非生效合同」。这里把已审批订单扫一遍，列出异常单。
 */

export type LinkIssue =
  | 'no_contract'
  | 'contract_missing'
  | 'contract_invalid'
  | 'supplier_mismatch';

export interface LinkAuditRow {
  orderId: string;
  orderNo: string;
  orderStatus: string;
  orderAmount: number;
  supplierId?: string | null;
  supplierName?: string | null;
  contractId?: string | null;
  contractNo?: string | null;
  contractStatus?: string | null;
  contractSupplierName?: string | null;
  createdAt?: string | null;
  issue: LinkIssue;
  hint: string;
}

export interface LinkAudit {
  rows: LinkAuditRow[];
  total: number;
  noContract: number;
  contractMissing: number;
  contractInvalid: number;
  supplierMismatch: number;
  affectedAmount: number;
  windowDays: number;
  hint: string;
}

export const contractLinkAuditApi = {
  audit: async (days = 180, issue?: LinkIssue): Promise<ApiResponse<LinkAudit>> => {
    return apiClient.scm.get('/purchase-orders/contract-link-audit', {
      params: { days, ...(issue ? { issue } : {}) },
    });
  },
};
