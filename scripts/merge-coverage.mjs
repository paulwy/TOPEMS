#!/usr/bin/env node
/**
 * merge-coverage.mjs — 合并多个 vitest(v8 provider) 分片产生的 coverage-final.json
 *
 * 背景：frontend-coverage 单机全量跑要 35+ 分钟，撞 25 分钟 timeout。
 * 改成分片跑（unit + component shard-1..5），每片各自产出 istanbul 格式的
 * coverage-final.json，再由本脚本合并成一份全量报告，阈值校验逻辑不变。
 *
 * 用法:
 *   node scripts/merge-coverage.mjs --in <分片产物根目录> --out <输出目录>
 *
 * 合并语义（与 istanbul-lib-coverage 的 merge 对齐）：
 *   - 同一文件的多份记录：statement / function / branch 命中计数按 key 求和
 *   - 计数求和无副作用：覆盖率判定只看 "计数 > 0"，同一语句被两个分片重复覆盖不会虚高百分比
 *   - lines 由 statementMap 推导（某行只要有一条被执行过的语句即算覆盖，与 istanbul 一致）
 *
 * 输出（<out>/ 下）：
 *   coverage-final.json    合并后的原始覆盖数据
 *   coverage-summary.json  含 total 的汇总（CI 阈值校验读这个）
 */
import fs from 'node:fs';
import path from 'node:path';

function parseArgs(argv) {
  const args = { in: null, out: null };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === '--in') args.in = argv[++i];
    else if (a === '--out') args.out = argv[++i];
    else if (a === '--help' || a === '-h') args.help = true;
  }
  return args;
}

function findCoverageFiles(root) {
  const found = [];
  const walk = (dir) => {
    let entries;
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.name === 'coverage-final.json') found.push(full);
    }
  };
  walk(root);
  return found.sort();
}

export function percent(covered, total) {
  if (total > 0) return Math.floor((1000 * 100 * covered) / total / 10) / 100;
  return 100;
}

function emptyBucket(total, covered) {
  return { total, covered, skipped: 0, pct: percent(covered, total) };
}

export function summarize(fileCov) {
  const sValues = Object.values(fileCov.s || {});
  const fValues = Object.values(fileCov.f || {});
  const coveredS = sValues.filter((v) => v > 0).length;
  const coveredF = fValues.filter((v) => v > 0).length;

  let branchTotal = 0;
  let branchCovered = 0;
  for (const arr of Object.values(fileCov.b || {})) {
    if (!Array.isArray(arr)) continue;
    branchTotal += arr.length;
    branchCovered += arr.filter((v) => v > 0).length;
  }

  const lineState = new Map();
  for (const [key, stmt] of Object.entries(fileCov.statementMap || {})) {
    const line = stmt?.start?.line;
    if (typeof line !== 'number') continue;
    const hit = (fileCov.s?.[key] || 0) > 0;
    lineState.set(line, (lineState.get(line) || false) || hit);
  }
  const lines = [...lineState.values()];

  return {
    lines: emptyBucket(lines.length, lines.filter(Boolean).length),
    statements: emptyBucket(sValues.length, coveredS),
    functions: emptyBucket(fValues.length, coveredF),
    branches: emptyBucket(branchTotal, branchCovered),
  };
}

