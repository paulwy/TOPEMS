#!/usr/bin/env node
/**
 * scripts/ci/check-allowlist-integrity.mjs
 *
 * 豁免 / allow 名单防腐化门禁（B4-2，预研 `20261203-ci-gate-治理批次预研.md` §1）。
 *
 * 只扫描注册表内 14 个 allow/allowlist 型名单；规则映射 / 别名 / 幻影路由 /
 * 下限 / 分类 / 冲突 / 观察等规则型 JSON，以及纯基线快照（*-baseline.json）
 * 不在本器范围，避免把正常规则配置误当豁免。
 *
 * 名单按形态分派判据（不能假设统一 schema）：
 *
 *   object-array  容器数组，元素为对象，须带非空依据（reason / note / ...）
 *   object-map    容器对象，值为对象，须带非空依据
 *   text-map      容器对象，值为非空说明字符串（依据写在值中）
 *   string-list   容器数组，元素为非空编号串（CVE / advisory 编号，豁免条目内 reason 判据）
 *   empty         容器可为空；当前无条目，不强判依据
 *
 * 校验项：
 *   1) JSON 可解析；
 *   2) 容器存在，且形态与注册表一致；
 *   3) 对象条目依据字段非空；文本映射值非空；编号串非空；
 *   4) 顶层 total / count 与实际条目数自洽（若文件自行声明）。
 *
 * 分级：默认 **warn**（仅提示、不阻断，exit 0）；`--gate` 转阻断（任一问题 exit 1）。
 * 后续补齐缺依据 / 裸串条目后，再把 lefthook 任务切到 `--gate`。
 *
 * 用法：
 *   node scripts/ci/check-allowlist-integrity.mjs                 # 全量（warn）
 *   node scripts/ci/check-allowlist-integrity.mjs --changed-only  # 仅暂存名单/脚本变更
 *   node scripts/ci/check-allowlist-integrity.mjs --gate          # 问题转阻断
 *   node scripts/ci/check-allowlist-integrity.mjs --json
 */

import { readFileSync, existsSync, mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, basename } from 'node:path';
import { execSync, spawnSync } from 'node:child_process';

const ROOT = process.cwd();
// 自证用：允许把名单目录指向临时 fixture 目录（否则 --selftest 只能跑真名单，验不出误判）
const CI_DIR = process.env.ALLOWLIST_CI_DIR ? resolve(process.env.ALLOWLIST_CI_DIR) : join(ROOT, 'scripts', 'ci');

const args = process.argv.slice(2);
const CHANGED_ONLY = args.includes('--changed-only');
const GATE = args.includes('--gate');
const JSON_MODE = args.includes('--json');

/** 元字段：说明 / 分组 / 计数，不算豁免条目。 */
const META_KEYS = new Set([
  '_meta', '_comment', '_note', 'description', 'note', 'total', 'count', 'updated_at',
]);

/** 依据字段候选（按优先级；命中任一非空即视为有依据）。 */
const REASON_FIELDS = ['reason', 'note', 'justification', 'basis', 'comment', 'description'];

/**
 * 注册表：file 相对 scripts/ci；container 为容器键，null 表示根对象本身。
 * reasonFields 仅对象条目型使用，缺省走 REASON_FIELDS。
 */
const ALLOWLISTS = [
  { file: 'api-boundary-allowlist.json', kind: 'object-array', container: 'entries' },
  // 2026-12-07：硬编码中文扫描的非 UI 白名单（接口枚举值 / 表单默认值），
  // 缺 reason 或把 UI 文案混进来会让棘轮失真，故纳入防腐化。
  { file: 'i18n-hardcoded-allowlist.json', kind: 'object-array', container: 'entries' },
  { file: 'spec-prune-allowlist.json', kind: 'object-array', container: 'allow' },
  { file: 'txn-write-non2xx-allowlist.json', kind: 'object-array', container: 'allow' },
  { file: 'migration-ledger-only-allow.json', kind: 'object-map', container: 'versions' },
  { file: 'bridge-coverage-allowlist.json', kind: 'object-map', container: 'exempt' },
  { file: 'schema-boundary-allowlist.json', kind: 'text-map', container: 'entries' },
  { file: 'rls-global-tables-allow.json', kind: 'text-map', container: null },
  { file: 'rls-empty-tenant-allow.json', kind: 'text-map', container: null },
  { file: 'public-write-routes-allow.json', kind: 'text-map', container: 'routes' },
  { file: 'dependency-audit-allowlist.json', kind: 'string-list', container: 'advisories' },
  { file: 'api-contract-missing-allowlist.json', kind: 'empty', container: 'knownGaps' },
  { file: 'fe-permission-codes-allow.json', kind: 'empty', container: 'codes' },
  { file: 'resource-read-gaps-allow.json', kind: 'empty', container: 'allow' },
];

