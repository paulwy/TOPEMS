#!/usr/bin/env node
/**
 * spec 路径数地板线检查。
 *
 * 背景：`docs/api/openapi.json` 是「多源并集」产物（本仓注解 + openapi-gen
 * 合并 + 历史路径）。任何人只跑 `openapi-gen` 就覆盖提交，都会把并集里
 * 别的分支刚补的路径整片抹掉——2026-11-29 就发生过一次：SCM 询价单 5 条
 * 路径 / 9 个 operation 被一次「重生成 spec」提交整体回退，而当时的
 * `spec-superset-check --base origin/main` 只跟 main 比，main 本身已经被
 * 覆盖成小集合，因此判定「OK（无回退）」，缺口从 0 变 10 也没人发现。
 *
 * 做法：把当前 spec 的 paths/operations 数与 `scripts/ci/spec-floor.json`
 * 里记录的地板值比较，低于地板即失败。补路径后需显式抬地板：
 *
 *   node scripts/ci/spec-floor-check.mjs --update   # 用当前 spec 抬地板
 *
 * 用法：
 *   node scripts/ci/spec-floor-check.mjs [--spec docs/api/openapi.json]
 *                                      [--floor scripts/ci/spec-floor.json]
 */

import { readFileSync, writeFileSync } from 'node:fs';

const METHODS = new Set(['get', 'post', 'put', 'delete', 'patch', 'head', 'options']);

function arg(name, fallback) {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}

const specPath = arg('--spec', 'docs/api/openapi.json');
const floorPath = arg('--floor', 'scripts/ci/spec-floor.json');
const update = process.argv.includes('--update');

const spec = JSON.parse(readFileSync(specPath, 'utf8'));
const paths = spec.paths ?? {};
const pathCount = Object.keys(paths).length;
const opCount = Object.values(paths).reduce(
  (acc, item) => acc + Object.keys(item).filter((k) => METHODS.has(k)).length,
  0,
);

let floor;
try {
  floor = JSON.parse(readFileSync(floorPath, 'utf8'));
} catch {
  floor = { paths: 0, operations: 0, note: '初始地板线' };
}

if (update) {
  const next = {
    ...floor,
    paths: Math.max(floor.paths ?? 0, pathCount),
    operations: Math.max(floor.operations ?? 0, opCount),
    updated_at: new Date().toISOString().slice(0, 10),
  };
  writeFileSync(floorPath, `${JSON.stringify(next, null, 2)}\n`);
  console.log(`地板线已更新：paths ${floor.paths} → ${next.paths}，operations ${floor.operations} → ${next.operations}`);
  process.exit(0);
}

const lostPaths = pathCount < (floor.paths ?? 0);
const lostOps = opCount < (floor.operations ?? 0);

console.log(`当前 spec：${pathCount} paths / ${opCount} operations`);
console.log(`地板线：  ${floor.paths ?? 0} paths / ${floor.operations ?? 0} operations`);

if (lostPaths || lostOps) {
  console.error(
    `\n✗ spec 低于地板线（少 ${(floor.paths ?? 0) - pathCount} paths / ${(floor.operations ?? 0) - opCount} operations）。\n` +
      '  典型原因：只跑了 openapi-gen 就把产物覆盖提交，抹掉了并集里的其他路径。\n' +
      '  处理：用 operation 级并集重建 spec（保留旧文件 + gen 产物），确认无回退后再提交；\n' +
      '  确属有意删除时用 --update 显式抬/降地板并写进审计文档。',
  );
  process.exit(1);
}

console.log('判定：OK（不低于地板线）');
