/**
 * 限流 / 非重放配置 API（admin 页）
 *
 * 后端：`svc/unified-core/src/routes/rate_limit_config.rs`，挂在 `/api/core/iam/v1/rate-limit/config`。
 * - GET  /rate-limit/config          读当前限流配置
 * - PUT  /rate-limit/config          整体覆盖写
 * - POST /rate-limit/config/reset    恢复出厂默认（默认值由后端 `RateLimitConfig::default()` 决定）
 * - GET/PUT /rate-limit/config/anti-replay  读写非重放配置
 *
 * 两个口径都在本层收口，页面只处理数组形态：
 * - 线上 `path_rules` 是 `{ path: rule }` 对象，页面用的是 `PathRule[]`；
 * - 「恢复默认」必须打后端 reset，默认值只允许后端一处定义。页面里曾自己拼一份
 *   DEFAULT_CONFIG 去 POST 原路径（只挂 GET/PUT，必然 405），且那份值与后端早已漂移。
 */
import { apiClient } from '@/api/client';
import type { ApiResponse } from '@/api/client';

export interface RateLimitRule {
  requests: number;
  window_secs: number;
  priority: number;
}

export interface RateLimitPathRule {
  path: string;
  rule: RateLimitRule;
}

/** 页面/调用方使用的形态：path_rules 一律是数组 */
export interface RateLimitConfig {
  enabled: boolean;
  by_tenant: boolean;
  by_user: boolean;
  by_ip: boolean;
  by_global: boolean;
  tenant_default: RateLimitRule;
  user_default: RateLimitRule;
  ip_default: RateLimitRule;
  global_default: RateLimitRule;
  path_rules: RateLimitPathRule[];
  skip_paths: string[];
  updated_at?: string;
}

/** 线上形态：path_rules 是 `{ path: rule }` 对象 */
type WireRateLimitConfig = Omit<RateLimitConfig, 'path_rules'> & {
  path_rules?: Record<string, RateLimitRuleWire> | RateLimitPathRule[];
};

interface RateLimitRuleWire {
  requests?: number;
  window_secs?: number;
  priority?: number;
}

export interface AntiReplayConfig {
  enabled: boolean;
  tolerance_secs: number;
  nonce_cache_secs: number;
  timestamp_header: string;
  nonce_header: string;
  enforce_paths: string[];
}

const BASE = '/iam/v1/rate-limit/config';

/** 对象形态 `{ path: rule }` → 数组形态 `[{ path, rule }]` */
export const toPathRulesArray = (rules: unknown): RateLimitPathRule[] => {
  if (Array.isArray(rules)) return rules as RateLimitPathRule[];
  if (rules && typeof rules === 'object') {
    return Object.entries(rules as Record<string, RateLimitRuleWire>).map(([path, rule]) => ({
      path,
      rule: {
        requests: rule?.requests ?? 0,
        window_secs: rule?.window_secs ?? 60,
        priority: rule?.priority ?? 0,
      },
    }));
  }
  return [];
};

/** 数组形态 → 对象形态（保存时回写给后端） */
export const toPathRulesObject = (rules: RateLimitPathRule[]): Record<string, RateLimitRule> =>
  Object.fromEntries(
    rules.map((r) => [
      r.path,
      { requests: r.rule.requests, window_secs: r.rule.window_secs, priority: r.rule.priority },
    ])
  );

function normalize(res: ApiResponse<WireRateLimitConfig>): ApiResponse<RateLimitConfig> {
  if (!res.data) return res as unknown as ApiResponse<RateLimitConfig>;
  return { ...res, data: { ...res.data, path_rules: toPathRulesArray(res.data.path_rules) } };
}

export const rateLimitConfigApi = {
  get: async (): Promise<ApiResponse<RateLimitConfig>> =>
    normalize(await apiClient.core.get<WireRateLimitConfig>(BASE)),

  update: async (next: RateLimitConfig): Promise<ApiResponse<RateLimitConfig>> =>
    normalize(
      await apiClient.core.put<WireRateLimitConfig>(BASE, {
        ...next,
        path_rules: toPathRulesObject(next.path_rules),
      })
    ),

  /** 恢复出厂默认：无入参，返回生效中的配置（后端决定默认值） */
  reset: async (): Promise<ApiResponse<RateLimitConfig>> =>
    normalize(await apiClient.core.post<WireRateLimitConfig>(`${BASE}/reset`, {})),

  getAntiReplay: async (): Promise<ApiResponse<AntiReplayConfig>> =>
    apiClient.core.get<AntiReplayConfig>(`${BASE}/anti-replay`),

  updateAntiReplay: async (next: AntiReplayConfig): Promise<ApiResponse<AntiReplayConfig>> =>
    apiClient.core.put<AntiReplayConfig>(`${BASE}/anti-replay`, next),
};
