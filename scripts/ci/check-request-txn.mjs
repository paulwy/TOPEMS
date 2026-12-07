#!/usr/bin/env node
/**
 * scripts/ci/check-request-txn.mjs
 *
 * §17.2 配套门禁：请求内的数据库访问必须复用请求事务（`Db::scope_with`），
 * 不得（a）拿裸 `&mut **txn` 直接查、也不得（b）在请求路径里再 `pool.begin()`。
 *
 * 为什么：
 *   - (a) 裸 `&mut **txn` 走的是池的会话级 search_path，模块各自的 schema 域失效，
 *       同名表会解析到影子副本；且与 `scope_with` 混用时"静默改解析目标"（SET LOCAL 是事务级）。
 *   - (b) `.scope()` / `.scope_read()` 会自己 `BEGIN`，一个写请求吃 2 条连接，
 *       直接抵消 §17.1 的连接预算收益。
 *
 * 规则（按服务计数，只减不增）：
 *   - 统计 `svc/<svc>/src/**` 中 `&mut **txn` 的出现次数（kind=bare_txn）；
 *     例外：同一函数块内出现 `txn_arc.lock()` 的，视为「请求级 RlsTxnCell 复用」——
 *     那条 txn 就是 tenant_middleware 建的请求事务，解引用它符合 §17.2 意图，不计入
 *     （2026-12-01 口径修正：此前未排除，全仓 1818 里约 96.8% 属误计）；
 *   - 统计 `.scope()` / `.scope_read()` 的调用次数（kind=own_txn）——
 *     `scope_system` / `scope_read_system` / `scope_for_tenant` / `scope_read_for_tenant`
 *     / `scope_with` 不计入（后台任务与显式租户遍历是合法路径）；
 *   - 测试代码（`tests/`、`*_test.rs`、`*_tests.rs`）不扫描。
 *
 * 基线 `scripts/ci/request-txn-baseline.json` 记录各服务现有计数；任一项**增加**即退出码 1。
 *
 * 用法：
 *   node scripts/ci/check-request-txn.mjs                 # 全量（CI）
 *   node scripts/ci/check-request-txn.mjs --changed-only  # 仅暂存 svc/*.rs 时执行（pre-commit）
 *   node scripts/ci/check-request-txn.mjs --json
 *   node scripts/ci/check-request-txn.mjs --update-baseline
 *   node scripts/ci/check-request-txn.mjs --report-only    # 只报告不阻断
 *
 * 退出码：0 通过；1 存在计数上升。
 */

