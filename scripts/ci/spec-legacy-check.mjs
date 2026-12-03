#!/usr/bin/env node
/**
 * legacy 清单完整性检查。
 *
 * 背景：`docs/api/openapi.json` 允许比「纯注解集」多出一批历史路径（早期手工写进
 * spec、handler 没注解）。这批路径显式登记在 `docs/api/spec-legacy-paths.json`，
 * `openapi-gen` 默认 prune 时会保留它们；不登记的路径一律被裁掉。
 *
 * 本脚本守住两件事：
 *   1. 登记的 legacy 路径必须仍然存在于 `docs/api/openapi.json`（防止清单腐化成废条目）
 *   2. `spec - 纯注解集` 必须正好等于 legacy 清单（防止有人绕过登记、手改 spec 加路径）
 *
 * 做法：临时把 legacy 文件移走 → 跑一次 openapi-gen 得到纯注解集 → 还原 → 比对。
 *
 * 用法：
 *   node scripts/ci/spec-legacy-check.mjs [--spec docs/api/openapi.json]
 *                                        [--legacy docs/api/spec-legacy-paths.json]
 */

import { readFileSync, renameSync, existsSync, statSync, readdirSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const METHODS = new Set(['get', 'post', 'put', 'delete', 'patch', 'head', 'options']);

function arg(name, fallback) {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}

/** 递归找 .rs 的最新 mtime（秒级精度足够判断二进制是否过期） */
function newestRsMtime(dir, acc = 0) {
  let best = acc;
  let entries;
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch {
    return best;
  }
  for (const e of entries) {
    if (e.name === 'target' || e.name === 'node_modules' || e.name.startsWith('.')) continue;
    const full = join(dir, e.name);
    if (e.isDirectory()) {
      best = newestRsMtime(full, best);
    } else if (e.name.endsWith('.rs')) {
      const m = statSync(full).mtimeMs;
      if (m > best) best = m;
    }
  }
  return best;
}

/**
 * 选 openapi-gen 的调用方式：
 *   预构建二进制存在且比所有 .rs 新 → 直接跑（秒级，替代 CI 用）
 *   否则 → cargo run（正确优先，会编译）
 * 可用 OPENAPI_GEN_BIN 指定二进制路径。
 */
function resolveGen() {
  const srcNewest = Math.max(newestRsMtime('svc'), newestRsMtime('lib'));
  const cands = [process.env.OPENAPI_GEN_BIN, 'target/release/openapi-gen', 'target/debug/openapi-gen'].filter(Boolean);
  for (const bin of cands) {
    if (!existsSync(bin)) continue;
    if (statSync(bin).mtimeMs >= srcNewest) {
      console.log(`[info] 使用预构建 openapi-gen: ${bin}`);
      return { cmd: bin, args: [] };
    }
    console.log(`[info] ${bin} 比源码旧（可能未重编），回退 cargo run`);
  }
  return { cmd: 'cargo', args: ['run', '-q', '-p', 'topems-server', '--bin', 'openapi-gen', '--'] };
}

const specPath = arg('--spec', 'docs/api/openapi.json');
const legacyPath = arg('--legacy', 'docs/api/spec-legacy-paths.json');
const out = join(tmpdir(), `spec-legacy-check-${process.pid}.json`);

function ops(spec) {
  const set = new Set();
  for (const [p, item] of Object.entries(spec.paths ?? {})) {
    for (const m of Object.keys(item)) if (METHODS.has(m)) set.add(`${m.toUpperCase()} ${p}`);
  }
  return set;
}

const spec = JSON.parse(readFileSync(specPath, 'utf8'));
const legacyJson = JSON.parse(readFileSync(legacyPath, 'utf8'));
const legacyPaths = new Set(legacyJson.paths ?? []);
const specPaths = new Set(Object.keys(spec.paths ?? {}));

const failures = [];

// 1. legacy 必须仍然在 spec 里
const stale = [...legacyPaths].filter((p) => !specPaths.has(p));
if (stale.length) {
  failures.push(`legacy 清单里有 ${stale.length} 条已不在 spec 中（清单腐化，应删除）：\n  ${stale.slice(0, 10).join('\n  ')}`);
}

// 2. spec - 注解集 == legacy
const gen = resolveGen();
const backup = `${legacyPath}.check-bak`;
renameSync(legacyPath, backup);
try {
  execFileSync(gen.cmd, [...gen.args, '--out', out], {
    stdio: ['ignore', 'ignore', 'inherit'],
  });
} finally {
  if (existsSync(backup)) renameSync(backup, legacyPath);
}

const annotations = new Set(Object.keys(JSON.parse(readFileSync(out, 'utf8')).paths ?? {}));
const unregistered = [...specPaths].filter((p) => !annotations.has(p) && !legacyPaths.has(p));
const phantom = [...legacyPaths].filter((p) => annotations.has(p));

if (unregistered.length) {
  failures.push(
    `spec 里有 ${unregistered.length} 条路径既无注解来源、也没登记进 legacy（只增不减漏洞）：\n  ${unregistered.slice(0, 10).join('\n  ')}\n  处理：给 handler 补 #[utoipa::path]，或登记进 ${legacyPath}`,
  );
}
if (phantom.length) {
  failures.push(
    `legacy 清单里有 ${phantom.length} 条其实已经有注解了（应删掉清单条目，交给注解自动生成）：\n  ${phantom.slice(0, 10).join('\n  ')}`,
  );
}

const specOps = ops(spec);
console.log(`spec:        ${specPaths.size} paths / ${specOps.size} operations`);
console.log(`注解集:      ${annotations.size} paths`);
console.log(`legacy:      ${legacyPaths.size} 条（清单版本 count=${legacyJson.count ?? 'n/a'}）`);
console.log(`未登记多出:  ${unregistered.length}`);
console.log(`已可认领:    ${phantom.length}`);

if (failures.length) {
  console.error(`\n❌ FAIL\n\n${failures.join('\n\n')}`);
  process.exit(1);
}
console.log('\n判定：OK（legacy 与注解集差额一致，无未登记路径）');
