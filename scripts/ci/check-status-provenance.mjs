#!/usr/bin/env node
/**
 * [Gate STATUS-PROVENANCE] 前端状态字面量必须能在后端找到出处
 * ------------------------------------------------------------------
 * 为什么加这一层：`audit-status-vocabulary --gate` 只保证「值没超出基线」，
 * 而基线是照当前代码冻结的——页面新写一个 `status === 'paused'`，只要把它补进
 * 基线就绿了，值本身是否真在库里/后端出现过，没有任何门审判。于是每批新页面
 * 都会稳定漏出几个「前端判得到、后端永远不写」的幽灵值（与
 * `audit-status-fe-be-parity.py` 撞见的是同一类 bug，只是那条路要求字段可定表，
 * 而页面组件里绝大多数是裸 `status`）。
 *
 * 本门禁只做一件事：把前端域的每个 status 值，到「后端真源」里查一遍出处。
 * 出处按可信度分三档，前两档直接放行：
 *
 *   1. same_domain —— 同域后端服务（`components/report` ↔ `svc/analytics`，见 DOMAIN_ALIAS）
 *                     或 `docs/database/status-check-catalog.json` 的库内 CHECK 值集朝这边；
 *   2. repo_known  —— 全仓后端词表、库内约束、`packages/shared-types/src/status-vocabulary.ts`
 *                     的基元里出现过（值是真的，只是不在本域，多为枚举复用/共享态）；
 *   3. allowlisted  —— 登在 `scripts/ci/status-provenance-allowlist.json` 里，且写明
 *                     类别（ui_transient / filter_meta / backend_gap）与理由；
 *   4. 其余 —— 未登记，`--gate` 直接 FAIL。
 *
 * 白名单是**手维护**的，没有 `--write` 自动登记：新值要么补进后端枚举/库约束，
 * 要么由人判断后写进白名单（写之前必须回答「这个值前端凭什么判」）。
 * 白名单里已经不再出现的条目只 WARN（`--strict-allowlist` 下 FAIL），避免清理类
 * 改动把门禁卡死。
 *
 * 用法
 * ----
 *   node scripts/ci/check-status-provenance.mjs              # 报告
 *   node scripts/ci/check-status-provenance.mjs --gate       # 未登记值 exit 1
 *   node scripts/ci/check-status-provenance.mjs --json
 *   node scripts/ci/check-status-provenance.mjs --selftest   # 判定逻辑自证
 */

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const AUDIT = path.join(ROOT, 'scripts/audit-status-vocabulary.mjs');
const CATALOG = path.join(ROOT, 'docs/database/status-check-catalog.json');
const PRIMITIVES = path.join(ROOT, 'packages/shared-types/src/status-vocabulary.ts');
const ALLOWLIST = path.join(ROOT, 'scripts/ci/status-provenance-allowlist.json');

const args = process.argv.slice(2);
const GATE = args.includes('--gate');
const JSON_ONLY = args.includes('--json');
const STRICT_ALLOWLIST = args.includes('--strict-allowlist');

/**
 * 前端域 → 后端服务目录名。只登记能确定对应的；
 * 未登记的域（aps/asset/doc/oa/notification/templates/ui/workflow/admin/web-shared 等）
 * 没有同域后端，只能走 repo_known 或白名单，这是真实状态，不强行猜。
 */
const DOMAIN_ALIAS = {
  master: 'master-data',
  report: 'analytics',
  bi: 'analytics',
  desktop: 'portal',
  im: 'communication',
  iam: 'unified-core',
  system: 'unified-core',
  shared: 'unified-core',
  common: 'unified-core',
  automation: 'server',
};

