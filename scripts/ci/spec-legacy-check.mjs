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

import { readFileSync, renameSync, existsSync, mkdtempSync, writeFileSync, chmodSync, rmSync } from 'node:fs';
import { execFileSync, spawnSync as spawnProcess } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const SELF_PATH = fileURLToPath(import.meta.url);
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const METHODS = new Set(['get', 'post', 'put', 'delete', 'patch', 'head', 'options']);

function arg(name, fallback) {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}

/**
 * 选 openapi-gen 的调用方式。
 *
 * 旧实现用「预构建二进制的 mtime >= 全仓 .rs 最新 mtime」判断新鲜度，实测不可靠：
 * 2026-12-04 本机 target/release/openapi-gen（05:42）被判新鲜，实际编自旧源码，
 * 产出 4251 paths 且缺新参数名，造成 6 条假红。mtime 无法证明二进制与源码同源
 * （别的 worktree / 别的分支构建留下的产物同样满足 mtime 条件）。
 *
 * 现在改为：默认 cargo run 现编（增量构建，源码没变通常一两秒），只有显式传
 * OPENAPI_GEN_BIN 才用预构建二进制。正确性优先于省那几秒。
 */
function resolveGen() {
  const explicit = process.env.OPENAPI_GEN_BIN;
  if (explicit) {
    if (!existsSync(explicit)) {
      console.error(`[error] OPENAPI_GEN_BIN 指向的文件不存在: ${explicit}`);
      process.exit(1);
    }
    console.log(`[info] 使用指定的预构建 openapi-gen: ${explicit}（正确性由调用方负责）`);
    return { cmd: explicit, args: [] };
  }
  console.log('[info] 用 cargo run 现编 openapi-gen（增量构建；要复用二进制请显式设 OPENAPI_GEN_BIN）');
  return { cmd: 'cargo', args: ['run', '-q', '-p', 'topems-server', '--bin', 'openapi-gen', '--'] };
}

/**
 * 自证（--selftest）：用假 openapi-gen（OPENAPI_GEN_BIN，产出固定注解集）喂临时 spec/legacy，
 * 反证「差额一致放行」「spec 多出未登记路径置红」「legacy 条目已被注解认领置红」。
 */
function selftest() {
  const dir = mkdtempSync(join(tmpdir(), 'spec-legacy-selftest-'));
  const spec = join(dir, 'openapi.json');
  const legacy = join(dir, 'legacy.json');
  const fakeGen = join(dir, 'fake-openapi-gen.mjs');
  const fails = [];
  const run = (args) =>
    spawnProcess(process.execPath, [SELF_PATH, ...args], {
      encoding: 'utf8',
      env: { ...process.env, OPENAPI_GEN_BIN: fakeGen },
    });
  const writeSpec = (paths) => writeFileSync(spec, JSON.stringify({ paths: Object.fromEntries(paths.map((p) => [p, { get: {} }])) }));
  const writeLegacy = (paths) => writeFileSync(legacy, JSON.stringify({ count: paths.length, paths }));
  try {
    // 假生成器：注解集固定为 /api/a，把 --out 指向的文件写出来
    writeFileSync(
      fakeGen,
      '#!/usr/bin/env node\n' +
        "import { writeFileSync } from 'node:fs';\n" +
        "const i = process.argv.indexOf('--out');\n" +
        "writeFileSync(process.argv[i + 1], JSON.stringify({ paths: { '/api/a': { get: {} } } }));\n",
    );
    chmodSync(fakeGen, 0o755);

    // 1) spec = 注解集 + legacy 清单 → 放行
    writeSpec(['/api/a', '/api/legacy']);
    writeLegacy(['/api/legacy']);
    if (run(['--spec', spec, '--legacy', legacy]).status !== 0) fails.push('差额一致未放行');

    // 2) spec 多出一条既无注解也没登记的路径 → 置红
    writeSpec(['/api/a', '/api/legacy', '/api/ghost']);
    const ghost = run(['--spec', spec, '--legacy', legacy]);
    if (ghost.status !== 1) fails.push(`未登记路径未置红 exit=${ghost.status}`);
    else if (!/既无注解来源、也没登记进 legacy/.test(ghost.stderr)) fails.push('未报未登记路径');

    // 3) legacy 条目其实已有注解 → 清单腐化，置红
    writeSpec(['/api/a']);
    writeLegacy(['/api/a']);
    const phantom = run(['--spec', spec, '--legacy', legacy]);
    if (phantom.status !== 1) fails.push(`已认领条目未置红 exit=${phantom.status}`);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[spec-legacy-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[spec-legacy-selftest] SELFTEST PASS：差额一致放行 / 未登记路径置红 / 已认领条目置红');
  return 0;
}

if (process.argv.includes('--selftest')) {
  process.exit(selftest());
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
