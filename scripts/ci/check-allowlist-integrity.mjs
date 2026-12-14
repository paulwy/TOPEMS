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

import { readFileSync, existsSync, mkdtempSync, mkdirSync, writeFileSync, rmSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, basename } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execSync, spawnSync } from 'node:child_process';

const ROOT = process.cwd();
// 自证用：允许把名单目录指向临时 fixture 目录（否则 --selftest 只能跑真名单，验不出误判）
const CI_DIR = process.env.ALLOWLIST_CI_DIR ? resolve(process.env.ALLOWLIST_CI_DIR) : join(ROOT, 'scripts', 'ci');

const args = process.argv.slice(2);
const CHANGED_ONLY = args.includes('--changed-only');
const GATE = args.includes('--gate');
const JSON_MODE = args.includes('--json');
// B4：登记检查默认阻断，`--warn-only` 供「先把存量跑一遍、不阻断」的过渡期使用。
const WARN_ONLY = args.includes('--warn-only');
// 夹具模式（--selftest 用临时目录）没有 ledger-meta，登记检查无意义，跳过。
const FIXTURE_MODE = Boolean(process.env.ALLOWLIST_CI_DIR);

/** 账本命名判据：scripts/ci 下命中即视为「基线/白名单」类账本，必须在登记表里有 owner。 */
const LEDGER_RE = /(baseline|allow|allowlist|frozen)/i;
const LEDGER_META = join(ROOT, 'scripts', 'ci', 'ledger-meta.json');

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
/** 已登记的账本数（全量登记检查用；只在跑过登记检查时有值）。 */
let ledgersRegistered = null;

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
 * 账本登记检查（B4）：scripts/ci 下的基线/白名单 JSON 必须都在
 * `scripts/ci/ledger-meta.json` 里有 owner / reviewed_at / evidence_cmd / expires_days。
 *
 * 没有 owner 的棘轮等于「谁都不敢动、谁都能加」——这条检查防的正是这个：
 * 新增一份 baseline 却没人认领时，CI 直接拦，而不是等半年后没人说得清它为什么在。
 */
function checkLedgerRegistry() {
  if (FIXTURE_MODE) return;
  if (!existsSync(LEDGER_META)) {
    addProblem('error', 'ledger-meta.json', '账本登记表缺失');
    return;
  }
  let meta;
  try {
    meta = JSON.parse(readFileSync(LEDGER_META, 'utf8'));
  } catch (e) {
    addProblem('error', 'ledger-meta.json', `不可解析：${e.message}`);
    return;
  }
  const registered = new Set(Object.keys(meta.ledgers || {}));
  ledgersRegistered = registered.size;
  const onDisk = readdirSync(CI_DIR)
    .filter((f) => f.endsWith('.json'))
    .filter((f) => LEDGER_RE.test(f))
    .sort();
  for (const f of onDisk) {
    const rel = `scripts/ci/${f}`;
    if (!registered.has(rel)) {
      addProblem(
        WARN_ONLY ? 'warn' : 'error',
        f,
        `账本未登记：请在 scripts/ci/ledger-meta.json 补 owner / reviewed_at / evidence_cmd / expires_days（${rel}）`,
      );
    }
  }
  for (const rel of registered) {
    if (!existsSync(join(ROOT, rel))) {
      addProblem('error', rel, '已登记但文件不存在（改名或删除后需同步登记表）');
    }
  }
}

/**
 * 自证（--selftest）：名单防腐化门禁自己必须能分辨「合规 / 缺依据 / 坏 JSON」。
 * 用临时 fixture 目录（ALLOWLIST_CI_DIR）跑真解析路径，避免只测到真名单。
 */
