#!/usr/bin/env node
/**
 * spec-doc-placeholder-check.mjs — `_doc_*` 文档占位声明的一致性守卫
 *
 * 背景：仓库里有 600+ 个 `fn _doc_xxx() {}` 空函数，只为挂 `#[utoipa::path]` 让路径进 OpenAPI。
 * 这些占位不挂在真实 handler 上，handler 下线/改路径时不会自动同步，是长期维护债：
 *   ① 占位还在、spec 里却查不到 → 说明没注册进 `paths(...)` 或被剪掉了（死占位）；
 *   ② 占位被删/改名，spec 条目却还在 → 文档描述了一个不存在的端点；
 *   ③ 新加占位不登记 → 无声增长。
 *
 * 本脚本把「源码里的占位集合」与 `docs/api/doc-placeholders.json` 快照、
 * `docs/api/openapi.json` 三者对齐：
 *   - 死占位（spec 无该 method+path）           → FAIL
 *   - 源码有、清单没有（未登记新增）            → FAIL
 *   - 清单有、源码没有（删了没更新清单）        → FAIL
 *   - --with-live：占位路径不在 live 且不在已知缺口清单 → WARN（疑似 handler 已下线）
 *
 * 用法：
 *   node scripts/ci/spec-doc-placeholder-check.mjs
 *   node scripts/ci/spec-doc-placeholder-check.mjs --update          # 重写清单
 *   node scripts/ci/spec-doc-placeholder-check.mjs --with-live <csv> # 追加 live 漂移检查
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import os from 'node:os';

const SELF_PATH = fileURLToPath(import.meta.url);
// 脚本目录用 fileURLToPath 取：new URL(...).pathname 在 Windows 会给出 "/D:/repo/..."，
// 被 path.resolve 再拼一次盘符后变成 "D:\D:\repo\..."，本机 node 直接 ENOENT（CI 是 Linux 才没暴露）。
const SCRIPT_DIR = path.dirname(SELF_PATH);

// GATE_SPEC_REPO 覆盖仓库根：自证在临时仓库里喂「占位/清单/spec」三份输入
const REPO_ROOT = path.resolve(
  process.env.GATE_SPEC_REPO || path.resolve(SCRIPT_DIR, '../..'),
);
const SPEC = path.join(REPO_ROOT, 'docs/api/openapi.json');
const MANIFEST = path.join(REPO_ROOT, 'docs/api/doc-placeholders.json');
const KNOWN_GAPS = path.join(REPO_ROOT, 'docs/api/route-graph-known-gaps.json');
const SVC = path.join(REPO_ROOT, 'svc');

const args = process.argv.slice(2);
const UPDATE = args.includes('--update');
const LIVE_CSV = args.includes('--with-live') ? args[args.indexOf('--with-live') + 1] : null;

// crate 名 → OpenAPI domain（与 openapi_gen 的 normalize_path 同口径）
const DOMAIN_ALIAS = { 'unified-core': 'core', 'plugin-registry': 'plugins' };

function domainOf(relFile) {
  const crate = relFile.split('/')[1] || '';
  return DOMAIN_ALIAS[crate] || crate;
}

/** 与 svc/server/src/bin/openapi_gen.rs 的 normalize_path 保持一致 */
function normalizePath(p, domain) {
  if (p.startsWith('/api/') || !p.startsWith('/')) return p;
  const seg = `/${domain}`;
  if (p === seg) return `/api/${domain}`;
  if (p.startsWith(`${seg}/`)) return `/api/${domain}/${p.slice(seg.length + 1)}`;
  return `/api/${domain}${p}`;
}

/** 路径参数归一：{id}/{user_id} → {p}；同时折叠 /api/core/flow|iam 历史前缀（门禁同口径） */
function paramNorm(p) {
  return p
    .replace(/^\/api\/core\/(flow|iam)\//, '/api/core/')
    .split('/')
    .map((s) => (/^\{.+\}$/.test(s) ? '{p}' : s))
    .join('/');
}

function walk(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name === 'target' || e.name === 'node_modules') continue;
      walk(full, out);
    } else if (e.name.endsWith('.rs')) {
      out.push(full);
    }
  }
  return out;
}

