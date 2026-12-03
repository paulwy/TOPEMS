export const BASE_URL = process.env.BASE_URL || 'http://localhost:3001';
export const API_URL = process.env.API_URL || 'http://localhost:8000';

// ── 租户头补全（2026-12-03）─────────────────────────────────────────────
// 后端 W7 严格租户策略下，只有 JWT 没有租户标识会直接 400「缺少租户上下文」；
// 前端统一 axios 拦截器（apps/web/src/api/client.ts）会自动注入 x-tenant-id，
// 但 spec 里的裸 fetch 不会。这里在模块加载时给指向 API_URL 的 fetch 补上默认租户，
// 避免 18 个数据流 spec 各自重复写同一行（也避免漏一个就整条 spec 失败）。
export const TENANT_ID = process.env.E2E_TENANT_ID || '00000000-0000-0000-0000-000000000001';

{
  const g = globalThis as unknown as { fetch: typeof fetch; __topemsTenantFetchPatched?: boolean };
  if (!g.__topemsTenantFetchPatched) {
    const original = g.fetch.bind(globalThis);
    g.fetch = ((input: any, init?: any) => {
      const url = typeof input === 'string' ? input : input?.url ?? '';
      if (url.startsWith(API_URL)) {
        const headers = new Headers(init?.headers ?? (typeof input !== 'string' ? input.headers : undefined));
        if (!headers.has('x-tenant-id')) headers.set('x-tenant-id', TENANT_ID);
        return original(input, { ...(init ?? {}), headers });
      }
      return original(input, init);
    }) as typeof fetch;
    g.__topemsTenantFetchPatched = true;
  }
}

export const TEST_ACCOUNTS = {
  superadmin: { username: 'admin', password: 'admin123' },
  admin: { username: 'admin_admin', password: 'admin123' },
  hr_admin: { username: 'hr_admin', password: 'admin123' },
  employee: { username: 'employee', password: 'admin123' },
};

// 生成 mock JWT token（用于测试环境 fallback）
function generateMockToken(username: string, role: string = 'admin'): string {
  const header = Buffer.from(JSON.stringify({ alg: 'HS256', typ: 'JWT' })).toString('base64url');
  const payload = Buffer.from(JSON.stringify({
    sub: username,
    role,
    tenant_id: 'test-tenant',
    user_id: `user_${username}`,
    exp: Math.floor(Date.now() / 1000) + 86400,
    iat: Math.floor(Date.now() / 1000),
  })).toString('base64url');
  return `${header}.${payload}.mock-signature-for-testing`;
}

export async function apiLogin(username: string, password: string): Promise<string> {
  // 高负载下 IAM 偶发 401/500/连接失败，重试三次降低 flake（全量回归曾连续 mock token）
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      const response = await fetch(`${API_URL}/api/core/iam/auth/login`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ username, password }),
      });

      const data = await response.json();
      if (data.code !== 0) {
        throw new Error(`登录失败: ${data.message}`);
      }

      return data.data.access_token || data.data.token || data.token || '';
    } catch (error) {
      if (attempt === 1) {
        // Fallback：mock token 改为 opt-in（默认关闭）。
        // 批 C-1：后端栈不齐时 mock token 会造成 401 假失败并误判「redirect:/login」。
        // 仅当显式 ALLOW_MOCK_TOKEN=1 才回退；否则抛错，要求先起真后端栈（scripts/dev/run-e2e-stack.sh login）。
        if (process.env.ALLOW_MOCK_TOKEN === '1') {
          console.warn(`[apiLogin] IAM 服务不可用，使用 mock token（ALLOW_MOCK_TOKEN=1）: ${(error as Error).message}`);
          const role = username.includes('admin') ? 'superadmin' : 'employee';
          return generateMockToken(username, role);
        }
        throw new Error(
          `IAM 登录不可用且 ALLOW_MOCK_TOKEN≠1：请先起真后端栈（scripts/dev/run-e2e-stack.sh login）。原因：${(error as Error).message}`,
        );
      }
      // 首次/二次失败：退避后重试（高负载下 IAM 偶发 401/500/连接重置）
      await new Promise((r) => setTimeout(r, 600 + attempt * 500));
    }
  }
  // unreachable
  return '';
}