/** 前端值集：跑审计脚本拿实时扫描结果（不读基线，避免基线滞后掩盖新值）。 */
function scanFrontend() {
  const out = execFileSync(process.execPath, [AUDIT, '--json'], {
    cwd: ROOT,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  const report = JSON.parse(out);
  const fe = new Map();
  for (const [domain, d] of Object.entries(report.frontend || {})) {
    fe.set(domain, (d.values || []).map((v) => ({ value: v.value, samples: v.samples || [] })));
  }
  const be = new Map();
  for (const [svc, d] of Object.entries(report.backend || {})) {
    be.set(svc, new Set((d.values || []).map((v) => v.value)));
  }
  return { fe, be, summary: report.summary || {} };
}

/** 库内 CHECK 值集（真源）。 */
function dbVocabulary() {
  if (!fs.existsSync(CATALOG)) return new Set();
  const catalog = JSON.parse(fs.readFileSync(CATALOG, 'utf8'));
  const values = new Set();
  for (const c of catalog.constraints || []) {
    for (const v of c.values || c.allowed || []) if (v) values.add(v);
  }
  return values;
}

/** status-vocabulary.ts 里的基元数组（ACTIVE_INACTIVE / LIFECYCLE / …）。 */
function primitiveVocabulary() {
  if (!fs.existsSync(PRIMITIVES)) return new Set();
  const text = fs.readFileSync(PRIMITIVES, 'utf8');
  const values = new Set();
  for (const m of text.matchAll(/\[([^[\]]*'[a-z][a-z0-9_]*'(?:[^[\]]*))\]+/g)) {
    for (const v of m[1].matchAll(/'([a-z][a-z0-9_]*)'/g)) values.add(v[1]);
  }
  return values;
}

function loadAllowlist() {
  if (!fs.existsSync(ALLOWLIST)) return { entries: [], byKey: new Map() };
  const doc = JSON.parse(fs.readFileSync(ALLOWLIST, 'utf8'));
  const entries = doc.entries || [];
  const byKey = new Map(entries.map((e) => [`${e.domain}|${e.value}`, e]));
  return { entries, byKey, categories: doc.categories || {} };
}

/** 判定一个前端值属于哪一档。纯函数，`--selftest` 直接拿去验。 */
function classify({ domain, value }, ctx) {
  const service = DOMAIN_ALIAS[domain] || domain;
  const sameDomain = ctx.backend.get(service);
  if (sameDomain && sameDomain.has(value)) return { tier: 'same_domain', via: `svc/${service}` };
  if (ctx.db.has(value)) return { tier: 'same_domain', via: '库内 CHECK 约束' };
  if (ctx.repoKnown.has(value)) {
    const owners = [...ctx.backend.entries()].filter(([, s]) => s.has(value)).map(([n]) => n);
    return { tier: 'repo_known', via: owners.length ? `svc/${owners.join(',svc/')}` : '基元/库约束' };
  }
  const hit = ctx.allowlist.byKey.get(`${domain}|${value}`);
  if (hit) return { tier: 'allowlisted', via: `${hit.category}` };
  return { tier: 'violation', via: '' };
}

function main() {
  const { fe, be, summary } = scanFrontend();
  const db = dbVocabulary();
  const prim = primitiveVocabulary();
  const allowlist = loadAllowlist();
  const repoKnown = new Set([...db, ...prim]);
  for (const s of be.values()) for (const v of s) repoKnown.add(v);
  const ctx = { backend: be, db, repoKnown, allowlist };

  const violations = [];
  const stale = [];
  const used = new Set();
  const tiers = { same_domain: 0, repo_known: 0, allowlisted: 0 };
  let total = 0;

  for (const [domain, values] of [...fe.entries()].sort()) {
    for (const { value, samples } of values) {
      total += 1;
      const verdict = classify({ domain, value }, ctx);
      if (verdict.tier === 'violation') {
        violations.push({ domain, value, samples });
      } else {
        tiers[verdict.tier] += 1;
        if (verdict.tier === 'allowlisted') used.add(`${domain}|${value}`);
      }
    }
  }
  for (const e of allowlist.entries) {
    if (!used.has(`${e.domain}|${e.value}`)) stale.push(`${e.domain}|${e.value}`);
  }

  const out = {
    summary: {
      frontend_values: total,
      same_domain: tiers.same_domain,
      repo_known: tiers.repo_known,
      allowlisted: tiers.allowlisted,
      violations: violations.length,
      stale_allowlist: stale.length,
      backend_values: summary.backend_values ?? null,
      db_values: db.size,
    },
    violations,
    stale_allowlist: stale,
  };

  if (JSON_ONLY) {
    console.log(JSON.stringify(out, null, 2));
  } else {
    const s = out.summary;
    const pct = total ? Math.round((100 * (s.same_domain + s.repo_known)) / total) : 100;
    console.log(
      `[status-provenance] 前端 ${total} 个值：同域有据 ${s.same_domain}、他域已知 ${s.repo_known}（合计 ${pct}% 有后端出处）、白名单 ${s.allowlisted}、未登记 ${s.violations}`
    );
    console.log(`[status-provenance] 后端词表 ${s.backend_values ?? '?'} 值 / 库内约束 ${s.db_values} 值 / 白名单 ${allowlist.entries.length} 条`);
    for (const v of violations) {
      const at = v.samples.slice(0, 2).join(' ');
      console.log(`  ✗ ${v.domain} → '${v.value}'${at ? `  (${at})` : ''}`);
    }
    if (stale.length && !GATE) {
      console.log(`[status-provenance] 白名单已失效条目 ${stale.length} 条（值已不再出现，可清理）：${stale.slice(0, 8).join('、')}${stale.length > 8 ? '…' : ''}`);
    }
  }

  if (GATE && violations.length) {
    console.error(`\n[status-provenance] FAIL：${violations.length} 个前端状态值找不到后端出处。`);
    console.error('处置：');
    console.error('  1) 值是真业务状态 → 补到后端写路径/迁移 CHECK，再重跑 gen-status-registry；');
    console.error('  2) 是前端瞬时/筛选态 → 在 scripts/ci/status-provenance-allowlist.json 登记（category + 理由）；');
    console.error('  3) 是写错了值（后端从不写它）→ 改页面，别补白名单。');
    process.exit(1);
  }
  if (GATE && STRICT_ALLOWLIST && stale.length) {
    console.error(`\n[status-provenance] FAIL（--strict-allowlist）：白名单 ${stale.length} 条已失效：${stale.join('、')}`);
    process.exit(1);
  }
  if (GATE) console.log('[status-provenance] PASS');
}

// ---------------------------------------------------------------- selftest
if (args.includes('--selftest')) {
  const backend = new Map([
    ['analytics', new Set(['active', 'paused'])],
    ['wms', new Set(['receiving'])],
  ]);
  const db = new Set(['approved']);
  const prim = new Set(['draft']);
  const repoKnown = new Set([...db, ...prim, ...[...backend.values()].flatMap((s) => [...s])]);
  const allowlist = { byKey: new Map([['report|loading', { domain: 'report', value: 'loading', category: 'ui_transient' }]]) };
  const ctx = { backend, db, repoKnown, allowlist };

  const cases = [
    [{ domain: 'report', value: 'active' }, 'same_domain', '同域别名 report→analytics'],
    [{ domain: 'analytics', value: 'paused' }, 'same_domain', '同域直连'],
    [{ domain: 'report', value: 'approved' }, 'same_domain', '库内 CHECK 口径'],
    [{ domain: 'report', value: 'draft' }, 'repo_known', '共享基元'],
    [{ domain: 'report', value: 'receiving' }, 'repo_known', '他域后端值'],
    [{ domain: 'report', value: 'loading' }, 'allowlisted', '白名单登记'],
    [{ domain: 'report', value: 'ghost_state' }, 'violation', '全仓无出处的幽灵值'],
    [{ domain: 'wms', value: 'ghost_state' }, 'violation', '同域无该值也必须报红'],
  ];
  const bad = [];
  for (const [input, expect, why] of cases) {
    const got = classify(input, ctx).tier;
    if (got !== expect) bad.push(`${why}：期望 ${expect}，实际 ${got}`);
  }
  if (bad.length) {
    console.error('[status-provenance] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[status-provenance] SELFTEST PASS：三档放行 + 幽灵值必红');
  process.exit(0);
}

main();
