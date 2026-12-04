import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 合同要件完整性体检（/api/scm/purchase-contracts/completeness-audit，T160）
 *
 * 已审批合同里查五件要件：供应商绑定、付款条件、交付条款、合同附件、签署人。
 */

export type MissingItemKey = 'supplier' | 'payment' | 'delivery' | 'file' | 'signer';
export type CompletenessRisk = 'high' | 'medium' | 'ok';

export interface CompletenessRow {
  contractId: string;
  contractNo: string;
  title: string;
  supplierName?: string | null;
  status: string;
  totalAmount: number;
  effectiveDate?: string | null;
  expiryDate?: string | null;
  missing: MissingItemKey[];
  missingLabels: string[];
  completeness: number;
  risk: CompletenessRisk;
  hint: string;
}

export interface CompletenessAudit {
  rows: CompletenessRow[];
  total: number;
  incomplete: number;
  high: number;
  medium: number;
  missingSupplier: number;
  missingPayment: number;
  missingDelivery: number;
  missingFile: number;
  missingSigner: number;
  amountAtRisk: number;
  hint: string;
}

export const contractCompletenessApi = {
  audit: async (item?: MissingItemKey): Promise<ApiResponse<CompletenessAudit>> => {
    return apiClient.scm.get('/purchase-contracts/completeness-audit', {
      params: item ? { item } : {},
    });
  },
};
