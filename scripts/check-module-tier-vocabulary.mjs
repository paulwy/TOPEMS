#!/usr/bin/env node
/**
 * 门禁：tier 词表唯一（P1-6）。
 *
 * 背景
 * ----
 * 仓里原本同时存在两套 tier 词表：
 *   - `config/moduleTiers.ts`：`basic | standard | enterprise`，36 个业务域全覆盖，
 *     `useTenantModules` / `GlobalLayoutV3` 真正按它做菜单过滤 —— 这是**运行时权威**；
 *   - `routes/v2/types.ts`：另一套 `'basic' | 'advanced'`，44 个模块配置逐条写 `tier: 'basic'`，
 *     但全仓没有任何代码读 `route.tier` / `module.tier`，`filterModulesByTier` 只剩一段悬空 JSDoc
 *     （注释里自己也承认 core_tenant_modules 的拉取"not wired up yet"）——纯死代码。
 *
 * 规则
 * ----
 * 1) 只允许 `config/moduleTiers.ts` 定义 ModuleTier 类型，且取值必须恰好是 basic/standard/enterprise；
 * 2) DOMAIN_TIER_MAP 的 key 必须与 `module-configs/` 下的业务域**双向相等**（新增域不登记、删域不清理都会失败）；
 * 3) 全仓禁止再出现 tier 的 `'advanced'` 取值（历史上那套词表的唯一残留）；
 * 4) 全仓禁止再在路由/模块配置里逐条写 `tier:`（域级 tier 由 DOMAIN_TIER_MAP 统一决定）。
 *
 * 用法
 * ----
 *   node scripts/check-module-tier-vocabulary.mjs [--gate]
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SRC = path.join(ROOT, 'apps/web/src');
const TIERS_FILE = path.join(SRC, 'config/moduleTiers.ts');
const MODULE_CONFIGS = path.join(SRC, 'module-configs');

const read = (p) => (fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : '');
const ALLOWED = ['basic', 'standard', 'enterprise'];

function walk(dir, acc = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) { if (e.name !== 'node_modules') walk(p, acc); }
    else if (/\.(ts|tsx)$/.test(e.name)) acc.push(p);
  }
  return acc;
}

function main() {
  const errors = [];
  const tiers = read(TIERS_FILE);
  if (!tiers) { console.error('找不到 apps/web/src/config/moduleTiers.ts'); process.exit(1); }

  // 1) 唯一类型 + 取值
  const typeDef = tiers.match(/export type ModuleTier\s*=\s*([^;]+);/);
  if (!typeDef) errors.push('config/moduleTiers.ts 缺少 `export type ModuleTier = ...`');
  else {
    const values = [...typeDef[1].matchAll(/'([\w-]+)'/g)].map((m) => m[1]).sort();
    if (values.join(',') !== [...ALLOWED].sort().join(',')) {
      errors.push(`ModuleTier 取值必须是 ${ALLOWED.join('/')}，实际是 ${values.join('/') || '空'}`);
    }
  }

  // 2) 域覆盖双向相等
  const domains = fs.readdirSync(MODULE_CONFIGS, { withFileTypes: true })
    .filter((e) => e.isDirectory())
    .map((e) => e.name)
    .sort();
  const mapBody = (tiers.match(/DOMAIN_TIER_MAP[^{]*\{([\s\S]*?)\n\};/) || [])[1];
  if (!mapBody) errors.push('config/moduleTiers.ts 缺少 DOMAIN_TIER_MAP');
  else {
    const mapped = [...mapBody.matchAll(/^\s*'?([\w-]+)'?:\s*'([\w-]+)'/gm)].map((m) => m[1]).sort();
    const missing = domains.filter((d) => !mapped.includes(d));
    const extra = mapped.filter((d) => !domains.includes(d));
    if (missing.length) errors.push(`DOMAIN_TIER_MAP 缺少业务域登记：${missing.join(', ')}`);
    if (extra.length) errors.push(`DOMAIN_TIER_MAP 含已不存在的业务域：${extra.join(', ')}`);
    const badValues = [...mapBody.matchAll(/:\s*'([\w-]+)'/g)].map((m) => m[1]).filter((v) => !ALLOWED.includes(v));
    if (badValues.length) errors.push(`DOMAIN_TIER_MAP 出现非法 tier 取值：${[...new Set(badValues)].join(', ')}`);
  }

  // 3)+4) 全仓残留
  for (const file of walk(SRC)) {
    if (file === TIERS_FILE) continue;
    const rel = path.relative(ROOT, file);
    const text = read(file);
    if (/\btier\s*:\s*'advanced'|\btier\s*===\s*'advanced'/.test(text)) {
      errors.push(`${rel} 仍在使用 'advanced' tier（旧词表残留）`);
    }
    if (/\bModuleTier\s*=\s*'/.test(text)) errors.push(`${rel} 重复定义了 ModuleTier 类型（唯一权威在 config/moduleTiers.ts）`);
    // 只约束路由/模块配置：MDM 订阅、插件卸载档位里的 tier 是各自领域的合法字段
    const isRouteConfig = rel.includes('/routes/') || rel.includes('/module-configs/');
    if (isRouteConfig && /^\s*tier:\s*'(basic|standard|enterprise)',\s*$/m.test(text)) {
      errors.push(`${rel} 在路由/模块配置里逐条写 tier，域级 tier 只由 DOMAIN_TIER_MAP 决定`);
    }
  }

  if (errors.length) {
    for (const e of errors) console.error(`  FAIL  ${e}`);
    if (process.argv.includes('--gate')) process.exit(1);
  } else {
    console.log(`[Gate MODULE-TIER] PASS：唯一词表 basic/standard/enterprise，${domains.length} 个业务域已登记`);
  }
}

main();