/** 从源码抽取占位：向上找最近的 #[utoipa::path(...)] 块拿 method/path */
function collectPlaceholders() {
  const out = [];
  for (const file of walk(SVC)) {
    // 统一成 / 分隔：domainOf 按 '/' 切 crate，清单 file 字段也按 '/' 记；Windows 下
    // path.relative 给的是反斜杠，会让 domain 退化成空串、resolved 变成 /api//xxx。
    const rel = path.relative(REPO_ROOT, file).split(path.sep).join('/');
    const lines = fs.readFileSync(file, 'utf-8').split('\n');
    for (let i = 0; i < lines.length; i++) {
      const m = /fn\s+(_doc_\w+)\s*\(/.exec(lines[i]);
      if (!m) continue;
      const blk = [];
      for (let j = i - 1; j >= Math.max(0, i - 60); j--) {
        blk.push(lines[j]);
        if (lines[j].includes('#[utoipa::path')) break;
      }
      const text = blk.reverse().join('\n');
      const p = /path\s*=\s*"([^"]+)"/.exec(text);
      const meth = /#\[utoipa::path\(\s*(get|post|put|delete|patch)\b/.exec(text);
      if (!p || !meth) continue;
      const domain = domainOf(rel);
      out.push({
        symbol: m[1],
        method: meth[1].toUpperCase(),
        path: p[1],
        domain,
        file: rel,
        line: i + 1,
        resolved: normalizePath(p[1], domain),
      });
    }
  }
  return out.sort((a, b) =>
    a.file === b.file ? a.line - b.line : a.file.localeCompare(b.file)
  );
}

function specOps() {
  const spec = JSON.parse(fs.readFileSync(SPEC, 'utf-8'));
  const set = new Set();
  for (const [p, ops] of Object.entries(spec.paths || {})) {
    for (const m of Object.keys(ops)) set.add(`${m.toUpperCase()} ${paramNorm(p)}`);
  }
  return set;
}

function keyOf(x) {
  return `${x.symbol} ${x.method} ${x.path}`;
}

/**
 * 自证（--selftest）：临时仓库里放一个 _doc_ 占位 + 匹配的 spec 与清单。
 * 反证三件事：三者一致放行 / spec 查不到（死占位）置红 / 清单缺条目（未登记新增）置红。
 */
