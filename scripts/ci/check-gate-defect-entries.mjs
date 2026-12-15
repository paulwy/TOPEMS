#!/usr/bin/env node
// ─────────────────────────────────────────────────────────────────────────────
// [Gate K-ENTRY] K 缺陷登记结构门禁
//
// 背景：`docs/database/known-gate-defects.md` 单文件追加，一晚之内让 #1598 因
// main 合入 K65/K67/K68 被顶 dirty 两次，同段两侧新增还会并出重复标题
// （K63 与 K66 并存）。改成一条一文件后，不同 PR 不再动同一文件。
//
// 新约定（docs/database/known-gate-defects/README.md）：
//   - 历史文件 known-gate-defects.md 冻结（外部有 #L118-L134 行锚），只作归档；
//   - 新条目写 docs/database/known-gate-defects/K<n>-<slug>.md，一条一文件。
//
// 本门禁只判结构，不判内容对错：
//   1. 文件名严格 `K<数字>-<短横线英文 slug>.md`
//   2. 目录内编号不重复
//   3. 编号不撞历史归档里的 `## K<数字>`（否则同一编号两处说法）
//   4. 每条必须有 `- **状态**：OPEN|RESOLVED|MITIGATED` 与 `- **登记日期**：YYYY-MM-DD`
//
// 用法：
//   node scripts/ci/check-gate-defect-entries.mjs --check      # 门禁（默认）
//   node scripts/ci/check-gate-defect-entries.mjs --next       # 打印下一个可用编号
//   node scripts/ci/check-gate-defect-entries.mjs --selftest   # 自证（判红 + 判绿）
// ─────────────────────────────────────────────────────────────────────────────

