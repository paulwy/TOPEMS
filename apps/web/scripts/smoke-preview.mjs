#!/usr/bin/env node
/**
 * 发版前浏览器冒烟：用生产构建产物跑真实 Chromium
 *
 * 覆盖：
 *   1) `vite preview` 起得来、index.html 200
 *   2) 页面不白屏（有可见文本）
 *   3) 无未捕获 JS 异常 / console.error / 静态资源 4xx-5xx
 *   4) Service Worker 注册并 activated，脚本可获取
 *   5) 已注册 SW 是否具备 push / notificationclick 能力（推送可用性判据）
 *
 * 用法（在 apps/web 下）：
 *   pnpm build && pnpm smoke:preview
 *   PORT=4400 pnpm smoke:preview
 *
 * 退出码：0 全部通过；1 有失败项。
 */
import { spawn } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const PORT = Number(process.env.PORT || 4321);
const BASE = `http://127.0.0.1:${PORT}`;

const server = spawn(
  'node_modules/.bin/vite',
  ['preview', '--port', String(PORT), '--strictPort', '--host', '127.0.0.1'],
  { stdio: ['ignore', 'pipe', 'pipe'] }
);
let serverLog = '';
server.stdout.on('data', (d) => (serverLog += d.toString()));
server.stderr.on('data', (d) => (serverLog += d.toString()));

async function waitServer() {
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(BASE + '/', { signal: AbortSignal.timeout(1500) });
      if (r.ok) return true;
    } catch {
      /* not up yet */
    }
    await sleep(500);
  }
  return false;
}

const checks = [];
const add = (name, ok, detail) => {
  checks.push({ name, ok });
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ' — ' + detail : ''}`);
};

try {
  const up = await waitServer();
  add('preview server up', up, up ? BASE : serverLog.slice(-500));
  if (!up) throw new Error('preview server not ready');

  const browser = await chromium.launch({ channel: 'chrome', headless: true });
  const context = await browser.newContext({ serviceWorkers: 'allow' });
  const page = await context.newPage();

  const consoleErrors = [];
  const pageErrors = [];
  const badResponses = [];
  page.on('console', (m) => {
    if (m.type() === 'error') consoleErrors.push(m.text().slice(0, 200));
  });
  page.on('pageerror', (e) => pageErrors.push(String(e).slice(0, 200)));
  page.on('response', (r) => {
    if (r.status() >= 400) badResponses.push(`${r.status()} ${r.url().slice(0, 120)}`);
  });

  const resp = await page.goto(BASE + '/', { waitUntil: 'domcontentloaded', timeout: 30000 });
  add('index.html 200', resp?.status() === 200, `status=${resp?.status()}`);
  await sleep(4000);

  const swInfo = await page.evaluate(async () => {
    if (!('serviceWorker' in navigator)) return { supported: false };
    try {
      const reg = await Promise.race([
        navigator.serviceWorker.ready,
        new Promise((_, rej) => setTimeout(() => rej(new Error('timeout 15s')), 15000)),
      ]);
      return {
        supported: true,
        scope: reg.scope,
        active: reg.active?.state,
        scriptURL: reg.active?.scriptURL,
      };
    } catch (e) {
      return { supported: true, error: String(e) };
    }
  });
  add('SW 注册并激活', swInfo.supported && swInfo.active === 'activated', JSON.stringify(swInfo));

  const swText = await page.evaluate(async () => {
    const r = await fetch('/service-worker.js');
    return { status: r.status, text: await r.text() };
  });
  add('service-worker.js 可获取', swText.status === 200, `status=${swText.status} bytes=${swText.text.length}`);
  add(
    '已注册 SW 含 push 监听',
    /addEventListener\(\s*['"]push['"]/.test(swText.text),
    '当前注册脚本为 public/service-worker.js'
  );
  add(
    '已注册 SW 含 notificationclick 监听',
    /addEventListener\(\s*['"]notificationclick['"]/.test(swText.text),
    ''
  );

  const bodyText = (await page.evaluate(() => document.body.innerText || '')).trim();
  add('页面有可见文本（非白屏）', bodyText.length > 20, bodyText.slice(0, 60).replace(/\n/g, ' / '));

  add('无未捕获 JS 异常', pageErrors.length === 0, pageErrors.slice(0, 3).join(' | '));
  add('无 console.error', consoleErrors.length === 0, consoleErrors.slice(0, 3).join(' | '));

  const realBad = badResponses.filter((x) => !/\/api\//.test(x));
  add('无静态资源 4xx/5xx', realBad.length === 0, realBad.slice(0, 5).join(' | '));

  const sws = context.serviceWorkers();
  add('浏览器上下文存在 SW 实例', sws.length > 0, sws.map((s) => s.url()).join(','));
  if (sws.length) {
    const hasShowNotification = await sws[0].evaluate(() => typeof self.registration?.showNotification);
    add('SW 内 showNotification 可用', hasShowNotification === 'function', String(hasShowNotification));
  }

  await browser.close();
} catch (e) {
  checks.push({ name: 'script error', ok: false });
  console.log('ERROR', String(e));
} finally {
  server.kill('SIGTERM');
}

const failed = checks.filter((c) => !c.ok);
console.log(`\n=== 结论：${failed.length === 0 ? 'PASS' : 'FAIL'} (${failed.length}/${checks.length} 失败)`);
process.exit(failed.length === 0 ? 0 : 1);
