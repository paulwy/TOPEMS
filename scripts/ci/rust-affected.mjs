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
import { existsSync } from 'node:fs';
import path from 'node:path';

const argv = process.argv.slice(2);
let base = '';
let head = 'HEAD';
let listOnly = false;
for (let i = 0; i < argv.length; i += 1) {
  if (argv[i] === '--base') base = argv[++i] || '';
  else if (argv[i] === '--head') head = argv[++i] || '';
  else if (argv[i] === '--list') listOnly = true;
  else if (argv[i] === '--help') {
    console.log('用法: rust-affected.mjs --base <ref> [--head <ref>] [--list]');
    process.exit(0);
  } else {
    console.error(`未知参数: ${argv[i]}`);
    process.exit(2);
  }
}
if (!base) {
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
try {
  meta = JSON.parse(run('cargo', ['metadata', '--format-version', '1']));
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
