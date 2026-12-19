#!/usr/bin/env node
/**
 * scripts/ci/check-continue-on-error-covered.mjs
 *
 * 门禁：workflow 里每个 `continue-on-error: true` 的步骤，要么它的 outcome 被所在 job
 * 的汇总判定显式收集，要么带一条 `# advisory: <理由>` 标注。两者都没有 = 静默红。
 *
 * 为什么需要它（B5 取证，2026-12-19）：
 *   ci.yml 里 28 条 continue-on-error 中有 27 条的 blocks 会被汇总步读 `steps.<id>.outcome`，
 *   失败仍能让 job 判红；只有 1 条（quality-gate 的 sqlx-cache）是刻意 advisory。所以
 *   「30 处红了也不看」不成立——真正的问题是**新增条目没有任何守卫**：加一个
 *   continue-on-error 而不进汇总，红就被悄悄吞掉，评审也看不出来。
 *
 * 判据（只认字面量，不做 YAML 解析——注释/行号在解析后丢失，正是本门禁要看的东西）：
 *   1) 步骤必须有 `id:`，否则无法被 `steps.<id>.outcome` 收集 → error；
 *   2) 同 job 内出现 `steps.<id>.outcome` 或 `steps.<id>.conclusion` → 视为已收集；
 *   3) 未收集时，步骤块内或紧邻其上的注释块出现 `# advisory: <理由>`（理由 ≥ 6 字）→ 放行；
 *   4) `continue-on-error` 取值为表达式（`${{ ... }}`）而非字面量 → 无法静态判定，记 warn 跳过。
 *
 * 用法：
 *   node scripts/ci/check-continue-on-error-covered.mjs               # 全量，阻断
 *   node scripts/ci/check-continue-on-error-covered.mjs --changed-only
 *   node scripts/ci/check-continue-on-error-covered.mjs --warn-only
 *   node scripts/ci/check-continue-on-error-covered.mjs --json
 *   node scripts/ci/check-continue-on-error-covered.mjs --selftest
 *
 * 夹具模式：`CI_WF_DIR=<dir>` 覆盖扫描目录（--selftest 用）。
 */

import { readFileSync, readdirSync, mkdtempSync, writeFileSync, rmSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, basename } from 'node:path';
import { spawnSync } from 'node:child_process';

const ROOT = process.cwd();
const WF_DIR = process.env.CI_WF_DIR ? resolve(process.env.CI_WF_DIR) : join(ROOT, '.github', 'workflows');
const FIXTURE_MODE = Boolean(process.env.CI_WF_DIR);

const args = process.argv.slice(2);
const CHANGED_ONLY = args.includes('--changed-only');
const WARN_ONLY = args.includes('--warn-only');
const JSON_MODE = args.includes('--json');
const SELFTEST = args.includes('--selftest');

const ADVISORY_RE = /#\s*advisory:\s*(.*)$/i;
const JOB_RE = /^ {2}([A-Za-z0-9_-]+):\s*$/;
const STEP_RE = /^ {6}- /;
const ID_RE = /^\s+id:\s*([A-Za-z0-9_-]+)\s*$/;
const COCE_RE = /^ {8,}continue-on-error:\s*(.*)$/;

/** 步骤上方最多回溯多少行找注释块（注释块要紧贴步骤，隔太远不算）。 */
const ADVISORY_LOOKBACK = 15;
/** advisory 理由最短长度（太短等于没写）。 */
const MIN_REASON = 6;

function listWorkflows(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => /\.ya?ml$/i.test(f))
    .map((f) => join(dir, f))
    .sort();
}

