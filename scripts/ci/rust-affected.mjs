#!/usr/bin/env node
// =============================================================================
// rust-affected.mjs — 由改动路径推导「受影响的 workspace 包」集合
//
// 用途：让 PR 上的重量级 Rust job（nextest / clippy）只跑受影响的包，
//       把 workspace 全量留给 main push 与 nightly。合入前仍由
//       `cargo check --workspace` 兜全局编译面（见 ci.yml Rust Tests 的 Quick check）。
//
// 判定规则（fail-open，宁可多跑不可漏跑）：
//   1. 命中全局文件（Cargo.toml / Cargo.lock / rust-toolchain.toml / .cargo/** /
//      scripts/ci/** / .github/workflows/** / tests/** / tools/**）→ 输出 --workspace。
//   2. 否则按 manifest 目录最长前缀归属到包，再沿反向依赖闭包扩圈
//      （改 lib/shared-core 会扩到几乎所有 svc，这是期望行为）。
//   3. 扩圈后覆盖 ≥ 一半包、或解析失败、或改动路径一个都没归属上 → --workspace。
//
// 用法：
//   node scripts/ci/rust-affected.mjs --base <ref>                       # 打印 "--workspace" 或 "-p a -p b"
//   node scripts/ci/rust-affected.mjs --base <ref> --head <ref>           # 显式指定比较的另一端（缺省 HEAD）
//   node scripts/ci/rust-affected.mjs --base <ref> --list                 # 只打印包名（逗号分隔）
//   退出码：0 正常（含 --workspace 兜底）；2 参数错误。
//
// 为什么是两点差分 `git diff <base> <head>` 而不是三点 `base...head`
// ------------------------------------------------------------------
// 三点差分要先求 merge-base，而 PR 上的 checkout 是 `refs/pull/N/merge` 的单个
// 合并提交（fetch-depth=1），再 `git fetch --depth=1` 抓 base 得到的是另一个孤立
// 浅根，两者没有共同祖先 → `fatal: no merge base` → 本条规则恒回落 --workspace，
// 收窄在真实流水线上从未生效（[K41]）。
// 两点差分只比较两个树的快照，浅仓成立。分支落后 base 时会把 base 侧独有改动
// 也算进来，属于**过度包含**（多跑几个包），方向与「宁可全量」一致，不会漏包。
// =============================================================================

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

// 脚本所在仓库根：cargo metadata 显式指向它，而不是依赖 cwd。
// 这样 --selftest 可以在临时 git 仓里跑 diff，归属判定仍读真实 manifest。
const SCRIPT_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');

const argv = process.argv.slice(2);
let base = '';
let head = 'HEAD';
let listOnly = false;
let selftest = false;
for (let i = 0; i < argv.length; i += 1) {
  if (argv[i] === '--base') base = argv[++i] || '';
  else if (argv[i] === '--head') head = argv[++i] || '';
  else if (argv[i] === '--list') listOnly = true;
  else if (argv[i] === '--selftest') selftest = true;
  else if (argv[i] === '--help') {
    console.log('用法: rust-affected.mjs --base <ref> [--head <ref>] [--list] | --selftest');
    process.exit(0);
  } else {
    console.error(`未知参数: ${argv[i]}`);
    process.exit(2);
  }
}
if (!selftest && !base) {
  console.error('缺少 --base <ref>');
  process.exit(2);
}
if (!head) {
  console.error('--head 传了空值');
  process.exit(2);
}

const run = (cmd, args, opts = {}) =>
  execFileSync(cmd, args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, ...opts });

const emit = (pkgs) => {
  // pkgs = null 表示 workspace
  if (listOnly) {
    console.log(pkgs ? pkgs.join(',') : 'workspace');
    return;
  }
  console.log(pkgs ? pkgs.map((p) => `-p ${p}`).join(' ') : '--workspace');
};

if (selftest) {
  process.exit(runSelftest());
}

// 全局触发：这些路径一改，任何包都可能受影响
const GLOBAL_RE = /^(Cargo\.toml|Cargo\.lock|rust-toolchain\.toml|\.cargo\/|scripts\/ci\/|scripts\/dev\/|\.github\/workflows\/|tests\/|tools\/)/;

let changed = [];
try {
  // 两点差分：浅仓/无共同祖先也成立（见文件头 [K41] 说明）
  changed = run('git', ['diff', '--name-only', base, head])
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean);
} catch {
  // base/head 不可达（浅克隆/force-push）→ 宁可全量
  console.log(listOnly ? 'workspace' : '--workspace');
  process.exit(0);
}
if (changed.length === 0) {
  emit(null);
  process.exit(0);
}
if (changed.some((f) => GLOBAL_RE.test(f))) {
  emit(null);
  process.exit(0);
}

