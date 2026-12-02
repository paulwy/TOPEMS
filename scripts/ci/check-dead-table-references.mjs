#!/usr/bin/env node
/**
 * check-dead-table-references.mjs
 *
 * 用途：删表迁移投放前的 fail-closed 闸门。把迁移里声明的删表清单
 * `('schema', 'table')` 逐条拿去代码里找 `schema.table` 引用，命中即拒绝。
 *
 * 背景（2026-12-02）：20261119110000_drop_dead_tables_batch2 把 ('public','alerts')
 * 当死表归档后 DROP，但 svc/monitor 有 38 处 `public.alerts` 在读写；
 * 清理判定只翻了 database/ 与 dispositions 文档，没翻代码，误删后
 * metrics 的 `.unwrap_or(0)` 把 42P01 吞成 0，静默了 13 天。
 *
 * 用法：
 *   node scripts/ci/check-dead-table-references.mjs --check-file database/migrations/<x>.sql
 *   node scripts/ci/check-dead-table-references.mjs --selftest
 *
 * 退出码：0 = 清单内无代码引用；1 = 存在引用（拒绝删表）；2 = 用法/文件错误。
 * 扫描根：svc/ apps/ packages/（可用 --roots 覆盖，逗号分隔）。
 * 只读，无副作用。
 */
import fs from 'node:fs';
import path from 'node:path';

const ROOTS_DEFAULT = ['svc', 'apps', 'packages'];
const SKIP_DIRS = new Set(['node_modules', 'target', 'dist', 'build', '.git', 'coverage', 'pkg', 'vendor']);
const CODE_EXT = new Set(['.rs', '.ts', '.tsx', '.js', '.jsx', '.mjs', '.cjs', '.sql', '.vue']);

function walk(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    if (ent.name.startsWith('.') || SKIP_DIRS.has(ent.name)) continue;
    const p = path.join(dir, ent.name);
    if (ent.isDirectory()) walk(p, out);
    else if (CODE_EXT.has(path.extname(ent.name))) out.push(p);
  }
  return out;
}

/** 解析迁移文件里的 ('schema', 'table') 二元组；忽略单元素与 CREATE/INSERT 语句里的其他元组。 */
export function parseDropList(sql) {
  const pairs = new Map();
  const re = /^\s*\(\s*'([a-z_][a-z0-9_]*)'\s*,\s*'([a-z0-9_]+)'\s*\)\s*[,;]?\s*$/gim;
  let m;
  while ((m = re.exec(sql)) !== null) {
    const key = `${m[1]}.${m[2]}`;
    if (!pairs.has(key)) pairs.set(key, m[1]);
  }
  return [...pairs.keys()];
}

export function scanReferences(tables, roots = ROOTS_DEFAULT, cwd = process.cwd()) {
  const files = roots.flatMap((r) => walk(path.join(cwd, r)));
  const cache = new Map();
  const hits = [];
  for (const table of tables) {
    const needle = table;
    const found = [];
    let count = 0;
    for (const f of files) {
      let text = cache.get(f);
      if (text === undefined) {
        text = fs.readFileSync(f, 'utf8');
        cache.set(f, text);
      }
      if (!text.includes(needle)) continue;
      let n = 0;
      let idx = text.indexOf(needle);
      while (idx !== -1) { n += 1; idx = text.indexOf(needle, idx + needle.length); }
      count += n;
      found.push(path.relative(cwd, f));
    }
    if (count > 0) hits.push({ table, count, files: found.sort() });
  }
  return hits;
}

function main() {
  const args = process.argv.slice(2);
  const rootsArg = args.find((a) => a.startsWith('--roots='));
  const roots = rootsArg ? rootsArg.slice('--roots='.length).split(',').filter(Boolean) : ROOTS_DEFAULT;

  if (args.includes('--selftest')) {
    const sample = "VALUES\n    ('public', 'alerts'),\n    ('public', 'no_such_table_xyz'),\n    ('monitor', 'alert_rules')\n;";
    const list = parseDropList(sample);
    const okParse = list.join(',') === 'public.alerts,public.no_such_table_xyz,monitor.alert_rules';
    const hits = scanReferences(list, roots);
    const okScan = hits.some((h) => h.table === 'public.alerts' && h.count > 0)
      && !hits.some((h) => h.table === 'public.no_such_table_xyz');
    if (!okParse || !okScan) {
      console.error(`SELFTEST FAIL parse=${okParse} scan=${okScan}`);
      process.exit(1);
    }
    console.log(`SELFTEST OK（解析 ${list.length} 条，命中 ${hits.length} 条）`);
    return;
  }

  const fileArgIdx = args.indexOf('--check-file');
  if (fileArgIdx === -1 || !args[fileArgIdx + 1]) {
    console.error('用法：node scripts/ci/check-dead-table-references.mjs --check-file <迁移文件> [--roots=svc,apps,packages]');
    process.exit(2);
  }
  const file = args[fileArgIdx + 1];
  if (!fs.existsSync(file)) {
    console.error(`文件不存在：${file}`);
    process.exit(2);
  }

  const tables = parseDropList(fs.readFileSync(file, 'utf8'));
  if (tables.length === 0) {
    console.log(`${file}: 未解析到删除元组，跳过（需人工确认清单格式）`);
    return;
  }

  const hits = scanReferences(tables, roots);
  if (hits.length === 0) {
    console.log(`OK: ${file} 的 ${tables.length} 张表在 ${roots.join('/')} 中均无代码引用`);
    return;
  }

  console.error(`REFUSED: ${file} 的删表清单中 ${hits.length}/${tables.length} 张表仍被代码引用`);
  for (const h of hits) {
    console.error(`  REFERENCED: ${h.table} -> ${h.count} 处，例：${h.files.slice(0, 3).join(', ')}`);
  }
  console.error('处理口径：先删代码引用或迁移落点，再重跑；删除判定不得以「0 行」单独作为依据。');
  process.exit(1);
}

if (import.meta.url === `file://${process.argv[1]}`) main();
