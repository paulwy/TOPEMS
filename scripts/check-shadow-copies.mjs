#!/usr/bin/env node
/**
 * 影子副本门禁（B2/B3 收口，2026-11-30）
 *
 * 问题形态
 * --------
 * 同一个表在多个 schema 各有一份，权威只在其中一个。search_path 排序一旦变化
 * （`SET search_path = flow, public` 这种），读写就会落到副本上——请求看起来成功，
 * 数据其实写进了没人读的表。现行仓库里踩过：
 *   ehs.qa_ehs_hazards（权威）  vs public.qa_ehs_hazards / qms.qa_ehs_hazards（空副本）
 *   public.core_menus（权威）   vs flow.core_menus（20261027200000 删过一次，又被建库脚本建回来）
 *
 * 为什么不扫"所有跨 schema 同名表"
 * --------------------------------
 * public 与各业务 schema 存在大量**正常**同名表（历史迁移的 public 兜底副本仍在被读），
 * 全量扫描会产出几百条噪声，门禁一旦噪声化就没人看。所以这里维护**显式 watch 清单**：
 * 每一条都写明权威 schema 与禁止再出现的 schema，加一条就检查一条。
 *
 * 用法
 * ----
 *   node scripts/check-shadow-copies.mjs                 # 报告（默认 DSN dbname=topems_prod）
 *   node scripts/check-shadow-copies.mjs --gate          # 有命中即 exit 1
 *   node scripts/check-shadow-copies.mjs --dsn "dbname=xxx" --json
 *   node scripts/check-shadow-copies.mjs --list          # 只打印 watch 清单
 *
 * 权威清单文件：scripts/ci/shadow-copies-watch.json
 */

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const WATCH = path.join(ROOT, 'scripts/ci/shadow-copies-watch.json');

const argv = process.argv.slice(2);
const has = (f) => argv.includes(f);
const val = (f, d) => {
  const i = argv.indexOf(f);
  return i >= 0 && argv[i + 1] ? argv[i + 1] : d;
};

const watch = JSON.parse(fs.readFileSync(WATCH, 'utf8'));

if (has('--selftest')) {
  // 判据只认「权威在、副本不在」。三态各造一份，全内存，不连库。
  const W = {
    watched: [{ table: 'qa_probe', authority: 'ehs', forbidden: ['public', 'qms'] }],
  };
  const cases = [
    ['权威在、副本不在', new Set(['ehs.qa_probe']), 0],
    ['副本复活', new Set(['ehs.qa_probe', 'public.qa_probe']), 1],
    ['权威表缺失', new Set(['public.qa_probe']), 2],
  ];
  const bad = [];
  for (const [label, set, want] of cases) {
    const got = judge(W, set).fails.length;
    if (got !== want) bad.push(`${label}：期望 ${want} 条 FAIL，实际 ${got} 条`);
  }
  if (bad.length) {
    console.error('[Gate SHADOW] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[Gate SHADOW] SELFTEST PASS：干净放行 / 副本复活命中 / 权威缺失命中');
  process.exit(0);
}

if (has('--list')) {
  for (const w of watch.watched) {
    console.log(`${w.table}: 权威 ${w.authority}，禁止出现于 ${w.forbidden.join(', ') || '(无)'}`);
  }
  process.exit(0);
}

const dsn = val('--dsn', process.env.TOPEMS_AUDIT_DSN || 'dbname=topems_prod');

let rows;
try {
  const out = execFileSync(
    'psql',
    [
      dsn,
      '-tAc',
      `select n.nspname || '|' || c.relname
         from pg_class c
         join pg_namespace n on n.oid = c.relnamespace
        where c.relkind = 'r'
          and n.nspname not in ('pg_catalog', 'information_schema')`,
    ],
    { encoding: 'utf8' }
  );
  rows = out
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
    .map((l) => l.split('|'));
} catch (e) {
  console.error(`[SHADOW] FAIL: 连库失败（${e.message.split('\n')[0]}）`);
  process.exit(2);
}

const existing = new Set(rows.map(([s, t]) => `${s}.${t}`));

/** 纯判定：watch 清单 × 现存表集合 → {fails, report}
 *  用函数声明而不是 const，方便 --selftest 在连库之前调用。 */
export function judge(watchDef, existingSet) {
  const fails = [];
  const report = [];
  for (const w of watchDef.watched) {
    const auth = `${w.authority}.${w.table}`;
    const authExists = existingSet.has(auth);
    const hits = w.forbidden.filter((s) => existingSet.has(`${s}.${w.table}`));
    report.push({ table: w.table, authority: auth, authorityExists: authExists, hits });
    if (!authExists) {
      // 权威表本身不见了，比副本更严重：说明有人改了权威 schema 或迁移跑错库
      fails.push(`权威表 ${auth} 不存在（${w.note || w.table}）`);
    }
    for (const s of hits) {
      fails.push(`${s}.${w.table} 重新出现——权威在 ${auth}，search_path 一旦排序不对就会写到这里`);
    }
  }
  return { fails, report };
}

const { fails, report } = judge(watch, existing);

if (has('--json')) {
  console.log(JSON.stringify({ dsn, report, fails }, null, 2));
} else {
  console.log(`[Gate SHADOW] 检查 ${watch.watched.length} 组（${dsn}）`);
  for (const r of report) {
    const mark = r.hits.length ? 'FAIL' : 'ok  ';
    console.log(`  ${mark} ${r.table}: 权威 ${r.authority}${r.authorityExists ? '' : '（缺失!）'}${r.hits.length ? ` / 副本 ${r.hits.join(', ')}` : ''}`);
  }
}

if (has('--gate') && fails.length) {
  console.error(`\n[Gate SHADOW] FAIL：${fails.length} 条`);
  for (const f of fails) console.error(`  - ${f}`);
  process.exit(1);
}
if (has('--gate')) console.log('[Gate SHADOW] PASS：无影子副本复活');
