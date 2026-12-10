/**
 * ERP · 合并报表科目映射（svc/erp/src/modules/consolidation/account_mapping_api.rs）
 *
 * 路由：
 *   GET    /consolidation/account-mappings             生效映射 + 现金流量科目前缀
 *   POST   /consolidation/account-mappings             新增/更新一条（upsert）
 *   DELETE /consolidation/account-mappings/{prefix}    软删除一条
 *
 * 查询要 `erp:read`，写入要 `erp:consolidation-report:write`。
 */
import apiClient from '../client';

export type AccountMappingSource = 'config' | 'default';

export interface AccountMappingRule {
  account_prefix: string;
  /** `current_assets` / `cash` / `revenue` 等后端字段码 */
  report_field: string;
  /** `debit` / `credit` / `contra_debit` */
  balance_side: string;
  source: AccountMappingSource;
  note?: string | null;
}

export interface AccountMappingView {
  source: AccountMappingSource;
  rules: AccountMappingRule[];
  /** 现金流量取数使用的科目前缀（已去掉通配符） */
  cash_prefixes: string[];
}

export interface UpsertAccountMappingRequest {
  account_prefix: string;
  report_field: string;
  balance_side: string;
  note?: string | null;
}

export const getAccountMappings = async (): Promise<AccountMappingView> => {
  const res = await apiClient.erp.get<AccountMappingView>('/consolidation/account-mappings');
  return res.data as AccountMappingView;
};

export const upsertAccountMapping = async (
  req: UpsertAccountMappingRequest
): Promise<{ account_prefix: string; report_field: string; balance_side: string }> => {
  const res = await apiClient.erp.post<{
    account_prefix: string;
    report_field: string;
    balance_side: string;
  }>('/consolidation/account-mappings', req);
  return res.data;
};

export const deleteAccountMapping = async (prefix: string): Promise<void> => {
  await apiClient.erp.delete<{ account_prefix: string }>(
    `/consolidation/account-mappings/${encodeURIComponent(prefix)}`
  );
};
