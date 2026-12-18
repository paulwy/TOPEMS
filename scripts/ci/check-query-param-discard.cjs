#!/usr/bin/env node
/**
 * Gate · Query 入参丢弃检查（假带参）
 * =============================================================================
 * 背景（2026-12-14）：一批评测定位到「接口声明了 query 参数，handler 却写成
 * `Query(_params)` 整段丢弃」的情况，最典型的三类后果：
 *
 *   - 监控统计的窗口参数被丢 → 前端传 start/end 恒返回全量
 *   - 漏斗的 period/stage 被丢 → 趋势图所有行落进同一个周期
 *   - 账龄的 as_of_date 被丢 → 无法按任意基准日复盘
 *
 * 这类写法不报错、不 501，OpenAPI 上参数齐全，属于最难发现的一类「假成功」。
 *
 * 规则：生产代码（`#[cfg(test)]` 之前）里出现 `Query(_params): Query<T>` 时，必须满足其一：
 *   1. 该 handler 是诚实的 501 桩——utoipa 注解里声明了 `status(501`，
 *      或函数体里出现 `not_implemented` / `NOT_IMPLEMENTED`；
 *   2. 在 `Query(_params)` 行或其上方 3 行内写明原因：
 *      `// allow-query-param-discard: <为什么必须忽略>`
 *
 * 用法：
 *   node scripts/ci/check-query-param-discard.cjs                # 全仓检查
 *   node scripts/ci/check-query-param-discard.cjs --changed-only # CI：只算本次改动文件
 *   node scripts/ci/check-query-param-discard.cjs --selftest     # 自证（内置 fixture）
 * =============================================================================
 */

'use strict';

const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

const ROOT = path.resolve(__dirname, '..', '..');
const SKIP_DIRS = new Set([
  'target',
  'node_modules',
  '.git',
  '_archive',
  '.sqlx',
  'dist',
  'tests',
  'examples',
]);

const DISCARD_RX = /Query\(_params\)\s*:\s*(?:axum::extract::)?Query<([^>]*)>/g;
const ALLOW_MARKER_RX = /allow-query-param-discard\s*:\s*\S/;
const STUB_BODY_RX = /not_implemented|NOT_IMPLEMENTED/;
const STUB_PATH_RX = /status\s*[=(]\s*501/;
const FN_RX = /\basync\s+fn\s+([a-z0-9_]+)/gi;
const ALLOWLIST_PATH = path.join(ROOT, 'scripts', 'ci', 'query-param-discard-allowlist.json');

const args = new Set(process.argv.slice(2));
const CHANGED_ONLY = args.has('--changed-only');
const SELFTEST = args.has('--selftest');

/**
 * 只取测试段之前的生产代码。注意不能用「第一处 `#[cfg(test)]`」一刀切：
 * 文件级 inner attribute（`#![cfg(test)]`）不在扫描目录里，但会有 `#[cfg(test)] mod xxx;`
 * 声明；这类声明之后仍然是生产代码，因此按「`#[cfg(test)]` + 紧邻的 `mod`」判断。
 */
function productionPart(content) {
  const lines = content.split('\n');
  const out = [];
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    if (/^\s*#\[cfg\(test\)\]\s*$/.test(line)) {
      // 往后看几行，确认是测试模块/测试函数而不是条件导入
      const lookahead = lines.slice(i + 1, i + 4).join('\n');
      if (/\bmod\s|^\s*#\[|\bfn\s/.test(lookahead)) return out.join('\n');
      // `#[cfg(test)] use ...` 之类保留，交给后面的行继续
    }
    out.push(line);
  }
  return out.join('\n');
}

function* walkRustFiles(dir) {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const ent of entries) {
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      if (!SKIP_DIRS.has(ent.name)) yield* walkRustFiles(full);
    } else if (ent.name.endsWith('.rs')) {
      yield full;
    }
  }
}

/** 取 `Query(_params)` 之前最近的一个 `async fn` 名（handler 名）。 */
function enclosingFn(text, offset) {
  let name = '<unknown>';
  FN_RX.lastIndex = 0;
  let m;
  while ((m = FN_RX.exec(text)) !== null) {
    if (m.index > offset) break;
    name = m[1];
  }
  return name;
}

function lineOf(text, offset) {
  return text.slice(0, offset).split('\n').length;
}

/**
 * 判断一处丢弃是否可接受。
 * @returns {{ok: boolean, reason: string}}
 */
function classify(text, offset) {
  const lineStart = text.lastIndexOf('\n', offset) + 1;
  const head = text.slice(Math.max(0, lineStart - 400), lineStart + 200);
  if (ALLOW_MARKER_RX.test(head)) return { ok: true, reason: 'marker' };
  // utoipa 注解里的 status(501)：往上看 2500 字符足够覆盖一个 path 块
  const before = text.slice(Math.max(0, offset - 2500), offset);
  if (STUB_PATH_RX.test(before)) return { ok: true, reason: 'openapi-501' };
  const after = text.slice(offset, offset + 2500);
  if (STUB_BODY_RX.test(after)) return { ok: true, reason: 'body-501' };
  return { ok: false, reason: 'discard' };
}

