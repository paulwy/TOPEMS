import apiClient from '../client';
import type { ApiResponse } from '../client';

/** T108：冻结/拉黑期间的下单拦截记录 */
export interface SupplierBlockEvent {
  id: string;
  supplierId: string;
  supplierNo?: string | null;
  supplierName?: string | null;
  blockKind: 'freeze' | 'blacklist';
  blockLevel?: string | null;
  message?: string | null;
  requesterName?: string | null;
  totalAmount: number;
  occurredAt: string;
}

export interface SupplierBlockSummary {
  total: number;
  freeze: number;
  blacklist: number;
  suppliers: number;
  last30: number;
  amount: number;
  severity: 'none' | 'watch' | 'high';
  attention: boolean;
}

export interface SupplierBlockBoard {
  summary: SupplierBlockSummary;
  items: SupplierBlockEvent[];
}

export const supplierBlockAuditApi = {
  board: async (supplierId?: string | null): Promise<ApiResponse<SupplierBlockBoard>> => {
    const qs = supplierId ? `?supplierId=${encodeURIComponent(supplierId)}` : '';
    return apiClient.scm.get(`/suppliers/block-events${qs}`);
  },
};
