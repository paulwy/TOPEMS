#!/usr/bin/env node
// 门禁：把 decode-contract 里「DB 列可空 × Rust 字段非 Option」这一类从「只报告」
// 升级为「棘轮阻断」。
//
// 为什么单独一条：这类缺陷不会在编译期暴露，只会在某条 NULL 数据落地后炸在运行时，
// 表现是整页列表 500（sqlx: `error occurred while decoding column "x": unexpected null`）。
// 本仓已连中两次：
//   - svc/wms/.../inbound_order.rs 的 order_date（NULL 行打挂入库单列表）
//   - svc/master-data/.../supplier_master.rs 的 risk_level（NULL 行打挂供应商列表）
// 现有 scripts/ci/check-decode-contract.mjs 能识别该形态，但把风险定级为 medium 且
// 只打印、不改退出码，所以历史上没挡住。本脚本复用它的解析结果，只负责阻断语义。
//
// 用法：
//   node scripts/ci/check-nullable-mapping.mjs                  # 报告（不改变退出码）
//   node scripts/ci/check-nullable-mapping.mjs --gate            # 有任何非基线命中即 exit 1
//   node scripts/ci/check-nullable-mapping.mjs --write-baseline  # 登记现存命中（棘轮基线）
//   node scripts/ci/check-nullable-mapping.mjs --changed-only    # 只看 git 变更文件（本地 hook 用）
//
// 数据源：scripts/ci/data/prod_cols.psv（仓库内快照，无需连库；刷新见 refresh-prod-cols.sh）。
//
// 判定口径（刻意保守，宁可漏也不误伤）：
//   - 只取 decode-contract 判为 medium 且原因为「列可空 / 非 Option」的条目；
//   - 跳过测试代码（/tests/、/examples/、/benches/ 目录，以及 subject 里带 test_ 的用例函数）；
//   - 指纹 = 文件::subject::DB 列，不含行号（行号随改动漂移，不能当身份）。
//
// 修法（择一）：
//   1) SQL 侧兜底：`COALESCE(<col>, <合理默认>) AS <col>`（读路径展示型字段首选）；
//   2) Rust 侧改类型：`Option<T>`，由调用方决定空值语义；
//   3) 确认该列在业务上永不为 NULL：补 NOT NULL 迁移（要连带回填历史行）。
// 任一种落地后跑 --write-baseline 收缩基线，不要靠加白名单放行。

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync, spawnSync } from 'node:child_process';
import os from 'node:os';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '../..');
// 扫描器/列目录可覆盖：自证用假扫描器喂判据，避免整仓重扫
const SCANNER = path.resolve(process.env.GATE_NULLABLE_SCANNER || path.join(HERE, 'check-decode-contract.mjs'));
const CATALOG = path.resolve(process.env.GATE_NULLABLE_CATALOG || path.join(HERE, 'data/prod_cols.psv'));
const BASELINE_FILE = path.join(HERE, 'nullable-nonoption-baseline.json');

const argv = process.argv.slice(2);
const hasFlag = (f) => argv.includes(f);
const GATE = hasFlag('--gate') || hasFlag('--strict');
const WRITE = hasFlag('--write-baseline');
const CHANGED_ONLY = hasFlag('--changed-only');

// 测试代码不是运行时风险面：测试构造的 struct 常故意省 Option。
const TEST_PATH = /(\/tests?\/|\/examples?\/|\/benches?\/|_test\.rs$|tests\.rs$)/;
const TEST_SUBJECT = /(^|[.>:])(test_|tests?_)/i;

function changedFiles() {
  try {
    const out = execFileSync('git', ['diff', '--name-only', 'HEAD'], { cwd: ROOT, encoding: 'utf8' });
    const staged = execFileSync('git', ['diff', '--name-only', '--cached'], { cwd: ROOT, encoding: 'utf8' });
    return new Set(`${out}\n${staged}`.split('\n').map((s) => s.trim()).filter(Boolean));
  } catch {
    return null;
  }
}

