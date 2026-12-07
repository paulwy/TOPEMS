const { chromium } = require('playwright');

(async () => {
  const browser = await chromium.launch({ headless: true, channel: 'chrome' });
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await ctx.newPage();
  page.on('response', async (r) => {
    if (r.url().includes('health-alerts') && !r.ok()) console.log('HTTP', r.status(), r.url());
  });
  await page.goto('http://127.0.0.1:3103/login');
  await page.locator('input').nth(0).fill('admin');
  await page.locator('input').nth(1).fill('Topems@2026');
  await page.getByRole('button', { name: /登录|Sign in/i }).click();
  await page.waitForTimeout(3000);
  await page.goto('http://127.0.0.1:3103/scm/purchase-orders');
  await page.waitForTimeout(2500);
  await page.getByRole('button', { name: /整改跟踪/ }).first().click({ force: true });
  await page.waitForTimeout(1500);
  await page.getByRole('button', { name: /健康度/ }).first().click({ force: true });
  await page.waitForTimeout(1500);
  await page.getByRole('button', { name: /通知订阅/ }).first().click({ force: true });
  await page.waitForTimeout(2500);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t188-alerts.png' });
  // 关掉「催办超时未回执」订阅，验证保存与列表联动
  const dlg = page.locator('.MuiDialog-root').last();
  await dlg.locator('input[type="checkbox"]').nth(2).click({ force: true });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t188-filter.png' });
  await page.locator('.MuiDialog-root').last().getByRole('button', { name: '全部标记已读' }).click({ force: true });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t188-acked.png' });
  console.log('shots done');
  await browser.close();
})().catch((e) => { console.error('FAIL', e); process.exit(1); });
