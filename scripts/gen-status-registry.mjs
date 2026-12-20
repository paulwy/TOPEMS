#!/usr/bin/env node
/**
 * 从库内实测的 CHECK 约束目录（docs/database/status-check-catalog.json）
 * 生成前端可消费的状态注册表（P3-15）。
 *
 * 为什么要有它
 * ------------
 * 状态值此前有三种维护方式：文档里的「status 约束清单」、各页面手写的字符串联合、
 * 以及 `business-status.ts` 里一份 200+ 值的平铺枚举（0 引用）。
 * 三者都不跟库走，库加了值前端不知道，前端写了库没有的值只有运行时才炸。
 * 这里只做一件事：把 DDL 读成代码，让「库里允许哪些值」成为**可 import 的单源**。
 *
 * 产物
 * ----
 *   packages/shared-types/src/status-registry.generated.ts
 *     STATUS_CONSTRAINTS: { 'schema.table.column': readonly string[] }
 *     STATUS_ENUM_TYPES:   { 'schema.enum_name': readonly string[] }
 *     UNCONSTRAINED_STATUS_COLUMNS: 有 status 列但无 CHECK 的表（数量 + 明细，供后续补约束）
 *
 * 用法
 * ----
 *   node scripts/gen-status-registry.mjs            # 打印摘要
 *   node scripts/gen-status-registry.mjs --write    # 写盘
 *   node scripts/gen-status-registry.mjs --check    # 产物落后于 catalog 即 exit 1
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import prettier from 'prettier';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const CATALOG = path.join(ROOT, 'docs/database/status-check-catalog.json');
const OUT = path.join(ROOT, 'packages/shared-types/src/status-registry.generated.ts');

const readJson = (p) => JSON.parse(fs.readFileSync(p, 'utf8'));

/** 值集签名：排序后拼接，用于「同一组值 = 同一个语义集合」 */
export const setSignature = (values) => [...new Set(values)].sort().join('|');

function build() {
  const cat = readJson(CATALOG);

  /** @type {Map<string, string[]>} key = schema.table.column */
  const constraints = new Map();
  for (const c of cat.constraints || []) {
    for (const col of c.columns || []) {
      const key = `${c.schema}.${c.table}.${col}`;
      const prev = constraints.get(key);
      const merged = [...new Set([...(prev || []), ...(c.values || [])])].sort();
      constraints.set(key, merged);
    }
  }

  /** @type {Map<string, string[]>} key = schema.name */
  const enumTypes = new Map();
  for (const e of cat.enum_types || []) {
    enumTypes.set(`${e.schema}.${e.name}`, [...new Set(e.values || [])].sort());
  }

  const uncovered = (cat.uncovered || []).map((u) => `${u.schema}.${u.table}.${u.column}`).sort();

  return { constraints, enumTypes, uncovered, version: cat.catalog_version || 0 };
}

const q = (s) => `'${String(s).replace(/\\/g, '\\\\').replace(/'/g, "\\'")}'`;

function render({ constraints, enumTypes, uncovered, version }) {
  const lines = [];
  lines.push('/**');
  lines.push(' * AUTO-GENERATED — 不要手改。');
  lines.push(` * 来源：docs/database/status-check-catalog.json (catalog_version ${version})`);
  lines.push(' * 生成：node scripts/gen-status-registry.mjs --write');
  lines.push(' * 校验：node scripts/check-status-enums.mjs --gate（pre-commit）');
  lines.push(' *');
  lines.push(' * 用法：');
  lines.push(" *   import { STATUS_CONSTRAINTS, type StatusValueOf } from '@topems/shared-types';");
  lines.push(" *   type OrderStatus = StatusValueOf<'mes.work_orders.status'>;");
  lines.push(' */');
  lines.push('');
  lines.push('export const STATUS_CONSTRAINTS = {');
  for (const [k, v] of [...constraints].sort(([a], [b]) => a.localeCompare(b))) {
    lines.push(`  ${q(k)}: [${v.map(q).join(', ')}],`);
  }
  lines.push('} as const;');
  lines.push('');
  lines.push('export type StatusTable = keyof typeof STATUS_CONSTRAINTS;');
  lines.push('export type StatusValueOf<T extends StatusTable> =');
  lines.push('  (typeof STATUS_CONSTRAINTS)[T][number];');
  lines.push('');
  lines.push('/** 库里的原生 enum 类型（与 CHECK 约束并存的两套历史写法） */');
  lines.push('export const STATUS_ENUM_TYPES = {');
  for (const [k, v] of [...enumTypes].sort(([a], [b]) => a.localeCompare(b))) {
    lines.push(`  ${q(k)}: [${v.map(q).join(', ')}],`);
  }
  lines.push('} as const;');
  lines.push('');
  lines.push('/** 有 status 类列但没有 CHECK / enum 约束的表（≠ 没有值，是没人管） */');
  lines.push('export const UNCONSTRAINED_STATUS_COLUMNS = [');
  for (const u of uncovered) lines.push(`  ${q(u)},`);
  lines.push('] as const;');
  lines.push('');
  return lines.join('\n');
}

const built = build();

/**
 * 产物必须过 prettier：否则 `--check` 比的是"未格式化文本"，
 * 一旦有人对仓库跑了 prettier（pre-commit 会），门禁就假报不一致。
 * 与 scripts/generate-tokens.ts 同一教训：prettier.format 不自动读配置，
 * 必须显式 resolveConfig，否则退回默认值（单引号/80 列）又和仓库风格打架。
 */
const config = (await prettier.resolveConfig(OUT)) || {};
const text = await prettier.format(render(built), {
  ...config,
  parser: 'typescript',
  filepath: OUT,
});

const summary =
  `[status-registry] ${built.constraints.size} 条 CHECK 约束 / ${built.enumTypes.size} 个 enum 类型` +
  ` / ${built.uncovered.length} 个无约束列（catalog_version ${built.version}）`;

if (process.argv.includes('--check')) {
  const current = fs.existsSync(OUT) ? fs.readFileSync(OUT, 'utf8') : '';
  if (current !== text) {
    console.error(
      `${summary}\n[status-registry] FAIL：生成物落后于 catalog，跑 node scripts/gen-status-registry.mjs --write`
    );
    process.exit(1);
  }
  console.log(`${summary}\n[status-registry] PASS：生成物与 catalog 一致`);
} else if (process.argv.includes('--write')) {
  fs.mkdirSync(path.dirname(OUT), { recursive: true });
  fs.writeFileSync(OUT, text);
  console.log(`${summary}\n[status-registry] 已写入 ${path.relative(ROOT, OUT)}`);
} else {
  console.log(summary);
  const sigs = new Map();
  for (const [, values] of built.constraints) {
    const s = setSignature(values);
    sigs.set(s, (sigs.get(s) || 0) + 1);
  }
  console.log(`[status-registry] 不同值集 ${sigs.size} 个；复用最多：`);
  for (const [s, n] of [...sigs].filter(([, n]) => n > 1).sort((a, b) => b[1] - a[1])) {
    console.log(`  ${n} 表  ${s.split('|').join(' / ')}`);
  }
}
