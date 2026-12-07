#!/usr/bin/env node
/**
 * Schema Boundary Gate (V531, 2026-09-07)
 *
 * Scans all services (svc/*) for BARE `sqlx::query*` SQL that references a
 * schema other than the service's own schema or the shared allowlist.
 *
 * Rationale:
 *  - `only_own_schema_query!` (lib/shared-boundary) enforces schema ownership
 *    at compile time, but ONLY for queries wrapped in the macro. Bare
 *    `sqlx::query("...")` string literals bypass it, silently depending on
 *    search_path and eroding service boundaries.
 *  - Baseline (2026-09-07 audit): 0 violations.
 *  - This gate is defensive: any NEW cross-schema bare reference blocks CI.
 *
 * Detection: for each bare sqlx call site, only the string literal content
 * (regular "..." or raw r#"..."#) is scanned for `schema.table` tokens;
 * Rust field access outside strings is never considered.
 *
 * Allowlist (shared/infrastructure schemas):
 *   public / unified_core / pg_catalog / information_schema
 *
 * Fact source (read this before editing the allowlist):
 *   - THIS file's allowlist = scripts/ci/schema-boundary-allowlist.json, keyed by
 *     repo-relative FILE PATH. It covers PRE-EXISTING bare cross-schema call sites.
 *   - The PYTHON gate (scripts/check_schema_boundary.py) uses a DIFFERENT model:
 *     per-service schema ownership from scripts/schema_boundary.json, and scans ALL
 *     SQL literals (including only_own_schema_query!-wrapped ones). The two are
 *     complementary; temporary entries (unified-core 只读投影=D1/U1, search 聚合检索,
 *     integration qms/ehs 直写=D3/U3) are documented in BOTH files and must be
 *     revoked together after stage-2. See allowlist.json `_meta.temporary_entries`.
 *
 * Usage: node scripts/ci/check-schema-boundary.cjs
 * Exit codes: 0 = pass, 1 = violations found
 */
'use strict';

const fs = require('node:fs');
const path = require('node:path');

const REPO_ROOT = path.join(__dirname, '..', '..');
// 扫描目录与 allowlist 均可用 env 覆盖：自证用、排障时可指向单个服务目录
const SVC_DIR = process.env.GATE_SVC_DIR
  ? path.resolve(process.env.GATE_SVC_DIR)
  : path.join(REPO_ROOT, 'svc');
const ALLOWLIST_PATH = process.env.GATE_SCHEMA_BOUNDARY_ALLOWLIST
  ? path.resolve(process.env.GATE_SCHEMA_BOUNDARY_ALLOWLIST)
  : path.join(__dirname, 'schema-boundary-allowlist.json');

const SHARED_SCHEMAS = new Set([
  'public',
  'unified_core',
  'pg_catalog',
  'information_schema',
]);

// Locates a bare sqlx invocation up to the closing ')' that terminates the
// call expression (balanced parens, ignoring string contents).
function findSqlxCalls(text) {
  const calls = [];
  const re = /sqlx::(?:query|query_as|query_scalar|query_file|query_as_file|query_scalar_file)(?!!)/g;
  let m;
  while ((m = re.exec(text)) !== null) {
    // Walk forward from the call name to find the first '(' then balance.
    let i = m.index + m[0].length;
    while (i < text.length && text[i] !== '(') i += 1;
    if (i >= text.length) continue;
    let depth = 0;
    let inStr = null; // null | '"' | 'r#'
    for (let j = i; j < text.length; j += 1) {
      const ch = text[j];
      if (inStr === 'r#') {
        if (text.startsWith('"#', j)) { inStr = null; j += 1; }
        continue;
      }
      if (inStr === '"') {
        if (ch === '\\') { j += 1; continue; }
        if (ch === '"') inStr = null;
        continue;
      }
      if (ch === '"') {
        inStr = (text.startsWith('r#"', j)) ? 'r#' : '"';
        if (inStr === 'r#') j += 2;
        continue;
      }
      if (ch === '(') depth += 1;
      else if (ch === ')') {
        depth -= 1;
        if (depth === 0) {
          calls.push({ start: m.index, end: j + 1, chunk: text.slice(m.index, j + 1) });
          break;
        }
      }
    }
  }
  return calls;
}

