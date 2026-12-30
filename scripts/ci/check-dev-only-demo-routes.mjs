#!/usr/bin/env node
/**
 * [Gate DEV-ROUTE] 演示/自测页不得注册进生产路由表。
 *
 * 背景：`/template-demo`（1400+ 行模板演示，内置 mockTemplates 与 setTimeout 假加载）与
 * `/redesign-demo`（设计系统组件演示）没有导航入口、没有真实数据源，却曾无条件注册在
 * `apps/web/src/routes/appRoutes.tsx` 里——登录后手敲 URL 就是一个「假数据 + 假加载」的页面。
 * 2026-12-29 起这类路由统一由 `apps/web/src/routes/devDemoRoutes.tsx` 用
 * `import.meta.env.DEV` 守卫（生产构建连 chunk 一起摇掉）。
 *
 * 判据（结构性，不靠正则猜语义）：
 *   1. `apps/web/src/routes/**` 中出现的演示类字面量路径（`-demo` / demo / playground / sandbox
 *      结尾或包含），只允许出现在 `routes/devDemoRoutes.tsx` 里；
 *   2. 该守卫文件必须真的含 `import.meta.env.DEV` 判断，否则空数组只是摆设。
 *
 * 用法：node scripts/ci/check-dev-only-demo-routes.mjs [--root <dir>] [--selftest]
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const rootArgIdx = args.indexOf('--root');
const scanRoot = rootArgIdx >= 0 ? args[rootArgIdx + 1] : path.join(__dirname, '..', '..');
const routesDir = path.join(scanRoot, 'apps', 'web', 'src', 'routes');
const GUARD_FILE = 'devDemoRoutes.tsx';

/** 演示/自测类路径特征：段末是 demo / 或以 demo/playground/sandbox 命名 */
const DEMO_PATH_RE = /^\/(?:[\w-]*?(?:demo|playground|sandbox)[\w-]*)$/i;
const PATH_LITERAL_RE = /path=(?:\{\s*)?['"]([^'"]+)['"]/g;

function* walk(dir) {
  if (!fs.existsSync(dir)) return;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === 'node_modules' || entry.name === '__tests__') continue;
      yield* walk(full);
    } else if (/\.(ts|tsx)$/.test(entry.name)) {
      yield full;
    }
  }
}

function scan(root) {
  const routesRoot = path.join(root, 'apps', 'web', 'src', 'routes');
  /** @type {{ file: string, path: string, line: number }[]} */
  const violations = [];
  for (const file of walk(routesRoot)) {
    const rel = path.relative(routesRoot, file).split(path.sep).join('/');
    if (rel === GUARD_FILE) continue;
    const src = fs.readFileSync(file, 'utf8');
    const lines = src.split('\n');
    for (let i = 0; i < lines.length; i++) {
      PATH_LITERAL_RE.lastIndex = 0;
      let m;
      while ((m = PATH_LITERAL_RE.exec(lines[i]))) {
        if (DEMO_PATH_RE.test(m[1])) {
          violations.push({ file: rel, path: m[1], line: i + 1 });
        }
      }
    }
  }
  return violations;
}

function guardIsReal(root) {
  const guard = path.join(root, 'apps', 'web', 'src', 'routes', GUARD_FILE);
  if (!fs.existsSync(guard)) return 'missing';
  const src = fs.readFileSync(guard, 'utf8');
  if (!/import\.meta\.env\.DEV/.test(src)) return 'unguarded';
  if (!/DEMO_ROUTES/.test(src)) return 'no-export';
  return 'ok';
}

// ---------------------------------------------------------------- selftest
// 三态：守卫文件里写字面量放行 / 普通业务路径放行 / 路由表里写演示路径命中。
if (args.includes('--selftest')) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dev-route-selftest-'));
  const bad = [];
  try {
    const routesDirTmp = path.join(tmp, 'apps', 'web', 'src', 'routes');
    fs.mkdirSync(routesDirTmp, { recursive: true });

    fs.writeFileSync(
      path.join(routesDirTmp, GUARD_FILE),
      [
        "const enabled = import.meta.env.DEV;",
        "export const DEMO_ROUTES = enabled ? [{ path: '/template-demo' }, { path: '/redesign-demo' }] : [];",
        '',
      ].join('\n'),
      'utf8'
    );
    fs.writeFileSync(
      path.join(routesDirTmp, 'appRoutes.tsx'),
      [
        "const A = () => <Route path='/orders' element={null} />;",
        "const B = () => <Route path='/qms/inspection' element={null} />;",
        '',
      ].join('\n'),
      'utf8'
    );
    if (scan(tmp).length !== 0) bad.push(`干净路由表：期望 0 处，实际 ${scan(tmp).length} 处`);
    if (guardIsReal(tmp) !== 'ok') bad.push(`守卫文件被判为 ${guardIsReal(tmp)}，期望 ok`);

    fs.appendFileSync(
      path.join(routesDirTmp, 'appRoutes.tsx'),
      "const C = () => <Route path='/chart-playground' element={null} />;\n",
      'utf8'
    );
    const hit = scan(tmp);
    if (hit.length !== 1) bad.push(`路由表写演示路径：期望 1 处，实际 ${hit.length} 处`);
    else if (hit[0].path !== '/chart-playground') bad.push(`命中路径错误：${hit[0].path}`);

    fs.writeFileSync(
      path.join(routesDirTmp, GUARD_FILE),
      "export const DEMO_ROUTES = [{ path: '/template-demo' }];\n",
      'utf8'
    );
    if (guardIsReal(tmp) !== 'unguarded') bad.push(`去掉 DEV 判断应判 unguarded，实际 ${guardIsReal(tmp)}`);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  if (bad.length) {
    console.error('[dev-route-gate] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[dev-route-gate] SELFTEST PASS：守卫文件放行 / 业务路径放行 / 路由表演示路径命中 / 去守卫判红');
  process.exit(0);
}

const guardState = guardIsReal(scanRoot);
if (guardState !== 'ok') {
  const why = {
    missing: `缺少守卫文件 apps/web/src/routes/${GUARD_FILE}`,
    unguarded: `守卫文件 ${GUARD_FILE} 没有 import.meta.env.DEV 判断（空数组只是摆设）`,
    'no-export': `守卫文件 ${GUARD_FILE} 没有导出 DEMO_ROUTES`,
  }[guardState];
  console.error(`[dev-route-gate] FAIL ${why}`);
  process.exit(1);
}

const violations = scan(scanRoot);
if (violations.length) {
  console.error(
    `[dev-route-gate] FAIL 演示/自测页被写进生产路由表（应统一走 apps/web/src/routes/${GUARD_FILE}）：`
  );
  for (const v of violations) {
    console.error(`  ${path.posix.join('apps/web/src/routes', v.file)}:${v.line}  path='${v.path}'`);
  }
  process.exit(1);
}

console.log('[dev-route-gate] OK 演示/自测路由只从 devDemoRoutes.tsx 声明，且受 import.meta.env.DEV 守卫');