function runSelf() {
  const dir = mkdtempSync(join(tmpdir(), 'allowlist-integrity-selftest-'));
  const writeAll = (target = dir) => {
    for (const spec of ALLOWLISTS) {
      const container = spec.container === null ? null : spec.container;
      let body;
      if (spec.kind === 'object-array') body = { [container]: [{ name: 'x', reason: 'fixture' }] };
      else if (spec.kind === 'object-map') body = { [container]: { k1: { reason: 'fixture' } } };
      else if (spec.kind === 'text-map') body = container === null ? { x: '说明' } : { [container]: { x: '说明' } };
      else if (spec.kind === 'string-list') body = { [container]: ['CVE-2024-0001'] };
      else body = { [container]: [] };
      writeFileSync(join(target, spec.file), JSON.stringify(body));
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

  // 账本登记（B4）：独立临时仓库，验「未登记必红 / 登记后放行」。
  // 这两条不能放进上面的 fixture 循环——登记检查按 cwd 找 scripts/ci/ledger-meta.json，
  // 与名单夹具是两套口径。
  const regDir = mkdtempSync(join(tmpdir(), 'allowlist-registry-'));
  try {
    const regCi = join(regDir, 'scripts', 'ci');
    mkdirSync(regCi, { recursive: true });
    writeAll(regCi); // 名单本身保持合规，避免「文件缺失」把登记结论盖住
    writeFileSync(join(regCi, 'z-baseline.json'), '{}');
    const metaFor = (withZ) => {
      const keys = ALLOWLISTS.map((s) => `scripts/ci/${s.file}`);
      if (withZ) keys.push('scripts/ci/z-baseline.json');
      const ledgers = {};
      for (const k of keys) {
        ledgers[k] = {
          owner: 'x', reviewed_at: '2026-12-01', expires_days: 90,
          stale_source: 'manual', evidence_cmd: 'true', delete_rule: 'x',
        };
      }
      return { ledgers };
    };
    const writeMeta = (withZ) => writeFileSync(join(regCi, 'ledger-meta.json'), JSON.stringify(metaFor(withZ)));
    const runIn = () => spawnSync(process.execPath, [fileURLToPath(import.meta.url)], {
      cwd: regDir, encoding: 'utf8',
    }).status;

    writeMeta(false);
    if (runIn() !== 1) failures.push('未登记的账本未阻断');
    writeMeta(true);
    if (runIn() !== 0) failures.push('已登记账本被误判');
    // 登记了但文件被删/改名 → 同样要红（否则登记表会长期指向不存在的账本）
    rmSync(join(regCi, 'z-baseline.json'));
    if (runIn() !== 1) failures.push('登记指向不存在的账本未阻断');
  } finally {
    rmSync(regDir, { recursive: true, force: true });
  }

  if (failures.length) {
    console.error('[allowlist-integrity-selftest] SELFTEST FAIL');
    for (const f of failures) console.error('  - ' + f);
    return 1;
  }
  console.log('[allowlist-integrity-selftest] SELFTEST PASS：合规放行 / 缺依据 warn 且 --gate 阻断 / 坏 JSON 阻断 / 计数不符告警 / 账本未登记阻断');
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

  // 登记检查是全量口径：changed-only 下只在登记表本身变动时跑，避免每次改一个名单都全扫。
  if (!CHANGED_ONLY || stagedFiles().has('scripts/ci/ledger-meta.json')) {
    checkLedgerRegistry();
  }

  const errors = problems.filter((p) => p.level === 'error');
  const warns = problems.filter((p) => p.level === 'warn');

  if (JSON_MODE) {
    console.log(JSON.stringify({
      scanned: selected.length,
      ledgers_registered: ledgersRegistered,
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
    const reg = ledgersRegistered === null ? '' : `；账本登记 ${ledgersRegistered} 个`;
    console.log(`\nallow 名单防腐化：扫描 ${selected.length} 个${reg}，error ${errors.length}，warn ${warns.length}（${GATE ? 'gate 阻断' : 'warn 不阻断'}）。`);
  }

  const blocking = GATE ? problems.length > 0 : errors.length > 0;
  process.exit(blocking ? 1 : 0);
}

if (args.includes('--selftest')) {
  process.exit(runSelf());
}
main();
