import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  workers: process.env.CI ? 2 : undefined,
  reporter: [
    ['html', { outputFolder: 'playwright-report/api' }],
    ['list'],
  ],

  use: {
    baseURL: process.env.BASE_URL || 'http://localhost:3001',
    // 前端是 PWA（src/lib/pwa.ts 注册 Service Worker）。SW 接管的 fetch 不经过
    // page.route 拦截，且会缓存 API GET：mock 类用例 routeHits=0、数据被旧缓存顶掉
    // 都由此而来。UI 矩阵不测 SW 行为，统一屏蔽，保证网络可观测、可 mock。
    serviceWorkers: 'block',
    trace: 'on-first-retry',
    screenshot: 'only-on-failure',
    video: 'retain-on-failure',
  },
});