let meta;
// 自证专用接缝：`TOPEMS_AFFECTED_MANIFEST` 指向一份 cargo metadata 形状的 fixture，
// 用它替代 `cargo metadata`。Gate ST 的 job 只装 node/pnpm、没有 Rust 工具链，
// 直接跑 cargo 会失败并回落 workspace —— 自证里「该收窄」的两项因此恒红（K49）。
// 生产路径不设这个变量，行为完全不变；fixture 里的 `__CWD__` 会被替换成临时仓路径。
const metaFixture = process.env.TOPEMS_AFFECTED_MANIFEST;
try {
  if (metaFixture) {
    meta = JSON.parse(readFileSync(metaFixture, 'utf8').split('__CWD__').join(process.cwd()));
  } else {
    meta = JSON.parse(
      run('cargo', ['metadata', '--format-version', '1', '--manifest-path', path.join(SCRIPT_ROOT, 'Cargo.toml')]),
    );
  }
} catch {
  emit(null);
  process.exit(0);
}

const root = path.resolve(meta.workspace_root);
const byId = new Map(meta.packages.map((p) => [p.id, p]));
const dirOf = (p) => path.dirname(path.resolve(p.manifest_path));
const nameOf = new Map(meta.packages.map((p) => [p.id, p.name]));

// 反向依赖：child -> parents
const parents = new Map();
for (const node of meta.resolve?.nodes ?? []) {
  for (const dep of node.deps ?? []) {
    if (!parents.has(dep.pkg)) parents.set(dep.pkg, new Set());
    parents.get(dep.pkg).add(node.id);
  }
}

const direct = new Set();
for (const file of changed) {
  const abs = path.resolve(root, file);
  let best = null;
  for (const p of meta.packages) {
    const dir = dirOf(p);
    if (abs === dir || abs.startsWith(`${dir}${path.sep}`)) {
      if (!best || dir.length > dirOf(best).length) best = p;
    }
  }
  if (best) direct.add(best.id);
}

if (direct.size === 0) {
  // 改动路径没落到任何包（例如只改数据库/前端）→ 无法判断，按全量
  emit(null);
  process.exit(0);
}

const affected = new Set(direct);
const queue = [...direct];
while (queue.length) {
  const cur = queue.pop();
  for (const parent of parents.get(cur) ?? []) {
    if (!affected.has(parent)) {
      affected.add(parent);
      queue.push(parent);
    }
  }
}

const total = meta.packages.length;
if (affected.size * 2 >= total) {
  emit(null);
  process.exit(0);
}
emit([...affected].map((id) => nameOf.get(id)).filter(Boolean).sort());