function mergeInto(target, src, label) {
  let mismatched = 0;
  for (const [key, count] of Object.entries(src.s || {})) {
    if (key in target.s) target.s[key] += count;
    else mismatched += 1;
  }
  for (const [key, count] of Object.entries(src.f || {})) {
    if (key in target.f) target.f[key] += count;
    else mismatched += 1;
  }
  for (const [key, arr] of Object.entries(src.b || {})) {
    if (!Array.isArray(arr) || !(key in target.b) || !Array.isArray(target.b[key])) {
      mismatched += 1;
      continue;
    }
    for (let i = 0; i < arr.length && i < target.b[key].length; i += 1) {
      target.b[key][i] += arr[i];
    }
  }
  return mismatched;
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.help || !args.in || !args.out) {
    console.error('用法: node scripts/merge-coverage.mjs --in <分片产物根目录> --out <输出目录>');
    process.exit(args.help ? 0 : 2);
  }

  const inRoot = path.resolve(args.in);
  const outDir = path.resolve(args.out);
  const files = findCoverageFiles(inRoot);
  if (files.length === 0) {
    console.error(`[merge-coverage] ${inRoot} 下没有找到 coverage-final.json`);
    process.exit(1);
  }

  console.log(`[merge-coverage] 输入分片 (${files.length}):`);
  for (const f of files) console.log(`  - ${path.relative(inRoot, f)}`);

  const merged = new Map();
  const fileAdds = new Map();
  let warnings = 0;

  for (const file of files) {
    let data;
    try {
      data = JSON.parse(fs.readFileSync(file, 'utf8'));
    } catch (err) {
      console.warn(`[merge-coverage] 跳过无法解析的文件 ${file}: ${err.message}`);
      warnings += 1;
      continue;
    }
    const label = path.relative(inRoot, file);
    for (const [absPath, cov] of Object.entries(data)) {
      if (!cov || !cov.statementMap) continue;
      if (!merged.has(absPath)) {
        merged.set(absPath, {
          path: absPath,
          statementMap: cov.statementMap,
          fnMap: cov.fnMap || {},
          branchMap: cov.branchMap || {},
          s: { ...(cov.s || {}) },
          f: { ...(cov.f || {}) },
          b: Object.fromEntries(
            Object.entries(cov.b || {}).map(([k, arr]) => [k, Array.isArray(arr) ? [...arr] : []]),
          ),
        });
        fileAdds.set(absPath, new Set([label]));
        continue;
      }
      const target = merged.get(absPath);
      fileAdds.get(absPath).add(label);
      const mismatched = mergeInto(target, cov, label);
      if (mismatched > 0) {
        warnings += 1;
        if (warnings <= 5) {
          console.warn(
            `[merge-coverage] ${absPath} 在 ${label} 的结构与基准不一致，忽略 ${mismatched} 个无法对齐的键`,
          );
        }
      }
    }
  }

  const summary = {};
  const total = {
    lines: { total: 0, covered: 0, skipped: 0 },
    statements: { total: 0, covered: 0, skipped: 0 },
    functions: { total: 0, covered: 0, skipped: 0 },
    branches: { total: 0, covered: 0, skipped: 0 },
  };

  for (const [absPath, cov] of merged) {
    const one = summarize(cov);
    summary[absPath] = one;
    for (const metric of ['lines', 'statements', 'functions', 'branches']) {
      total[metric].total += one[metric].total;
      total[metric].covered += one[metric].covered;
    }
  }
  for (const metric of ['lines', 'statements', 'functions', 'branches']) {
    total[metric].pct = percent(total[metric].covered, total[metric].total);
  }

  fs.mkdirSync(outDir, { recursive: true });
  const finalJson = Object.fromEntries(merged);
  fs.writeFileSync(path.join(outDir, 'coverage-final.json'), JSON.stringify(finalJson));
  fs.writeFileSync(
    path.join(outDir, 'coverage-summary.json'),
    `${JSON.stringify({ total, ...summary }, null, 2)}\n`,
  );

  const pct = (m) => `${total[m].pct}% (${total[m].covered}/${total[m].total})`;
  console.log(`[merge-coverage] 合并 ${merged.size} 个文件，来自 ${files.length} 个分片`);
  console.log(`  Statements: ${pct('statements')}`);
  console.log(`  Branches  : ${pct('branches')}`);
  console.log(`  Functions : ${pct('functions')}`);
  console.log(`  Lines     : ${pct('lines')}`);
  if (warnings > 0) console.warn(`[merge-coverage] 共 ${warnings} 条结构告警（不影响合并结果）`);
  console.log(`[merge-coverage] 输出: ${outDir}`);
}

main();