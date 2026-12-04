#!/usr/bin/env node
/**
 * 生成《前端页面清单》CSV：docs/前端页面清单-YYYY-MM-DD.csv
 * 数据源：docs/api/frontend-routes.json（含 539+ 路由与 35 模块）
 *
 * 用法：node scripts/generate-page-inventory.mjs [输出路径]
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const manifestPath = path.join(ROOT, 'docs/api/frontend-routes.json');
if (!fs.existsSync(manifestPath)) {
  console.error('缺少 docs/api/frontend-routes.json，先运行 node scripts/generate-frontend-routes.mjs');
  process.exit(1);
}
const { routes } = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));

const today = new Date().toISOString().slice(0, 10);
const outPath = process.argv[2] || path.join(ROOT, `docs/前端页面清单-${today}.csv`);

const esc = (v) => {
  const s = v == null ? '' : String(v);
  return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
};

const header = ['模块', '路由路径', '路由编码', '标题键', '权限', '组件'];
const lines = [header.join(',')];
for (const r of routes) {
  lines.push(
    [r.module, r.path, r.code, r.titleKey, r.permissions, r.importPath].map(esc).join(',')
  );
}
fs.writeFileSync(outPath, `${lines.join('\n')}\n`);
console.log(`[page-inventory] ${routes.length} 条 -> ${path.relative(ROOT, outPath)}`);
