#!/usr/bin/env node
/**
 * 门禁：状态枚举与库内 CHECK 约束必须一致（P3-15）。
 *
 * 为什么不是「再写一份清单」
 * ------------------------
 * 之前的状态知识散在：库 CHECK 约束（真源）→ 文档「status 约束清单」（人会过期）→
 * 页面手写字面量（无校验）→ `business-status.ts` 200+ 值平铺枚举（0 引用）。
 * 本门禁把「真源 → 代码」这条路变成可执行：
 *
 * 规则
 * ----
 * 1) `status-registry.generated.ts` 必须与 `docs/database/status-check-catalog.json` 逐字一致
 *    （catalog 变了没重新生成 → FAIL，提示跑 gen-status-registry.mjs --write）。
 * 2) catalog 里的**每个值集**都必须在 `scripts/ci/status-set-classification.json` 登记：
 *    要么归到某个基元（`primitive`），要么显式 `null` 表示"业务专用，不提炼"。
 *    新增值集漏登记 → FAIL（逼人做一次判断，而不是让新值悄悄流进前端）。
 * 3) 分类表引用的 primitive 必须在 `status-vocabulary.ts` 里真实导出。
 * 4) 基元里的每个值必须出现在它映射到的约束里（防止手写多一个库里没有的值 → 前端写出脏值）。
 * 5) 覆盖率报告：DB 里出现、但 `BusinessStatusCode` 没覆盖的值（WARN，不阻断——
 *    该枚举是历史产物，正在被基元与 STATUS_CONSTRAINTS 取代）。
 *
 * 用法
 * ----
 *   node scripts/check-status-enums.mjs            # 报告
 *   node scripts/check-status-enums.mjs --gate     # 违规 exit 1
 *   node scripts/check-status-enums.mjs --json     # 机器可读
 */

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const CATALOG = path.join(ROOT, 'docs/database/status-check-catalog.json');
const GENERATED = path.join(ROOT, 'packages/shared-types/src/status-registry.generated.ts');
const VOCAB = path.join(ROOT, 'packages/shared-types/src/status-vocabulary.ts');
const CLASSIFY = path.join(ROOT, 'scripts/ci/status-set-classification.json');
const LEGACY = path.join(ROOT, 'packages/shared-types/src/business-status.ts');

const read = (p) => (fs.existsSync(p) ? fs.readFileSync(p, 'utf8') : '');
const setSignature = (values) => [...new Set(values)].sort().join('|');

const errors = [];
const warnings = [];

// ---- 1) 生成物是否最新 ----
let genOut = '';
try {
  genOut = execFileSync(process.execPath, [path.join(ROOT, 'scripts/gen-status-registry.mjs'), '--check'], {
    encoding: 'utf8',
  });
} catch (e) {
  errors.push(`status-registry.generated.ts 与 catalog 不一致（跑 node scripts/gen-status-registry.mjs --write）`);
  genOut = String(e.stdout || '') + String(e.stderr || '');
}

// ---- 读取真源 ----
const catalog = JSON.parse(read(CATALOG) || '{}');
const constraints = new Map(); // schema.table.column -> values[]
for (const c of catalog.constraints || []) {
  for (const col of c.columns || []) {
    const key = `${c.schema}.${c.table}.${col}`;
    constraints.set(key, [...new Set([...(constraints.get(key) || []), ...(c.values || [])])].sort());
  }
}

// ---- 2/3) 分类表覆盖 + primitive 真实存在 ----
const classify = JSON.parse(read(CLASSIFY) || '{}');
const sets = classify.sets || {};

const vocabSrc = read(VOCAB);
const primitives = new Map(); // name -> values[]
for (const m of vocabSrc.matchAll(/export const (\w+) = \[([^\]]*)\] as const;/g)) {
  const values = [...m[2].matchAll(/'([^']+)'/g)].map((x) => x[1]).sort();
  primitives.set(m[1], values);
}

const signatures = new Map(); // signature -> tables[]
for (const [key, values] of constraints) {
  const s = setSignature(values);
  if (!signatures.has(s)) signatures.set(s, []);
  signatures.get(s).push(key);
}

