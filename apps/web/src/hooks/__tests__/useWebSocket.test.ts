import { describe, it, expect, vi, beforeEach } from 'vitest';

// 覆盖 D3 真机复核暴露的两处前端握手缺口：
//  1. 单例 webSocketService 握手 URL 必须携带当前登录 token（此前 authToken 恒为 null）；
//  2. 超管握手必须附 tenant_id，优先级 current_tenant_id > tenant_id > JWT tenant_id claim。

const TOKEN = 'test-ws-token-placeholder-0001';
const TENANT = '00000000-0000-0000-0000-000000000001';

interface MockWs {
  url: string;
  readyState: number;
  close: ReturnType<typeof vi.fn>;
  send: ReturnType<typeof vi.fn>;
}

function installMockWs(): MockWs[] {
  const instances: MockWs[] = [];
  class MockWebSocket {
    static readonly OPEN = 1;
    readyState = 0;
    close = vi.fn();
    send = vi.fn();
    url: string;
    constructor(url: string) {
      this.url = url;
      instances.push(this);
    }
  }
  vi.stubGlobal('WebSocket', MockWebSocket);
  return instances;
}

// 每用例重置模块，拿到全新单例（避免上一用例悬挂的 connectionPromise 串状态）。
async function loadService() {
  vi.resetModules();
  const mod = await import('@/hooks/useWebSocket');
  return mod.webSocketService as {
    connect: () => Promise<void>;
    setAuthToken: (token: string | null) => void;
  };
}

function parse(url: string) {
  return new URL(url);
}

function makeJwt(payload: Record<string, unknown>): string {
  const encode = (value: unknown) =>
    Buffer.from(JSON.stringify(value), 'utf8').toString('base64url');
  return `${encode({ alg: 'HS256', typ: 'JWT' })}.${encode(payload)}.signature`;
}

describe('webSocketService 单例握手鉴权注入', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  it('普通用户：握手 URL 携带 localStorage token，不附 tenant_id', async () => {
    const instances = installMockWs();
    localStorage.setItem('token', TOKEN);
    const svc = await loadService();
    svc.connect(); // executor 同步完成 new WebSocket；onopen 不触发，不等待悬挂 Promise
    expect(instances).toHaveLength(1);
    const params = parse(instances[0].url).searchParams;
    expect(params.get('token')).toBe(TOKEN);
    expect(params.get('tenant_id')).toBeNull();
  });

  it('超管：回落 tenant_id 键，握手同时带 token 与 tenant_id', async () => {
    const instances = installMockWs();
    localStorage.setItem('token', TOKEN);
    localStorage.setItem('user', JSON.stringify({ is_superuser: true }));
    localStorage.setItem('tenant_id', TENANT);
    const svc = await loadService();
    svc.connect();
    const params = parse(instances[0].url).searchParams;
    expect(params.get('token')).toBe(TOKEN);
    expect(params.get('tenant_id')).toBe(TENANT);
  });

  it('超管：current_tenant_id 优先于 tenant_id', async () => {
    const instances = installMockWs();
    localStorage.setItem('token', TOKEN);
    localStorage.setItem('user', JSON.stringify({ is_superuser: true }));
    localStorage.setItem('current_tenant_id', TENANT);
    localStorage.setItem('tenant_id', '00000000-0000-0000-0000-000000000002');
    const svc = await loadService();
    svc.connect();
    expect(parse(instances[0].url).searchParams.get('tenant_id')).toBe(TENANT);
  });

  it('超管：localStorage 无租户键时回退 JWT tenant_id claim', async () => {
    const instances = installMockWs();
    localStorage.setItem('token', makeJwt({ tenant_id: TENANT }));
    localStorage.setItem('user', JSON.stringify({ is_superuser: true }));
    const svc = await loadService();
    svc.connect();
    const params = parse(instances[0].url).searchParams;
    expect(params.get('token')).toBe(makeJwt({ tenant_id: TENANT }));
    expect(params.get('tenant_id')).toBe(TENANT);
  });

  it('超管：current_tenant_id 优先于 JWT claim（切换租户后）', async () => {
    const instances = installMockWs();
    const otherTenant = '00000000-0000-0000-0000-000000000002';
    localStorage.setItem('token', makeJwt({ tenant_id: TENANT }));
    localStorage.setItem('user', JSON.stringify({ is_superuser: true }));
    localStorage.setItem('current_tenant_id', otherTenant);
    const svc = await loadService();
    svc.connect();
    expect(parse(instances[0].url).searchParams.get('tenant_id')).toBe(otherTenant);
  });

  it('普通用户：即使 JWT 含 tenant_id 也不附加（租户由后端按 claim 解析）', async () => {
    const instances = installMockWs();
    localStorage.setItem('token', makeJwt({ tenant_id: TENANT }));
    localStorage.setItem('user', JSON.stringify({ is_superuser: false }));
    const svc = await loadService();
    svc.connect();
    expect(parse(instances[0].url).searchParams.get('tenant_id')).toBeNull();
  });

  it('超管：JWT 损坏或无 tenant claim 时不抛错且不附 tenant_id', async () => {
    const instances = installMockWs();
    localStorage.setItem('token', 'not-a-jwt');
    localStorage.setItem('user', JSON.stringify({ is_superuser: true }));
    const svc = await loadService();
    svc.connect();
    expect(parse(instances[0].url).searchParams.get('tenant_id')).toBeNull();
  });

  it('无登录 token：握手 URL 不附 token/tenant_id', async () => {
    const instances = installMockWs();
    const svc = await loadService();
    svc.connect();
    const params = parse(instances[0].url).searchParams;
    expect(params.get('token')).toBeNull();
    expect(params.get('tenant_id')).toBeNull();
  });

  it('显式 setAuthToken 优先于 localStorage token', async () => {
    const instances = installMockWs();
    localStorage.setItem('token', 'local-token');
    const svc = await loadService();
    svc.setAuthToken('explicit-token');
    svc.connect();
    expect(parse(instances[0].url).searchParams.get('token')).toBe('explicit-token');
  });
});
