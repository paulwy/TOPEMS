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

import { readFileSync, renameSync, existsSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const METHODS = new Set(['get', 'post', 'put', 'delete', 'patch', 'head', 'options']);

function arg(name, fallback) {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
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
const backup = `${legacyPath}.check-bak`;
renameSync(legacyPath, backup);
try {
  execFileSync('cargo', ['run', '-q', '-p', 'topems-server', '--bin', 'openapi-gen', '--', '--out', out], {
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
