/**
 * Finance · 报表订阅（/reports/subscriptions）
 *
 * 后端 `svc/finance/src/modules/financial_reports.rs`：读写真实表
 * `finance.finance_report_subscriptions`（tenant_id + 软删 + FORCE RLS）。
 * - `GET`：`finance:report:read`，支持 report_type / isactive / page / page_size；
 * - `POST` / `PUT` / `DELETE`：`finance:admin`；PUT 为部分更新（未传字段保留原值），
 *   DELETE 为软删。
 * 白名单：report_type ∈ balance_sheet / income_statement / cash_flow；
 * frequency ∈ daily / weekly / monthly / quarterly / yearly；format ∈ pdf / xlsx / csv。
 * 订阅投递（send-now）与执行历史后端已诚实下线，前端不提供这两个入口。
 */
import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export type ReportSubscriptionType = 'balance_sheet' | 'income_statement' | 'cash_flow';
export type ReportSubscriptionFrequency = 'daily' | 'weekly' | 'monthly' | 'quarterly' | 'yearly';
export type ReportSubscriptionFormat = 'pdf' | 'xlsx' | 'csv';

export interface ReportSubscription {
  id: string;
  name: string;
  report_type: string;
  org_ids: string[] | null;
  periods: string[] | null;
  frequency: string;
  format: string;
  recipients: string[] | null;
  enabled: boolean;
  last_run_at?: string | null;
  next_run_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface ReportSubscriptionPage {
  items: ReportSubscription[];
  total: number;
  page: number;
  page_size: number;
  total_pages: number;
}

export interface ReportSubscriptionQuery {
  report_type?: string;
  isactive?: boolean;
  page?: number;
  page_size?: number;
}

export interface ReportSubscriptionInput {
  name: string;
  report_type: ReportSubscriptionType;
  frequency: ReportSubscriptionFrequency;
  format: ReportSubscriptionFormat;
  org_ids: string[];
  periods: string[];
  recipients: string[];
  isactive: boolean;
}

export const reportSubscriptionApi = {
  list: (params: ReportSubscriptionQuery = {}): Promise<ApiResponse<ReportSubscriptionPage>> =>
    apiClient.finance.get('/reports/subscriptions', { params }),

  create: (input: ReportSubscriptionInput): Promise<ApiResponse<ReportSubscription>> =>
    apiClient.finance.post('/reports/subscriptions', input),

  update: (
    id: string,
    patch: Partial<ReportSubscriptionInput>
  ): Promise<ApiResponse<ReportSubscription>> =>
    apiClient.finance.put(`/reports/subscriptions/${id}`, patch),

  remove: (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.finance.delete(`/reports/subscriptions/${id}`),
};

export default reportSubscriptionApi;
