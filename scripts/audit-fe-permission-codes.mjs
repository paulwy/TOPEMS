#!/usr/bin/env node
/**
 * 前端权限码悬空审计（B4 尾项）
 *
 * 背景（2026-11-30）：前端有 6 处权限判断引用了库里**根本不存在**的码，
 * 例如 `wms:stocktake:admin`、`mes:production_order:start`。
 * `useOptionalPermission` 是精确判定（只做 `:view` → `:read` 回退），
 * 库里没有的码任何角色都不会有 → 按钮对所有非超管**永久不可见**，
 * 而超管权限集是 `*` / `all` 恒为 true，所以超管测不出来。
 *
 * 另有 8 处（fe_only）引用了库里存在、但后端从不校验的细码：按钮可见，保存 403。
 * 两类都是「前端判定与后端判定不同源」。B4 已把 14 处统一改成模块码，
 * 本门禁防止再引入新的悬空码。
 *
 * 判定：`X:Y:Z` 在库里存在 → 通过；`X:Y:view` 且 `X:Y:read` 存在 → 通过（前端别名规则）。
 */

import fs from 'node:fs';
import path from 'node:path';
import { execSync } from 'node:child_process';

const ROOT = process.cwd();
const WEB_SRC = 'apps/web/src';
const ALLOW_FILE = 'scripts/ci/fe-permission-codes-allow.json';

/** 只看「权限判断」上下文，避免把事件名、模块 id 等三段字符串当权限码 */
const PATTERNS = [
  /checkPermission\(\s*['"]([^'"]+)['"]/g,
  /hasPermission(?:WithInheritance)?\([^,]+,\s*['"]([^'"]+)['"]/g,
  /(?:create|edit|delete|write|read|submit|approve|Permission)Permission=\s*['"]([^'"]+)['"]/g,
  /permission(?:s)?=\s*\{\s*\[\s*['"]([^'"]+)['"]/g,
  /requiredPermission=\s*['"]([^'"]+)['"]/g,
];

/** 三段码形态 */
const CODE_RE = /^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$/;

const allow = (() => {
  const abs = path.join(ROOT, ALLOW_FILE);
  if (!fs.existsSync(abs)) return {};
  try {
    const raw = JSON.parse(fs.readFileSync(abs, 'utf8'));
    return raw.codes ?? raw;
  } catch (e) {
    console.error(`[Gate FE-PERM-CODES] ${ALLOW_FILE} 解析失败：${e.message}`);
    process.exit(1);
  }
})();

const dsn = process.env.TOPEMS_AUDIT_DSN || 'dbname=topems_prod';

let dbCodes;
try {
  const out = execSync(`psql "${dsn}" -tAc "select code from public.core_permissions"`, {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  dbCodes = new Set(out.split('\n').map((s) => s.trim()).filter(Boolean));
} catch {
  console.log('[Gate FE-PERM-CODES] SKIP：连不上库（设置 TOPEMS_AUDIT_DSN 或 DATABASE_URL）');
  process.exit(0);
}

if (dbCodes.size === 0) {
  console.log('[Gate FE-PERM-CODES] SKIP：core_permissions 为空');
  process.exit(0);
}

const resolveOk = (code) => {
  if (dbCodes.has(code)) return true;
  const parts = code.split(':');
  if (parts.length === 3 && parts[2] === 'view') {
    return dbCodes.has(`${parts[0]}:${parts[1]}:read`);
  }
  return false;
};

const walk = (dir, out = []) => {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  for (const e of entries) {
    if (e.name === 'node_modules' || e.name.startsWith('.')) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name === '__tests__' || e.name === '__mocks__') continue;
      walk(p, out);
    } else if (/\.(ts|tsx)$/.test(e.name) && !/\.(test|spec)\./.test(e.name)) {
      out.push(p);
    }
  }
  return out;
};

const findings = [];
const seen = new Set();

for (const file of walk(path.join(ROOT, WEB_SRC))) {
  const text = fs.readFileSync(file, 'utf8');
  const rel = path.relative(ROOT, file);
  for (const re of PATTERNS) {
    re.lastIndex = 0;
    let m;
    while ((m = re.exec(text)) !== null) {
      const code = m[1];
      if (!CODE_RE.test(code)) continue;
      if (resolveOk(code)) continue;
      if (Object.prototype.hasOwnProperty.call(allow, code)) continue;
      const line = text.slice(0, m.index).split('\n').length;
      const key = `${code}@${rel}:${line}`;
      if (seen.has(key)) continue;
      seen.add(key);
      findings.push({ code, file: rel, line });
    }
  }
}

if (findings.length === 0) {
  console.log(
    `[Gate FE-PERM-CODES] PASS：前端权限判断无悬空码（库 ${dbCodes.size} 码，已登记豁免 ${Object.keys(allow).length} 条）`
  );
  process.exit(0);
}

console.error(`[Gate FE-PERM-CODES] FAIL：${findings.length} 处前端权限判断引用了库里不存在的码`);
for (const f of findings) {
  console.error(`  ✗ ${f.file}:${f.line}  ${f.code}`);
}
console.error('');
console.error('  这些码任何角色都不会有 → 按钮/区块对所有非超管永久不可见，超管因 * 通配测不出来。');
console.error('  修法：改成后端该路由实际校验的模块码（如 mes:write / scm:write / wms:write）；');
console.error(`  确有前端专用码时登记 ${ALLOW_FILE}，写清为什么。`);
process.exit(1);
