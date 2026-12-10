/**
 * 现金流量项目相关的前端判定。
 *
 * 现金类科目前缀必须与后端取数口径一致（`financials.rs` 的
 * `1001 库存现金 / 1002 银行存款 / 1012 其他货币资金`），
 * 否则前端标了、后端不取，用户会以为数据已就绪。
 */
export const CASH_ACCOUNT_PREFIXES = ['1001', '1002', '1012'] as const;

export const isCashAccount = (code?: string): boolean =>
  !!code && CASH_ACCOUNT_PREFIXES.some((prefix) => code.startsWith(prefix));