function scan() {
  if (!fs.existsSync(CATALOG)) {
    console.error(`缺少列目录 ${path.relative(ROOT, CATALOG)}，请先 bash scripts/ci/refresh-prod-cols.sh`);
    process.exit(2);
  }
  let stdout;
  try {
    stdout = execFileSync(process.execPath, [SCANNER, CATALOG], {
      cwd: ROOT,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
    });
  } catch (e) {
    // 扫描器自身把「缺目录」判为 2，其余异常原样上抛，避免把工具故障误报成通过。
    if (e.status === 2) process.exit(2);
    throw e;
  }

  const hits = [];
  for (const line of stdout.split('\n')) {
    if (!line.startsWith('medium|')) continue;
    const parts = line.split('|');
    if (parts.length < 4) continue;
    const [, loc, subjectPart, dbPart, why = ''] = parts;
    if (!/可空/.test(why) || !/非 Option/.test(why)) continue;

    const at = loc.lastIndexOf(':');
    const file = loc.slice(0, at);
    const lineNo = Number(loc.slice(at + 1)) || 0;
    if (TEST_PATH.test(file)) continue;

    const cut = subjectPart.lastIndexOf(':');
    const subject = cut > 0 ? subjectPart.slice(0, cut) : subjectPart;
    const rustType = cut > 0 ? subjectPart.slice(cut + 1) : '';
    if (TEST_SUBJECT.test(subject)) continue;

    hits.push({
      file,
      line: lineNo,
      subject,
      rustType,
      db: dbPart,
      fp: `${file}::${subject}::${dbPart}`,
    });
  }
  return hits;
}

function loadBaseline() {
  if (!fs.existsSync(BASELINE_FILE)) return new Set();
  try {
    const data = JSON.parse(fs.readFileSync(BASELINE_FILE, 'utf8'));
    return new Set(Array.isArray(data.entries) ? data.entries : []);
  } catch (e) {
    console.error(`基线文件损坏：${path.relative(ROOT, BASELINE_FILE)} — ${e.message}`);
    process.exit(2);
  }
}

/**
 * 自证（--selftest）：用假扫描器喂「medium|可空…非 Option」判据行，反证这条棘轮
 * 的三件事真的生效：新增命中置红、进基线后放行、测试代码路径天然豁免。
 */
