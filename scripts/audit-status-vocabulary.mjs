#!/usr/bin/env node
/**
 * 状态词表反推（C4 / B1 批次2 的输入）
 * -----------------------------------
 * 问题：库里的 status CHECK 约束只有一部分有业务依据（B1 批次1 的 borrowed 档已因
 * wms 反例撤回）。前端页面比对的 `status === 'receiving'`、后端写入的
 * `status = 'picking'`，才是业务真实在用的词。这些词散落在 800+ 处字面量里，
 * 没有任何清单可以拿给业务确认。
 *
 * 本脚本做一件事：从代码里把「每个域实际使用过的状态值」捞出来，和库内约束对账，
 * 产出「代码用了但库里没约束」「库里约束了但代码没用」两张表。
 * 业务确认后，用这份清单重跑 gen-status-check-constraints.py，约束才有依据。
 *
 * 用法：
 *   node scripts/audit-status-vocabulary.mjs                  # 打印摘要
 *   node scripts/audit-status-vocabulary.mjs --write-report   # 写 markdown + json
 *   node scripts/audit-status-vocabulary.mjs --json           # 只吐 json
 *   node scripts/audit-status-vocabulary.mjs --gate           # 新增未登记值即 FAIL（配合 baseline）
 *
 * 口径说明：
 *   - 只认 status 语境（避免把 type/kind 的字符串混进来）：左侧必须是 status 相关标识符
 *     （status / \w*_status / \w*Status），比较符 === == = != !==，或对象字面量 status: 'x'。
 *   - 值必须是小写蛇形（[a-z][a-z0-9_]*），排除中文、空串、模板串。
 *   - 排除测试文件与 stories，避免用样例数据污染词表。
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const __args = process.argv.slice(2);
const __rootIdx = __args.indexOf('--root');
/** 扫描根：默认仓库根；--root 仅用于 --selftest 造临时 fixture，生成物始终写回仓库 */
let ROOT = __rootIdx >= 0 && __args[__rootIdx + 1] ? path.resolve(__args[__rootIdx + 1]) : REPO;
const CATALOG = path.join(REPO, 'docs/database/status-check-catalog.json');
const OUT_MD = path.join(REPO, 'docs/database/status-vocabulary-candidates.md');
const OUT_JSON = path.join(REPO, 'scripts/ci/status-vocabulary-baseline.json');

const args = process.argv.slice(2);
const WRITE = args.includes('--write-report');
const JSON_ONLY = args.includes('--json');
const GATE = args.includes('--gate');

const SKIP_DIRS = new Set(['node_modules', 'dist', 'build', 'target', '.git', 'coverage', 'test-results']);
const SKIP_FILE = /\.(test|spec|stories)\.(t|j)sx?$/;

const VALUE_RE = /^[a-z][a-z0-9_]{0,39}$/;
/** TS 原语名：出现在 typeof 守卫或类型标注里，永远不是业务状态值 */
const TS_PRIMITIVES = new Set(['string', 'number', 'boolean', 'object', 'undefined', 'function', 'symbol', 'bigint', 'null']);

/** 前端：status === 'x' / status !== 'x' / status: 'x' / status == 'x' */
const FE_PATTERNS = [
  /\b\w*[sS]tatus\s*(?:===|!==|==|!=)\s*['"]([a-z][a-z0-9_]*)['"]/g,
  /\b\w*[sS]tatus\s*:\s*['"]([a-z][a-z0-9_]*)['"]/g,
];
/** 后端 Rust：status = 'x' / status = "x" / status: "x".into() / "x".to_string() 赋值 */
const BE_PATTERNS = [
  /\b\w*status\s*=\s*'([a-z][a-z0-9_]*)'/g,
  /\b\w*status\s*=\s*"([a-z][a-z0-9_]*)"/g,
  /\bstatus\s*:\s*"([a-z][a-z0-9_]*)"/g,
];

function walk(dir, out) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.name.startsWith('.') && entry.name !== '.') continue;
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name)) continue;
      walk(p, out);
    } else if (/\.(ts|tsx)$/.test(entry.name) && !SKIP_FILE.test(entry.name)) {
      out.push(p);
    }
  }
  return out;
}

