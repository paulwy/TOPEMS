#!/usr/bin/env node
/**
 * Gate · 查询失败静默归零（2026-12-02 public.alerts 误删事故）
 * =============================================================================
 * 事故回溯：
 *   20261119110000_drop_dead_tables_batch2.sql 把 public.alerts 当死表 DROP，
 *   而 svc/monitor 侧有 38 处代码仍在读写它。告警计数走的是
 *     sqlx::query_scalar(...).fetch_one(&mut scope).await.unwrap_or(0)
 *   —— 42P01（relation does not exist）被 unwrap_or(0) 吞成 0，
 *   于是「监控概览告警数恒为 0」这个信号持续 13 天没有任何报错，
 *   直到端点 /api/monitor/alerts 直接 500 才被发现。
 *
 * 规则（只判「数据库查询结果」这一类，不碰普通 Option 兜底）：
 *   1. silent-db-default
 *      <DB 查询>.await.{unwrap_or(..)|unwrap_or_default()|unwrap_or_else(|_| 默认值)}
 *      且所在语句窗口内没有 warn!/error! → 违规
 *   2. silent-db-ok-swallow
 *      <DB 查询>.await.ok() 后紧跟 .flatten()/.and_then(..)/.unwrap_or*(..)
 *      —— 把 Err 直接丢成 None 再接默认值，等价于静默 → 违规
 *
 * 豁免（视为正确写法，不拦）：
 *   - unwrap_or_else(|e| { warn!(...); 默认值 })   ← 推荐修法
 *   - 语句窗口内已有 warn!/error!（如 match 的 Err 分支打了日志）
 *   - #[cfg(test)] 模块内的代码（测试断言默认值不算生产静默）
 *
 * 用法：
 *   node scripts/ci/check-silent-fallback.mjs                  # 全量报告，不失败
 *   node scripts/ci/check-silent-fallback.mjs --gate           # 有任何非基线命中即失败
 *   node scripts/ci/check-silent-fallback.mjs --staged         # pre-commit：只判暂存文件
 *   node scripts/ci/check-silent-fallback.mjs --changed-only   # CI：只拦本次提交新增
 *   node scripts/ci/check-silent-fallback.mjs --write-baseline  # 登记现存命中（棘轮基线）
 *   node scripts/ci/check-silent-fallback.mjs --selftest       # 自检判定规则
 *   node scripts/ci/check-silent-fallback.mjs --roots=svc,lib  # 限定扫描根
 * =============================================================================
 */

import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..', '..');
const BASELINE_FILE = path.join(HERE, 'silent-fallback-baseline.json');

const args = process.argv.slice(2);
const hasFlag = (f) => args.includes(f);
const getOpt = (name, dflt) => {
  const hit = args.find((a) => a.startsWith(`--${name}=`));
  return hit ? hit.slice(name.length + 3) : dflt;
};

const CHANGED_ONLY = hasFlag('--changed-only');
const STAGED_ONLY = hasFlag('--staged');
const GATE = hasFlag('--gate') || hasFlag('--strict') || CHANGED_ONLY || STAGED_ONLY;
const WRITE_BASELINE = hasFlag('--write-baseline');
const SELFTEST = hasFlag('--selftest');
const BASE_REF = getOpt('base', 'origin/main');
const ROOTS = getOpt('roots', 'svc,lib')
  .split(',')
  .map((s) => s.trim())
  .filter(Boolean);

