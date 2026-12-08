#!/usr/bin/env node
/**
 * spec operationId 唯一性检查。
 *
 * 背景：OpenAPI 要求 `operationId` 全局唯一（客户端 SDK 生成、接口埋点、
 * 契约测试都按它建索引）。但同一 service 里不同模块常有同名 handler
 * （ai 的 `classify`/`generate`/`history` 同时挂在多个路径上），
 * `openapi-gen` 又按「base 优先」保留手写元数据，于是重名 id 会一直冻结在
 * `docs/api/openapi.json` 里，越攒越多（2026-12-08 实测 439 组 / 1192 个 op）。
 *
 * 约定：生成器在做完 merge 后统一去重（重名项改为 `<id>__<path 派生后缀>`，
 * 唯一 id 原样保留），本门禁只负责兜底断言，防止有人手改 spec 或绕过生成器
 * 把重名 id 提回来。
 *
 * 用法：
 *   node scripts/ci/spec-operation-id-check.mjs [--spec docs/api/openapi.json]
 *   node scripts/ci/spec-operation-id-check.mjs --selftest
 */

import { readFileSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';

const METHODS = ['get', 'post', 'put', 'delete', 'patch', 'head', 'options', 'trace'];

function arg(name, fallback) {
  const i = process.argv.indexOf(name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}

function collect(specPath) {
  const spec = JSON.parse(readFileSync(specPath, 'utf8'));
  const paths = spec.paths ?? {};
  const ids = new Map();
  let ops = 0;
  for (const [path, item] of Object.entries(paths)) {
    for (const m of METHODS) {
      const op = item?.[m];
      if (!op || typeof op !== 'object') continue;
      ops += 1;
      const id = op.operationId;
      if (typeof id !== 'string' || id === '') {
        const list = ids.get('<empty>') ?? [];
        list.push(`${m.toUpperCase()} ${path}`);
        ids.set('<empty>', list);
        continue;
      }
      const list = ids.get(id) ?? [];
      list.push(`${m.toUpperCase()} ${path}`);
      ids.set(id, list);
    }
  }
  return { ops, ids };
}

function check(specPath) {
  const { ops, ids } = collect(specPath);
  const bad = [...ids.entries()].filter(([id, list]) => id === '<empty>' || list.length > 1);
  if (bad.length === 0) {
    console.log(`✅ PASS: ${ops} 个 operation 的 operationId 全局唯一（${ids.size} 个 id）`);
    return 0;
  }
  const groups = bad.reduce((n, [, l]) => n + l.length, 0);
  console.error(`❌ FAIL: ${bad.length} 组 operationId 重名，涉及 ${groups} 个 operation`);
  for (const [id, list] of bad.slice(0, 20)) {
    console.error(`  - ${id === '<empty>' ? '(空 operationId)' : id}`);
    for (const loc of list) console.error(`      ${loc}`);
  }
  if (bad.length > 20) console.error(`  … 另有 ${bad.length - 20} 组未展开`);
  console.error('修复：在仓库根跑 `cargo run -p topems-server --bin openapi-gen -- --refresh-meta`');
  console.error('      重生成 docs/api/openapi.json（生成器默认对重名 id 做路径派生去重）。');
  return 1;
}

/**
 * 自证（--selftest）：用临时 fixture 走真实读文件/判定/退出码路径，
 * 覆盖「唯一放行」「重名置红」「空 id 置红」三种判据。
 */
function selftest() {
  const dir = join(tmpdir(), `opid-selftest-${process.pid}`);
  mkdirSync(dir, { recursive: true });
  const ok = join(dir, 'ok.json');
  writeFileSync(
    ok,
    JSON.stringify({
      paths: {
        '/api/a': { get: { operationId: 'a_get' } },
        '/api/b': { post: { operationId: 'b_post' } },
      },
    }),
  );
  const dup = join(dir, 'dup.json');
  writeFileSync(
    dup,
    JSON.stringify({
      paths: {
        '/api/a': { post: { operationId: 'classify' } },
        '/api/b': { post: { operationId: 'classify' } },
      },
    }),
  );
  const empty = join(dir, 'empty.json');
  writeFileSync(
    empty,
    JSON.stringify({ paths: { '/api/a': { get: { summary: 'x' } } } }),
  );

  const cases = [
    ['唯一 id 放行', ok, 0],
    ['重名置红', dup, 1],
    ['空 id 置红', empty, 1],
  ];
  let failed = 0;
  try {
    for (const [name, file, expect] of cases) {
      let code = 0;
      try {
        execFileSync(process.execPath, [process.argv[1], '--spec', file], { stdio: 'pipe' });
      } catch (e) {
        code = e.status ?? 1;
      }
      const pass = code === expect;
      if (!pass) failed += 1;
      console.log(`${pass ? '✅' : '❌'} selftest: ${name}（实际退出 ${code}，期望 ${expect}）`);
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  return failed === 0 ? 0 : 1;
}

if (process.argv.includes('--selftest')) process.exit(selftest());
process.exit(check(arg('--spec', 'docs/api/openapi.json')));
