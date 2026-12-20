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
//   node scripts/ci/check-gate-defect-entries.mjs --check          # 门禁（默认）
//   node scripts/ci/check-gate-defect-entries.mjs --next           # 打印下一个可用编号
//   node scripts/ci/check-gate-defect-entries.mjs --new <slug>     # 按下一个可用编号建骨架
//   node scripts/ci/check-gate-defect-entries.mjs --selftest       # 自证（判红 + 判绿）
//
// `--new` 存在的原因：K72 被 #1946、#1598 分别占用过一次（目录里 K72 早就存在），
// 两次都是人手填号 + 只查在途 PR 造成的。建骨架时由脚本取号，人手就没有填错的机会。
// ─────────────────────────────────────────────────────────────────────────────

import {
  readdirSync,
  readFileSync,
  mkdtempSync,
  writeFileSync,
  mkdirSync,
  rmSync,
  existsSync,
} from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const LEGACY = join(ROOT, 'docs/database/known-gate-defects.md');
const DIR = join(ROOT, 'docs/database/known-gate-defects');
const TPL = join(DIR, '_TEMPLATE.md');

const NAME_RE = /^K(\d+)-[a-z0-9]+(?:-[a-z0-9]+)*\.md$/;
const SLUG_RE = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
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
  console.log(`K${nextNumber(listNames(DIR), legacy)}`);
  return 0;
}

function listNames(dir) {
  try {
    return readdirSync(dir);
  } catch {
    return [];
  }
}

// 纯函数：取「两边已用最大值 + 1」。不用最小空位：K1–K5 是历史缺号，
// 复用会让老文档「K6 之前没有条目」的叙述变成谎言。
export function nextNumber(names, legacy) {
  let max = 0;
  for (const k of legacy) if (num(k) > max) max = num(k);
  for (const n of names) {
    const m = NAME_RE.exec(n);
    if (m && num(m[1]) > max) max = num(m[1]);
  }
  return max + 1;
}

function todayShanghai() {
  return new Date().toLocaleDateString('en-CA', { timeZone: 'Asia/Shanghai' });
}

// 纯函数：按 _TEMPLATE.md 生成骨架，编号与日期都由脚本填，人不用手写号
export function renderEntry({ template, n, today }) {
  return template
    .replace('K<编号>', `K${n}`)
    .replaceAll('<OPEN|RESOLVED|MITIGATED>', 'OPEN')
    .replaceAll('<YYYY-MM-DD>', today);
}

export function isValidSlug(slug) {
  return typeof slug === 'string' && SLUG_RE.test(slug);
}

function newEntry(slug) {
  if (!isValidSlug(slug)) {
    console.error(`slug 不合规：${slug ?? '(空)'}；应为短横线英文，如 pnpm-store-per-instance`);
    return 2;
  }
  const { legacy } = collect();
  const names = listNames(DIR);
  const n = nextNumber(names, legacy);
  const target = `K${n}-${slug}.md`;

  const sameSlug = names.filter((x) => x.endsWith(`-${slug}.md`))[0];
  if (sameSlug) {
    console.error(`❌ 已有同 slug 条目 ${sameSlug}；一条缺陷只留一条文件，不要重复登记`);
    return 1;
  }
  if (existsSync(join(DIR, target))) {
    console.error(`❌ ${target} 已存在（并发占用？）`);
    return 1;
  }

  const body = renderEntry({
    template: readFileSync(TPL, 'utf8'),
    n,
    today: todayShanghai(),
  });
  writeFileSync(join(DIR, target), body);
  console.log(`✅ 已建 ${join('docs/database/known-gate-defects', target)}（K${n}）`);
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
    cases.push({ label, ok, detail: errors.join(' | '), expect: expectFail ? 'red' : 'green' });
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

  // --new：取号、slug 校验、生成物自洽（K72 被两次手填撞号的入口侧反证）
  const legacy = legacyNumbers(legacyPath);
  const eq = (label, actual, expect) =>
    cases.push({
      label,
      ok: actual === expect,
      detail: `期望 ${expect}，实得 ${actual}`,
      expect: expect === false ? 'red' : 'green',
    });

  eq('取号=两边最大值+1（归档 K68）', nextNumber([], legacy), 69);
  eq('取号含目录条目（K70 → 71）', nextNumber(['K70-a.md'], legacy), 71);
  eq('取号取最大不取空位（K70/K72 → 73）', nextNumber(['K70-a.md', 'K72-b.md'], legacy), 73);
  eq('取号忽略非条目文件', nextNumber(['README.md', '_TEMPLATE.md'], legacy), 69);
  eq('slug 合规', isValidSlug('pnpm-store-per-instance'), true);
  eq('slug 含空格拒绝', isValidSlug('pnpm store'), false);
  eq('slug 含大写拒绝', isValidSlug('PNPM-store'), false);
  eq('slug 为空拒绝', isValidSlug(''), false);

  const tpl = readFileSync(join(DIR, '_TEMPLATE.md'), 'utf8');
  const rendered = renderEntry({ template: tpl, n: 79, today: '2026-12-21' });
  cases.push({
    label: '--new 生成物结构合规（判绿）',
    ok: inspect({ names: ['K79-x.md'], read: () => rendered, legacy }).length === 0,
    detail: inspect({ names: ['K79-x.md'], read: () => rendered, legacy }).join(' | '),
    expect: 'green',
  });
  cases.push({
    label: '--new 生成物带编号与日期',
    ok: rendered.includes('K79') && rendered.includes('2026-12-21'),
    detail: 'renderEntry 未替换编号/日期',
    expect: 'green',
  });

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
  const green = cases.filter((c) => c.expect !== 'red').length;
  console.log(`✅ selftest 通过 ${cases.length}/${cases.length}（判绿 ${green}、判红 ${cases.length - green}）`);
  return 0;
}

const mode = process.argv[2] ?? '--check';
const handlers = {
  '--check': check,
  '--next': next,
  '--new': () => newEntry(process.argv[3]),
  '--selftest': selftest,
};
const handler = handlers[mode];
if (!handler) {
  console.error(`未知参数 ${mode}；可用：--check / --next / --new <slug> / --selftest`);
  process.exit(2);
}
process.exit(handler());