const problems = [];

function addProblem(level, file, message) {
  problems.push({ level, file, message });
}

function nonEmptyStr(v) {
  return typeof v === 'string' && v.trim().length > 0;
}

function hasReason(obj, fields) {
  const keys = fields && fields.length ? fields : REASON_FIELDS;
  return keys.some((k) => nonEmptyStr(obj[k]));
}

/** 取暂存（含新增/修改）文件清单；changed-only 用于在无变更时秒级跳过。 */
function stagedFiles() {
  try {
    const out = execSync('git diff --cached --name-only --diff-filter=ACM', { cwd: ROOT, encoding: 'utf8' });
    return new Set(out.split('\n').map((s) => s.trim()).filter(Boolean));
  } catch {
    return new Set();
  }
}

function entriesOf(root, container) {
  if (container === null) return root;
  return root ? root[container] : undefined;
}

function validateEntry(file, kind, entry, key) {
  const loc = key === undefined ? '[]' : `[${key}]`;

  if (kind === 'object-array' || kind === 'object-map') {
    if (entry === null || typeof entry !== 'object' || Array.isArray(entry)) {
      addProblem('warn', file, `${loc} 形态不符：应为对象条目`);
      return;
    }
    if (!hasReason(entry)) {
      addProblem('warn', file, `${loc} 缺少非空依据（reason/note/...）`);
    }
    return;
  }

  if (kind === 'text-map') {
    if (!nonEmptyStr(entry)) {
      addProblem('warn', file, `${loc} 依据须为非空说明字符串`);
    }
    return;
  }

  if (kind === 'string-list') {
    if (!nonEmptyStr(entry)) {
      addProblem('warn', file, `${loc} 编号须为非空字符串`);
    }
  }
}

function checkOne(spec) {
  const path = join(CI_DIR, spec.file);
  if (!existsSync(path)) {
    addProblem('error', spec.file, '名单文件缺失');
    return;
  }

  let root;
  try {
    root = JSON.parse(readFileSync(path, 'utf8'));
  } catch (e) {
    addProblem('error', spec.file, `JSON 不可解析：${e.message}`);
    return;
  }
  if (root === null || typeof root !== 'object' || Array.isArray(root)) {
    addProblem('error', spec.file, '顶层须为对象');
    return;
  }

  const container = entriesOf(root, spec.container);
  const containerLabel = spec.container === null ? '<root>' : spec.container;

  if (container === undefined) {
    addProblem('error', spec.file, `容器 "${containerLabel}" 缺失`);
    return;
  }

  let count = 0;

  if (Array.isArray(container)) {
    if (spec.kind !== 'object-array' && spec.kind !== 'string-list' && spec.kind !== 'empty') {
      addProblem('warn', spec.file, `容器 "${containerLabel}" 是数组，与注册表形态 "${spec.kind}" 不符`);
    }
    container.forEach((entry, i) => {
      validateEntry(spec.file, spec.kind, entry, i);
      count += 1;
    });
  } else if (typeof container === 'object' && container !== null) {
    if (spec.kind !== 'object-map' && spec.kind !== 'text-map' && spec.kind !== 'empty') {
      addProblem('warn', spec.file, `容器 "${containerLabel}" 是对象，与注册表形态 "${spec.kind}" 不符`);
    }
    for (const [key, entry] of Object.entries(container)) {
      if (META_KEYS.has(key)) continue;
      validateEntry(spec.file, spec.kind, entry, key);
      count += 1;
    }
  } else {
    addProblem('error', spec.file, `容器 "${containerLabel}" 形态非法`);
    return;
  }

  // 计数自洽：文件自行声明 total/count 时与实际条目数核对。
  for (const counterKey of ['total', 'count']) {
    if (typeof root[counterKey] === 'number' && root[counterKey] !== count) {
      addProblem('warn', spec.file, `顶层 ${counterKey}=${root[counterKey]} 与实际条目数 ${count} 不一致`);
    }
  }
}

/**
 * 自证（--selftest）：名单防腐化门禁自己必须能分辨「合规 / 缺依据 / 坏 JSON」。
 * 用临时 fixture 目录（ALLOWLIST_CI_DIR）跑真解析路径，避免只测到真名单。
 */
