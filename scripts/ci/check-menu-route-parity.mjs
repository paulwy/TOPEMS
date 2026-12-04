#!/usr/bin/env node
/**
 * 菜单 ↔ 前端路由/导航 一致性门禁
 *
 * 依赖 docs/api/frontend-routes.json（由 scripts/generate-frontend-routes.mjs 生成）
 * 数据库为运行时权威：public.core_menus。无 DATABASE_URL 时跳过（CI 安全）。
 *
 * 用法：
 *   node scripts/ci/check-menu-route-parity.mjs            # 有死链则退出 1
 *   node scripts/ci/check-menu-route-parity.mjs --warn     # 只报告不失败
 *   node scripts/ci/check-menu-route-parity.mjs --json     # 输出 JSON
 */
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const MANIFEST = path.join(ROOT, 'docs/api/frontend-routes.json');
const WARN = process.argv.includes('--warn');
const JSON_OUT = process.argv.includes('--json');

function loadDatabaseUrl() {
  if (process.env.DATABASE_URL) return process.env.DATABASE_URL;
  const envFile = path.join(ROOT, '.env');
  if (!fs.existsSync(envFile)) return null;
  for (const line of fs.readFileSync(envFile, 'utf8').split('\n')) {
    const m = line.match(/^\s*DATABASE_URL\s*=\s*["']?([^"'\s]+)["']?\s*$/);
    if (m) return m[1];
  }
  return null;
}

function queryMenus(url) {
  const sql = `select coalesce(code,''), coalesce(name,''), coalesce(path,''), coalesce(permissions->>'permission','')
from public.core_menus
where coalesce(status, 'active') in ('active', 'enabled', '1')
order by sort_order, code`;
  const out = execFileSync('psql', [url, '-At', '-F', '\t', '-c', sql], { encoding: 'utf8' });
  return out
    .split('\n')
    .filter(Boolean)
    .map((line) => {
      const [code, name, menuPath, permission] = line.split('\t');
      return { code, name, path: menuPath, permission };
    });
}

const norm = (p) => (p || '').replace(/\/+$/, '') || '/';
const isDetail = (p) => /\/:|\/create$|\/edit$|\/new$|detail/i.test(p);

if (!fs.existsSync(MANIFEST)) {
  console.error('[menu-route] 缺少 docs/api/frontend-routes.json，先运行 node scripts/generate-frontend-routes.mjs');
  process.exit(1);
}
const manifest = JSON.parse(fs.readFileSync(MANIFEST, 'utf8'));
const routePaths = new Set(manifest.routes.map((r) => norm(r.path)));
const navCodes = new Set(manifest.navItems.map((n) => n.code).filter(Boolean));

const url = loadDatabaseUrl();
if (!url) {
  console.log('[menu-route] SKIP：未配置 DATABASE_URL（CI 环境跳过）');
  process.exit(0);
}

let menus;
try {
  menus = queryMenus(url);
} catch (err) {
  console.error('[menu-route] 数据库不可用，跳过：', err.message.split('\n')[0]);
  process.exit(0);
}

const deadLinks = menus.filter((m) => m.path && m.path.startsWith('/') && !routePaths.has(norm(m.path)));
const hidden = manifest.routes
  .filter((r) => r.path && !menus.some((m) => norm(m.path) === norm(r.path)))
  .filter((r) => !isDetail(r.path))
  .map((r) => ({ module: r.module, path: r.path, code: r.code }));

// 同一路径多条路由（父级 redirect 等）只算一次
const hiddenUnique = [...new Map(hidden.map((h) => [h.path, h])).values()];

const navMissingInDb = manifest.navItems.filter((n) => n.code && !menus.some((m) => m.code === n.code));
const dbMissingInNav = menus.filter((m) => m.code && !navCodes.has(m.code));

const result = {
  menus: menus.length,
  routes: manifest.routes.length,
  navItems: manifest.navItems.length,
  deadLinks,
  hiddenRoutes: hiddenUnique,
  navItemsNotInDb: navMissingInDb.map((n) => ({ module: n.module, code: n.code, path: n.path })),
  dbMenusNotInNav: dbMissingInNav.map((m) => ({ code: m.code, path: m.path })),
};

if (JSON_OUT) {
  console.log(JSON.stringify(result, null, 2));
} else {
  console.log(
    `[menu-route] 菜单 ${result.menus} / 路由 ${result.routes} / 导航 ${result.navItems}｜死链 ${deadLinks.length}｜非明细隐藏页 ${hiddenUnique.length}`
  );
  for (const m of deadLinks) console.log(`  DEAD  ${m.code}  ${m.path}  (${m.name})`);
  for (const h of hiddenUnique.slice(0, 30)) console.log(`  HIDDEN ${h.module}  ${h.path}`);
  if (hiddenUnique.length > 30) console.log(`  ... 其余 ${hiddenUnique.length - 30} 条`);
  if (navMissingInDb.length) console.log(`  NAV≠DB: config 有、DB 无 ${navMissingInDb.length} 条`);
  if (dbMissingInNav.length) {
    console.log(`  NAV≠DB: DB 有、config 无 ${dbMissingInNav.length} 条`);
    for (const m of dbMissingInNav) console.log(`    ${m.code}  ${m.path}`);
  }
}

const failed = deadLinks.length > 0;
if (failed && !WARN) process.exit(1);
