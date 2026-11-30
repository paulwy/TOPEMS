#!/usr/bin/env node
/**
 * 门禁：时间列绑定缺陷回归检测（P3-15）
 *
 * 背景
 * ----
 * `docs/audit/2026-11/时间类型绑定缺陷清单-2026-11-14.md` 记录 65 条运行时 500：
 * 请求体用 `String` 承接时间，SQL 里 `issued_date = $1` 没有 `::date`，
 * 参数到 PG 报 `column ... is of type date but expression is of type text`。
 * 清单是一次性扫描，修一条少一条，但没人能证明「没有新增」。
 *
 * 判据（三重条件同时满足才报，避免把 `Uuid`/`DateTime` 的正确绑定也算进来）
 * ----------------------------------------------------------------
 * 1) SQL 里出现 `<时间语义列> = $n`（或 < > 比较），且该 `$n` 在同一条 SQL 里
 *    **没有** `$n::date|timestamptz|timestamp` 或 `CAST($n AS ...)`；
 * 2) 同文件里有 struct 字段声明为 `String` / `Option<String>`，且该字段名与
 *    第 n 个 `.bind(...)` 实参对得上（`&req.<field>`）；
 * 3) bind 顺序按 sqlx 约定与 `$n` 一一对应（第 n 个 bind 对应 `$n`）。
 *
 * 它仍是启发式：动态拼 SQL、`query_as!` 宏、跨函数传参都会漏。
 * 因此定位是**下界护栏**（baseline 只许降），不是唯一依据；根治手段是逐步改用 `query!` 宏。
 *
 * 用法
 * ----
 *   node scripts/check-time-binding.mjs            # 报告 + 修复进度
 *   node scripts/check-time-binding.mjs --gate     # 出现 baseline 之外的新增即 exit 1
 *   node scripts/check-time-binding.mjs --update   # 写回 baseline（不允许含未处理的新增）
 *   node scripts/check-time-binding.mjs --json
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SVC = path.join(ROOT, 'svc');
const BASELINE = path.join(ROOT, 'scripts/ci/time-binding-baseline.json');

/** 时间语义列名 */
const TEMPORAL_COL =
  /(^|_)(at|date|time|datetime|deadline|start|end|birthday|issued|expiry|valid_from|valid_to|period_start|period_end)(_|$)/i;

const read = (p) => fs.readFileSync(p, 'utf8');

function walk(dir, acc = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (['target', 'node_modules', '.git'].includes(e.name)) continue;
      walk(p, acc);
    } else if (e.name.endsWith('.rs')) acc.push(p);
  }
  return acc;
}

