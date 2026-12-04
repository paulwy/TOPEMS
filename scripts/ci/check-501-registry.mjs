#!/usr/bin/env node
/**
 * 501 决策登记校验。
 *
 * 规则：svc/**\/*.rs 里每一处 ApiResponse::not_implemented 都必须在
 * docs/api/501-decisions.json 有对应条目（key = 文件#处理函数），
 * 且 decision 属于 补/降级/隐藏/保持 四选一。
 *
 * 用途：阻止新增"未实现但无人认领"的接口；决策变化必须改登记表。
 * 退出码：0 全部登记；1 有未登记或决策非法。
 */
import { readFileSync } from 'node:fs';
import { execSync } from 'node:child_process';
import path from 'node:path';

const ROOT = process.cwd();
const REGISTRY = 'docs/api/501-decisions.json';
const VALID = new Set(['补', '降级', '隐藏', '保持']);

function listFiles() {
  const out = execSync("find svc -name '*.rs' -type f", { cwd: ROOT, encoding: 'utf8' });
  return out
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean);
}

function scan() {
  const found = new Map();
  for (const file of listFiles()) {
    const lines = readFileSync(path.join(ROOT, file), 'utf8').split('\n');
    lines.forEach((line, idx) => {
      if (!line.includes('ApiResponse::not_implemented')) return;
      let handler = '';
      for (let j = idx; j >= Math.max(0, idx - 80); j -= 1) {
        const m = lines[j].match(/^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)/);
        if (m) {
          handler = m[1];
          break;
        }
      }
      const key = `${file}#${handler}`;
      found.set(key, (found.get(key) ?? 0) + 1);
    });
  }
  return found;
}

const registry = JSON.parse(readFileSync(path.join(ROOT, REGISTRY), 'utf8'));
const entries = new Map((registry.entries ?? []).map((e) => [e.key, e]));
const found = scan();

const errors = [];
for (const [key, count] of found) {
  const entry = entries.get(key);
  if (!entry) {
    errors.push(`未登记: ${key}（${count} 处）`);
    continue;
  }
  if (!VALID.has(entry.decision)) {
    errors.push(`决策非法: ${key} -> ${entry.decision}`);
  }
}
for (const key of entries.keys()) {
  if (!found.has(key)) errors.push(`登记过期: ${key}（代码中已无 501）`);
}

if (errors.length) {
  console.error('❌ 501 决策登记不一致：');
  for (const e of errors) console.error('  - ' + e);
  console.error(`\n修复：更新 ${REGISTRY} 后重跑 npm run check:stubs`);
  process.exit(1);
}

const summary = {};
for (const e of entries.values()) summary[e.decision] = (summary[e.decision] ?? 0) + 1;
console.log(
  `✅ 501 登记一致：${found.size} 个 handler，${[...found.values()].reduce((a, b) => a + b, 0)} 处调用`,
  JSON.stringify(summary)
);
