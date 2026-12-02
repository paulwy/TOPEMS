import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购异常总览（/api/scm/purchase-anomalies/overview，T144）
 *
 * 复用 T139~T143 五个体检模块的判定，把待审批、没转单、没收货、
 * 库存没进账、退货没冲销、退货未结算收敛成一屏；每段带上
 * 目标页面与 `?check=` 参数，前端点进去直接打开对应体检面板。
 */
export type AnomalySeverity = 'critical' | 'warning' | 'ok';

export interface AnomalyItem {
  id: string;
  docNo: string;
  party?: string | null;
  detail: string;
  amount: number;
  days?: number | null;
  severity: AnomalySeverity;
}

export interface AnomalySection {
  key: string;
  title: string;
  page: string;
  check: string;
  total: number;
  issues: number;
  ready: number;
  /** 能处理但还没处理（待办，不算异常） */
  pending: number;
  amount: number;
  oldestDays?: number | null;
  severity: AnomalySeverity;
  hint: string;
  items: AnomalyItem[];
}

export interface AnomalyOverview {
  sections: AnomalySection[];
  totalIssues: number;
  totalAmount: number;
  worst?: string | null;
  worstTitle?: string | null;
  days: number;
  generatedAt: string;
  hint: string;
}

export const purchaseAnomaliesApi = {
  overview(days = 90): Promise<ApiResponse<AnomalyOverview>> {
    return apiClient.scm.get<AnomalyOverview>(`/purchase-anomalies/overview?days=${days}`);
  },
};