function extractStringLiterals(chunk) {
  const strings = [];
  // (?:r#?)? ：raw 前缀是可选的。原正则写成 /r#?"..."#?/ 时把裸 "..." 整片漏掉——
  // 也就是 `sqlx::query("SELECT ... FROM other.t")` 这种最常见的写法从未被检查过。
  const re = /(?:r#?)?"([\s\S]*?)"#?/g;
  let m;
  while ((m = re.exec(chunk)) !== null) strings.push(m[1]);
  return strings;
}

// Only `schema.table` appearing right after a SQL keyword counts; alias
// references (u.col) and email-like tokens (user@topems.com) never match.
const SCHEMA_REF_RE =
  /\b(?:FROM|JOIN|INTO|UPDATE|DELETE\s+FROM)\s+([a-z_][a-z0-9_]*)\.([a-z_][a-z0-9_]*)/gi;

// Services that own more than their directory-named schema.
const EXTRA_OWNED_SCHEMAS = {
  'unified-core': ['unified_core', 'iam', 'core'],
  analytics: ['bi'], // analytics 的权威 schema 是 bi（目录名 vs schema 名不一致）
  rd: ['rs'], // rd 启动时经 schema_defense 建 rs schema
  'master-data': ['master_data'], // 目录名连字符 vs schema 下划线；D1 起 master-data 独立拥有 master_data schema
};

// Pre-existing bare cross-schema references (see schema-boundary-allowlist.json).
// Keyed by repo-relative file path; any violation outside these keys blocks CI.
const ALLOWLIST = new Set(
  Object.keys(
    JSON.parse(
      fs.readFileSync(ALLOWLIST_PATH, 'utf8')
    ).entries
  )
);

// plugin_<name> schemas belong to service <name>.
function isOwnedBy(schema, svc) {
  if (schema === svc) return true;
  if (schema.startsWith('plugin_') && schema.slice('plugin_'.length) === svc) return true;
  const extra = EXTRA_OWNED_SCHEMAS[svc];
  return !!extra && extra.includes(schema);
}

function walk(dir, out) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(p, out);
    else if (entry.name.endsWith('.rs')) out.push(p);
  }
  return out;
}

/**
 * 自证（--selftest）：反证「裸 sqlx 里引用别的 schema 会被拦」，以及
 * 「自己的 schema / 共享 schema / allowlist 登记」三条放行路径。
 * 用 GATE_SVC_DIR / GATE_SCHEMA_BOUNDARY_ALLOWLIST 指向临时夹具。
 */
