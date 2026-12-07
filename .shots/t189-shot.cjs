const { chromium } = require('playwright');

(async () => {
  const browser = await chromium.launch({ headless: true, channel: 'chrome' });
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await ctx.newPage();
  await page.goto('http://127.0.0.1:3103/login');
  await page.locator('input').nth(0).fill('admin');
  await page.locator('input').nth(1).fill('Topems@2026');
  await page.getByRole('button', { name: /登录|Sign in/i }).click();
  await page.waitForTimeout(3000);
  await page.goto('http://127.0.0.1:3103/scm/purchase-orders');
  await page.waitForTimeout(2500);
  await page.getByRole('button', { name: /整改跟踪/ }).first().click({ force: true });
  await page.waitForTimeout(1200);
  await page.getByRole('button', { name: /健康度/ }).first().click({ force: true });
  await page.waitForTimeout(1200);
  await page.getByRole('button', { name: /责任人对账/ }).first().click({ force: true });
  await page.waitForTimeout(1500);
  await page.locator('.MuiDialog-root').last().getByRole('button', { name: /定向提醒/ }).click({ force: true });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t189-ping.png' });

  const dlg = page.locator('.MuiDialog-root').last();
  await dlg.getByRole('button', { name: /全选/ }).click({ force: true });
  await page.waitForTimeout(800);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t189-pick.png' });
  await dlg.getByRole('button', { name: /发送提醒/ }).click({ force: true });
  await page.waitForTimeout(2500);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t189-sent.png' });

  await page.locator('.MuiDialog-root').last().getByRole('button', { name: /确认收到/ }).first().click({ force: true });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t189-acked.png' });
  console.log('shots done');
  await browser.close();
})().catch((e) => { console.error('FAIL', e); process.exit(1); });