function selftest() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'nullable-mapping-selftest-'));
  const fakeScanner = path.join(dir, 'fake-scanner.mjs');
  const catalog = path.join(dir, 'prod_cols.psv');
  const baseline = path.join(HERE, 'nullable-nonoption-baseline.json');
  const backup = fs.existsSync(baseline) ? fs.readFileSync(baseline, 'utf8') : null;
  const fails = [];
  const run = (flag) =>
    spawnSync(process.execPath, [fileURLToPath(import.meta.url), flag], {
      encoding: 'utf8',
      env: {
        ...process.env,
        GATE_NULLABLE_SCANNER: fakeScanner,
        GATE_NULLABLE_CATALOG: catalog,
        GATE_REPO_ROOT: dir,
      },
    });
  const writeFake = (loc) =>
    fs.writeFileSync(
      fakeScanner,
      `console.log(${JSON.stringify(`medium|${loc}|DemoRow:order_date|demo.t.order_date|DB 列可空 × Rust 字段非 Option`)}) ;\n`,
    );
  try {
    fs.writeFileSync(catalog, 'demo|t|order_date|date|t|r\n');
    fs.writeFileSync(baseline, JSON.stringify({ entries: [] }, null, 2));

    // 1) 新增命中 → --gate 置红
    writeFake('svc/demo/src/a.rs:42');
    const dirty = run('--gate');
    if (dirty.status !== 1) fails.push(`新增命中未置红 exit=${dirty.status}`);
    else if (!/new\|svc\/demo\/src\/a\.rs:42/.test(dirty.stdout)) fails.push('未打印新增命中指纹');

    // 2) 写入基线后放行
    if (run('--write-baseline').status !== 0) fails.push('--write-baseline 未成功');
    if (run('--gate').status !== 0) fails.push('基线内命中未放行');

    // 3) 测试代码路径天然豁免
    writeFake('svc/demo/tests/a.rs:42');
    fs.writeFileSync(baseline, JSON.stringify({ entries: [] }, null, 2));
    if (run('--gate').status !== 0) fails.push('测试代码路径未豁免');
  } finally {
    if (backup === null) fs.rmSync(baseline, { force: true });
    else fs.writeFileSync(baseline, backup);
    fs.rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[nullable-mapping-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[nullable-mapping-selftest] SELFTEST PASS：新增置红 / 基线内放行 / 测试代码豁免');
  return 0;
}

if (hasFlag('--selftest')) process.exit(selftest());

let hits = scan();
if (CHANGED_ONLY) {
  const changed = changedFiles();
  if (changed) hits = hits.filter((h) => changed.has(h.file));
}

const baseline = loadBaseline();
const uniq = new Map(hits.map((h) => [h.fp, h]));
hits = [...uniq.values()];
const fresh = hits.filter((h) => !baseline.has(h.fp));
const stale = [...baseline].filter((fp) => !hits.some((h) => h.fp === fp));

if (WRITE) {
  const entries = [...new Set(hits.map((h) => h.fp))].sort();
  const payload = {
    gate: 'nullable-nonoption',
    note:
      'DB 列可空 × Rust 非 Option 的存量（棘轮基线）。新增命中一律拦截；修掉一条即从基线删除，不回填。',
    generated_at: new Date().toISOString().slice(0, 10),
    catalog_max_age_days: 7,
    count: entries.length,
    entries,
  };
  fs.writeFileSync(BASELINE_FILE, `${JSON.stringify(payload, null, 2)}\n`);
  console.log(
    `NULLABLE_NONOPTION_BASELINE written=${entries.length} file=${path.relative(ROOT, BASELINE_FILE)}`,
  );
  process.exit(0);
}

const tag = GATE ? 'GATE' : 'REPORT';
console.log(
  `NULLABLE_NONOPTION_${tag} hits=${hits.length} baselined=${hits.length - fresh.length} new=${fresh.length} stale=${stale.length} catalog=${path.relative(ROOT, CATALOG)}`,
);

for (const h of fresh) {
  console.log(`new|${h.file}:${h.line}|${h.subject}:${h.rustType}|${h.db}`);
}
if (!GATE && fresh.length) {
  const byFile = new Map();
  for (const h of fresh) byFile.set(h.file, (byFile.get(h.file) || 0) + 1);
  console.log(`按文件分布（未入基线的存量，共 ${fresh.length} 处）：`);
  for (const [f, n] of [...byFile].sort((a, b) => b[1] - a[1]).slice(0, 10)) {
    console.log(`  ${n}\t${f}`);
  }
}
if (stale.length) {
  console.log(`提示：基线里有 ${stale.length} 条已消失（代码已修），跑 --write-baseline 收缩基线。`);
}

if (GATE && fresh.length) {
  console.error(
    [
      '',
      '❌ 新增「DB 列可空 × Rust 非 Option」解码点：NULL 数据落地即 500，请在合并前处理。',
      '修法（择一）：SQL 侧 COALESCE(col, 默认值) / Rust 侧改 Option<T> / 补 NOT NULL 迁移并回填。',
      '确属可接受（且已人工确认业务上不会出现 NULL）时，跑：',
      '  node scripts/ci/check-nullable-mapping.mjs --write-baseline',
      '注意：--write-baseline 是登记存量，不是放行新代码的手段。',
      '',
    ].join('\n'),
  );
  process.exit(1);
}

process.exit(0);
