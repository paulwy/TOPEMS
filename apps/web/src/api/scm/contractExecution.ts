import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 采购合同执行情况 API（T56）。
 *
 * 合同页原来只能看合同头与合同明细，看不到这份合同实际下了多少单、还剩多少额度：
 * 订单表 `contract_id` 一直有值也没人展示。这里补两个只读端点：
 * - `execution(id)`：单份合同的已下单额 / 执行率 / 剩余额度 + 关联订单列表
 * - `summary()`：全局合同额、已下单额、整体执行率，以及未挂合同的订单数
 */
export interface ContractOrderLine {
  id: string;
  po_no: string;
  status: string;
  total_amount: number;
  order_date: string | null;
}

export interface ContractExecution {
  contract_no: string;
  contract_status: string;
  supplier_name: string;
  contract_amount: number;
  ordered_amount: number;
  order_count: number;
  by_status: Record<string, number>;
  remaining_amount: number;
  execution_rate: number;
  over_quota: boolean;
  orders: ContractOrderLine[];
}

export interface ExecutionSummary {
  contract_total: number;
  contract_active: number;
  contract_amount: number;
  ordered_amount: number;
  execution_rate: number;
  order_total: number;
  order_unlinked: number;
  order_unlinked_amount: number;
}

export const contractExecutionApi = {
  summary: async (): Promise<ApiResponse<ExecutionSummary>> => {
    return apiClient.scm.get('/purchase-contracts/execution-summary');
  },

  execution: async (id: string): Promise<ApiResponse<ContractExecution>> => {
    return apiClient.scm.get(`/purchase-contracts/${id}/execution`);
  },
};
