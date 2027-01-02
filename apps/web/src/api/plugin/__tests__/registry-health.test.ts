import { beforeEach, describe, expect, it, vi } from 'vitest';

import {
  checkAllPluginsHealth,
  fetchAllPluginInfo,
  getPluginRegistry,
  resetPluginHealthProbeStateForTest,
} from '../registry';
import { deploymentConfig } from '@/config/deployment';

const mocks = vi.hoisted(() => ({
  get: vi.fn(),
  warn: vi.fn(),
  requestHandlers: [],
}));

vi.mock('axios', () => ({
  default: {
    create: vi.fn(() => ({
      get: mocks.get,
      interceptors: {
        request: {
          use: (handler: (config: { headers: Record<string, string> }) => void) =>
            mocks.requestHandlers.push(handler),
        },
      },
    })),
  },
}));

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
  },
}));

vi.mock('@/utils/logger', () => ({
  apiLogger: {
    warn: mocks.warn,
    info: vi.fn(),
    debug: vi.fn(),
    error: vi.fn(),
  },
}));

const pluginCodes = Object.keys(getPluginRegistry());

describe('checkAllPluginsHealth', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetPluginHealthProbeStateForTest();
  });

  it('uses production-reachable /api/{code}/health endpoints and parses response variants', async () => {
    mocks.get.mockImplementation(async (url: string) => {
      if (url === '/api/bi/health/detailed') {
        return {
          data: { success: true, data: { status: 'healthy' } },
          headers: { 'content-type': 'application/json' },
        };
      }
      if (url === '/api/mobile/health') {
        return {
          data: 'Mobile Service OK',
          headers: { 'content-type': 'text/plain' },
        };
      }
      if (url === '/api/erp/health') {
        return {
          data: { message: 'topems-erp is running' },
          headers: { 'content-type': 'application/json' },
        };
      }
      return {
        data: { success: true, data: { status: 'ok' } },
        headers: { 'content-type': 'application/json' },
      };
    });

    const health = await checkAllPluginsHealth({ force: true });
    const urls = mocks.get.mock.calls.map((call) => call[0] as string);

    expect(urls).toHaveLength(pluginCodes.length);
    expect(urls).not.toContain('/plugin-health/erp/api/plugins/health');
    expect(
      urls.every(
        (url) =>
          url.startsWith('/api/') && (url.endsWith('/health') || url.endsWith('/health/detailed'))
      )
    ).toBe(true);
    expect(urls).toContain('/api/bi/health/detailed');
    expect(health.bi).toMatchObject({ healthy: true, status: 'healthy' });
    expect(health.mobile).toMatchObject({ healthy: true, status: 'running' });
    expect(health.erp).toMatchObject({ healthy: true, status: 'running' });
    expect(Object.keys(health)).toHaveLength(pluginCodes.length);
  });

  it('backs off after repeated HTML fallback responses instead of polling every 30 seconds', async () => {
    mocks.get.mockResolvedValue({
      data: '<!doctype html><html><body>SPA fallback</body></html>',
      headers: { 'content-type': 'text/html; charset=utf-8' },
    });

    const first = await checkAllPluginsHealth();
    const second = await checkAllPluginsHealth();

    expect(first).toEqual({});
    expect(second).toEqual({});
    expect(mocks.get).toHaveBeenCalledTimes(pluginCodes.length * 2);
    expect(mocks.warn).toHaveBeenCalledTimes(2);

    const skipped = await checkAllPluginsHealth();
    expect(skipped).toEqual({});
    expect(mocks.get).toHaveBeenCalledTimes(pluginCodes.length * 2);

    await checkAllPluginsHealth({ force: true });
    expect(mocks.get).toHaveBeenCalledTimes(pluginCodes.length * 3);
  });

  it('marks HTTP 5xx probes unhealthy instead of treating them as unknown', async () => {
    mocks.get.mockRejectedValue({ response: { status: 500 } });

    const health = await checkAllPluginsHealth({ force: true });

    expect(health.erp).toMatchObject({ healthy: false });
    expect(health.bi).toMatchObject({ healthy: false });
  });
});

describe('fetchAllPluginInfo', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('uses mounted info endpoints and falls back to static registry rows', async () => {
    mocks.get.mockImplementation(async (url: string) => {
      if (url === '/api/hrm/plugins/info') {
        return {
          status: 200,
          data: {
            success: true,
            data: {
              code: 'hrm',
              name: '人力资源管理',
              version: '0.1.0',
              description: 'HRM',
              author: 'topems',
              category: 'hr',
              plugin_type: 'runtime',
              permissions: [],
            },
          },
          headers: { 'content-type': 'application/json' },
        };
      }
      if (url === '/api/erp/plugins/info') {
        return {
          status: 200,
          data: '<!doctype html><html>SPA fallback</html>',
          headers: { 'content-type': 'text/html; charset=utf-8' },
        };
      }
      return {
        status: 404,
        data: { code: 404, success: false, data: null, message: 'not found' },
        headers: { 'content-type': 'application/json' },
      };
    });

    const infos = await fetchAllPluginInfo();
    const urls = mocks.get.mock.calls.map((call) => call[0] as string);

    expect(infos).toHaveLength(pluginCodes.length);
    expect(infos.map((info) => info.code).sort()).toEqual([...pluginCodes].sort());
    expect(infos.find((info) => info.code === 'hrm')).toMatchObject({ version: '0.1.0' });
    expect(infos.find((info) => info.code === 'erp')).toMatchObject({ version: 'unknown' });
    expect(urls.every((url) => url.startsWith('/api/') && url.endsWith('/plugins/info'))).toBe(
      true
    );
    expect(urls.some((url) => url.includes('/plugin-health/'))).toBe(false);
  });
});

describe('runtime request interceptor', () => {
  it('uses the stored tenant and falls back to the deployment default tenant', () => {
    const handler = mocks.requestHandlers[0];
    expect(typeof handler).toBe('function');

    localStorage.clear();
    const fallbackConfig = { headers: {} };
    handler(fallbackConfig);
    expect(fallbackConfig.headers['X-Tenant-ID']).toBe(deploymentConfig.defaultTenantId);

    localStorage.setItem('current_tenant_id', 'tenant-stored');
    const storedConfig = { headers: {} };
    handler(storedConfig);
    expect(storedConfig.headers['X-Tenant-ID']).toBe('tenant-stored');
  });
});