function collect(predicate) {
  const findings = [];
  for (const rootName of ['svc', 'lib']) {
    const rootDir = path.join(ROOT, rootName);
    for (const file of walkRustFiles(rootDir)) {
      const rel = path.relative(ROOT, file);
      if (predicate && !predicate(rel)) continue;
      const raw = fs.readFileSync(file, 'utf8');
      const prod = productionPart(raw);
      DISCARD_RX.lastIndex = 0;
      let m;
      while ((m = DISCARD_RX.exec(prod)) !== null) {
        const verdict = classify(prod, m.index);
        if (verdict.ok) continue;
        findings.push({
          file: rel,
          line: lineOf(prod, m.index),
          handler: enclosingFn(prod, m.index),
          paramType: m[1].trim(),
        });
      }
    }
  }
  return findings;
}

function changedFiles() {
  try {
    const out = execSync('git diff --cached --name-only --diff-filter=ACM', {
      cwd: ROOT,
      encoding: 'utf8',
    });
    const staged = out.split('\n').filter(Boolean);
    if (staged.length > 0) return staged;
  } catch {
    /* fall through */
  }
  try {
    const out = execSync('git diff --name-only --diff-filter=ACM HEAD', {
      cwd: ROOT,
      encoding: 'utf8',
    });
    return out.split('\n').filter(Boolean);
  } catch {
    return [];
  }
}

function loadAllowlist() {
  try {
    const raw = JSON.parse(fs.readFileSync(ALLOWLIST_PATH, 'utf8'));
    return raw.entries && typeof raw.entries === 'object' ? raw.entries : {};
  } catch {
    return {};
  }
}

function report(findings, allowlist) {
  const blocked = [];
  const tolerated = [];
  for (const f of findings) {
    const key = `${f.file}::${f.handler}`;
    if (allowlist[key]) tolerated.push(f);
    else blocked.push(f);
  }
  if (tolerated.length > 0) {
    console.log(
      `[query-param-discard] 允许清单暂存 ${tolerated.length} 处（应为待修项，修完请从 allowlist 删除）`
    );
    for (const f of tolerated) console.log(`  · ${f.file}:${f.line} ${f.handler}`);
  }
  if (blocked.length === 0) {
    console.log('[query-param-discard] PASS：未发现被丢弃的 Query 参数');
    return 0;
  }
  findings = blocked;
  console.log(
    `[query-param-discard] FAIL：${findings.length} 处 handler 声明了 query 参数却写成 Query(_params)`
  );
  for (const f of findings) {
    console.log(`  - ${f.file}:${f.line} ${f.handler} (Query<${f.paramType}>)`);
  }
  console.log('');
  console.log('处置：把参数真正接进查询；确实无法使用（如诚实的 501 桩）时，');
  console.log('      在 utoipa 注解声明 status(501)，或在 Query(_params) 行上方写');
  console.log('      `// allow-query-param-discard: <原因>`。');
  return 1;
}

function selftest() {
  const cases = [
    {
      name: '裸丢弃必须拦',
      src: 'pub async fn h(Query(_params): Query<Q>) -> R { ok() }\n',
      expect: 1,
    },
    {
      name: '参数被使用不拦',
      src: 'pub async fn h(Query(params): Query<Q>) -> R { use_it(params.a) }\n',
      expect: 0,
    },
    {
      name: 'openapi 声明 501 的桩放行',
      src:
        '#[utoipa::path(responses((status = 501, description = "未接入")))]\n' +
        'pub async fn h(Query(_params): Query<Q>) -> R { degraded() }\n',
      expect: 0,
    },
    {
      name: '函数体 not_implemented 放行',
      src: 'pub async fn h(Query(_params): Query<Q>) -> R { not_implemented("x") }\n',
      expect: 0,
    },
    {
      name: '带理由 marker 放行',
      src:
        'pub async fn h(\n    // allow-query-param-discard: 参数供前端透传，后端按 GUC 取租户\n' +
        '    Query(_params): Query<Q>,\n) -> R { ok() }\n',
      expect: 0,
    },
    {
      name: '测试段里的丢弃忽略',
      src: 'pub async fn h(Query(params): Query<Q>) -> R { ok() }\n#[cfg(test)]\nmod t {\n async fn x(Query(_params): Query<Q>) {}\n}\n',
      expect: 0,
    },
    {
      name: '两个 handler 只拦裸的那个',
      src:
        'pub async fn a(Query(params): Query<Q>) -> R { ok() }\n' +
        'pub async fn b(Query(_params): Query<Q>) -> R { ok() }\n',
      expect: 1,
    },
  ];

  let failed = 0;
  for (const c of cases) {
    const prod = productionPart(c.src);
    const hits = [];
    DISCARD_RX.lastIndex = 0;
    let m;
    while ((m = DISCARD_RX.exec(prod)) !== null) {
      if (!classify(prod, m.index).ok) hits.push(m.index);
    }
    const pass = hits.length === c.expect;
    if (!pass) failed += 1;
    console.log(`${pass ? 'PASS' : 'FAIL'} ${c.name}（期望 ${c.expect}，实得 ${hits.length}）`);
  }
  if (failed > 0) {
    console.log(`[selftest] FAIL ${failed}/${cases.length}`);
    return 1;
  }
  console.log(`[selftest] PASS ${cases.length}/${cases.length}`);
  return 0;
}

if (SELFTEST) process.exit(selftest());

const changed = CHANGED_ONLY ? new Set(changedFiles()) : null;
if (CHANGED_ONLY && changed.size === 0) {
  console.log('[query-param-discard] SKIP：本次改动无 Rust 文件');
  process.exit(0);
}
const pred = changed
  ? (rel) => changed.has(rel) && (rel.startsWith('svc/') || rel.startsWith('lib/'))
  : null;
process.exit(report(collect(pred), loadAllowlist()));