function runSelf() {
  const dir = mkdtempSync(join(tmpdir(), 'allowlist-integrity-selftest-'));
  const writeAll = () => {
    for (const spec of ALLOWLISTS) {
      const container = spec.container === null ? null : spec.container;
      let body;
      if (spec.kind === 'object-array') body = { [container]: [{ name: 'x', reason: 'fixture' }] };
      else if (spec.kind === 'object-map') body = { [container]: { k1: { reason: 'fixture' } } };
      else if (spec.kind === 'text-map') body = container === null ? { x: '说明' } : { [container]: { x: '说明' } };
      else if (spec.kind === 'string-list') body = { [container]: ['CVE-2024-0001'] };
      else body = { [container]: [] };
      writeFileSync(join(dir, spec.file), JSON.stringify(body));
    }
  };
  const run = (extra) => spawnSync(process.execPath, [process.argv[1], ...extra], {
    encoding: 'utf8',
    env: { ...process.env, ALLOWLIST_CI_DIR: dir },
  }).status;
  const failures = [];

  writeAll();
  if (run(['--json']) !== 0) failures.push('全合规 fixture 应 exit 0');

  // 缺依据 → 默认只 warn 不阻断；--gate 必须阻断
  const target = ALLOWLISTS.find((x) => x.kind === 'object-array');
  writeFileSync(join(dir, target.file), JSON.stringify({ [target.container]: [{ name: 'x' }] }));
  const warnOut = spawnSync(process.execPath, [process.argv[1], '--json'], {
    encoding: 'utf8', env: { ...process.env, ALLOWLIST_CI_DIR: dir },
  });
  const warnJson = JSON.parse(warnOut.stdout);
  if (warnOut.status !== 0) failures.push('缺依据在 warn 模式下不应阻断');
  if (warnJson.warnings < 1) failures.push('缺依据未被计入 warnings');
  if (run(['--gate']) !== 1) failures.push('缺依据在 --gate 模式下未阻断');

  // 坏 JSON → 任何模式都必须阻断
  writeFileSync(join(dir, target.file), '{"entries": [}');
  if (run(['--json']) !== 1) failures.push('坏 JSON 未置红');

  // 计数自洽：顶层 total 与实际条目数不符 → 至少一条 warn
  writeAll();
  writeFileSync(join(dir, target.file), JSON.stringify({ total: 99, [target.container]: [{ reason: 'fixture' }] }));
  const mismatch = spawnSync(process.execPath, [process.argv[1], '--json'], {
    encoding: 'utf8', env: { ...process.env, ALLOWLIST_CI_DIR: dir },
  });
  if (JSON.parse(mismatch.stdout).warnings < 1) failures.push('total 与条目数不一致未告警');

  rmSync(dir, { recursive: true, force: true });

  if (failures.length) {
    console.error('[allowlist-integrity-selftest] SELFTEST FAIL');
    for (const f of failures) console.error('  - ' + f);
    return 1;
  }
  console.log('[allowlist-integrity-selftest] SELFTEST PASS：合规放行 / 缺依据 warn 且 --gate 阻断 / 坏 JSON 阻断 / 计数不符告警');
  return 0;
}


function main() {
  let selected = ALLOWLISTS;

  if (CHANGED_ONLY) {
    const staged = stagedFiles();
    const selfHit = [...staged].some((f) => f.endsWith('check-allowlist-integrity.mjs'));
    selected = ALLOWLISTS.filter((spec) => selfHit || staged.has(join('scripts', 'ci', spec.file)));
  }

  for (const spec of selected) checkOne(spec);

  const errors = problems.filter((p) => p.level === 'error');
  const warns = problems.filter((p) => p.level === 'warn');

  if (JSON_MODE) {
    console.log(JSON.stringify({
      scanned: selected.length,
      errors: errors.length,
      warnings: warns.length,
      gate: GATE,
      problems,
    }, null, 2));
  } else {
    for (const p of problems) {
      const tag = p.level === 'error' ? 'ERROR' : 'WARN ';
      console.log(`[${tag}] ${p.file}: ${p.message}`);
    }
    console.log(`\nallow 名单防腐化：扫描 ${selected.length} 个，error ${errors.length}，warn ${warns.length}（${GATE ? 'gate 阻断' : 'warn 不阻断'}）。`);
  }

  const blocking = GATE ? problems.length > 0 : errors.length > 0;
  process.exit(blocking ? 1 : 0);
}

if (args.includes('--selftest')) {
  process.exit(runSelf());
}
main();