export async function authRequest(
  token: string,
  method: string,
  path: string,
  body?: Record<string, unknown>
): Promise<Response> {
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    Authorization: `Bearer ${token}`,
  };

  const response = await fetch(`${API_URL}${path}`, {
    method,
    headers,
    body: body ? JSON.stringify(body) : undefined,
  });

  return response;
}

export async function ensureTestAccounts(): Promise<void> {
  const superadminToken = await apiLogin(TEST_ACCOUNTS.superadmin.username, TEST_ACCOUNTS.superadmin.password);

  for (const [key, account] of Object.entries(TEST_ACCOUNTS)) {
    if (key === 'superadmin') continue;

    try {
      await apiLogin(account.username, account.password);
    } catch {
      const email = `${account.username}@test.com`;
      const response = await authRequest(superadminToken, 'POST', '/api/iam/users', {
        username: account.username,
        email,
        password: account.password,
        full_name: `测试用户 - ${account.username}`,
      });

      if (!response.ok) {
        const errorData = await response.json().catch(() => ({}));
        if (!errorData.message?.includes('数据重复')) {
          console.warn(`创建测试账号 ${account.username} 失败:`, errorData.message);
        }
      }
    }
  }
}

export async function createAuthenticatedContext(
  browser: any,
  username: string = TEST_ACCOUNTS.superadmin.username,
  password: string = TEST_ACCOUNTS.superadmin.password
): Promise<any> {
  const token = await apiLogin(username, password);
  
  // 创建 mock 用户数据（使用 AuthProvider 期望的格式）
  const mockUser = {
    id: `user_${username}`,
    username,
    email: `${username}@test.com`,
    name: username,
    full_name: username,
    fullName: username,
    role: username.includes('admin') ? 'superadmin' : 'employee',
    is_active: true,
    isActive: true,
    is_superuser: username.includes('admin'),
    isSuperuser: username.includes('admin'),
    tenant_id: 'test-tenant',
    tenantId: 'test-tenant',
  };
  
  const mockRoles = [username.includes('admin') ? 'superadmin' : 'employee'];
  const mockPermissions = ['*'];
  
  // authStore 的持久化数据格式
  const authStorageData = {
    state: {
      user: mockUser,
      token,
      permissions: mockPermissions,
      roles: mockRoles,
    },
    version: 0,
  };
  
  const context = await browser.newContext({
    storageState: {
      cookies: [],
      origins: [
        {
          origin: BASE_URL,
          localStorage: [
            // AuthProvider (useAuth.tsx) 使用的 key
            { name: 'token', value: token },
            { name: 'user', value: JSON.stringify(mockUser) },
            { name: 'roles', value: JSON.stringify(mockRoles) },
            { name: 'permissions', value: JSON.stringify(mockPermissions) },
            { name: 'token_expiry', value: String(Date.now() + 86400000) },
            // session.ts 使用的 key
            { name: 'topems_user', value: JSON.stringify(mockUser) },
            { name: 'last_activity', value: String(Date.now()) },
            // authStore (zustand persist) 使用的 key
            { name: 'topems-auth-storage', value: JSON.stringify(authStorageData) },
          ],
        },
      ],
    },
  });

  return context;
}

export async function createAuthenticatedPage(browser: any, username: string, password: string): Promise<any> {
  const context = await createAuthenticatedContext(browser, username, password);
  const page = await context.newPage();
  return { page, context };
}

export async function getStorageStatePath(username: string): Promise<string> {
  return `e2e/auth-state-${username}.json`;
}

export async function saveStorageState(page: any, username: string): Promise<void> {
  const path = await getStorageStatePath(username);
  await page.context().storageState({ path });
}

export async function loadStorageState(browser: any, username: string): Promise<any> {
  const path = await getStorageStatePath(username);
  return browser.newContext({ storageState: path });
}