import { readdirSync, readFileSync, mkdtempSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const LEGACY = join(ROOT, 'docs/database/known-gate-defects.md');
const DIR = join(ROOT, 'docs/database/known-gate-defects');

const NAME_RE = /^K(\d+)-[a-z0-9]+(?:-[a-z0-9]+)*\.md$/;
const STATUS_RE = /^\s*(?:[-*]\s*)?\*\*状态\*\*\s*[：:]\s*(OPEN|RESOLVED|MITIGATED)\s*$/m;
const DATE_RE = /^\s*(?:[-*]\s*)?\*\*登记日期\*\*\s*[：:]\s*\d{4}-\d{2}-\d{2}\s*$/m;
const IGNORE = new Set(['README.md', '_TEMPLATE.md']);

const num = (n) => Number(n);

function legacyNumbers(legacyPath) {
  let text = '';
  try {
    text = readFileSync(legacyPath, 'utf8');
  } catch {
    return []; // 归档文件不存在（或已迁走）不算错，编号空间从目录重算
  }
  const out = [];
  for (const line of text.split('\n')) {
    const m = /^##\s*K(\d+)\b/.exec(line);
    if (m) out.push(num(m[1]));
  }
  return out;
}

// 纯函数：给定「目录文件列表 + 内容读取器 + 历史编号」，返回问题列表
export function inspect({ names, read, legacy }) {
  const errors = [];
  const seen = new Map();
  const legacySet = new Set(legacy.map(num));

  for (const name of names) {
    if (IGNORE.has(name) || !name.endsWith('.md')) continue;
    const m = NAME_RE.exec(name);
    if (!m) {
      errors.push(`${name}: 文件名不合规，应为 K<编号>-<短横线英文 slug>.md`);
      continue;
    }
    const k = num(m[1]);
    if (seen.has(k)) errors.push(`${name}: 编号 K${k} 与 ${seen.get(k)} 重复`);
    else seen.set(k, name);

    if (legacySet.has(k)) {
      errors.push(`${name}: 编号 K${k} 已存在于历史归档 known-gate-defects.md，换一个未用编号（--next 可查）`);
    }

    const body = read(name);
    if (body === null) {
      errors.push(`${name}: 读不到内容`);
      continue;
    }
    if (!STATUS_RE.test(body)) {
      errors.push(`${name}: 缺状态行（应为 “- **状态**：OPEN|RESOLVED|MITIGATED”）`);
    }
    if (!DATE_RE.test(body)) {
      errors.push(`${name}: 缺登记日期（应为 “- **登记日期**：YYYY-MM-DD”）`);
    }
  }
  return errors;
}

function collect() {
  let names = [];
  try {
    names = readdirSync(DIR);
  } catch {
    names = [];
  }
  const read = (name) => {
    try {
      return readFileSync(join(DIR, name), 'utf8');
    } catch {
      return null;
    }
  };
  return { names, read, legacy: legacyNumbers(LEGACY) };
}

function check() {
  const { names, read, legacy } = collect();
  const errors = inspect({ names, read, legacy });
  const count = names.filter((n) => NAME_RE.test(n)).length;
  if (errors.length) {
    console.error('❌ K 登记条目结构不合规：');
    for (const e of errors) console.error(`  - ${e}`);
    return 1;
  }
  console.log(`✅ K 登记条目结构合规（目录 ${count} 条，历史归档 ${legacy.length} 条）`);
  return 0;
}

function next() {
  const { legacy } = collect();
  const used = new Set(legacy);
  try {
    for (const n of readdirSync(DIR)) {
      const m = NAME_RE.exec(n);
      if (m) used.add(num(m[1]));
    }
  } catch {
    /* 目录不存在 = 没有条目 */
  }
  // 取「已用最大值 + 1」而不是最小空位：K1–K5 这类空号是历史缺号，
  // 复用它们会让老文档里「K6 之前没有条目」的叙述变成谎言。
  let max = 0;
  for (const k of used) if (k > max) max = k;
  console.log(`K${max + 1}`);
  return 0;
}

function selftest() {
  console.log('── selftest：K 登记条目结构（判绿 + 判红）');
  const tmp = mkdtempSync(join(tmpdir(), 'k-entry-'));
  const dir = join(tmp, 'known-gate-defects');
  mkdirSync(dir);
  const legacyPath = join(tmp, 'legacy.md');
  writeFileSync(legacyPath, '# 归档\n\n## K1 老条目\n\n## K68 新条目\n');

  const good = '# K69 x — OPEN（2026-12-13 登记）\n\n- **状态**：OPEN\n- **登记日期**：2026-12-13\n';
  const cases = [];
  const run = (label, files, expectFail) => {
    for (const f of readdirSync(dir)) rmSync(join(dir, f));
    for (const [name, body] of Object.entries(files)) writeFileSync(join(dir, name), body);
    const read = (name) => {
      try {
        return readFileSync(join(dir, name), 'utf8');
      } catch {
        return null;
      }
    };
    const errors = inspect({
      names: readdirSync(dir),
      read,
      legacy: legacyNumbers(legacyPath),
    });
    const ok = expectFail ? errors.length > 0 : errors.length === 0;
    cases.push({ label, ok, detail: errors.join(' | ') });
  };

  run('合规条目通过', { 'K69-ok-entry.md': good }, false);
  run('两条不同编号通过', { 'K69-a.md': good, 'K70-b-b.md': good.replace('K69', 'K70') }, false);
  run('README/模板忽略', { 'README.md': 'x', '_TEMPLATE.md': 'y' }, false);
  run('重号判红', { 'K69-a.md': good, 'K69-b.md': good }, true);
  run('撞历史归档编号判红', { 'K68-dup.md': good }, true);
  run('文件名不合规判红', { 'k69-bad.md': good }, true);
  run('缺状态行判红', { 'K71-nostatus.md': '# K71 x\n\n- **登记日期**：2026-12-13\n' }, true);
  run('缺登记日期判红', { 'K72-nodate.md': '# K72 x\n\n- **状态**：OPEN\n' }, true);
  run('状态值非法判红', { 'K73-badstatus.md': good.replaceAll('OPEN', 'OPENISH') }, true);

  rmSync(tmp, { recursive: true, force: true });

  let fails = 0;
  for (const c of cases) {
    if (c.ok) {
      console.log(`  ✅ ${c.label}`);
    } else {
      fails += 1;
      console.error(`  ❌ ${c.label}${c.detail ? `：${c.detail}` : ''}`);
    }
  }
  if (fails) {
    console.error(`❌ selftest 失败 ${fails}/${cases.length}`);
    return 1;
  }
  console.log(`✅ selftest 通过 ${cases.length}/${cases.length}（判绿 3、判红 6）`);
  return 0;
}

const mode = process.argv[2] ?? '--check';
const handlers = { '--check': check, '--next': next, '--selftest': selftest };
const handler = handlers[mode];
if (!handler) {
  console.error(`未知参数 ${mode}；可用：--check / --next / --selftest`);
  process.exit(2);
}
process.exit(handler());