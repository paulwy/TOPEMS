import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 供应商响应时效考核（T204） */

export interface SupplierScore {
  supplierName: string;
  requests: number;
  responded: number;
  pending: number;
  overdue: number;
  escalated: number;
  avgRespondHours: number;
  overdueRate: number;
  escalationRate: number;
  score: number;
  grade: string;
}

export interface SupplierScorecard {
  suppliers: SupplierScore[];
  totalSuppliers: number;
  avgRespondHours: number;
  belowThreshold: number;
  hint: string;
  basis: string;
}

export async function fetchSupplierScorecard(): Promise<SupplierScorecard> {
  const res = await apiClient.scm.get<ApiResponse<SupplierScorecard>>(
    '/purchase-orders/health-supplier-receipts/supplier-scorecard',
  );
  return (res as unknown as { data: SupplierScorecard }).data;
}