/** 从文件路径推域：apps/web/src/components/<domain>/... 或 apps/web/src/modules/<domain>/... */
function domainOf(file, root) {
  const rel = path.relative(root, file).split(path.sep);
  const i = rel.findIndex((s) => s === 'components' || s === 'modules' || s === 'pages');
  if (i >= 0 && rel[i + 1]) return rel[i + 1];
  // apps/web/src 下非业务目录（api/hooks/config/constants 等）归公共池，避免把整包算成一个域
  if (rel[0] === 'apps') return 'web-shared';
  return rel[0] || 'unknown';
}

let fe = new Map(); // domain -> Map<value, count>
let be = new Map();
let samples = new Map(); // `domain|value|side` -> [file:line]

function runScan() {
  fe.clear();
  be.clear();
  samples.clear();

  function record(bucket, domain, value, where) {
    if (!VALUE_RE.test(value)) return;
    if (TS_PRIMITIVES.has(value)) return;
    if (!bucket.has(domain)) bucket.set(domain, new Map());
    const m = bucket.get(domain);
    m.set(value, (m.get(value) || 0) + 1);
    const key = `${domain}|${value}`;
    if (!samples.has(key)) samples.set(key, []);
    const arr = samples.get(key);
    if (arr.length < 3) arr.push(where);
  }

  function scan(files, patterns, bucket, side) {
    for (const file of files) {
      const text = fs.readFileSync(file, 'utf8');
      const domain = domainOf(file, ROOT);
      const lines = text.split('\n');
      for (const re of patterns) {
        re.lastIndex = 0;
        let m;
        while ((m = re.exec(text)) !== null) {
          const upto = text.slice(0, m.index);
          const line = upto.split('\n').length;
          const src = lines[line - 1] || '';
          // 排除注释行
          if (/^\s*(\/\/|\*|#)/.test(src)) continue;
          // 排除类型守卫：typeof x.status === 'string' 里的 'string' 是 TS 类型名，不是状态值
          const before = text.slice(Math.max(0, m.index - 80), m.index);
          if (/typeof\s+[\w.$?\[\]()]*\s*$/.test(before)) continue;
          record(bucket, domain, m[1], `${path.relative(ROOT, file)}:${line}`);
        }
      }
    }
  }

  const webFiles = walk(path.join(ROOT, 'apps/web/src'), []);
  scan(webFiles, FE_PATTERNS, fe, 'fe');

  const svcRoot = path.join(ROOT, 'svc');
  if (fs.existsSync(svcRoot)) {
    const rsFiles = [];
    (function walkRs(dir) {
      for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        const p = path.join(dir, entry.name);
        if (entry.isDirectory()) {
          if (SKIP_DIRS.has(entry.name)) continue;
          walkRs(p);
        } else if (entry.name.endsWith('.rs')) rsFiles.push(p);
      }
    })(svcRoot);
    for (const file of rsFiles) {
      const rel = path.relative(svcRoot, file).split(path.sep);
      const svc = rel[0];
      const text = fs.readFileSync(file, 'utf8');
      for (const re of BE_PATTERNS) {
        re.lastIndex = 0;
        let m;
        while ((m = re.exec(text)) !== null) {
          const line = text.slice(0, m.index).split('\n').length;
          record(be, svc, m[1], `${path.relative(ROOT, file)}:${line}`);
        }
      }
    }
  }
}

runScan();

// ---------------------------------------------------------------- selftest
// 判据：前端只认 status 语境的小写字面量；注释、测试文件、非 status 字段不得入词表。
if (args.includes('--selftest')) {
  const os = await import('node:os');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'status-vocab-selftest-'));
  const bad = [];
  const write = (rel, body) => {
    const abs = path.join(tmp, rel);
    fs.mkdirSync(path.dirname(abs), { recursive: true });
    fs.writeFileSync(abs, body, 'utf8');
  };
  try {
    write(
      'apps/web/src/components/orders/List.tsx',
      [
        "if (r.status === 'picking') {}",
        "const s = { status: 'pending' };",
        "// status === 'commented_out'",
        "const kind = type === 'not_a_status';",
        "if (typeof r.status === 'string') {}",
      ].join('\n') + '\n'
    );
    write('apps/web/src/components/orders/List.test.tsx', "if (x.status === 'test_only') {}\n");
    write('svc/wms/src/lib.rs', 'let status = "receiving";\n');

    ROOT = tmp;
    fe.clear();
    be.clear();
    samples.clear();
    runScan();

    const feVals = [...(fe.get('orders') || new Map()).keys()].sort().join(',');
    const beVals = [...(be.get('wms') || new Map()).keys()].sort().join(',');
    if (feVals !== 'pending,picking') bad.push(`前端值集期望 pending,picking，实际 ${feVals || '(空)'}`);
    if (beVals !== 'receiving') bad.push(`后端值集期望 receiving，实际 ${beVals || '(空)'}`);
    for (const banned of ['commented_out', 'not_a_status', 'test_only', 'string']) {
      const hit = [...fe.values()].some((m) => m.has(banned)) || [...be.values()].some((m) => m.has(banned));
      if (hit) bad.push(`不该入词表的值被收录：${banned}`);
    }
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  if (bad.length) {
    console.error('[status-vocab] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[status-vocab] SELFTEST PASS：status 语境取值入表 / 注释·测试·非 status 字段被排除');
  process.exit(0);
}

// ---- 与库内约束对账 ----
const catalog = JSON.parse(fs.readFileSync(CATALOG, 'utf8'));
const constraints = catalog.constraints || [];
// schema.table.column -> values
const dbByColumn = new Map();
const dbBySchema = new Map(); // schema -> Map<signature, [columns]>
for (const c of constraints) {
  const key = `${c.schema}.${c.table}.${c.column}`;
  const vals = (c.values || c.allowed || []).filter(Boolean);
  if (!vals.length) continue;
  dbByColumn.set(key, vals);
  if (!dbBySchema.has(c.schema)) dbBySchema.set(c.schema, new Map());
  const sig = [...new Set(vals)].sort().join('|');
  const m = dbBySchema.get(c.schema);
  if (!m.has(sig)) m.set(sig, []);
  m.get(sig).push(key);
}

/** 某域代码里用到的值，是否被该 schema 的任一约束值集覆盖 */
function coverage(schema, values) {
  const sigs = dbBySchema.get(schema);
  if (!sigs) return { covered: [], uncovered: values, note: '该 schema 无任何 status 约束' };
  const union = new Set();
  for (const [sig] of sigs) sig.split('|').forEach((v) => union.add(v));
  return {
    covered: values.filter((v) => union.has(v)),
    uncovered: values.filter((v) => !union.has(v)),
    note: union.size ? '' : '该 schema 无任何 status 约束',
  };
}

const report = { generated_at: new Date().toISOString(), frontend: {}, backend: {}, summary: {} };
let totalUncovered = 0;

function build(bucket, side) {
  const out = {};
  for (const [domain, vals] of [...bucket.entries()].sort()) {
    const list = [...vals.entries()].sort((a, b) => b[1] - a[1]);
    const values = list.map(([v]) => v);
    const cov = coverage(domain, values);
    totalUncovered += cov.uncovered.length;
    out[domain] = {
      value_count: values.length,
      occurrences: list.reduce((s, [, n]) => s + n, 0),
      values: list.map(([v, n]) => ({ value: v, count: n, covered: !cov.uncovered.includes(v), samples: samples.get(`${domain}|${v}`) || [] })),
      uncovered_count: cov.uncovered.length,
      note: cov.note,
    };
  }
  return out;
}

report.frontend = build(fe, 'fe');
report.backend = build(be, 'be');
report.summary = {
  frontend_domains: Object.keys(report.frontend).length,
  backend_services: Object.keys(report.backend).length,
  frontend_values: Object.values(report.frontend).reduce((s, d) => s + d.value_count, 0),
  backend_values: Object.values(report.backend).reduce((s, d) => s + d.value_count, 0),
  uncovered_values: totalUncovered,
  db_constrained_columns: constraints.length,
};

if (JSON_ONLY) {
  console.log(JSON.stringify(report, null, 2));
} else {
  console.log(`[status-vocab] 前端 ${report.summary.frontend_domains} 域 / ${report.summary.frontend_values} 值；后端 ${report.summary.backend_services} 服务 / ${report.summary.backend_values} 值`);
  console.log(`[status-vocab] 库内约束列 ${report.summary.db_constrained_columns}；代码用到但库内未覆盖的值 ${report.summary.uncovered_values} 个`);
  const worst = Object.entries(report.frontend)
    .map(([d, v]) => [d, v.uncovered_count, v.value_count])
    .sort((a, b) => b[1] - a[1])
    .slice(0, 8);
  console.log('[status-vocab] 前端未覆盖 top：' + worst.map(([d, u, t]) => `${d} ${u}/${t}`).join('、'));
}

if (WRITE) {
  fs.writeFileSync(OUT_JSON, JSON.stringify(report, null, 2) + '\n', 'utf8');
  const md = [];
  md.push('# 状态词表候选清单（代码反推）', '');
  md.push(`> 生成时间：${report.generated_at}；脚本：\`scripts/audit-status-vocabulary.mjs\``);
  md.push('>', '> 用途：库内 status CHECK 约束只保留有实测依据的部分（B1 批次1 borrowed 档已撤回）。');
  md.push('> 本清单给业务确认各域真实状态值，确认后重跑 `scripts/gen-status-check-constraints.py` 生成有依据的约束。');
  md.push('> 「库内已覆盖」= 该值出现在同 schema 至少一条 status 约束里；不等于该列约束正确。', '');
  md.push('## 汇总', '');
  md.push(`- 前端：${report.summary.frontend_domains} 个域、${report.summary.frontend_values} 个不同值`);
  md.push(`- 后端：${report.summary.backend_services} 个服务、${report.summary.backend_values} 个不同值`);
  md.push(`- 代码用到但库内无任何约束覆盖的值：${report.summary.uncovered_values} 个（前端+后端合计）`, '');
  for (const [side, label] of [['frontend', '前端'], ['backend', '后端']]) {
    md.push(`## ${label}词表`, '');
    md.push('| 域 | 值数 | 出现次数 | 库内未覆盖 |', '|---|---|---|---|');
    for (const [d, v] of Object.entries(report[side])) {
      md.push(`| ${d} | ${v.value_count} | ${v.occurrences} | ${v.uncovered_count}${v.note ? `（${v.note}）` : ''} |`);
    }
    md.push('');
    md.push('<details><summary>展开明细</summary>', '');
    for (const [d, v] of Object.entries(report[side])) {
      md.push(`### ${d}`, '');
      md.push(v.values.map((x) => `${x.covered ? '' : '**'}${x.value}${x.covered ? '' : '**'}(${x.count})`).join('、'), '');
    }
    md.push('</details>', '');
  }
  fs.writeFileSync(OUT_MD, md.join('\n') + '\n', 'utf8');
  console.log(`[status-vocab] 已写入 ${path.relative(ROOT, OUT_MD)} 与 ${path.relative(ROOT, OUT_JSON)}`);
}

if (GATE) {
  // 门禁口径：前端每个域的值集合必须 ⊆ baseline（新值出现即 FAIL，要求确认后 --write-report 更新）
  if (!fs.existsSync(OUT_JSON)) {
    console.error('[status-vocab][Gate] 缺 baseline，先跑 --write-report');
    process.exit(1);
  }
  const baseline = JSON.parse(fs.readFileSync(OUT_JSON, 'utf8'));
  const added = [];
  for (const side of ['frontend', 'backend']) {
    for (const [d, v] of Object.entries(report[side])) {
      const known = new Set((baseline[side]?.[d]?.values || []).map((x) => x.value));
      for (const x of v.values) if (!known.has(x.value)) added.push(`${side}/${d}: ${x.value}`);
    }
  }
  if (added.length) {
    console.error(`[status-vocab][Gate] FAIL：出现 ${added.length} 个未登记状态字面量`);
    added.slice(0, 20).forEach((a) => console.error('  + ' + a));
    console.error('  确认后用 --write-report 更新基线');
    process.exit(1);
  }
  console.log(`[status-vocab][Gate] PASS：状态字面量未超出基线（前端 ${report.summary.frontend_values} 值 / 后端 ${report.summary.backend_values} 值）`);
}
