#!/usr/bin/env node
import {
  readdirSync,
  statSync,
  readFileSync,
  writeFileSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
} from 'node:fs';
import { join, basename, extname, relative } from 'node:path';
import { tmpdir } from 'node:os';
import { execSync, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const MIGRATIONS_DIR = join(process.cwd(), 'database', 'migrations');
const EXEMPTIONS_FILE = join(process.cwd(), 'database', 'migration-exemptions.json');
const MIGRATIONS_PATHSPEC = 'database/migrations/';

// 基准比对结果，供报告输出（由 checkNoModify 填充）
let diffBase = { ref: null, cmp: null, mode: 'none' };

const RE_EARLY = /^(\d{3})[-_]([A-Za-z0-9][A-Za-z0-9_-]*)\.sql$/;
const RE_NEW = /^(\d{8})(\d{6})_(.+)\.sql$/;

const errors = [];
const warnings = [];

function scanFiles(dir) {
  const entries = readdirSync(dir, { withFileTypes: true });
  const files = [];
  const nonSql = [];
  for (const e of entries) {
    if (e.isDirectory()) continue;
    const name = e.name;
    // 治理文档（README/*.md）为有意保留的说明文件，非迁移产物，不计入非 .sql 错误。
    // 见 commit 89f703a04「迁移目录治理收尾（READMEs + checksums 自举）」。
    if (/^README(\..*)?$/i.test(name) || extname(name) === '.md') continue;
    if (extname(name) !== '.sql') {
      nonSql.push(name);
    } else {
      files.push(name);
    }
  }
  return { files, nonSql };
}

function checkNonSql(nonSql) {
  for (const n of nonSql) {
    errors.push(`非 .sql 文件: ${n}`);
  }
}

function classify(files) {
  const early = [];
  const neu = [];
  const unrecognized = [];
  for (const f of files) {
    const mEarly = f.match(RE_EARLY);
    if (mEarly) {
      early.push({ file: f, num: parseInt(mEarly[1], 10) });
      continue;
    }
    const mNew = f.match(RE_NEW);
    if (mNew) {
      neu.push({
        file: f,
        date: mNew[1],
        seq: parseInt(mNew[2], 10),
      });
      continue;
    }
    unrecognized.push(f);
  }
  return { early, neu, unrecognized };
}

function checkNaming(unrecognized) {
  for (const f of unrecognized) {
    errors.push(`命名不符合规范: ${f}（应为 NNN-description.sql 或 YYYYMMDDNNNNNN_*.sql）`);
  }
}

function checkEarlySeq(early) {
  const sorted = [...early].sort((a, b) => a.num - b.num);
  const seen = new Set();
  const dups = [];
  for (const item of sorted) {
    if (seen.has(item.num)) {
      dups.push(item.num);
    }
    seen.add(item.num);
  }
  if (dups.length > 0) {
    errors.push(`早期格式重复序号: ${dups.join(', ')}`);
  }
  const nums = sorted.map((x) => x.num);
  if (nums.length > 0) {
    // 早期格式允许从 0 开始（如 000_create_schemas.sql），期望 0..N-1 连续
    const expected = [];
    for (let i = 0; i < nums.length; i++) expected.push(i);
    const missing = [];
    for (const n of expected) {
      if (!nums.includes(n)) missing.push(n);
    }
    if (missing.length > 0) {
      errors.push(`早期格式序号不连续，缺失: ${missing.map((x) => String(x).padStart(3, '0')).join(', ')}`);
    }
    const extras = nums.filter((n) => n > nums.length);
    if (extras.length > 0 && missing.length === 0) {
      errors.push(`早期格式序号不连续，超前: ${extras.map((x) => String(x).padStart(3, '0')).join(', ')}`);
    }
  }
}

function pad6(n) {
  return String(n).padStart(6, '0');
}

function collapseRanges(nums) {
  if (nums.length === 0) return '';
  const parts = [];
  let lo = nums[0];
  let hi = nums[0];
  for (let i = 1; i < nums.length; i++) {
    if (nums[i] === hi + 1) {
      hi = nums[i];
    } else {
      parts.push(lo === hi ? pad6(lo) : `${pad6(lo)}..${pad6(hi)}`);
      lo = hi = nums[i];
    }
  }
  parts.push(lo === hi ? pad6(lo) : `${pad6(lo)}..${pad6(hi)}`);
  return parts.join(', ');
}

/**
 * 版本号全局唯一性（2026-11-05 新增）：
 * 同一 14 位版本号被多个迁移文件共用时，sqlx 迁移器视为冲突、账本也只能存一条。
 * 与 checkNewSeq 的序号连续性检查互补，此处输出完整版本号 + 冲突文件清单。
 */
function checkVersionUniqueness(neu) {
  const byVersion = new Map();
  for (const item of neu) {
    const version = `${item.date}${pad6(item.seq)}`;
    if (!byVersion.has(version)) byVersion.set(version, []);
    byVersion.get(version).push(item.file);
  }
  for (const [version, files] of byVersion) {
    if (files.length > 1) {
      errors.push(
        `重复迁移版本号 ${version}: ${files.join(' | ')}（账本每个版本只允许一条，请为其中一方分配未使用的唯一时间戳）`
      );
    }
  }
}

function checkNewSeq(neu) {
  const byDate = new Map();
  for (const item of neu) {
    if (!byDate.has(item.date)) byDate.set(item.date, []);
    byDate.get(item.date).push(item);
  }
  for (const [date, items] of byDate) {
    const sorted = [...items].sort((a, b) => a.seq - b.seq);
    const seen = new Set();
    for (const it of sorted) {
      seen.add(it.seq);
    }
    const seqs = sorted.map((x) => x.seq);
    const min = seqs[0];
    const max = seqs[seqs.length - 1];
    const missing = [];
    for (let s = min; s <= max; s++) {
      if (!seen.has(s)) missing.push(s);
    }
    if (missing.length > 0) {
      // 项目采用分段/步长编号（如 19xxxx/20xxxx、090001/100001 批次），
      // 严格连续性无法可靠判定"删除"，降级为警告；重复序号仍为错误。
      warnings.push(
        `新格式 ${date} 序号不连续: 范围 [${pad6(min)}..${pad6(max)}] 缺失 ${missing.length} 个 → ${collapseRanges(missing)}`
      );
    }
  }
}

/**
 * 登记豁免制（2026-10-28 方案 A）：已提交迁移的受控修改需在
 * database/migration-exemptions.json 显式登记（维护者 + 原因 + 验证证据）。
 * 登记且 approved 的文件放行并打印审计提示；未登记的内容修改仍为硬错误。
 */
function readExemptions() {
  try {
    const raw = readFileSync(EXEMPTIONS_FILE, 'utf-8');
    const data = JSON.parse(raw);
    if (!Array.isArray(data?.exemptions)) return [];
    return data.exemptions.filter((e) => e && e.approved === true && Array.isArray(e.files));
  } catch {
    return []; // 登记文件缺失/损坏时按无豁免处理（保持硬规则）
  }
}

function isExempt(file, exemptions) {
  const norm = (p) => p.split('/').pop();
  return exemptions.some((e) => e.files.some((f) => norm(f) === norm(file)));
}

function git(args) {
  return execSync(`git ${args}`, {
    encoding: 'utf-8',
    cwd: process.cwd(),
    stdio: ['pipe', 'pipe', 'ignore'],
    maxBuffer: 8 * 1024 * 1024,
    timeout: 120000,
  }).trim();
}

/**
 * 基准分支解析（2026-12-07）：优先级
 *   MIGRATION_BASE_REF（显式覆盖）→ PR 环境的 origin/<GITHUB_BASE_REF> → origin/main
 *   → upstream/main → 本地 main。
 * 全部不可解析时返回 null，由调用方走显式告警的降级路径。
 */
function resolveBaseRef() {
  const candidates = [];
  if (process.env.MIGRATION_BASE_REF) candidates.push(process.env.MIGRATION_BASE_REF);
  if (process.env.GITHUB_BASE_REF) {
    candidates.push(`origin/${process.env.GITHUB_BASE_REF}`, process.env.GITHUB_BASE_REF);
  }
  candidates.push('origin/main', 'refs/remotes/origin/main', 'upstream/main', 'main');

  const tried = [];
  for (const ref of candidates) {
    if (!ref || tried.includes(ref)) continue;
    tried.push(ref);
    try {
      git(`rev-parse --verify --quiet "${ref}^{commit}"`);
      return { ref, tried };
    } catch {
      // 该候选不可解析，继续下一个
    }
  }
  return { ref: null, tried };
}

/**
 * 禁止修改已提交的迁移（内容变更）——基准比对，2026-12-07 改造：
 * 旧实现 `git diff --name-status HEAD` 只比对「工作区 vs HEAD」，即只看未提交改动；
 * CI 里工作区永远是干净的，于是这条门禁在 CI 中等价空转——#394 修改已提交的
 * 20260831191000 就是这样一路绿进 main，直到 checksums 门禁才炸。
 * 现改为与基准分支比对（默认 origin/main），取 merge-base（或基准树）到工作区的差异，
 * 既覆盖「分支上已提交的改动」（PR 场景），也覆盖本地未提交改动（pre-commit 场景）。
 * 仅 M（内容修改）为硬错误；A/D/R 属结构变更，走既有告警路径。
 */
function checkNoModify() {
  let nameStatus = '';
  const base = resolveBaseRef();

  if (base.ref) {
    // 优先用 merge-base：本地历史完整时，它能把「本地落后于基准」造成的伪差异排除掉；
    // CI 只取一条 merge ref（浅克隆、无共同祖先）时 merge-base 会失败，退化为树级比对。
    let cmpTree = base.ref;
    let mergeBase = '';
    try {
      mergeBase = git(`merge-base "${base.ref}" HEAD`);
    } catch {
      // 浅克隆 / 无共同祖先：走树级比对
    }
    if (mergeBase) {
      cmpTree = mergeBase;
      diffBase = { ref: base.ref, cmp: mergeBase, mode: 'merge-base' };
    } else {
      diffBase = { ref: base.ref, cmp: base.ref, mode: 'tree' };
    }
    try {
      nameStatus = git(`diff --name-status "${cmpTree}" -- ${MIGRATIONS_PATHSPEC}`);
    } catch {
      errors.push(`基准比对失败：git diff ${cmpTree} 无法执行（仓库状态异常？）`);
      return;
    }
  } else {
    // 基准不可解析时退回旧行为，但必须显式告警——这条路径看不到「已提交在分支上」的改动，
    // 正是 #394 修改已提交迁移仍能过 CI 的成因，不能静默降级。
    diffBase = { ref: null, cmp: 'HEAD', mode: 'fallback' };
    warnings.push(
      `无法解析基准分支（已尝试 ${base.tried.join(' / ')}），退化为仅比对未提交改动（git diff HEAD）：` +
        '此路径看不到分支上已提交的迁移改动，请先 git fetch origin main，或显式设置 MIGRATION_BASE_REF 指定基准'
    );
    try {
      nameStatus = git(`diff --name-status HEAD -- ${MIGRATIONS_PATHSPEC}`);
    } catch {
      return;
    }
  }

  if (!nameStatus.trim()) return;

  // Only flag M (modified) entries.
  // D (delete), A (add), R (rename), C (copy) are all structural changes,
  // not content modifications to existing migrations.
  // Content-modifying an existing migration is the only forbidden operation.
  const exemptions = readExemptions();
  const contentModified = [];
  const docsChanged = [];
  const exempted = [];
  let renameCount = 0;
  for (const line of nameStatus.split('\n')) {
    if (!line.trim()) continue;
    const m = line.match(/^([MADRCU])\s+(.+)$/);
    if (!m) continue;
    const status = m[1];
    if (status === 'M') {
      // 治理文档（README/*.md）不是迁移产物：sqlx 不执行、也不参与 checksum。
      // 目录里的说明文档会随机制演进更新，不能按「修改已提交迁移」处理。
      if (!/\.sql$/i.test(m[2])) {
        docsChanged.push(m[2]);
        continue;
      }
      if (isExempt(m[2], exemptions)) {
        exempted.push(m[2]);
      } else {
        contentModified.push(m[2]);
      }
    } else if (status === 'R' || status === 'D') {
      renameCount++;
    }
  }

  for (const f of contentModified) {
    errors.push(`禁止修改已提交的迁移（内容变更）: ${f}`);
  }

  if (exempted.length > 0) {
    warnings.push(
      `受控修改豁免登记命中（database/migration-exemptions.json）: ${exempted.join(', ')} — 请复核登记中的原因与验证证据`
    );
  }

  if (docsChanged.length > 0) {
    warnings.push(`迁移目录下的说明文档有改动（非迁移产物，不计错误）: ${docsChanged.join(', ')}`);
  }

  if (contentModified.length === 0 && renameCount > 0) {
    warnings.push(
      `检测到 ${renameCount} 个历史迁移文件重命名（纯结构，无内容修改）。建议后续提交时用 git mv 让 git 识别为 rename。`
    );
  }
}

function describeBase() {
  if (diffBase.mode === 'merge-base') {
    return `${diffBase.ref} (merge-base ${String(diffBase.cmp).slice(0, 7)})`;
  }
  if (diffBase.mode === 'tree') {
    return `${diffBase.ref}（无共同祖先，树级比对）`;
  }
  if (diffBase.mode === 'fallback') {
    return 'HEAD（基准不可解析，仅未提交改动）';
  }
  return '（未执行）';
}

function reportJson(stats) {
  const report = {
    pass: errors.length === 0,
    stats,
    base: diffBase,
    errors,
    warnings,
  };
  console.log(JSON.stringify(report, null, 2));
}

function reportText(stats) {
  console.log('');
  console.log('='.repeat(60));
  console.log('  TOPEMS Migration Gate — database/migrations/');
  console.log('='.repeat(60));
  console.log(`  扫描目录      : ${relative(process.cwd(), MIGRATIONS_DIR)}`);
  console.log(`  基准比对      : ${describeBase()}`);
  console.log(`  总 SQL 文件   : ${stats.total}`);
  console.log(`    早期格式    : ${stats.earlyCount}  (NNN-description.sql)`);
  console.log(`    新格式      : ${stats.newCount}  (YYYYMMDDNNNNNN_*.sql)`);
  console.log(`    未识别      : ${stats.unrecognizedCount}`);
  console.log(`    非 .sql 文件: ${stats.nonSqlCount}`);
  console.log(`  错误          : ${errors.length}`);
  console.log(`  警告          : ${warnings.length}`);
  console.log('-'.repeat(60));

  if (errors.length === 0) {
    console.log('  ✅ PASS — 全部检查通过');
  } else {
    for (const e of errors) console.log(`  ❌ ${e}`);
  }
  if (warnings.length > 0) {
    for (const w of warnings) console.log(`  ⚠️  ${w}`);
  }
  console.log('='.repeat(60));
  console.log('');
}

// ---------- selftest（--selftest：这条门禁自己的 bug 不再靠人肉相信） ----------
// 2026-12-07：改造基准比对时发现原实现「只比对未提交改动」，CI 里恒空转。
// 这种「门禁看着绿、其实没跑」的失效单靠跑一次 PASS 是发现不了的，所以把
// 关键判据固化成自证：在沙箱仓库里构造已提交/未提交/豁免/落后基准/无共同祖先，
// 断言门禁在该红时红、该绿时绿。
const SELFTEST_ALPHA = '20260831191000_selftest_alpha.sql';
const SELFTEST_BETA = '20261001000001_selftest_beta.sql';

function runSelftest() {
  const scriptPath = fileURLToPath(import.meta.url);
  const sandbox = mkdtempSync(join(tmpdir(), 'tp-check-migrations-selftest-'));
  const results = [];

  const sh = (cmd, cwd) =>
    execSync(cmd, { cwd, encoding: 'utf-8', stdio: ['pipe', 'pipe', 'ignore'] }).trim();
  const migDir = (dir) => join(dir, 'database', 'migrations');

  function makeRepo(dir) {
    mkdirSync(migDir(dir), { recursive: true });
    writeFileSync(join(migDir(dir), SELFTEST_ALPHA), '-- selftest alpha\nSELECT 1;\n');
    writeFileSync(join(migDir(dir), SELFTEST_BETA), '-- selftest beta\nSELECT 2;\n');
    writeFileSync(
      join(dir, 'database', 'migration-exemptions.json'),
      `${JSON.stringify({ schema: 1, policy: 'selftest', exemptions: [] }, null, 2)}\n`
    );
    sh('git init -q -b main', dir);
    sh('git config user.email selftest@example.com', dir);
    sh('git config user.name selftest', dir);
    sh('git config commit.gpgsign false', dir);
    sh('git add -A', dir);
    sh('git commit -q -m base', dir);
    sh(`git update-ref refs/remotes/origin/main ${sh('git rev-parse HEAD', dir)}`, dir);
  }

  function writeExemptions(dir, approved) {
    writeFileSync(
      join(dir, 'database', 'migration-exemptions.json'),
      `${JSON.stringify(
        {
          schema: 1,
          policy: 'selftest',
          exemptions: [
            {
              id: 'SELFTEST-EXEMPT',
              date: '2026-12-07',
              committer: 'selftest',
              reason: '自证用登记',
              files: [SELFTEST_ALPHA],
              evidence: '自证用证据',
              approved,
            },
          ],
        },
        null,
        2
      )}\n`
    );
    sh('git add -A', dir);
    sh('git commit -q -m exempt', dir);
  }

  function runGate(dir) {
    const env = { ...process.env };
    delete env.MIGRATION_BASE_REF;
    delete env.GITHUB_BASE_REF;
    const r = spawnSync(process.execPath, [scriptPath, '--json'], { cwd: dir, encoding: 'utf-8', env });
    const out = `${r.stdout ?? ''}${r.stderr ?? ''}`;
    const at = out.indexOf('{\n  "pass"');
    let json = null;
    if (at >= 0) {
      try {
        json = JSON.parse(out.slice(at));
      } catch {
        json = null;
      }
    }
    return { rc: r.status, out, json };
  }

  const cases = [
    {
      name: 'clean-baseline：无任何改动应 PASS',
      setup: () => {},
      expect: ({ rc, json }) => rc === 0 && Boolean(json) && json.errors.length === 0,
    },
    {
      name: 'committed-modify：分支上已提交的内容修改必须红（旧实现看不见）',
      setup: (dir) => {
        sh('git checkout -q -b feature-committed', dir);
        writeFileSync(join(migDir(dir), SELFTEST_ALPHA), '-- selftest alpha\nSELECT 99;\n');
        sh('git add -A', dir);
        sh('git commit -q -m modify-committed', dir);
      },
      expect: ({ rc, json }) =>
        rc === 1 && Boolean(json) && json.errors.some((e) => e.includes('禁止修改已提交的迁移')),
    },
    {
      name: 'uncommitted-modify：本地未提交的内容修改必须红（pre-commit 场景）',
      setup: (dir) => {
        writeFileSync(join(migDir(dir), SELFTEST_ALPHA), '-- selftest alpha\nSELECT 98;\n');
      },
      expect: ({ rc, json }) =>
        rc === 1 && Boolean(json) && json.errors.some((e) => e.includes('禁止修改已提交的迁移')),
    },
    {
      name: 'exempt-approved：已登记 approved 的受控修改应放行并告警',
      setup: (dir) => {
        writeFileSync(join(migDir(dir), SELFTEST_ALPHA), '-- selftest alpha\nSELECT 97;\n');
        writeExemptions(dir, true);
      },
      expect: ({ rc, json }) =>
        rc === 0 && Boolean(json) && json.warnings.some((w) => w.includes('受控修改豁免登记命中')),
    },
    {
      name: 'exempt-unapproved：未 approved 的登记不得放行',
      setup: (dir) => {
        writeFileSync(join(migDir(dir), SELFTEST_ALPHA), '-- selftest alpha\nSELECT 96;\n');
        writeExemptions(dir, false);
      },
      expect: ({ rc, json }) =>
        rc === 1 && Boolean(json) && json.errors.some((e) => e.includes('禁止修改已提交的迁移')),
    },
    {
      name: 'new-migration-edited：分支内新增文件被改写属 A 不属 M，不应误红',
      setup: (dir) => {
        sh('git checkout -q -b feature-new', dir);
        const f = join(migDir(dir), '20261207000001_selftest_brand_new.sql');
        writeFileSync(f, '-- brand new\nSELECT 3;\n');
        sh('git add -A', dir);
        sh('git commit -q -m add-new', dir);
        writeFileSync(f, '-- brand new\nSELECT 4;\n');
        sh('git add -A', dir);
        sh('git commit -q -m tweak-new', dir);
      },
      expect: ({ rc }) => rc === 0,
    },
    {
      name: 'behind-base：本地落后基准但无改动，不得误红（merge-base 排除伪差异）',
      setup: (dir) => {
        sh('git checkout -q -b ahead-branch', dir);
        writeFileSync(join(migDir(dir), SELFTEST_BETA), '-- selftest beta\nSELECT 22;\n');
        sh('git add -A', dir);
        sh('git commit -q -m ahead', dir);
        sh(`git update-ref refs/remotes/origin/main ${sh('git rev-parse HEAD', dir)}`, dir);
        sh('git checkout -q main', dir);
      },
      expect: ({ rc, json }) => rc === 0 && Boolean(json) && json.errors.length === 0,
    },
    {
      name: 'no-common-ancestor：CI 浅克隆形态（树级比对）仍须逮住已提交改动',
      setup: (dir) => {
        const baseSha = sh('git rev-parse HEAD', dir);
        sh('git checkout -q --orphan ci-merge-ref', dir);
        sh('git add -A', dir);
        sh('git commit -q -m merge-ref-root', dir);
        writeFileSync(join(migDir(dir), SELFTEST_ALPHA), '-- selftest alpha\nSELECT 94;\n');
        sh('git add -A', dir);
        sh('git commit -q -m modify-in-orphan', dir);
        sh(`git update-ref refs/remotes/origin/main ${baseSha}`, dir);
      },
      expect: ({ rc, json }) =>
        rc === 1 &&
        Boolean(json) &&
        json.base.mode === 'tree' &&
        json.errors.some((e) => e.includes('禁止修改已提交的迁移')),
    },
    {
      name: 'no-base-ref：基准不可解析时必须显式告警而非静默通过',
      setup: (dir) => {
        sh('git update-ref -d refs/remotes/origin/main', dir);
        sh('git branch -m trunk', dir);
        writeFileSync(join(migDir(dir), SELFTEST_ALPHA), '-- selftest alpha\nSELECT 95;\n');
        sh('git add -A', dir);
        sh('git commit -q -m modify-no-base', dir);
      },
      expect: ({ rc, json }) =>
        rc === 0 &&
        Boolean(json) &&
        json.base.mode === 'fallback' &&
        json.warnings.some((w) => w.includes('无法解析基准分支')),
    },
  ];

  for (const c of cases) {
    const dir = join(sandbox, String(cases.indexOf(c) + 1));
    mkdirSync(dir, { recursive: true });
    try {
      makeRepo(dir);
      c.setup(dir);
      const res = runGate(dir);
      const ok = Boolean(c.expect(res));
      results.push({
        name: c.name,
        ok,
        detail: ok ? '' : `rc=${res.rc}\n${(res.out || '').split('\n').slice(-8).join('\n')}`,
      });
    } catch (e) {
      results.push({ name: c.name, ok: false, detail: `setup 抛错: ${e.message}` });
    }
  }

  console.log('');
  console.log('='.repeat(60));
  console.log('  TOPEMS Migration Gate — selftest');
  console.log('='.repeat(60));
  let failed = 0;
  for (const r of results) {
    console.log(`  ${r.ok ? '✅' : '❌'} ${r.name}`);
    if (!r.ok) {
      failed++;
      for (const line of r.detail.split('\n')) console.log(`       ${line}`);
    }
  }
  console.log('-'.repeat(60));
  console.log(`  自证通过: ${results.length - failed}/${results.length}`);
  console.log('='.repeat(60));
  console.log('');

  rmSync(sandbox, { recursive: true, force: true });
  return failed;
}

// ---------- main ----------
if (process.argv.includes('--selftest')) {
  process.exit(runSelftest() === 0 ? 0 : 1);
}

if (!statSync(MIGRATIONS_DIR, { throwIfNoEntry: false })) {
  console.error(`[check-migrations] 目录不存在: ${MIGRATIONS_DIR}`);
  process.exit(1);
}

const { files, nonSql } = scanFiles(MIGRATIONS_DIR);
checkNonSql(nonSql);

const { early, neu, unrecognized } = classify(files);
checkNaming(unrecognized);
checkEarlySeq(early);
checkVersionUniqueness(neu);
checkNewSeq(neu);
checkNoModify();

const stats = {
  total: files.length,
  earlyCount: early.length,
  newCount: neu.length,
  unrecognizedCount: unrecognized.length,
  nonSqlCount: nonSql.length,
};

reportText(stats);

if (process.argv.includes('--json')) {
  reportJson(stats);
}

process.exit(errors.length === 0 ? 0 : 1);