// ─────────────────────────────────────────────────────────────────────────────
// 自证（--selftest）：本条规则的价值全在「该收窄时真的收窄」，而它曾经整整
// 一个版本都在静默回落 --workspace。所以自证必须覆盖判红的那一面：
//   1. 浅仓/无共同祖先（三点差分必挂）拓扑下，收窄仍然生效；
//   2. 全局文件 / 空改动 / base 不可达 仍然回落全量；
//   3. 三点差分在该拓扑下确实失败（反证自证本身没在空转）。
// 用临时 git 仓跑真 git，manifest 归属仍读本仓 cargo metadata。
// ─────────────────────────────────────────────────────────────────────────────
function runSelftest() {
  const tmp = mkdtempSync(path.join(os.tmpdir(), 'rust-affected-selftest-'));
  const env = {
    ...process.env,
    GIT_AUTHOR_NAME: 'selftest', GIT_AUTHOR_EMAIL: 'selftest@local',
    GIT_COMMITTER_NAME: 'selftest', GIT_COMMITTER_EMAIL: 'selftest@local',
  };
  const git = (...a) => execFileSync('git', ['-C', tmp, ...a], { encoding: 'utf8', env }).trim();
  // 自证不依赖本机 Rust：用 fixture 顶掉 `cargo metadata`（Gate ST 的 job 没有 cargo）。
  const metaDir = mkdtempSync(path.join(os.tmpdir(), 'rust-affected-meta-'));
  const metaFixture = path.join(metaDir, 'meta.json');
  writeFileSync(metaFixture, JSON.stringify({
    workspace_root: '__CWD__',
    // 必须给足包数：affected*2 >= total 会回落 workspace（全量保护），只放一个包时
    // 自证里的「该收窄」项会永远判成回落，测不出真行为。
    packages: [
      { id: 'topems-crm 0.1.0', name: 'topems-crm', manifest_path: '__CWD__/svc/crm/Cargo.toml' },
      ...Array.from({ length: 7 }, (_, i) => ({
        id: `filler${i} 0.1.0`, name: `filler${i}`, manifest_path: `__CWD__/svc/filler${i}/Cargo.toml`,
      })),
    ],
    resolve: { nodes: [{ id: 'topems-crm 0.1.0', deps: [] }] },
  }));
  const invoke = (args) => {
    try {
      return { rc: 0, out: execFileSync(process.execPath, [fileURLToPath(import.meta.url), ...args], {
        encoding: 'utf8', cwd: tmp, env: { ...process.env, TOPEMS_AFFECTED_MANIFEST: metaFixture },
      }).trim() };
    } catch (e) {
      return { rc: e.status ?? 1, out: `${e.stdout ?? ''}${e.stderr ?? ''}`.trim() };
    }
  };
  const write = (rel, body = 'probe\n') => {
    const abs = path.join(tmp, rel);
    mkdirSync(path.dirname(abs), { recursive: true });
    writeFileSync(abs, body);
  };

  const results = [];
  const check = (name, ok, detail) => results.push({ name, ok, detail });

  git('init', '-q');
  git('config', 'commit.gpgsign', 'false');
  write('README.md', 'base\n');
  git('add', '-A');
  git('commit', '-qm', 'A');
  const A = git('rev-parse', 'HEAD');

  write('svc/crm/src/lib.rs');
  git('add', '-A');
  git('commit', '-qm', 'B');
  const B = git('rev-parse', 'HEAD');

  write('Cargo.toml', '[workspace]\n');
  git('add', '-A');
  git('commit', '-qm', 'C');
  const C = git('rev-parse', 'HEAD');

  // 1) 单包改动 → 收窄
  let r = invoke(['--base', A, '--head', B, '--list']);
  check('单包改动收窄到受影响 crate', r.rc === 0 && r.out !== 'workspace' && r.out.split(',').includes('topems-crm'), r.out || `rc=${r.rc}`);

  // 2) 全局文件 → 全量
  r = invoke(['--base', B, '--head', C, '--list']);
  check('命中全局文件回落 workspace', r.out === 'workspace', r.out || `rc=${r.rc}`);

  // 3) 空改动 → 全量
  r = invoke(['--base', B, '--head', B, '--list']);
  check('空改动回落 workspace', r.out === 'workspace', r.out || `rc=${r.rc}`);

  // 4) base 不可达 → 全量
  r = invoke(['--base', 'deadbeef'.repeat(5), '--list']);
  check('base 不可达回落 workspace', r.out === 'workspace', r.out || `rc=${r.rc}`);

  // 5) 无共同祖先（CI 真实拓扑）→ 三点差分必挂、两点差分仍收窄
  git('checkout', '-q', '--orphan', 'z');
  for (const entry of readdirSync(tmp)) {
    if (entry !== '.git') rmSync(path.join(tmp, entry), { recursive: true, force: true });
  }
  write('svc/crm/src/limits.rs');
  git('add', '-A');
  git('commit', '-qm', 'Z');
  const Z = git('rev-parse', 'HEAD');

  let threeDotFailed = false;
  try {
    git('diff', '--name-only', `${B}...${Z}`);
  } catch {
    threeDotFailed = true;
  }
  check('反证：无共同祖先时三点差分确实失败（自证没空转）', threeDotFailed, threeDotFailed ? 'fatal: no merge base' : '三点差分意外成功');

  r = invoke(['--base', B, '--head', Z, '--list']);
  check('无共同祖先仍能收窄（两点差分）', r.rc === 0 && r.out !== 'workspace' && r.out.split(',').includes('topems-crm'), r.out || `rc=${r.rc}`);

  rmSync(tmp, { recursive: true, force: true });
  rmSync(metaDir, { recursive: true, force: true });

  const failed = results.filter((x) => !x.ok);
  console.log(`[rust-affected][selftest] 自证 ${results.length} 项，失败 ${failed.length} 项`);
  for (const x of results) console.log(`  ${x.ok ? '✓' : '✗'} ${x.name} — ${x.detail}`);
  if (failed.length) {
    console.error('[rust-affected][selftest] FAIL');
    return 1;
  }
  console.log('[rust-affected][selftest] PASS：收窄与回落两边都判红/判绿');
  return 0;
}
