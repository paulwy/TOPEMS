#!/usr/bin/env node
/**
 * check-nonblocking-aggregation.mjs
 *
 * 守住 `.github/workflows/**` 里 `continue-on-error: true` 的语义：
 * 这个开关只允许用来「跑完所有子门禁再统一判定」，不允许用来「让红变绿」。
 *
 * 判据（每条都是结构性事实，不猜意图）：
 *   R1 每个 continue-on-error 步骤必须有 id —— 否则汇总判定无法引用它的 outcome。
 *   R2 每个 continue-on-error 步骤必须被同一 job 内的某个汇总步骤引用
 *      （汇总步骤 = 自身不是 continue-on-error、且 run 文本里出现 `steps.<id>.outcome`）。
 *   R3 汇总步骤必须带 `if: always()` —— 否则前面步骤跳过时汇总自己也会被跳过，红就丢了。
 *   R4 两条都不满足的，必须在 continue-on-error 上一行写免检指令：
 *        # nonblocking-ok: <理由>
 *      理由不能为空。这是唯一的合法放行口，且理由会随 diff 一起进评审。
 *   R5 changed-only 步骤（if 里出现 needs.changes.outputs.<flag>）的跳过有两种：改动无关
 *      的正常跳过，和 changes 判错导致的「该跑却没跑」。后者会被汇总判定当成非失败放过去，
 *      所以汇总步骤必须也读同一个 needs.changes.outputs.<flag>，才有能力区分这两者。
 *
 * 用法：
 *   node scripts/ci/check-nonblocking-aggregation.mjs            # 默认扫 .github/workflows
 *   node scripts/ci/check-nonblocking-aggregation.mjs --root <dir>
 *   node scripts/ci/check-nonblocking-aggregation.mjs --selftest  # 反证判据本身
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const WORKFLOW_DIR = path.join('.github', 'workflows');

function parseArgs(argv) {
  const opts = { root: process.cwd(), selftest: false, quiet: false };
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--root') opts.root = argv[++i];
    else if (a === '--selftest') opts.selftest = true;
    else if (a === '--quiet') opts.quiet = true;
    else if (a === '--help' || a === '-h') {
      console.log('usage: check-nonblocking-aggregation.mjs [--root <dir>] [--selftest] [--quiet]');
      process.exit(0);
    } else {
      console.error(`未知参数: ${a}`);
      process.exit(2);
    }
  }
  return opts;
}

/** 把一份 workflow 文本切成 job → steps。纯缩进解析，不依赖 yaml 库。 */
function parseWorkflow(text) {
  const lines = text.split(/\r?\n/);
  const jobs = [];
  let job = null;
  let step = null;
  let blockScalarIndent = -1; // > 0 表示正处于 run: | 之类的块标量里

  const pushStep = () => { if (step) { job.steps.push(step); step = null; } };
  const closeJob = () => { pushStep(); if (job) { jobs.push(job); job = null; } };

  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const indent = raw.length - raw.trimStart().length;
    const line = raw.trimEnd();

    if (blockScalarIndent >= 0) {
      if (line.trim() === '' || indent > blockScalarIndent) {
        if (step) step.body.push(line);
        continue;
      }
      blockScalarIndent = -1;
    }

    // job 头：恰好缩进 2 的 `key:`
    const jobHead = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(line);
    if (jobHead) { closeJob(); job = { id: jobHead[1], steps: [] }; continue; }

    if (!job) continue;

    // step 头：`- name: xx` / `- uses: xx`，缩进 >= 4
    const stepHead = /^(\s{4,})- /.exec(line);
    if (stepHead) {
      pushStep();
      step = { indent: stepHead[1].length, line: i + 1, id: '', name: '', coe: false, coeLine: 0, always: false, body: [line] };
      const nm = /^\s*-?\s*name:\s*(.*)$/.exec(line.trim());
      if (nm) step.name = nm[1].trim().replace(/^["']|["']$/g, '');
      // 头部行本身也可能是 `- id: x` / `- continue-on-error: true`：
      // 只解析 body 会把 `- id:` 写在首行的步骤误判成「缺 id」（R1 假红）。
      applyStepFields(step, line.replace(/^\s*-\s*/, ''), i, lines);
      if (/^\s*-?\s*(run|with|env):\s*[|>]/.test(line)) blockScalarIndent = stepHead[1].length;
      continue;
    }

    if (!step) continue;

    // 缩进回到 step 头之前 → 该 step 结束
    if (line.trim() !== '' && indent < step.indent) { pushStep(); continue; }

    step.body.push(line);
    applyStepFields(step, line, i, lines);
    if (/^\s*-?\s*(run|with|env):\s*[|>]/.test(line)) blockScalarIndent = indent;
  }
  closeJob();
  return jobs;
}

/** 逐行解析一个 step 的 id / continue-on-error / always / if，头部行与 body 行共用。 */
function applyStepFields(step, line, i, lines) {
  if (/^\s*id:\s*\S+/.test(line)) {
    step.id = /^\s*id:\s*(\S+)/.exec(line)[1].replace(/^["']|["']$/g, '');
  }
  if (/^\s*continue-on-error:\s*(true|\$\{\{)/.test(line)) {
    step.coe = true;
    step.coeLine = i + 1;
    // 同行尾注释 / 上一行注释里的免检指令
    const inline = /nonblocking-ok:\s*(.*)$/.exec(line);
    const prev = (lines[i - 1] || '').match(/^\s*#\s*nonblocking-ok:\s*(.*)$/);
    if (inline) step.allow = inline[1].trim();
    else if (prev) step.allow = prev[1].trim();
  }
  if (/^\s*if:\s*always\(\)/.test(line)) step.always = true;
  const ifm = /^\s*if:\s*(.+)$/.exec(line);
  if (ifm && !step.ifExpr) {
    step.ifExpr = ifm[1];
    step.ifFlags = [...ifm[1].matchAll(/needs\.changes\.outputs\.([A-Za-z0-9_]+)/g)].map((m) => m[1]);
  }
}

function checkFile(file, text) {
  const jobs = parseWorkflow(text);
  const problems = [];
  const stats = { jobs: 0, coe: 0, aggregated: 0, allowlisted: 0 };

  for (const job of jobs) {
    const coeSteps = job.steps.filter((s) => s.coe);
    if (coeSteps.length === 0) continue;
    stats.jobs++;

    const aggregators = job.steps.filter(
      (s) => !s.coe && s.body.some((l) => /\.(outcome|conclusion)\b/.test(l)),
    );

    for (const s of coeSteps) {
      stats.coe++;
      const tag = s.id || '(无 id)';

      if (s.allow !== undefined) {
        stats.allowlisted++;
        if (s.allow === '') {
          problems.push({ file, job: job.id, step: tag, line: s.coeLine, rule: 'R4', msg: 'nonblocking-ok 的理由为空' });
        }
        continue;
      }

      if (!s.id) {
        problems.push({ file, job: job.id, step: tag, line: s.coeLine, rule: 'R1', msg: 'continue-on-error 步骤缺 id，汇总判定无法引用' });
        continue;
      }

      const ref = `steps.${s.id}.`;
      const hit = aggregators.filter((a) => a.body.some((l) => l.includes(ref)));
      if (hit.length === 0) {
        problems.push({ file, job: job.id, step: tag, line: s.coeLine, rule: 'R2', msg: `job ${job.id} 内没有任何汇总步骤引用 steps.${s.id}.outcome —— 这个红会被静默吞掉` });
        continue;
      }
      stats.aggregated++;

      const withAlways = hit.filter((a) => a.always);
      if (withAlways.length === 0) {
        problems.push({ file, job: job.id, step: tag, line: s.coeLine, rule: 'R3', msg: `引用该步骤的汇总步骤（第 ${hit[0].line} 行）没有 if: always()，前置跳过时汇总自身也会被跳过` });
      }

      // R5：changed-only 步骤的 skipped 要能被区分「无关跳过」与「该跑没跑」
      for (const flag of [...new Set(s.ifFlags || [])]) {
        const token = `needs.changes.outputs.${flag}`;
        const knows = hit.some((a) => a.body.some((l) => l.includes(token)));
        if (!knows) {
          problems.push({ file, job: job.id, step: tag, line: s.coeLine, rule: 'R5', msg: `if 依赖 ${token}，但汇总步骤没有读它 —— changes 判错时这一步会 skipped，而汇总会当成正常跳过` });
        }
      }
    }
  }
  return { problems, stats };
}

function run(root) {
  const dir = path.join(root, WORKFLOW_DIR);
  if (!fs.existsSync(dir)) {
    console.error(`FAIL  找不到目录 ${dir}`);
    return 1;
  }
  const files = fs.readdirSync(dir).filter((f) => /\.ya?ml$/.test(f)).sort();
  const all = [];
  const total = { files: files.length, jobs: 0, coe: 0, aggregated: 0, allowlisted: 0 };

  for (const f of files) {
    const full = path.join(dir, f);
    const text = fs.readFileSync(full, 'utf8');
    const { problems, stats } = checkFile(path.join(WORKFLOW_DIR, f), text);
    all.push(...problems);
    total.jobs += stats.jobs;
    total.coe += stats.coe;
    total.aggregated += stats.aggregated;
    total.allowlisted += stats.allowlisted;
  }

  console.log(`扫描 ${total.files} 个 workflow；含 continue-on-error 的 job ${total.jobs} 个，步骤 ${total.coe} 个`);
  console.log(`  被汇总判定覆盖: ${total.aggregated}`);
  console.log(`  显式免检(带理由): ${total.allowlisted}`);
  console.log(`  问题: ${all.length}`);

  for (const p of all) {
    console.error(`  [${p.rule}] ${p.file}:${p.line}  job=${p.job}  step=${p.step}`);
    console.error(`        ${p.msg}`);
  }

  if (all.length === 0) {
    console.log('PASS  continue-on-error 全部有汇总判定或显式理由');
    return 0;
  }
  console.error('FAIL  存在会被静默吞掉的非阻断步骤，见上');
  return 1;
}

function selftest() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'nb-agg-'));
  const cases = [
    {
      name: 'R2 漏接：coe 有 id 但无汇总 → 必红',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Gate A',
        '        id: gate_a',
        '        continue-on-error: true',
        '        run: node a.mjs',
        '      - name: Done',
        '        run: echo done',
      ].join('\n'),
      expect: 1,
      rule: 'R2',
    },
    {
      name: '正常：coe + 汇总引用 + always() → 必绿',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Gate A',
        '        id: gate_a',
        '        continue-on-error: true',
        '        run: node a.mjs',
        '      - name: 汇总',
        '        if: always()',
        '        run: echo "${{ steps.gate_a.outcome }}"',
      ].join('\n'),
      expect: 0,
    },
    {
      name: 'R1 无 id → 必红',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Gate A',
        '        continue-on-error: true',
        '        run: node a.mjs',
      ].join('\n'),
      expect: 1,
      rule: 'R1',
    },
    {
      name: '`- id:` 写在 step 首行（合法写法）→ 必绿，不许误判 R1',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - id: gate_a',
        '        continue-on-error: true',
        '        run: node a.mjs',
        '      - name: 汇总',
        '        if: always()',
        '        run: echo "${{ steps.gate_a.outcome }}"',
      ].join('\n'),
      expect: 0,
    },
    {
      name: 'R4 显式免检（有理由）→ 必绿',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Advisory',
        '        id: adv',
        '        # nonblocking-ok: dry-run 观察期',
        '        continue-on-error: true',
        '        run: node adv.mjs',
      ].join('\n'),
      expect: 0,
    },
    {
      name: 'R4 免检但理由为空 → 必红',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Advisory',
        '        id: adv',
        '        # nonblocking-ok:',
        '        continue-on-error: true',
        '        run: node adv.mjs',
      ].join('\n'),
      expect: 1,
      rule: 'R4',
    },
    {
      name: 'R3 汇总缺 always() → 必红',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Gate A',
        '        id: gate_a',
        '        continue-on-error: true',
        '        run: node a.mjs',
        '      - name: 汇总',
        '        run: echo "${{ steps.gate_a.outcome }}"',
      ].join('\n'),
      expect: 1,
      rule: 'R3',
    },
    {
      name: 'R5 changed-only 步骤：汇总没读改动标记 → 必红',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Gate A',
        '        id: gate_a',
        '        if: needs.changes.outputs.rust == \'true\'',
        '        continue-on-error: true',
        '        run: node a.mjs',
        '      - name: 汇总',
        '        if: always()',
        '        run: echo "${{ steps.gate_a.outcome }}"',
      ].join('\n'),
      expect: 1,
      rule: 'R5',
    },
    {
      name: 'R5 汇总读了改动标记 → 必绿',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Gate A',
        '        id: gate_a',
        '        if: needs.changes.outputs.rust == \'true\'',
        '        continue-on-error: true',
        '        run: node a.mjs',
        '      - name: 汇总',
        '        if: always()',
        '        run: |',
        '          echo "rust=${{ needs.changes.outputs.rust }}"',
        '          echo "${{ steps.gate_a.outcome }}"',
      ].join('\n'),
      expect: 0,
    },
    {
      name: '块标量里的 - 行不算新 step',
      yaml: [
        'jobs:',
        '  g:',
        '    steps:',
        '      - name: Gate A',
        '        id: gate_a',
        '        continue-on-error: true',
        '        run: |',
        '          echo one',
        '          - not-a-step: true',
        '      - name: 汇总',
        '        if: always()',
        '        run: echo "${{ steps.gate_a.outcome }}"',
      ].join('\n'),
      expect: 0,
    },
  ];

  let failed = 0;
  for (const c of cases) {
    const dir = path.join(tmp, WORKFLOW_DIR);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'probe.yml'), c.yaml);
    const { problems } = checkFile('probe.yml', c.yaml);
    const ok = c.expect === 0 ? problems.length === 0 : problems.some((p) => p.rule === c.rule);
    console.log(`${ok ? 'ok  ' : 'FAIL'}  ${c.name}  (problems=${problems.length}${problems.length ? ' → ' + problems.map((p) => p.rule).join(',') : ''})`);
    if (!ok) failed++;
  }
  fs.rmSync(tmp, { recursive: true, force: true });

  if (failed) {
    console.error(`FAIL  selftest ${failed}/${cases.length} 条未按预期`);
    return 1;
  }
  console.log(`PASS  selftest ${cases.length}/${cases.length} 条判据自证通过`);
  return 0;
}

const opts = parseArgs(process.argv);
process.exit(opts.selftest ? selftest() : run(opts.root));