/** 带 index 的字符串字面量抽取（普通串 + raw 串） */
function literals(src) {
  const out = [];
  const lineOf = (idx) => src.slice(0, idx).split('\n').length;
  const rawRanges = [];
  for (const m of src.matchAll(/r(#+)?"([\s\S]*?)"\1/g)) {
    rawRanges.push([m.index, m.index + m[0].length]);
    out.push({ text: m[2], index: m.index, line: lineOf(m.index) });
  }
  const inRaw = (i) => rawRanges.some(([a, b]) => i >= a && i < b);
  for (const m of src.matchAll(/(^|[^A-Za-z0-9_"#])"((?:[^"\\]|\\.)*)"/g)) {
    const at = m.index + m[1].length;
    if (inRaw(at)) continue;
    out.push({ text: m[2], index: at, line: lineOf(at) });
  }
  return out;
}

/** struct 字段 → 类型（同文件，只用于判断是否 String 承接） */
function structFields(src) {
  const fields = new Map();
  for (const m of src.matchAll(/struct\s+\w+\s*\{([\s\S]*?)\n\}/g)) {
    for (const f of m[1].matchAll(/pub\s+(\w+)\s*:\s*([^,\n]+)/g)) {
      fields.set(f[1], f[2].trim());
    }
    for (const f of m[1].matchAll(/^\s{4}(\w+)\s*:\s*([^,\n]+),/gm)) {
      if (!fields.has(f[1])) fields.set(f[1], f[2].trim());
    }
  }
  return fields;
}

function scanFile(file) {
  const src = read(file);
  const fields = structFields(src);
  const hits = [];

  for (const lit of literals(src)) {
    const sql = lit.text;
    if (!/\b(select|insert|update|delete)\b/i.test(sql)) continue;
    if (!/\$\d/.test(sql)) continue;

    const casted = new Set(
      [...sql.matchAll(/\$(\d+)\s*::/g)]
        .map((m) => m[1])
        .concat([...sql.matchAll(/cast\s*\(\s*\$(\d+)/gi)].map((m) => m[1]))
    );

    // 该 SQL 之后（同一表达式链）的 bind 实参序列，按 sqlx 约定对应 $1..$n
    const tail = src.slice(lit.index + lit.text.length, lit.index + lit.text.length + 2500);
    const params = [...tail.matchAll(/\.bind\(\s*([^)]*?)\s*\)/g)].map((m) => m[1]);

    /** 列 → 占位符编号。两种写法都要覆盖：UPDATE 的 `col = $n`、INSERT 的列清单与 VALUES 位置对应 */
    const pairs = [];
    for (const m of sql.matchAll(/([a-z_][a-z0-9_]*)\s*(?:=|<>|<=|>=|<|>)\s*\$(\d+)/gi)) {
      pairs.push([m[1].toLowerCase(), Number(m[2])]);
    }
    const ins = sql.match(/insert\s+into\s+[\w."]+\s*\(([^)]*)\)\s*values\s*\(([^)]*)\)/i);
    if (ins) {
      const cols = ins[1].split(',').map((c) => c.trim().replace(/"/g, '').toLowerCase());
      const vals = ins[2].split(',').map((v) => v.trim());
      vals.forEach((v, i) => {
        const vm = v.match(/^\$(\d+)$/);
        if (vm && cols[i]) pairs.push([cols[i], Number(vm[1])]);
      });
    }

    for (const [col, n] of pairs) {
      if (casted.has(String(n))) continue;
      if (!TEMPORAL_COL.test(col)) continue;

      const param = params[n - 1] || '';
      const fm = param.match(/&?\s*(?:req|body|payload|dto)\.(\w+)/);
      if (!fm) continue; // 传的是 DateTime 变量或已转换，交给人判
      const ty = fields.get(fm[1]);
      if (!ty || !/String/i.test(ty) || /Date|Time|Naive|Uuid/i.test(ty)) continue; // 正确绑定

      hits.push({
        file: path.relative(ROOT, file),
        line: lit.line,
        column: col,
        placeholder: `$${n}`,
        field: fm[1],
        field_type: ty,
      });
    }
  }

  const seen = new Set();
  return hits.filter((h) => {
    const k = `${h.file}:${h.column}:${h.field}:${h.placeholder}`;
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

const keyOf = (h) => `${h.file}::${h.column}::${h.field}`;

function main() {
  if (!fs.existsSync(SVC)) {
    console.error('[time-binding] 找不到 svc/ 目录');
    process.exit(1);
  }
  const files = walk(SVC);
  const all = files.flatMap(scanFile);
  const current = new Map();
  for (const h of all) current.set(keyOf(h), h);

  const baseline = fs.existsSync(BASELINE) ? JSON.parse(read(BASELINE)) : { entries: [] };
  const base = new Map((baseline.entries || []).map((e) => [keyOf(e), e]));

  const added = [...current].filter(([k]) => !base.has(k)).map(([, v]) => v);
  const fixed = [...base].filter(([k]) => !current.has(k)).map(([, v]) => v);

  if (process.argv.includes('--update')) {
    const seeding = !fs.existsSync(BASELINE); // 首次播种：允许把当前存量整体写成基线
    if (added.length && !seeding) {
      console.error(`[time-binding] 拒绝更新 baseline：还有 ${added.length} 条 baseline 之外的新增`);
      for (const h of added.slice(0, 10)) console.error(`  + ${h.file}:${h.line} ${h.column} ← ${h.field}`);
      process.exit(1);
    }
    fs.writeFileSync(
      BASELINE,
      JSON.stringify(
        {
          note: '时间列 String 绑定缺陷基线（只许降）。由 scripts/check-time-binding.mjs --update 写入；判据见脚本头注释。',
          updated_at: new Date().toISOString().slice(0, 10),
          entries: [...current.values()].sort((a, b) => keyOf(a).localeCompare(keyOf(b))),
        },
        null,
        2
      ) + '\n'
    );
    console.log(`[time-binding] baseline 已更新：${base.size} → ${current.size}（本次修复 ${fixed.length} 条）`);
    return;
  }

  const report = {
    scanned_files: files.length,
    current: current.size,
    baseline: base.size,
    added,
    fixed,
  };

  if (process.argv.includes('--json')) {
    console.log(JSON.stringify(report, null, 2));
    return;
  }

  console.log(
    `[Gate TIME-BIND] 扫描 ${report.scanned_files} 个 .rs；确认候选 ${report.current} 条；baseline ${report.baseline}`
  );
  if (fixed.length) console.log(`  已修复（相对 baseline）：${fixed.length} 条`);
  if (added.length) {
    for (const h of added.slice(0, 20)) {
      console.error(
        `  FAIL 新增 ${h.file}:${h.line} 列 ${h.column} ← String 字段 ${h.field}（绑 ${h.placeholder} 未加 ::date/timestamptz）`
      );
    }
    if (added.length > 20) console.error(`  … 其余 ${added.length - 20} 条见 --json`);
    if (process.argv.includes('--gate')) process.exit(1);
  } else {
    console.log('[Gate TIME-BIND] PASS：无新增（baseline 未被抬高）');
  }
}

main();