import { readFileSync, writeFileSync, existsSync, readdirSync, statSync, mkdtempSync, mkdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { join, relative } from 'node:path';
import { execSync } from 'node:child_process';

const ROOT = process.cwd();
const SVCS_DIR = join(ROOT, 'svc');
const BASELINE_FILE = join(ROOT, 'scripts/ci/request-txn-baseline.json');

const args = process.argv.slice(2);

/**
 * 自证（--selftest）：反证「裸 &mut **txn 与 .scope() 都会让服务级计数上升并阻断」。
 * 脚本 ROOT=process.cwd()，故整跑在临时目录里（自建 svc/demo/src），基线缺省为空，
 * 任何命中都算 increase。
 */
function selftest() {
  const dir = mkdtempSync(join(tmpdir(), 'request-txn-selftest-'));
  const src = join(dir, 'svc', 'demo', 'src');
  mkdirSync(src, { recursive: true });
  const fails = [];
  const run = () =>
    spawnSync(process.execPath, [fileURLToPath(import.meta.url), '--json'], { cwd: dir, encoding: 'utf8' });
  try {
    writeFileSync(
      join(src, 'clean.rs'),
      'pub async fn handler(txn: &mut Transaction<\'_, Postgres>) -> Result<()> {\n    Db::scope_with(&mut *txn).await?;\n    Ok(())\n}\n'
    );
    const clean = run();
    if (clean.status !== 0) fails.push(`干净 handler 未放行 exit=${clean.status}`);

    writeFileSync(
      join(src, 'bare.rs'),
      'pub async fn handler(txn: &mut Transaction<\'_, Postgres>) -> Result<()> {\n    sqlx::query("select 1").execute(&mut **txn).await?;\n    Ok(())\n}\n'
    );
    const bare = run();
    if (bare.status !== 1) fails.push(`裸 &mut **txn 未置红 exit=${bare.status}`);
    const bareJson = JSON.parse(bare.stdout || '{}');
    if (!(bareJson.increases || []).some((i) => i.key === 'demo::bare_txn'))
      fails.push('裸 txn 未计入 demo::bare_txn');

    writeFileSync(
      join(src, 'own.rs'),
      'pub async fn handler(db: &Db) -> Result<()> {\n    let mut t = db.scope().await?;\n    Ok(())\n}\n'
    );
    const own = run();
    if (own.status !== 1) fails.push(`请求内 .scope() 未置红 exit=${own.status}`);
    const ownJson = JSON.parse(own.stdout || '{}');
    if (!(ownJson.increases || []).some((i) => i.key === 'demo::own_txn'))
      fails.push('.scope() 未计入 demo::own_txn');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[request-txn-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[request-txn-selftest] SELFTEST PASS：干净放行 / 裸 txn 置红 / 自开事务置红');
  return 0;
}

if (args.includes('--selftest')) {
  process.exit(selftest());
}

const CHANGED_ONLY = args.includes('--changed-only');
const JSON_MODE = args.includes('--json');
const REPORT_ONLY = args.includes('--report-only');
const UPDATE_BASELINE = args.includes('--update-baseline');

// 裸请求事务：handler 直接把 `&mut Transaction` 解引用成连接用
const BARE_TXN_RE = /&mut\s+\*\*\s*txn\b/g;
// 自开事务：`.scope()` / `.scope_read()`（后面紧跟 `_system` / `_for_tenant` 的不算）
const OWN_TXN_RE = /\.(scope|scope_read)\(\s*\)/g;

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    const st = statSync(p);
    if (st.isDirectory()) {
      if (name === 'target' || name === 'node_modules' || name === 'tests') continue;
      walk(p, out);
    } else if (name.endsWith('.rs') && !/_test(?:s)?\.rs$/.test(name)) {
      out.push(p);
    }
  }
  return out;
}

function countMatches(text, re) {
  re.lastIndex = 0;
  let n = 0;
  while (re.exec(text) !== null) n += 1;
  return n;
}

/**
 * 抹掉「请求级 RlsTxnCell 复用」块里的 `&mut **txn`。
 *
 * `RlsTxnCell = Arc<Mutex<Option<Transaction<'static, Postgres>>>>` 是由 tenant_middleware
 * 创建、挂到请求扩展上的**请求事务句柄**；handler 走 `Extension(txn_arc)` + `txn_arc.lock()`
 * 取到的正是那条连接，此时 `&mut **txn` 解引用的就是请求事务本身——完全符合 §17.2
 * 「请求内复用请求事务」的意图，不是「拿裸 txn 直查」。
 *
 * 判据按**函数块**切：同块内出现 `txn_arc.lock()` 才排除，避免一个文件里某个合法 handler
 * 把同文件其它真违规块也放行。
 */
function stripRequestTxnCellSites(text) {
  const fnRe = /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+/;
  const lines = text.split('\n');
  const blocks = [];
  let start = 0;
  for (let i = 0; i < lines.length; i += 1) {
    if (fnRe.test(lines[i])) {
      blocks.push([start, i]);
      start = i;
    }
  }
  blocks.push([start, lines.length]);
  return blocks
    .map(([s, e]) => {
      const seg = lines.slice(s, e);
      const isRequestTxnCell = seg.some((l) => l.includes('txn_arc.lock()'));
      const joined = seg.join('\n');
      return isRequestTxnCell ? joined.replace(BARE_TXN_RE, '&mut *txn') : joined;
    })
    .join('\n');
}

/** 逐服务、逐 kind 统计；返回 { "svc::kind": count } 与命中明细。 */
function scan(files) {
  const counts = {};
  const sites = {};
  for (const file of files) {
    const rel = relative(ROOT, file);
    const svc = rel.split('/')[1];
    if (!svc) continue;
    const text = readFileSync(file, 'utf8');
    const bare = countMatches(stripRequestTxnCellSites(text), BARE_TXN_RE);
    const own = countMatches(text, OWN_TXN_RE);
    for (const [kind, n] of [
      ['bare_txn', bare],
      ['own_txn', own],
    ]) {
      if (!n) continue;
      const key = `${svc}::${kind}`;
      counts[key] = (counts[key] || 0) + n;
      (sites[key] ||= []).push(`${rel}(${n})`);
    }
  }
  return { counts, sites };
}

const baseline = existsSync(BASELINE_FILE)
  ? JSON.parse(readFileSync(BASELINE_FILE, 'utf8'))
  : { generated_at: null, counts: {} };

// pre-commit：仅在暂存了 svc/*.rs 时才做全量比对（计数是服务级的，必须全量扫才准）
if (CHANGED_ONLY) {
  const staged = execSync('git diff --cached --name-only --diff-filter=ACM', { encoding: 'utf8' })
    .split('\n')
    .filter((f) => /^svc\/.*\.rs$/.test(f));
  if (!staged.length) process.exit(0);
}

const allFiles = existsSync(SVCS_DIR) ? walk(SVCS_DIR) : [];
const { counts, sites } = scan(allFiles);

const keys = [...new Set([...Object.keys(counts), ...Object.keys(baseline.counts || {})])].sort();
const increases = [];
const decreases = [];
const summary = { services: {}, total: { bare_txn: 0, own_txn: 0 }, increases: 0, decreases: 0 };

for (const key of keys) {
  const now = counts[key] || 0;
  const was = baseline.counts?.[key] || 0;
  const [svc, kind] = key.split('::');
  (summary.services[svc] ||= { bare_txn: 0, own_txn: 0 })[kind] = now;
  summary.total[kind] += now;
  if (now > was) {
    increases.push({ key, svc, kind, was, now, sites: sites[key] || [] });
  } else if (now < was) {
    decreases.push({ key, svc, kind, was, now });
  }
}
summary.increases = increases.length;
summary.decreases = decreases.length;

if (UPDATE_BASELINE) {
  const next = {
    generated_at: new Date().toISOString().slice(0, 10),
    note: '§17.2 只减不增基线：bare_txn = 裸 &mut **txn 直接查；own_txn = 请求路径自开事务（.scope()/.scope_read()）。--update-baseline 仅允许在计数下降后执行。',
    counts: Object.fromEntries(Object.entries(counts).sort(([a], [b]) => a.localeCompare(b))),
  };
  writeFileSync(BASELINE_FILE, JSON.stringify(next, null, 2) + '\n');
  console.log(`[request-txn] 基线已写入 ${relative(ROOT, BASELINE_FILE)}（${keys.length} 项）`);
  if (JSON_MODE) console.log(JSON.stringify({ summary }, null, 2));
  process.exit(0);
}

if (JSON_MODE) {
  console.log(JSON.stringify({ summary, increases, decreases, sites: sites }, null, 2));
} else {
  console.log(
    `[request-txn] bare_txn=${summary.total.bare_txn} own_txn=${summary.total.own_txn}` +
      `（基线 ${Object.values(baseline.counts || {}).reduce((a, b) => a + b, 0)}）`
  );
  const parts = Object.entries(summary.services)
    .filter(([, v]) => v.bare_txn || v.own_txn)
    .sort(([, a], [, b]) => b.bare_txn + b.own_txn - (a.bare_txn + a.own_txn))
    .map(([svc, v]) => `${svc}:bare=${v.bare_txn}/own=${v.own_txn}`);
  if (parts.length) console.log(`[request-txn] 按服务：${parts.join(' ')}`);
  for (const d of decreases) {
    console.log(`[request-txn] ↓ ${d.key}: ${d.was} → ${d.now}（可 --update-baseline 核销）`);
  }
  for (const i of increases) {
    console.error(`[request-txn] ✗ ${i.key}: ${i.was} → ${i.now}`);
    for (const s of i.sites.slice(0, 8)) console.error(`    ${s}`);
  }
}

if (increases.length && !REPORT_ONLY) {
  console.error(
    `[request-txn] FAILED：${increases.length} 项计数上升。请求内请改用 Db::scope_with(&mut *txn) 复用请求事务；` +
      `后台任务/脚本请用 Db::scope_system()/scope_read_system()（不计入本门禁）。`
  );
  process.exit(1);
}
