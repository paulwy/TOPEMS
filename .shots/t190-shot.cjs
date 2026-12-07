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
  await page.getByRole('button', { name: /周报/ }).first().click({ force: true });
  await page.waitForTimeout(1500);
  await page.locator('.MuiDialog-root').last().getByRole('button', { name: /待办/ }).click({ force: true });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t190-board.png' });

  // 通过表单登记一条
  const dlg = page.locator('.MuiDialog-root').last();
  const inputs = dlg.locator('input');
  await inputs.nth(0).fill('李娜把 PO-T159-DEMO3 的复核记录补齐');
  await inputs.nth(1).fill('李娜');
  await inputs.nth(2).fill('PO-T159-DEMO3');
  await inputs.nth(3).fill('2026-12-09');
  await dlg.getByRole('button', { name: '登记待办' }).click({ force: true });
  await page.waitForTimeout(2500);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t190-added.png' });

  await page.locator('.MuiDialog-root').last().getByRole('button', { name: '完成' }).first().click({ force: true });
  await page.waitForTimeout(2000);
  await page.screenshot({ path: '/Users/air/tp-t149/.shots/t190-done.png' });
  console.log('shots done');
  await browser.close();
})().catch((e) => { console.error('FAIL', e); process.exit(1); });