// --update-classification：把新出现的值集以 primitive=null 登记（表清单随库刷新），
// 并把 catalog 已不存在的条目删掉。只做"登记"，不猜基元——能不能提炼基元要人判。
if (process.argv.includes('--update-classification')) {
  const ordered = new Map();
  let added = 0;
  for (const [s, tables] of [...signatures.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
    const prev = sets[s] || {};
    if (!sets[s]) added += 1;
    ordered.set(s, { primitive: prev.primitive ?? null, tables: [...tables].sort() });
  }
  const removed = Object.keys(sets).filter((s) => !signatures.has(s));
  const payload = {
    description: classify.description,
    set_count: ordered.size,
    sets: Object.fromEntries(ordered),
  };
  fs.writeFileSync(CLASSIFY, JSON.stringify(payload, null, 2) + '\n');
  console.log(
    `[status-classification] 新增 ${added} 条（primitive 置 null 待判读）/ 删除 ${removed.length} 条失效 / 总计 ${ordered.size}`
  );
  if (removed.length) console.log(`  已删：「${removed.map((r) => r.split('|').join(' / ')).join('」「')}」`);
  process.exit(0);
}

for (const s of signatures.keys()) {
  if (!(s in sets)) {
    errors.push(
      `值集未分类：「${s.split('|').join(' / ')}」（在 scripts/ci/status-set-classification.json 登记 primitive 或 null）`
    );
  }
}
for (const [s, meta] of Object.entries(sets)) {
  if (!signatures.has(s)) {
    warnings.push(`分类表里有 catalog 已不存在的值集：「${s.split('|').join(' / ')}」（可删）`);
  }
  if (meta.primitive && !primitives.has(meta.primitive)) {
    errors.push(`分类表引用了未导出的基元 '${meta.primitive}'（status-vocabulary.ts 里没有）`);
  }
}

// ---- 4) 基元值必须落在其映射到的约束内 ----
for (const [name, values] of primitives) {
  const targets = Object.entries(sets).filter(([, m]) => m.primitive === name);
  if (!targets.length) {
    warnings.push(`基元 ${name} 没有任何值集映射到它（可能该退役）`);
    continue;
  }
  for (const [s] of targets) {
    const allowed = new Set(s.split('|'));
    const extra = values.filter((v) => !allowed.has(v));
    if (extra.length)
      errors.push(`基元 ${name} 含库里不允许的值：${extra.join(', ')}（对照值集「${s.split('|').join(' / ')}」）`);
  }
}

// ---- 5) 旧枚举覆盖率（WARN） ----
const legacySrc = read(LEGACY);
const legacyValues = new Set([...legacySrc.matchAll(/=\s*'([^']+)',?\s*$/gm)].map((m) => m[1]));
const dbValues = new Set([...constraints.values()].flat());
const uncovered = [...dbValues].filter((v) => !legacyValues.has(v)).sort();
if (uncovered.length) {
  warnings.push(
    `BusinessStatusCode 未覆盖 ${uncovered.length} 个库内值：${uncovered.slice(0, 12).join(', ')}${uncovered.length > 12 ? ' …' : ''}`
  );
}

// ---- 输出 ----
const report = {
  counts: {
    constraints: constraints.size,
    value_sets: signatures.size,
    primitives: primitives.size,
    classified: Object.values(sets).filter((m) => m.primitive).length,
    db_values: dbValues.size,
  },
  errors,
  warnings,
};

if (process.argv.includes('--json')) {
  console.log(JSON.stringify(report, null, 2));
} else {
  const c = report.counts;
  console.log(
    `[Gate STATUS-ENUM] ${c.constraints} 条约束 / ${c.value_sets} 个值集 / ${c.primitives} 个基元` +
      `（${c.classified} 个值集已归基元）/ 库内去重值 ${c.db_values}`
  );
  for (const w of warnings) console.log(`  WARN  ${w}`);
  for (const e of errors) console.error(`  FAIL  ${e}`);
  if (!errors.length) console.log('[Gate STATUS-ENUM] PASS：状态词表与库内约束一致');
}

if (errors.length && process.argv.includes('--gate')) process.exit(1);
