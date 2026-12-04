import { apiClient } from '../client';
import type {
  SalesInvoice,
  PurchaseInvoice,
  CollectionRecord,
  PaymentRecord,
  PaginatedResult,
  ApiResponse,
} from '../../types/finance';

// ============================================
// 应收/应付 CRUD（原 erp/receivablePayable.ts 归并入此，消除同名歧义）
// ============================================

import type { Receivable, Payable } from '../erp/types';

export const receivablePayableApi = {
  listSalesInvoices: (params?: {
    customer_id?: string;
    status?: string | string[];
    start_date?: string;
    end_date?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<PaginatedResult<SalesInvoice>>> => {
    return apiClient.finance.get('/receivables', { params });
  },

  getSalesInvoice: (id: string): Promise<ApiResponse<SalesInvoice>> => {
    return apiClient.finance.get(`/receivables/${id}`);
  },

  createSalesInvoice: (data: Partial<SalesInvoice>): Promise<ApiResponse<SalesInvoice>> => {
    return apiClient.finance.post('/receivables', data);
  },

  updateSalesInvoice: (
    id: string,
    data: Partial<SalesInvoice>
  ): Promise<ApiResponse<SalesInvoice>> => {
    return apiClient.finance.put(`/receivables/${id}`, data);
  },

  deleteSalesInvoice: (id: string): Promise<ApiResponse<void>> => {
    return apiClient.finance.delete(`/receivables/${id}`);
  },

  // 批 A（4.2）：应收批量操作
  batchReceivables: (
    invoices: Array<Partial<SalesInvoice>>
  ): Promise<ApiResponse<SalesInvoice[]>> => {
    return apiClient.finance.post('/receivables/batch', { invoices });
  },

  listPurchaseInvoices: (params?: {
    supplier_id?: string;
    status?: string | string[];
    start_date?: string;
    end_date?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<PaginatedResult<PurchaseInvoice>>> => {
    return apiClient.finance.get('/payables', { params });
  },

  getPurchaseInvoice: (id: string): Promise<ApiResponse<PurchaseInvoice>> => {
    return apiClient.finance.get(`/payables/${id}`);
  },

  createPurchaseInvoice: (
    data: Partial<PurchaseInvoice>
  ): Promise<ApiResponse<PurchaseInvoice>> => {
    return apiClient.finance.post('/payables', data);
  },

  updatePurchaseInvoice: (
    id: string,
    data: Partial<PurchaseInvoice>
  ): Promise<ApiResponse<PurchaseInvoice>> => {
    return apiClient.finance.put(`/payables/${id}`, data);
  },

  deletePurchaseInvoice: (id: string): Promise<ApiResponse<void>> => {
    return apiClient.finance.delete(`/payables/${id}`);
  },

  // 批 A（4.2）：应付批量操作
  batchPayables: (
    invoices: Array<Partial<PurchaseInvoice>>
  ): Promise<ApiResponse<PurchaseInvoice[]>> => {
    return apiClient.finance.post('/payables/batch', { invoices });
  },

  listCollections: (params?: {
    customer_id?: string;
    start_date?: string;
    end_date?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<PaginatedResult<CollectionRecord>>> => {
    return apiClient.finance.get('/collections', { params });
  },

  createCollection: (data: Partial<CollectionRecord>): Promise<ApiResponse<CollectionRecord>> => {
    return apiClient.finance.post('/collections', data);
  },

  // 收款核销：把收款单挂接到指定应收台账并核销（同事务回写应收已收/进度态）
  writeOffCollection: (payload: {
    collection_id: string;
    receivable_id: string;
    amount: number | string;
  }): Promise<ApiResponse<CollectionRecord>> => {
    return apiClient.finance.post('/collections/write-off', payload);
  },

  // 收款挂接：仅回填收款↔应收关系（不改金额、不置终态），同客户强校，不校币种
  attachCollection: (payload: {
    collection_id: string;
    receivable_id: string;
  }): Promise<ApiResponse<CollectionRecord>> => {
    return apiClient.finance.post(`/collections/${payload.collection_id}/attach`, {
      receivable_id: payload.receivable_id,
    });
  },

  // 收款解绑：清空挂接关系回待认领（不改金额/币种/状态），pending/confirmed 可解绑，终态锁定
  detachCollection: (collection_id: string): Promise<ApiResponse<CollectionRecord>> => {
    return apiClient.finance.post(`/collections/${collection_id}/detach`);
  },

  // B1 一对多分摊：把收款的一部分核销到指定应收，写分摊明细并累计收款/应收；
  // 同一收款可分次挂不同应收，剩余逐笔递减；同一收款对同一应收重复分摊后端判重拒绝
  allocateCollection: (payload: {
    collection_id: string;
    receivable_id: string;
    amount: number | string;
  }): Promise<ApiResponse<CollectionRecord>> => {
    return apiClient.finance.post(`/collections/${payload.collection_id}/allocate`, {
      receivable_id: payload.receivable_id,
      amount: payload.amount,
    });
  },

  // 应收闭环：paid → written_off 显式核销闭环（无 body）
  settleReceivable: (id: string): Promise<ApiResponse<Receivable>> => {
    return apiClient.finance.post(`/receivables/${id}/settle`);
  },

  // 收款单编辑/删除：后端 /collections/{id} 早已实现 PUT/DELETE，
  // 但前端页面此前用空壳函数返回入参（点保存看似成功、实际没落库）
  updateCollection: (
    id: string,
    data: Partial<CollectionRecord>
  ): Promise<ApiResponse<CollectionRecord>> => {
    return apiClient.finance.put(`/collections/${id}`, data);
  },

  deleteCollection: (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.finance.delete(`/collections/${id}`);
  },

  // 收款确认：pending → confirmed，同事务回写应收/发票已收；终态或重复确认返回冲突
  confirmCollection: (collection_id: string): Promise<ApiResponse<CollectionRecord>> => {
    return apiClient.finance.post(`/collections/${collection_id}/confirm`);
  },

  // 收款记录导出：后端信封 data 为 CSV 文本，封装层转为 Blob 供前端下载
  exportCollectionRecords: async (params: {
    customer_id?: string;
    start_date?: string;
    end_date?: string;
    format?: 'csv' | 'xlsx';
  }): Promise<Blob> => {
    const resp = await apiClient.finance.get<string>('/collections/export', {
      params,
    });
    return new Blob([resp?.data ?? ''], { type: 'text/csv;charset=utf-8' });
  },

  listPayments: (params?: {
    supplier_id?: string;
    start_date?: string;
    end_date?: string;
    page?: number;
    page_size?: number;
  }): Promise<ApiResponse<PaginatedResult<PaymentRecord>>> => {
    return apiClient.finance.get('/ap/payments', { params });
  },

  createPayment: (data: Partial<PaymentRecord>): Promise<ApiResponse<PaymentRecord>> => {
    return apiClient.finance.post('/ap/payments', data);
  },

  approvePayment: (id: string): Promise<ApiResponse<PaymentRecord>> => {
    return apiClient.finance.post(`/ap/payments/${id}/approve`);
  },

  rejectPayment: (id: string): Promise<ApiResponse<PaymentRecord>> => {
    return apiClient.finance.post(`/ap/payments/${id}/reject`);
  },

  reconcile: (params: {
    type: 'ar' | 'ap';
    invoice_id: string;
    record_ids: string[];
  }): Promise<ApiResponse<void>> => {
    return apiClient.finance.post('/reconcile', params);
  },

  autoReconcile: (params: {
    type: 'ar' | 'ap';
    entity_id: string;
    period: string;
  }): Promise<ApiResponse<{ reconciled: number }>> => {
    return apiClient.finance.post('/reconcile/auto', params);
  },

  getReceivableAging: (params: {
    company_id?: string;
    customer_ids?: string[];
    as_of_date: string;
  }): Promise<
    ApiResponse<{
      items: {
        customer_id: string;
        customer_name: string;
        total: number;
        current: number;
        over_30: number;
        over_60: number;
        over_90: number;
        over_180: number;
      }[];
      total: number;
    }>
  > => {
    return apiClient.finance.get('/ar/aging', { params });
  },

  getPayableAging: (params: {
    company_id?: string;
    supplier_ids?: string[];
    as_of_date: string;
  }): Promise<
    ApiResponse<{
      items: {
        supplier_id: string;
        supplier_name: string;
        total: number;
        current: number;
        over_30: number;
        over_60: number;
        over_90: number;
        over_180: number;
      }[];
      total: number;
    }>
  > => {
    return apiClient.finance.get('/ap/aging', { params });
  },
};

export default receivablePayableApi;

interface ReceivablePayableQueryParams {
  page?: number;
  page_size?: number;
  search?: string;
  status?: string;
  [key: string]: unknown;
}

const buildReceivablePayableParams = (
  params?: ReceivablePayableQueryParams
): Record<string, unknown> | undefined => {
  if (!params) return undefined;
  const { page, page_size: pageSize, ...rest } = params;
  const out: Record<string, unknown> = { ...rest };
  if (page !== undefined) out.page = page;
  if (pageSize !== undefined) out.page_size = pageSize;
  return out;
};

export const receivableApi = {
  list: (
    params?: ReceivablePayableQueryParams
  ): Promise<ApiResponse<PaginatedResult<Receivable>>> => {
    return apiClient.finance.get('/receivables', { params: buildReceivablePayableParams(params) });
  },
  get: (id: string): Promise<ApiResponse<Receivable>> => {
    return apiClient.finance.get(`/receivables/${id}`);
  },
  create: (data: Partial<Receivable>): Promise<ApiResponse<Receivable>> => {
    return apiClient.finance.post('/receivables', data);
  },
  update: (id: string, data: Partial<Receivable>): Promise<ApiResponse<Receivable>> => {
    return apiClient.finance.put(`/receivables/${id}`, data);
  },
  delete: (id: string): Promise<ApiResponse<string>> => {
    return apiClient.finance.delete(`/receivables/${id}`);
  },
};

export const payableApi = {
  list: (params?: ReceivablePayableQueryParams): Promise<ApiResponse<PaginatedResult<Payable>>> => {
    return apiClient.finance.get('/payables', { params: buildReceivablePayableParams(params) });
  },
  get: (id: string): Promise<ApiResponse<Payable>> => {
    return apiClient.finance.get(`/payables/${id}`);
  },
  create: (data: Partial<Payable>): Promise<ApiResponse<Payable>> => {
    return apiClient.finance.post('/payables', data);
  },
  update: (id: string, data: Partial<Payable>): Promise<ApiResponse<Payable>> => {
    return apiClient.finance.put(`/payables/${id}`, data);
  },
  delete: (id: string): Promise<ApiResponse<string>> => {
    return apiClient.finance.delete(`/payables/${id}`);
  },
};
