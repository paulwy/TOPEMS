import { test, expect } from '@playwright/test';
import { createAuthenticatedContext } from '../utils/testUtils';

// D2 i18n alignment: verify no raw-key leakage after backfilling zh<->en keys
// 注意：必须用相对路径 goto（走 playwright baseURL）。早先写死 http://localhost:3001
// 时，storageState 里的登录态存在 127.0.0.1 源下，跳到 localhost 源等于未登录，
// 断言拿到的是登录页正文（三个用例同时误红）。
test.describe('D2 i18n render sanity', () => {
  async function openPage(browser: any, url: string, lang: string) {
    const context = await createAuthenticatedContext(browser, 'test_admin', 'admin123');
    const page = context.pages()[0] ?? (await context.newPage());
    await page.goto('/');
    await page.evaluate((l) => localStorage.setItem('language', l), lang);
    await page.goto(url);
    await page.waitForLoadState('domcontentloaded');
    await page.waitForTimeout(1500);
    return { context, page };
  }

  test('en HRM dashboard renders without raw keys', async ({ browser }) => {
    const { context, page } = await openPage(browser, '/hrm', 'en');
    const body = await page.locator('body').innerText();
    expect(body).toContain('HR Dashboard');
    expect(body).not.toMatch(/hrm\.[a-z0-9_.]+|hrm_dashboard_page\./i);
    await context.close();
  });

  test('en employee list renders without raw keys', async ({ browser }) => {
    const { context, page } = await openPage(browser, '/hrm/employees', 'en');
    const body = await page.locator('body').innerText();
    expect(body).toMatch(/Home|Employees|HRM/i);
    expect(body).not.toMatch(/hrm_employee_create_page\.|hrm_employee_edit_page\./i);
    await context.close();
  });

  test('zh workspace renders without raw keys', async ({ browser }) => {
    const { context, page } = await openPage(browser, '/', 'zh');
    const body = await page.locator('body').innerText();
    expect(body).toContain('工作台');
    expect(body).not.toMatch(/dashboard\.[a-z0-9_.]+|common\.[a-z0-9_.]+/i);
    await context.close();
  });

  test('en CRM contracts renders without raw keys', async ({ browser }) => {
    const { context, page } = await openPage(browser, '/crm/contracts', 'en');
    const body = await page.locator('body').innerText();
    expect(body).not.toMatch(/contract_redesign\.|opportunity_redesign\./i);
    await context.close();
  });
});
