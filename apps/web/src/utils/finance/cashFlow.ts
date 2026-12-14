/**
 * 现金流量项目相关的前端判定。
 *
 * 现金类科目前缀以后端科目映射配置为准（`erp.consolidation_account_mapping`
 * 里 `report_field = 'cash'` 的前缀，接口 `/consolidation/account-mappings`
 * 的 `cash_prefixes`）；配置表为空时后端回落准则默认三前缀
 * `1001 / 1002 / 1012`，这里用同一份兜底，保证页面未加载配置时也不误判。
 */
import { getAccountMappings } from '@/api/consolidation/accountMappings';

export const DEFAULT_CASH_ACCOUNT_PREFIXES = ['1001', '1002', '1012'] as const;

let cashPrefixes: string[] = [...DEFAULT_CASH_ACCOUNT_PREFIXES];
let loaded = false;
let inflight: Promise<string[]> | null = null;

/** 本次会话生效的现金类科目前缀（同步读取，供渲染使用） */
export const getCashAccountPrefixes = (): string[] => cashPrefixes;

export const isCashAccount = (code?: string): boolean =>
  !!code && cashPrefixes.some((prefix) => code.startsWith(prefix));

/**
 * 拉取一次科目映射，覆盖本地前缀缓存。失败保持默认兜底，不阻塞页面。
 * 并发调用会复用同一个请求。
 */
export const initCashAccountPrefixes = async (force = false): Promise<string[]> => {
  if (loaded && !force) return cashPrefixes;
  if (inflight) return inflight;
  inflight = (async () => {
    try {
      const view = await getAccountMappings();
      if (view?.cash_prefixes?.length) {
        cashPrefixes = view.cash_prefixes;
      }
      loaded = true;
      return cashPrefixes;
    } catch {
      return cashPrefixes;
    } finally {
      inflight = null;
    }
  })();
  return inflight;
};
