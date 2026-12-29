/**
 * B4 导航链路巡检（重写 2026-12-27）
 *
 * 验证 V3 布局（GlobalLayoutV3）下的真实导航结构：
 * - 侧栏两级折叠：模块（SideRail 一级）→ 子分组（带「XX 展开」按钮）→ 叶子菜单
 * - 点击叶子项 → URL 正确跳转 + 页面渲染
 * - 面包屑：首页 > 模块 > 叶子（PageHeader nav ol / MuiBreadcrumbs）
 * - 浏览器返回：回到上一页
 * - 顶栏：header 存在且含搜索入口
 *
 * 历史（为什么改）：旧版断言的是扁平顶栏时代的「客户管理 / 制造执行 / 质量管理」
 * 这些一级模块名与「联系人」二级项，V3 改版后这些按钮在侧栏根本不存在；
 * 旧写法对不存在的元素反复 click（每次 5s）+ 15s waitForURL 累积超 300s 超时。
 * 现改为与 components.spec 同源的「模块 → 展开 → 叶子」链路，全部等待显式限时。
 */
import { test, expect } from '@playwright/test';
import { BASE_URL, createAuthenticatedContext } from '../utils/testUtils';

const NAV_SELECTOR = 'nav[aria-label="主导航"], nav[aria-label="Main navigation"]';
const TOP_MODULES = [
  '首页',
  '生产制造',
  '供应链',
  '财务',
  '人力资源',
  '研发',
  '质量',
  '设备资产',
  '平台管理',
  '数据分析',
  '协同办公',
];

test.describe('B4 导航链路', () => {
  test('侧栏/顶栏/面包屑/返回 全链路', async ({ browser }) => {
    test.setTimeout(3 * 60 * 1000);
    const context = await createAuthenticatedContext(browser, 'test_admin', 'admin123');
    const page = await context.newPage();
    const fails: string[] = [];
    const notes: string[] = [];
    const check = async (name: string, fn: () => Promise<boolean>) => {
      try {
        const ok = await fn();
        if (ok) notes.push(`✓ ${name}`);
        else fails.push(name);
      } catch (e) {
        fails.push(`${name}: ${String(e).slice(0, 120)}`);
      }
    };

    await page.goto(`${BASE_URL}/dashboard`, { waitUntil: 'domcontentloaded', timeout: 60_000 });
    const nav = page.locator(NAV_SELECTOR);
    const header = page.locator('header').first();
    await nav.waitFor({ state: 'attached', timeout: 30_000 }).catch(() => {});
    await page.waitForTimeout(800);

    await check('侧栏渲染', async () => (await nav.count()) > 0);
    await check('顶栏渲染', async () => (await header.count()) > 0);
    await check('侧栏含 11 个一级模块', async () => {
      const text = await nav.innerText();
      return TOP_MODULES.every((m) => text.includes(m));
    });

    // 2. 人力资源 → 展开子分组 → 叶子「员工管理」→ /hrm/employees
    await check('展开人力资源并进入员工管理', async () => {
      await nav
        .getByRole('button', { name: '人力资源', exact: true })
        .first()
        .click({ timeout: 8000 });
      const leaf = nav.getByRole('button', { name: '员工管理', exact: true }).first();
      for (let i = 0; i < 3 && !(await leaf.isVisible().catch(() => false)); i += 1) {
        const expander = nav.getByRole('button', { name: /展开$/ }).first();
        if (!(await expander.isVisible().catch(() => false))) break;
        await expander.click({ timeout: 5000 }).catch(() => {});
        await page.waitForTimeout(400);
      }
      if (!(await leaf.isVisible().catch(() => false))) return false;
      await leaf.click({ timeout: 8000 });
      await page.waitForURL('**/hrm/employees*', { timeout: 15_000 }).catch(() => {});
      await page.waitForTimeout(800);
      return page.url().includes('/hrm/employees');
    });

    // 3. 面包屑：首页 > 人力资源 > 员工管理
    await check('面包屑层级', async () => {
      const crumb = page.locator('[class*="MuiBreadcrumbs"] ol li, nav ol li');
      if ((await crumb.count()) < 2) return false;
      const text = await page
        .locator('[class*="MuiBreadcrumbs"], nav ol')
        .first()
        .innerText()
        .catch(() => '');
      console.log(`\n[B4-DIAG] crumbText=${text.slice(0, 120).replace(/\n/g, '|')}\n`);
      return text.includes('首页') && text.includes('员工');
    });

    // 4. 浏览器返回 → 离开员工列表
    await check('浏览器返回', async () => {
      await page.goBack({ timeout: 10_000 }).catch(() => {});
      await page.waitForTimeout(800);
      return !page.url().includes('/hrm/employees');
    });

    // 5. 顶栏搜索入口
    await check('顶栏搜索入口', async () => {
      const text = await header.innerText().catch(() => '');
      if (text.includes('搜索')) return true;
      const btn = page.locator('[data-testid="topbar-command-palette"]');
      if ((await btn.count()) === 0) return false;
      const aria = await btn.first().getAttribute('aria-label').catch(() => '');
      return (await btn.first().isVisible()) && !!aria && aria.includes('搜索');
    });

    await context.close();
    console.log(
      `\n=== B4 导航链路 ===\n${notes.join('\n')}\n${fails.length ? 'FAIL:\n' + fails.join('\n') : '全部通过'}\n`
    );
    expect(fails, `B4 失败项:\n${fails.join('\n')}`).toEqual([]);
  });
});
