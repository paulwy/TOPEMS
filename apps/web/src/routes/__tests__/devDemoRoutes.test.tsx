import { afterEach, describe, expect, it, vi } from 'vitest';

/**
 * 演示页（/template-demo、/redesign-demo）不是业务页面：没有导航入口、没有真实数据源，
 * 页内是 mockTemplates 与 setTimeout 假加载。它们此前被无条件注册进生产路由表，
 * 登录后手敲 URL 就能打开；本批把它们收敛到「仅开发环境」，这里是那条边界的断言。
 */
describe('devDemoRoutes：演示页只在开发环境注册', () => {
  afterEach(() => {
    vi.unstubAllEnvs();
    vi.resetModules();
  });

  it('DEV 为真时两条演示页进入路由表', async () => {
    vi.stubEnv('DEV', true);
    vi.resetModules();
    const mod = await import('@/routes/devDemoRoutes');

    expect(mod.DEMO_ROUTES.map((r: { path: string }) => r.path)).toEqual([
      '/template-demo',
      '/redesign-demo',
    ]);
    expect(mod.DEMO_ROUTES.every((r: { page: unknown }) => typeof r.page === 'object')).toBe(true);
  });

  it('DEV 为假时路由表为空，生产不会出现演示入口', async () => {
    vi.stubEnv('DEV', false);
    vi.resetModules();
    const mod = await import('@/routes/devDemoRoutes');

    expect(mod.DEMO_ROUTES).toEqual([]);
  });
});