/** 按行扫一个 workflow 文件，返回 { path, entries, errors, warns }。 */
function scanFile(path) {
  const text = readFileSync(path, 'utf8');
  const lines = text.split('\n').map((l) => l.replace(/\r$/, ''));
  const rel = path.includes(join(ROOT, '.github')) ? path.slice(ROOT.length + 1) : basename(path);

  // 只处理 jobs: 段之后的 2 空格键（顶层键在 0 列，天然排除）
  const jobsStart = lines.findIndex((l) => /^jobs:\s*$/.test(l));
  const body = jobsStart >= 0 ? lines.slice(jobsStart + 1) : [];
  const baseLine = jobsStart + 1;

  const jobStarts = [];
  for (let i = 0; i < body.length; i += 1) {
    const m = JOB_RE.exec(body[i]);
    if (m) jobStarts.push({ idx: i, name: m[1] });
  }

  const entries = [];
  const errors = [];
  const warns = [];

  for (let j = 0; j < jobStarts.length; j += 1) {
    const { idx: js, name: jobName } = jobStarts[j];
    const je = j + 1 < jobStarts.length ? jobStarts[j + 1].idx : body.length; // job 结束（不含）
    const jobText = body.slice(js, je).join('\n');

    for (let k = js; k < je; k += 1) {
      const cm = COCE_RE.exec(body[k]);
      if (!cm) continue;
      const rawVal = cm[1].trim().replace(/^["']|["']$/g, '');
      const lineNo = baseLine + k + 1;

      // 步骤块：向上找最近的 `      - `，向下找到下一个步骤或 job 结束
      let ss = -1;
      for (let p = k; p >= js; p -= 1) {
        if (STEP_RE.test(body[p])) { ss = p; break; }
      }
      let se = je;
      for (let p = k + 1; p < je; p += 1) {
        if (STEP_RE.test(body[p])) { se = p; break; }
      }

      // 步骤名（用于报错定位）
      let stepName = '(未命名步骤)';
      if (ss >= 0) {
        const nm = /^\s+- name:\s*(.*)$/.exec(body[ss]);
        if (nm) stepName = nm[1].trim().replace(/^["']|["']$/g, '').slice(0, 60);
      }

      const entry = { file: rel, line: lineNo, job: jobName, step: stepName, id: null, verdict: null, detail: '', advisory: null };

      // 取值判定
      if (/^\$\{\{/.test(rawVal)) {
        entry.verdict = 'skip-expr';
        entry.detail = `取值是表达式 ${rawVal}，静态无法判定`;
        warns.push(entry);
        entries.push(entry);
        continue;
      }
      if (!/^true$/i.test(rawVal)) {
        entry.verdict = 'skip-false';
        entry.detail = `取值为 ${rawVal || '(空)'}，不是 true`;
        entries.push(entry);
        continue;
      }

      // 必须能定位到步骤块
      if (ss < 0) {
        entry.verdict = 'error';
        entry.detail = 'continue-on-error 不在任何 `      - ` 步骤块内（缩进/结构异常）';
        errors.push(entry);
        entries.push(entry);
        continue;
      }

      // id
      let id = null;
      for (let p = ss; p < se; p += 1) {
        const m = ID_RE.exec(body[p]);
        if (m) { id = m[1]; break; }
      }
      entry.id = id;

      // advisory 标注：步骤块内 + 紧邻上方注释块
      let advisory = null;
      const advisorySearchFrom = Math.max(js, ss - ADVISORY_LOOKBACK);
      for (let p = advisorySearchFrom; p < se; p += 1) {
        const m = ADVISORY_RE.exec(body[p]);
        if (!m) continue;
        const reason = m[1].replace(/\*\/\s*$/, '').trim();
        if (!advisory) advisory = reason;
      }
      entry.advisory = advisory;

      const covered = id ? (jobText.includes(`steps.${id}.outcome`) || jobText.includes(`steps.${id}.conclusion`)) : false;

      if (!id) {
        if (advisory === null) {
          entry.verdict = 'error';
          entry.detail = '缺少 id，无法被 steps.<id>.outcome 收集；也没有 # advisory: 标注';
          errors.push(entry);
        } else if (advisory.length < MIN_REASON) {
          entry.verdict = 'error';
          entry.detail = `缺 id 且 advisory 理由过短（${advisory.length} < ${MIN_REASON}）：${advisory}`;
          errors.push(entry);
        } else {
          entry.verdict = 'pass-advisory';
          entry.detail = `无 id，但有 advisory 标注：${advisory}`;
          entries.push(entry);
        }
        continue;
      }

      if (covered) {
        entry.verdict = 'pass-covered';
        entry.detail = `${jobName} 的汇总步读 steps.${id}.outcome`;
        entries.push(entry);
        continue;
      }

      if (advisory !== null) {
        if (advisory.length < MIN_REASON) {
          entry.verdict = 'error';
          entry.detail = `advisory 理由过短（${advisory.length} < ${MIN_REASON}）：${advisory}`;
          errors.push(entry);
        } else {
          entry.verdict = 'pass-advisory';
          entry.detail = `advisory：${advisory}`;
          entries.push(entry);
        }
        continue;
      }

      entry.verdict = 'error';
      entry.detail = `steps.${id}.outcome 未被 ${jobName} 的任何汇总步读取，且无 # advisory: 标注 → 这条会静默红`;
      errors.push(entry);
      entries.push(entry);
    }
  }

  return { path: rel, entries, errors, warns };
}

function changedWorkflows() {
  const r = spawnSync('git', ['diff', '--cached', '--name-only', '--diff-filter=ACM'], { encoding: 'utf8' });
  if (r.status !== 0) return null;
  return r.stdout.split('\n').filter((l) => /^\.github\/workflows\/.*\.ya?ml$/i.test(l));
}

function runScan(files) {
  const all = files.map(scanFile);
  return {
    files: all,
    entries: all.flatMap((f) => f.entries),
    errors: all.flatMap((f) => f.errors),
    warns: all.flatMap((f) => f.warns),
  };
}

function printReport(res) {
  const total = res.entries.length;
  const by = {};
  for (const e of res.entries) by[e.verdict] = (by[e.verdict] || 0) + 1;
  console.log('[Gate COE] continue-on-error 覆盖检查');
  console.log(`  扫描文件 ${res.files.length} 个 / 条目 ${total} 条：` +
    `已收集 ${by['pass-covered'] || 0} / advisory ${by['pass-advisory'] || 0} / ` +
    `表达式跳过 ${by['skip-expr'] || 0} / 非 true 跳过 ${by['skip-false'] || 0} / 问题 ${by.error || 0}`);
  for (const w of res.warns) {
    console.log(`  ⚠ ${w.file}:${w.line} [${w.job}] ${w.step} — ${w.detail}`);
  }
  for (const e of res.errors) {
    console.log(`  ✗ ${e.file}:${e.line} [${e.job}] ${e.step} — ${e.detail}`);
  }
  if (res.errors.length === 0) {
    console.log('  ✅ 无静默红：每条 continue-on-error 的 outcome 都被汇总判定收集，或带 advisory 标注');
  }
}

function selftest() {
  const dir = mkdtempSync(join(tmpdir(), 'coe-selftest-'));
  const good = `name: fixture
on: [push]
jobs:
  agg:
    runs-on: ubuntu-latest
    steps:
      - name: A 已收集
        id: a
        continue-on-error: true
        run: echo a
      - name: B advisory
        # advisory: 只提示不判红，状态展示在 summary 表
        id: b
        continue-on-error: true
        run: echo b
      - name: 汇总
        if: always()
        run: |
          echo "\${{ steps.a.outcome }}"
`;
  const bad = `name: fixture
on: [push]
jobs:
  agg:
    runs-on: ubuntu-latest
    steps:
      - name: C 静默红
        id: c
        continue-on-error: true
        run: echo c
      - name: D 缺 id
        continue-on-error: true
        run: echo d
      - name: E 理由太短
        id: e
        continue-on-error: true
        run: echo e
      - name: F advisory 太短
        # advisory: 无
        id: f
        continue-on-error: true
        run: echo f
      - name: G 表达式
        id: g
        continue-on-error: \${{ inputs.soft }}
        run: echo g
      - name: H 显式 false
        id: h
        continue-on-error: false
        run: echo h
`;
  const expect = {
    'good.yml': { errors: 0, passCovered: 1, passAdvisory: 1 },
    'bad.yml': { errors: 4, skipExpr: 1, skipFalse: 1 },
  };
  let failed = 0;
  for (const [file, want] of Object.entries(expect)) {
    const p = join(dir, file);
    writeFileSync(p, file === 'good.yml' ? good : bad);
    const res = scanFile(p);
    const by = {};
    for (const e of res.entries) by[e.verdict] = (by[e.verdict] || 0) + 1;
    const got = {
      errors: res.errors.length,
      passCovered: by['pass-covered'] || 0,
      passAdvisory: by['pass-advisory'] || 0,
      skipExpr: by['skip-expr'] || 0,
      skipFalse: by['skip-false'] || 0,
    };
    const ok = Object.entries(want).every(([k, v]) => got[k] === v);
    console.log(`  ${ok ? '✓' : '✗'} ${file}: want ${JSON.stringify(want)} got ${JSON.stringify(got)}`);
    if (!ok) {
      failed += 1;
      for (const e of res.errors) console.log(`      error: ${e.job}/${e.step} — ${e.detail}`);
    }
  }
  rmSync(dir, { recursive: true, force: true });
  console.log(failed === 0 ? '[Gate COE] selftest PASS（2/2 夹具）' : `[Gate COE] selftest FAIL（${failed} 个夹具不符）`);
  return failed === 0 ? 0 : 1;
}

if (SELFTEST) process.exit(selftest());

let files;
if (CHANGED_ONLY && !FIXTURE_MODE) {
  const changed = changedWorkflows();
  if (!changed) {
    console.log('[Gate COE] 不在 git 仓库内，跳过 --changed-only');
    process.exit(0);
  }
  if (changed.length === 0) {
    console.log('[Gate COE] PASS：暂存区无 workflow 变更');
    process.exit(0);
  }
  files = changed.map((f) => join(ROOT, f)).filter((f) => existsSync(f));
} else {
  files = listWorkflows(WF_DIR);
}

if (files.length === 0) {
  console.log(`[Gate COE] PASS：未找到 workflow（扫描目录 ${WF_DIR}）`);
  process.exit(0);
}

const res = runScan(files);

if (JSON_MODE) {
  console.log(JSON.stringify({ entries: res.entries, errors: res.errors, warns: res.warns }, null, 2));
  process.exit(res.errors.length > 0 && !WARN_ONLY ? 1 : 0);
}

printReport(res);
if (res.errors.length > 0 && !WARN_ONLY) {
  console.log(`[Gate COE] FAIL：${res.errors.length} 条 continue-on-error 会静默红（补汇总判定，或加 # advisory: 理由）`);
  process.exit(1);
}
if (res.errors.length > 0) {
  console.log(`[Gate COE] WARN：${res.errors.length} 条问题（--warn-only 不阻断）`);
  process.exit(0);
}
console.log('[Gate COE] PASS');
process.exit(0);