function selftest() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'spec-doc-placeholder-selftest-'));
  const svc = path.join(dir, 'svc/demo/src');
  const api = path.join(dir, 'docs/api');
  const fails = [];
  const run = () =>
    spawnSync(process.execPath, [SELF_PATH], {
      encoding: 'utf8',
      env: { ...process.env, GATE_SPEC_REPO: dir },
    });
  const placeholder = "\n#[utoipa::path(get, path = \"/demo/orders\", responses((status = 200)))]\nfn _doc_demo_orders() {}\n";
  const manifestOf = (withEntry) =>
    JSON.stringify({
      note: 'x',
      count: withEntry ? 1 : 0,
      by_crate: withEntry ? { demo: 1 } : {},
      placeholders: withEntry
        ? [{ symbol: '_doc_demo_orders', method: 'GET', path: '/demo/orders', domain: 'demo', file: 'svc/demo/src/doc.rs' }]
        : [],
    });
  try {
    fs.mkdirSync(svc, { recursive: true });
    fs.mkdirSync(api, { recursive: true });
    fs.writeFileSync(path.join(svc, 'doc.rs'), placeholder);
    fs.writeFileSync(path.join(api, 'openapi.json'), JSON.stringify({ paths: { '/api/demo/orders': { get: {} } } }));
    fs.writeFileSync(path.join(api, 'doc-placeholders.json'), manifestOf(true));
    if (run().status !== 0) fails.push('三者一致未放行');

    // 死占位：spec 里没有该 method+path
    fs.writeFileSync(path.join(api, 'openapi.json'), JSON.stringify({ paths: {} }));
    const dead = run();
    if (dead.status !== 1) fails.push(`死占位未置红 exit=${dead.status}`);
    else if (!/死占位/.test(dead.stdout)) fails.push('未报死占位');

    // 未登记新增：源码有占位、清单没有（spec 恢复一致，排除死占位干扰）
    fs.writeFileSync(path.join(api, 'openapi.json'), JSON.stringify({ paths: { '/api/demo/orders': { get: {} } } }));
    fs.writeFileSync(path.join(api, 'doc-placeholders.json'), manifestOf(false));
    const added = run();
    if (added.status !== 1) fails.push(`未登记新增未置红 exit=${added.status}`);
    else if (!/未登记/.test(added.stdout)) fails.push('未报未登记新增');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[spec-doc-placeholder-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[spec-doc-placeholder-selftest] SELFTEST PASS：三者一致放行 / 死占位置红 / 未登记新增置红');
  return 0;
}

function main() {
  if (args.includes('--selftest')) return selftest();
  const placeholders = collectPlaceholders();
  const ops = specOps();
  const byCrate = {};
  for (const p of placeholders) {
    const crate = p.file.split('/')[1];
    byCrate[crate] = (byCrate[crate] || 0) + 1;
  }

  // ① 死占位：声明了但 spec 里没有该 method+path
  const dead = placeholders.filter((p) => !ops.has(`${p.method} ${paramNorm(p.resolved)}`));

  if (UPDATE) {
    const doc = {
      note: '`_doc_*` 文档占位声明快照（空函数 + #[utoipa::path]），只用于让路径进 OpenAPI。清单变了就要重跑本脚本 --update，否则 CI 报未登记新增/未清理删除。与 docs/api/openapi.json 的对应关系由 spec-doc-placeholder-check 守卫。',
      updated_at: new Date().toISOString().slice(0, 10),
      count: placeholders.length,
      by_crate: byCrate,
      placeholders: placeholders.map(({ symbol, method, path: p, domain, file }) => ({
        symbol,
        method,
        path: p,
        domain,
        file,
      })),
    };
    fs.writeFileSync(MANIFEST, `${JSON.stringify(doc, null, 2)}\n`, 'utf-8');
    console.log(`[已更新] ${path.relative(REPO_ROOT, MANIFEST)}  ${placeholders.length} 条`);
    return 0;
  }

  const prev = fs.existsSync(MANIFEST)
    ? JSON.parse(fs.readFileSync(MANIFEST, 'utf-8')).placeholders || []
    : [];
  const prevSet = new Set(prev.map(keyOf));
  const curSet = new Set(placeholders.map(keyOf));
  const added = placeholders.filter((p) => !prevSet.has(keyOf(p)));
  const removed = prev.filter((p) => !curSet.has(keyOf(p)));

  let liveWarn = [];
  if (LIVE_CSV && fs.existsSync(LIVE_CSV)) {
    const rows = fs.readFileSync(LIVE_CSV, 'utf-8').split('\n').slice(1);
    const live = new Set();
    for (const r of rows) {
      if (!r.trim()) continue;
      const cols = r.split(',');
      if (cols.length < 2) continue;
      live.add(`${cols[0].toUpperCase()} ${paramNorm(cols[1])}`);
    }
    // live 侧 normalize 的 domain 未知，用后缀匹配兜底：只要存在同 method 且路径结尾相同即视为命中
    const known = fs.existsSync(KNOWN_GAPS)
      ? JSON.parse(fs.readFileSync(KNOWN_GAPS, 'utf-8'))
      : { gaps: [], missed_by_ast: [] };
    const knownSet = new Set(
      [...(known.gaps || []), ...(known.missed_by_ast || [])].map(
        (g) => `${g.method.toUpperCase()} ${paramNorm(g.path)}`
      )
    );
    liveWarn = placeholders.filter((p) => {
      const k = `${p.method} ${paramNorm(p.resolved)}`;
      return !live.has(k) && !knownSet.has(k);
    });
  }

  console.log('═══════════════════════════════════════════════════════');
  console.log('  _doc_* 占位一致性检查');
  console.log('═══════════════════════════════════════════════════════');
  console.log(`  源码占位:   ${placeholders.length}`);
  console.log(`  清单快照:   ${prev.length}`);
  console.log(`  死占位:     ${dead.length}（声明了但 spec 查不到）`);
  console.log(`  未登记新增: ${added.length}`);
  console.log(`  已删未清理: ${removed.length}`);
  if (LIVE_CSV) console.log(`  live 疑似下线: ${liveWarn.length}（WARN，不阻断）`);

  const fail = dead.length > 0 || added.length > 0 || removed.length > 0;
  if (dead.length > 0) {
    console.log('\n  [死占位] 这些占位没有注册进 paths(...) 或已被 prune：');
    for (const d of dead.slice(0, 20)) console.log(`    - ${d.method} ${d.resolved}  (${d.file}:${d.line} ${d.symbol})`);
    if (dead.length > 20) console.log(`    ... 还有 ${dead.length - 20} 条`);
  }
  if (added.length > 0) {
    console.log('\n  [未登记新增] 新加的占位需要补进清单：');
    for (const d of added.slice(0, 20)) console.log(`    + ${d.method} ${d.path}  (${d.file} ${d.symbol})`);
    if (added.length > 20) console.log(`    ... 还有 ${added.length - 20} 条`);
  }
  if (removed.length > 0) {
    console.log('\n  [已删未清理] 占位已从源码移除，清单还留着：');
    for (const d of removed.slice(0, 20)) console.log(`    - ${d.method} ${d.path}  (${d.file} ${d.symbol})`);
    if (removed.length > 20) console.log(`    ... 还有 ${removed.length - 20} 条`);
  }
  if (liveWarn.length > 0) {
    console.log('\n  [WARN] 占位路径不在 live AST 输出、也不在已知缺口清单里，疑似 handler 已下线，请人工确认：');
    for (const d of liveWarn.slice(0, 20)) console.log(`    ~ ${d.method} ${d.resolved}  (${d.file} ${d.symbol})`);
    if (liveWarn.length > 20) console.log(`    ... 还有 ${liveWarn.length - 20} 条`);
    console.log('    （AST 有已知漏抽，命中 missed_by_ast 的已自动排除；剩下的多半是真下线）');
  }

  if (fail) {
    console.error('\n❌ FAIL: 占位与清单/spec 不一致。');
    console.error('  修复：补注册/删占位后重跑 `node scripts/ci/spec-doc-placeholder-check.mjs --update`');
    return 1;
  }
  console.log('\n✅ PASS: 占位集合、清单快照、spec 三者一致（无死占位）');
  return 0;
}

process.exit(main());
