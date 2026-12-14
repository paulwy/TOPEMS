import { describe, it, expect, vi, beforeEach } from 'vitest';
import {
  rateLimitConfigApi,
  toPathRulesArray,
  toPathRulesObject,
  type RateLimitConfig,
} from '../admin/rateLimitConfig';
import { apiClient } from '../client';

vi.mock('../client', () => ({
  apiClient: {
    core: {
      get: vi.fn(),
      post: vi.fn(),
      put: vi.fn(),
    },
  },
}));

const mockCore = apiClient.core as unknown as {
  get: ReturnType<typeof vi.fn>;
  post: ReturnType<typeof vi.fn>;
  put: ReturnType<typeof vi.fn>;
};

const WIRE_CONFIG = {
  enabled: true,
  by_tenant: false,
  by_user: true,
  by_ip: true,
  by_global: false,
  tenant_default: { requests: 500, window_secs: 60, priority: 0 },
  user_default: { requests: 500, window_secs: 60, priority: 0 },
  ip_default: { requests: 500, window_secs: 60, priority: 0 },
  global_default: { requests: 500, window_secs: 60, priority: 0 },
  path_rules: { '/api/erp': { requests: 200, window_secs: 60, priority: 1 } },
  skip_paths: ['/health'],
};

describe('rateLimitConfigApi', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('读取时把对象形态 path_rules 归一成数组', async () => {
    mockCore.get.mockResolvedValue({ success: true, data: WIRE_CONFIG });
    const res = await rateLimitConfigApi.get();
    expect(mockCore.get).toHaveBeenCalledWith('/iam/v1/rate-limit/config');
    expect(res.data?.path_rules).toEqual([
      { path: '/api/erp', rule: { requests: 200, window_secs: 60, priority: 1 } },
    ]);
  });

  it('保存时把数组形态 path_rules 转回对象', async () => {
    mockCore.put.mockResolvedValue({ success: true, data: WIRE_CONFIG });
    const next: RateLimitConfig = {
      ...WIRE_CONFIG,
      path_rules: [{ path: '/api/erp', rule: { requests: 200, window_secs: 60, priority: 1 } }],
    };
    await rateLimitConfigApi.update(next);
    expect(mockCore.put).toHaveBeenCalledWith('/iam/v1/rate-limit/config', {
      ...WIRE_CONFIG,
      path_rules: { '/api/erp': { requests: 200, window_secs: 60, priority: 1 } },
    });
  });

  it('恢复默认打 reset 端点（不能是原路径的 POST）', async () => {
    mockCore.post.mockResolvedValue({ success: true, data: WIRE_CONFIG });
    const res = await rateLimitConfigApi.reset();
    expect(mockCore.post).toHaveBeenCalledWith('/iam/v1/rate-limit/config/reset', {});
    expect(res.success).toBe(true);
  });

  it('非重放配置读写走 anti-replay 子路径', async () => {
    const anti = {
      enabled: false,
      tolerance_secs: 300,
      nonce_cache_secs: 600,
      timestamp_header: 'X-Request-Timestamp',
      nonce_header: 'X-Request-Nonce',
      enforce_paths: [],
    };
    mockCore.get.mockResolvedValue({ success: true, data: anti });
    mockCore.put.mockResolvedValue({ success: true, data: anti });

    await rateLimitConfigApi.getAntiReplay();
    await rateLimitConfigApi.updateAntiReplay(anti);

    expect(mockCore.get).toHaveBeenCalledWith('/iam/v1/rate-limit/config/anti-replay');
    expect(mockCore.put).toHaveBeenCalledWith('/iam/v1/rate-limit/config/anti-replay', anti);
  });

  it('path_rules 缺省/异常时归一为空数组，不抛错', () => {
    expect(toPathRulesArray(undefined)).toEqual([]);
    expect(toPathRulesArray(null)).toEqual([]);
    expect(toPathRulesArray({})).toEqual([]);
    expect(toPathRulesObject([])).toEqual({});
  });
});
