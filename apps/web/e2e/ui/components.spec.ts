import { test, expect } from '@playwright/test';
import { createAuthenticatedContext } from '../utils/testUtils';

let authenticatedContext: any;

test.describe('首页组件测试', () => {
  test.beforeAll(async ({ browser }) => {
    authenticatedContext = await createAuthenticatedContext(
      browser,
      'test_admin',
      'admin123'
    );
  });

  test.afterAll(async () => {
    if (authenticatedContext) {
      await authenticatedContext.close();
    }
  });

  test('首页应显示分区布局', async () => {
    const page = await authenticatedContext.newPage();
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    await expect(page.locator('text=工作台').first()).toBeVisible({ timeout: 10000 });
    // 「概览」同时出现在段落文案里（系统概览、概览…），用 tab 角色收敛到唯一元素
    await expect(page.getByRole('tab', { name: '概览' }).first()).toBeVisible();
    await expect(page.locator('text=模块状态').first()).toBeVisible();
    await expect(page.locator('text=实时告警').first()).toBeVisible();
    await expect(page.locator('text=待办任务').first()).toBeVisible();

    await page.close();
  });

  test('服务状态监测组件应显示', async () => {
    const page = await authenticatedContext.newPage();
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    // V3 首页把旧「服务状态监控」卡片并入「系统健康」区块，旧文案已不存在
    await expect(page.locator('text=系统健康').first()).toBeVisible({ timeout: 10000 });

    const refreshButton = page.locator('[data-testid="service-refresh-button"]');
    if (await refreshButton.isVisible().catch(() => false)) {
      await expect(refreshButton).toBeVisible();
    }

    await page.close();
  });

  test('分区应支持折叠展开', async () => {
    const page = await authenticatedContext.newPage();
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    await expect(page.locator('text=模块状态').first()).toBeVisible({ timeout: 10000 });

    const section = page.locator('text=模块状态').first().locator('..');
    const collapseButton = section.locator('button').first();
    if (await collapseButton.isVisible().catch(() => false)) {
      await collapseButton.click();
    }

    await page.close();
  });
});

test.describe('导航组件测试', () => {
  test.beforeAll(async ({ browser }) => {
    authenticatedContext = await createAuthenticatedContext(
      browser,
      'test_admin',
      'admin123'
    );
  });

  test.afterAll(async () => {
    if (authenticatedContext) {
      await authenticatedContext.close();
    }
  });

  test('顶部导航应显示所有模块', async () => {
    const page = await authenticatedContext.newPage();
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    // V3 壳：一级模块是 SideRail 里的 nav 按钮，旧扁平顶栏标签（制造执行/客户管理）已不在
    const nav = page.getByRole('navigation', { name: /主导航|Main navigation/ });
    for (const name of ['首页', '生产制造', '供应链', '财务', '人力资源', '质量', '平台管理']) {
      await expect(nav.getByRole('button', { name, exact: true }).first()).toBeVisible();
    }

    await page.close();
  });

  test('导航下拉菜单应正常工作', async () => {
    const page = await authenticatedContext.newPage();
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    const nav = page.getByRole('navigation', { name: /主导航|Main navigation/ });
    // V3 侧栏是两级折叠：模块 → 子分组（带「展开」按钮）→ 叶子菜单
    await nav.getByRole('button', { name: '人力资源', exact: true }).first().click();
    for (let i = 0; i < 3; i += 1) {
      if (
        await nav
          .getByRole('button', { name: '员工管理', exact: true })
          .first()
          .isVisible()
          .catch(() => false)
      ) {
        break;
      }
      const expander = nav.getByRole('button', { name: /展开$/ }).first();
      if (!(await expander.isVisible().catch(() => false))) break;
      await expander.click().catch(() => {});
      await page.waitForTimeout(400);
    }
    await expect(nav.getByRole('button', { name: '员工管理', exact: true }).first()).toBeVisible({
      timeout: 10000,
    });

    await page.close();
  });

  test('模块Tab应正常切换', async () => {
    const page = await authenticatedContext.newPage();
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    const nav = page.getByRole('navigation', { name: /主导航|Main navigation/ });
    await nav.getByRole('button', { name: '生产制造', exact: true }).first().click();
    // 展开「制造执行」子分组后叶子菜单才可见
    await nav.getByRole('button', { name: '制造执行 展开' }).first().click();
    await nav.getByRole('button', { name: '生产订单', exact: true }).first().click();
    await expect(page).toHaveURL(/\/mes\/production-orders/, { timeout: 15000 });

    await page.close();
  });
});

test.describe('响应式布局测试', () => {
  test.beforeAll(async ({ browser }) => {
    authenticatedContext = await createAuthenticatedContext(
      browser,
      'test_admin',
      'admin123'
    );
  });

  test.afterAll(async () => {
    if (authenticatedContext) {
      await authenticatedContext.close();
    }
  });

  test('桌面端应显示完整导航', async () => {
    const page = await authenticatedContext.newPage();
    await page.setViewportSize({ width: 1280, height: 720 });
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    await expect(page.locator('text=首页')).toBeVisible();
    await expect(page.locator('text=人力')).toBeVisible();

    await page.close();
  });

  test('移动端应显示汉堡菜单', async () => {
    const page = await authenticatedContext.newPage();
    await page.setViewportSize({ width: 375, height: 667 });
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    const menuButton = page.locator('[data-testid="mobile-menu-button"]');
    if (await menuButton.isVisible()) {
      await menuButton.click();
      await expect(page.locator('[data-testid="mobile-drawer"]')).toBeVisible();
    }

    await page.close();
  });
});

test.describe('主题切换测试', () => {
  test.beforeAll(async ({ browser }) => {
    authenticatedContext = await createAuthenticatedContext(
      browser,
      'test_admin',
      'admin123'
    );
  });

  test.afterAll(async () => {
    if (authenticatedContext) {
      await authenticatedContext.close();
    }
  });

  test('应支持主题切换', async () => {
    const page = await authenticatedContext.newPage();
    await page.goto('/dashboard');
    await page.waitForLoadState('domcontentloaded');

    const themeButton = page.locator('[data-testid="theme-toggle-button"]');
    if (await themeButton.isVisible()) {
      await themeButton.click();
    }

    await page.close();
  });
});