function selftest() {
  const os = require('node:os');
  const { spawnSync } = require('node:child_process');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'schema-boundary-selftest-'));
  const src = path.join(dir, 'svc', 'demo', 'src');
  fs.mkdirSync(src, { recursive: true });
  const allow = path.join(dir, 'allowlist.json');
  const fails = [];
  const run = (allowPath) =>
    spawnSync(process.execPath, [__filename], {
      encoding: 'utf8',
      env: {
        ...process.env,
        GATE_SVC_DIR: path.join(dir, 'svc'),
        GATE_SCHEMA_BOUNDARY_ALLOWLIST: allowPath,
      },
    });
  try {
    fs.writeFileSync(allow, JSON.stringify({ entries: {} }));
    fs.writeFileSync(path.join(src, 'clean.rs'), 'pub fn f() { sqlx::query("SELECT id FROM demo.t_demo").execute(); }\n');
    fs.writeFileSync(path.join(src, 'shared.rs'), 'pub fn f() { sqlx::query("SELECT id FROM public.t_demo").execute(); }\n');
    const clean = run(allow);
    if (clean.status !== 0) fails.push(`自身/共享 schema 未放行 exit=${clean.status}`);

    fs.writeFileSync(path.join(src, 'dirty.rs'), 'pub fn f() { sqlx::query("SELECT id FROM other_schema.t_demo").execute(); }\n');
    const dirty = run(allow);
    if (dirty.status !== 1) fails.push(`跨 schema 裸引用未置红 exit=${dirty.status}`);
    if (!/other_schema/.test(dirty.stderr)) fails.push('未报出被引用的 schema 名');

    // 夹具在仓库外，rel 计算会落到绝对路径；allowlist 键与之保持一致
    const key = path.join(src, 'dirty.rs').split(path.sep).join('/');
    fs.writeFileSync(allow, JSON.stringify({ entries: { [key]: { reason: 'selftest：存量登记' } } }));
    const listed = run(allow);
    if (listed.status !== 0) fails.push(`allowlist 登记后未放行 exit=${listed.status}`);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[schema-boundary-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[schema-boundary-selftest] SELFTEST PASS：自身/共享 schema 放行 / 跨 schema 置红 / allowlist 放行');
  return 0;
}

function main() {
  if (process.argv.includes('--selftest')) process.exit(selftest());
  if (!fs.existsSync(SVC_DIR)) {
    console.error('svc/ directory not found at', SVC_DIR);
    process.exit(1);
  }

  const services = fs
    .readdirSync(SVC_DIR, { withFileTypes: true })
    .filter((d) => d.isDirectory() && fs.existsSync(path.join(SVC_DIR, d.name, 'src')))
    .map((d) => d.name);

  const violations = [];
  const allowlisted = [];
  let filesChecked = 0;
  let callSites = 0;

  for (const svc of services) {
    const files = walk(path.join(SVC_DIR, svc, 'src'), []);
    for (const file of files) {
      const text = fs.readFileSync(file, 'utf8');
      for (const call of findSqlxCalls(text)) {
        // Queries already wrapped in only_own_schema_query! are compile-time
        // validated by the macro itself; skip them here.
        if (call.chunk.includes('only_own_schema_query!')) continue;
        callSites += 1;
        const schemas = new Set();
        for (const sql of extractStringLiterals(call.chunk)) {
          let m;
          while ((m = SCHEMA_REF_RE.exec(sql)) !== null) {
            const s = m[1].toLowerCase();
            if (!SHARED_SCHEMAS.has(s) && !isOwnedBy(s, svc)) schemas.add(s);
          }
        }
        if (schemas.size) {
          // Windows 下 path.sep 为 '\\'，必须归一化为 '/' 才能命中 allowlist 键（与 sqlx-prepare.sh 同思路）
          const rel = file.replace(REPO_ROOT + path.sep, '').replace(/\\/g, '/');
          const entry = { svc, file: rel, line: text.slice(0, call.start).split('\n').length, schemas: [...schemas].join(', ') };
          if (ALLOWLIST.has(rel)) allowlisted.push(entry);
          else violations.push(entry);
        }
      }
      filesChecked += 1;
    }
  }

  console.log(
    `[schema-boundary] checked ${services.length} services / ${filesChecked} files / ${callSites} bare sqlx call sites` +
      (allowlisted.length ? ` / ${allowlisted.length} allowlisted (pre-existing)` : '')
  );

  if (violations.length) {
    console.error(
      `[schema-boundary] FAIL: ${violations.length} cross-schema bare reference(s) found`
    );
    const byFile = {};
    for (const v of violations) {
      const key = `${v.svc}: ${v.file}`;
      byFile[key] = byFile[key] || new Set();
      byFile[key].add(v.schemas);
    }
    for (const [key, set] of Object.entries(byFile)) {
      console.error(`  - ${key} -> references ${[...set].join(' / ')}`);
    }
    console.error(
      '[schema-boundary] Fix: wrap the query in only_own_schema_query!(svc, sql, extra_schema...) or use explicit schema prefix.'
    );
    process.exit(1);
  }

  console.log('[schema-boundary] PASS: no cross-schema bare references');
  process.exit(0);
}

main();