// 数据库查询证据：语句窗口里出现这些才算 DB 查询，普通 Option/计数器兜底不判
const DB_MARKERS = [
  /\bsqlx\s*::/,
  /\bquery_scalar\s*\(/,
  /\bquery_as\s*\(/,
  /\bfetch_one\s*\(/,
  /\bfetch_optional\s*\(/,
  /\bfetch_all\s*\(/,
  /\bfetch_scalar\s*\(/,
  /\bscope_with\s*\(/,
  /&mut\s+scope\b/,
  /\btxn\b/,
  /\bconn\b/,
  /\bpool\b/,
  /\bpg_/,
];

const LOG_MARKER = /\b(?:tracing\s*::\s*)?(?:warn|error)!\s*\(/;

// A: .await.unwrap_or(..) / .unwrap_or_default() / .unwrap_or_else(|_| 默认值)
const RE_UNWRAP_AFTER_AWAIT =
  /\.await\s*\.\s*(?:unwrap_or\s*\(|unwrap_or_default\s*\(\s*\)|unwrap_or_else\s*\(\s*\|(?:[^|]*)\|\s*(?:0(?:\.0)?|false|""|String::new\s*\(\s*\)|Vec::new\s*\(\s*\)|Default::default\s*\(\s*\)|default\s*\(\s*\)))/g;

// B: .await.ok() 后接空值链路
const RE_OK_AFTER_AWAIT = /\.await\s*\.\s*ok\s*\(\s*\)/g;
const RE_OK_CHAIN = /^\s*\.\s*(?:flatten|and_then|unwrap_or|unwrap_or_default|unwrap_or_else)\s*\(/;

function relOf(file) {
  return path.relative(ROOT, file).split(path.sep).join('/');
}

function collectRs(dir, out) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (['target', 'node_modules', '.git', '_archive', '.sqlx', 'dist'].includes(entry.name)) continue;
      collectRs(p, out);
    } else if (entry.name.endsWith('.rs')) {
      out.push(p);
    }
  }
  return out;
}

/** #[cfg(test)] 修饰的模块行区间，测试内命中不计 */
function testRanges(src) {
  const ranges = [];
  const re = /#\[cfg\s*\(\s*test\s*\)\s*\]/g;
  let m;
  while ((m = re.exec(src)) !== null) {
    const braceStart = src.indexOf('{', m.index);
    if (braceStart === -1) continue;
    // 属性后面必须紧跟 fn/mod，否则不是测试模块
    const head = src.slice(m.index, braceStart);
    if (!/\b(?:mod|fn)\b/.test(head)) continue;
    let depth = 0;
    let i = braceStart;
    for (; i < src.length; i += 1) {
      const c = src[i];
      if (c === '{') depth += 1;
      else if (c === '}') {
        depth -= 1;
        if (depth === 0) break;
      }
    }
    ranges.push([m.index, i]);
    re.lastIndex = i;
  }
  return ranges;
}

function lineOf(src, pos) {
  return src.slice(0, pos).split('\n').length;
}

/** 语句窗口：从 hit 往前找最近的分号/花括号边界，再额外上浮 6 行容纳多行 let/match */
function statementWindow(src, pos) {
  let start = -1;
  for (let i = pos - 1; i >= 0; i -= 1) {
    const c = src[i];
    if (c === ';' || c === '{' || c === '}') {
      start = i + 1;
      break;
    }
    if (pos - i > 2000) {
      start = i;
      break;
    }
  }
  if (start < 0) start = 0;
  // 上浮：多行表达式/链式调用可能把 sqlx::query 写在更早的行
  let up = 0;
  let k = start - 1;
  while (k >= 0 && up < 6) {
    if (src[k] === '\n') up += 1;
    k -= 1;
  }
  return { start: k + 1, end: Math.min(src.length, pos + 500) };
}

function fingerprint(file, window, hit) {
  const norm = `${relOf(file)}|${window.replace(/\s+/g, ' ').trim()}|${hit.replace(/\s+/g, ' ').trim()}`;
  return crypto.createHash('sha1').update(norm).digest('hex').slice(0, 16);
}

function inRanges(pos, ranges) {
  return ranges.some(([s, e]) => pos >= s && pos <= e);
}

/** 单文件扫描 → 违规列表 */
export function scanSource(src, file = '<mem>') {
  const ranges = testRanges(src);
  const out = [];
  const push = (pos, rule, hit) => {
    if (inRanges(pos, ranges)) return;
    const w = statementWindow(src, pos);
    const window = src.slice(w.start, w.end);
    if (!DB_MARKERS.some((re) => re.test(window))) return;
    if (LOG_MARKER.test(window)) return;
    out.push({
      file: relOf(file),
      line: lineOf(src, pos),
      rule,
      hit: hit.replace(/\s+/g, ' ').trim(),
      fp: fingerprint(file, window, hit),
    });
  };

  // 命中片段取后 100 字符并压平空白，便于人工定位
  const snippet = (pos) => src.slice(pos, Math.min(src.length, pos + 100)).replace(/\s+/g, ' ').trim();

  let m;
  RE_UNWRAP_AFTER_AWAIT.lastIndex = 0;
  while ((m = RE_UNWRAP_AFTER_AWAIT.exec(src)) !== null) {
    push(m.index, 'silent-db-default', snippet(m.index));
  }

  RE_OK_AFTER_AWAIT.lastIndex = 0;
  while ((m = RE_OK_AFTER_AWAIT.exec(src)) !== null) {
    const tail = src.slice(m.index + m[0].length, m.index + m[0].length + 120);
    if (RE_OK_CHAIN.test(tail)) push(m.index, 'silent-db-ok-swallow', snippet(m.index));
  }

  return out;
}

/** pre-commit 口径：只看暂存区（与 check-pool-acquire / check-request-txn 一致） */
function stagedFiles() {
  try {
    const out = execSync('git diff --cached --name-only --diff-filter=ACMR', {
      cwd: ROOT,
      encoding: 'utf8',
    });
    return new Set(out.split('\n').map((s) => s.trim()).filter((s) => s.endsWith('.rs')));
  } catch {
    return new Set();
  }
}

/** CI 口径：与 origin/main 的合并基差异 */
function changedFiles() {
  try {
    const base = execSync(`git merge-base HEAD ${BASE_REF}`, { cwd: ROOT, encoding: 'utf8' }).trim();
    const out = execSync(`git diff --name-only --diff-filter=ACMR ${base} HEAD`, {
      cwd: ROOT,
      encoding: 'utf8',
    });
    return new Set(out.split('\n').map((s) => s.trim()).filter((s) => s.endsWith('.rs')));
  } catch {
    return null; // 取不到基线 → 退化为全量（宁严不松）
  }
}

function loadBaseline() {
  if (!fs.existsSync(BASELINE_FILE)) return new Set();
  try {
    const j = JSON.parse(fs.readFileSync(BASELINE_FILE, 'utf8'));
    return new Set((j.entries || []).map((e) => e.fp));
  } catch {
    return new Set();
  }
}

function runSelftest() {
  const bad1 = `async fn f(pool: &PgPool) -> i64 {
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM t").fetch_one(pool).await.unwrap_or(0);
    n
}`;
  const bad2 = `async fn f(scope: &mut Scope) -> Vec<Row> {
    sqlx::query("SELECT 1").fetch_all(&mut scope).await.ok().flatten().unwrap_or_default()
}`;
  const good1 = `async fn f(scope: &mut Scope) -> i64 {
    match sqlx::query_scalar("SELECT count(*) FROM t").fetch_one(&mut scope).await {
        Ok(n) => n,
        Err(e) => { tracing::warn!(error = %e, "统计失败，降级为 0"); 0 }
    }
}`;
  const good2 = `async fn f(scope: &mut Scope) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM t")
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| { tracing::warn!(error = %e, "统计失败"); 0 })
}`;
  const good3 = `fn f(v: Option<i64>) -> i64 { v.unwrap_or(0) }`;
  const good4 = `fn f(v: Option<usize>) -> usize { v.unwrap_or_default() }`;
  const testOnly = `#[cfg(test)]
mod tests {
    async fn t(pool: &PgPool) { let _ = sqlx::query_scalar("SELECT 1").fetch_one(pool).await.unwrap_or(0); }
}`;

  const cases = [
    ['silent db unwrap_or(0)', bad1, 1],
    ['silent db .ok().flatten()', bad2, 1],
    ['match + warn 分支', good1, 0],
    ['unwrap_or_else + warn', good2, 0],
    ['普通 Option 兜底（非 DB）', good3, 0],
    ['计数器 unwrap_or_default（非 DB）', good4, 0],
    ['cfg(test) 内命中', testOnly, 0],
  ];

  let ok = true;
  for (const [name, src, want] of cases) {
    const got = scanSource(src, `${ROOT}/__selftest__/x.rs`).length;
    const pass = got === want;
    ok = ok && pass;
    console.log(`${pass ? 'PASS' : 'FAIL'}  ${name}  want=${want} got=${got}`);
  }
  console.log(ok ? 'SELFTEST_OK' : 'SELFTEST_FAIL');
  return ok ? 0 : 1;
}

function main() {
  if (SELFTEST) process.exit(runSelftest());

  const files = ROOTS.flatMap((r) => collectRs(path.join(ROOT, r), []));
  const only = STAGED_ONLY ? stagedFiles() : CHANGED_ONLY ? changedFiles() : null;

  let hits = [];
  for (const f of files) {
    if (only && !only.has(relOf(f))) continue;
    const src = fs.readFileSync(f, 'utf8');
    hits = hits.concat(scanSource(src, f));
  }

  const baseline = WRITE_BASELINE ? loadBaseline() : loadBaseline();
  const fresh = hits.filter((h) => !baseline.has(h.fp));
  // 只有全量扫描时才有资格判「基线虚高」；暂存/增量模式下多数条目本来就不在视野内
  const staleCount =
    WRITE_BASELINE || only ? 0 : [...baseline].filter((fp) => !hits.some((h) => h.fp === fp)).length;

  if (WRITE_BASELINE) {
    const prev = new Map();
    if (fs.existsSync(BASELINE_FILE)) {
      try {
        for (const e of JSON.parse(fs.readFileSync(BASELINE_FILE, 'utf8')).entries || []) prev.set(e.fp, e);
      } catch {
        /* 损坏则重建 */
      }
    }
    const entries = hits
      .map((h) => ({
        fp: h.fp,
        file: h.file,
        line: h.line,
        rule: h.rule,
        // 首次登记时间：已有条目沿用原登记日，便于后续排期清理
        since: prev.get(h.fp)?.since || '2026-12-02',
      }))
      .sort((a, b) => (a.file + a.line).localeCompare(b.file, undefined, { numeric: true }));
    fs.writeFileSync(
      BASELINE_FILE,
      `${JSON.stringify(
        {
          gate: 'silent-fallback',
          note: 'DB 查询失败静默归零的现存存量（棘轮基线）。新增命中一律拦截；清理一条即从基线删除，不回填。',
          generated_at: new Date().toISOString().slice(0, 10),
          count: entries.length,
          entries,
        },
        null,
        2,
      )}\n`,
    );
    console.log(`BASELINE_WRITTEN entries=${entries.length} file=${relOf(BASELINE_FILE)}`);
    return 0;
  }

  console.log(
    `SILENT_FALLBACK_GATE db_hits=${hits.length} baselined=${hits.length - fresh.length} new=${fresh.length} stale=${staleCount}`,
  );

  for (const h of fresh) {
    console.log(`NEW: ${h.file}:${h.line} [${h.rule}] ${h.hit}`);
  }

  if (GATE && fresh.length > 0) {
    console.log('');
    console.log('拦截：数据库查询失败被静默压成默认值，且语句内没有任何 warn!/error!。');
    console.log('修法（二选一）：');
    console.log('  1) match 显式处理：Err(e) => { tracing::warn!(error = %e, "…查询失败，降级为 X"); 0 }');
    console.log('  2) unwrap_or_else(|e| { tracing::warn!(error = %e, "…"); 0 })');
    console.log('若确属「可接受降级」且已人工确认，跑 --write-baseline 登记后再次提交。');
    return 1;
  }

  if (GATE && staleCount > 0) {
    console.log(`提示：基线里有 ${staleCount} 条已消失（代码已改），建议 --write-baseline 收敛，避免基线虚高。`);
  }
  return 0;
}

process.exit(main());
