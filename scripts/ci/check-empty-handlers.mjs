#!/usr/bin/env node
/**
 * Gate · 前端空实现处理器（「按钮点了没反应」）
 * =============================================================================
 * 背景（2026-12-08）：qms 检验单详情页的 FSM 按钮、mobile 任务列表的右滑删除
 * 都是 `onClick: () => {}` / `handleAction = (...) => { void targetStatus; }`
 * 这类空实现 —— api 层方法一直存在，页面把方法接到按钮上这一步漏了。
 * 绑定池（scripts/rebuild-to-bind-pool.py）扫不出来：它认的是「前端 api 有没有
 * 这个路径+方法的调用」，方法在就算已绑。所以这类缺陷需要独立门禁。
 *
 * 判定规则（只判前端源码 apps/web/src，排除测试/故事/demo/mock）：
 *   1. empty-handler-prop    onXxx={ () => {} }（含 onClick/onChange/onSubmit 等）
 *   2. empty-handler-item    onXxx: () => {}（SwipeAction / MenuItem / toolbar 配置项）
 *   3. empty-handler-const   const handleXxx = (args) => {}（空函数定义）
 *   4. void-param-stub       函数体里只有 `void x;` 的占位实现
 *                            （如 `handleAction = (targetStatus) => { void targetStatus; }`）
 *
 * 用法：
 *   node scripts/ci/check-empty-handlers.mjs                  # 全量报告，不失败
 *   node scripts/ci/check-empty-handlers.mjs --gate           # 有任何非基线命中即失败
 *   node scripts/ci/check-empty-handlers.mjs --changed-only   # CI：只拦本次提交新增
 *   node scripts/ci/check-empty-handlers.mjs --write-baseline # 登记现存命中（棘轮基线）
 *   node scripts/ci/check-empty-handlers.mjs --selftest       # 自检判定规则
 *   node scripts/ci/check-empty-handlers.mjs --roots=apps/web/src
 * =============================================================================
 */

import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..', '..');
const BASELINE_FILE = path.join(HERE, 'empty-handlers-baseline.json');

const args = process.argv.slice(2);
const hasFlag = (f) => args.includes(f);
const getOpt = (name, dflt) => {
  const hit = args.find((a) => a.startsWith(`--${name}=`));
  return hit ? hit.slice(name.length + 3) : dflt;
};

const GATE = hasFlag('--gate') || hasFlag('--strict') || hasFlag('--changed-only');
const CHANGED_ONLY = hasFlag('--changed-only');
const WRITE_BASELINE = hasFlag('--write-baseline');
const SELFTEST = hasFlag('--selftest');
const BASE_REF = getOpt('base', 'origin/main');
const ROOTS = getOpt('roots', 'apps/web/src')
  .split(',')
  .map((s) => s.trim())
  .filter(Boolean);

// 排除：测试、故事、快照、demo 演示页、mock 数据
const EXCLUDE_PATH = [
  /__tests__\//,
  /__mocks__\//,
  /\.test\./,
  /\.spec\./,
  /\.stories\./,
  /\/mock[A-Z]?[^/]*\.(ts|tsx)$/,
  /\/mockData\.(ts|tsx)$/,
  /\/RedesignDemo\.(tsx|ts)$/,
  /\/(?:mock|fixtures|test-utils)\//,
];

// 规则：每条只描述「一个可执行的点击/回调行为被掏空」
const RULES = [
  {
    id: 'empty-handler-prop',
    // onXxx={ () => {} } / onXxx={() => {}}，允许中间有空白
    re: /on[A-Z][A-Za-z]*\s*=\s*\{\s*\(\)\s*(?::\s*[^=)]+)?=>\s*\{\s*\}\s*\}/g,
  },
  {
    id: 'empty-handler-item',
    // onXxx: () => {},（SwipeAction / MenuItem / toolbar 配置对象）
    re: /on[A-Z][A-Za-z]*\s*:\s*\(\)\s*(?::\s*[^=]+)?=>\s*\{\s*\}\s*,?/g,
  },
  {
    id: 'empty-handler-const',
    // const handleXxx = (...) => {}（空函数定义）
    re: /const\s+(handle[A-Za-z]+)\s*=\s*\([^)]*\)\s*(?::\s*[^=]+)?=>\s*\{\s*\}/g,
  },
  {
    id: 'void-param-stub',
    // 函数体只有 void x; 的占位实现（可跨多行）
    re: /=>\s*\{\s*((?:void\s+[A-Za-z_$][\w$]*\s*;[ \t\r\n]*)+)\}/g,
  },
];

function relOf(file) {
  return path.relative(ROOT, file).split(path.sep).join('/');
}

function collectSources(dir, out) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (['node_modules', '.git', 'dist', 'build', 'coverage'].includes(entry.name)) continue;
      collectSources(p, out);
    } else if (entry.name.endsWith('.tsx') || entry.name.endsWith('.ts')) {
      out.push(p);
    }
  }
  return out;
}

function shouldSkip(file) {
  const rel = relOf(file);
  return EXCLUDE_PATH.some((re) => re.test(rel));
}

function lineOf(src, pos) {
  return src.slice(0, pos).split('\n').length;
}

/** 指纹：文件 + 规则 + 命中文本 + 前后各 30 字符上下文（不含行号，重排代码不至于整片翻基线） */
function fingerprint(file, rule, hit, ctx) {
  const norm = `${relOf(file)}|${rule}|${hit.replace(/\s+/g, ' ').trim()}|${ctx.replace(/\s+/g, ' ').trim()}`;
  return crypto.createHash('sha1').update(norm).digest('hex').slice(0, 16);
}

/** 单文件扫描 → 命中列表（导出便于自检） */
export function scanSource(src, file = '<mem>') {
  const out = [];
  for (const rule of RULES) {
    rule.re.lastIndex = 0;
    let m;
    while ((m = rule.re.exec(src)) !== null) {
      const start = m.index;
      const end = m.index + m[0].length;
      const ctx = src.slice(Math.max(0, start - 30), Math.min(src.length, end + 30));
      const hit = m[0];
      out.push({
        file: relOf(file),
        line: lineOf(src, start),
        rule: rule.id,
        hit: hit.replace(/\s+/g, ' ').trim(),
        fp: fingerprint(file, rule.id, hit, ctx),
      });
    }
  }
  return out;
}

function changedFiles() {
  try {
    const names = execSync(`git diff --name-only ${BASE_REF}...HEAD`, {
      cwd: ROOT,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    })
      .split('\n')
      .filter(Boolean);
    return new Set(names.map((n) => n.replace(/\\/g, '/')));
  } catch {
    return null; // 拿不到 diff 时退回全量判定
  }
}

function loadBaseline() {
  if (!fs.existsSync(BASELINE_FILE)) return { entries: [] };
  try {
    return JSON.parse(fs.readFileSync(BASELINE_FILE, 'utf8'));
  } catch (e) {
    console.error(`baseline 解析失败，按空基线处理: ${e.message}`);
    return { entries: [] };
  }
}

function selftest() {
  const cases = [
    {
      name: '空 onClick prop 命中',
      src: `const A = () => <Button onClick={() => {}}>x</Button>;`,
      expect: ['empty-handler-prop'],
    },
    {
      name: '带返回类型的空 prop 命中',
      src: `const A = () => <Button onClick={(): void => {}}>x</Button>;`,
      expect: ['empty-handler-prop'],
    },
    {
      name: '空 SwipeAction item 命中',
      src: `const acts = [{ id: 'del', onClick: () => {}, label: 'x' }];`,
      expect: ['empty-handler-item'],
    },
    {
      name: '空 handle 定义命中',
      src: `const handleDelete = (id: string) => {};`,
      expect: ['empty-handler-const'],
    },
    {
      name: 'void 参数占位命中（跨行）',
      src: `const handleAction = (a: string, b: boolean) => {\n  void a;\n  void b;\n};`,
      expect: ['void-param-stub'],
    },
    {
      name: '正常实现不命中',
      src: `const handleSave = async () => { await api.save(); };`,
      expect: [],
    },
    {
      name: 'void 调用正常写法不命误判',
      src: `const handle = () => { void doSomething(); };`,
      expect: [],
    },
    {
      name: '空字符串 onClick 不命中',
      src: `const A = () => <Button onClick={() => { console.log(1); }}>x</Button>;`,
      expect: [],
    },
  ];
  let failed = 0;
  for (const c of cases) {
    const got = scanSource(c.src, '<selftest>');
    const ids = new Set(got.map((h) => h.rule));
    const ok = c.expect.every((id) => ids.has(id)) && ids.size === c.expect.length;
    if (!ok) {
      failed += 1;
      console.error(`  ✗ ${c.name}: 期望 ${JSON.stringify(c.expect)}，实际 ${JSON.stringify([...ids])}`);
    } else {
      console.log(`  ✓ ${c.name}`);
    }
  }
  if (failed > 0) {
    console.error(`selftest failed: ${failed}/${cases.length}`);
    process.exit(1);
  }
  console.log(`selftest passed: ${cases.length}/${cases.length}`);
  process.exit(0);
}

function main() {
  if (SELFTEST) selftest();

  const changed = CHANGED_ONLY ? changedFiles() : null;
  const files = [];
  for (const r of ROOTS) collectSources(path.join(ROOT, r), files);

  const hits = [];
  for (const f of files) {
    if (shouldSkip(f)) continue;
    const rel = relOf(f);
    if (changed && !changed.has(rel)) continue;
    const src = fs.readFileSync(f, 'utf8');
    hits.push(...scanSource(src, f));
  }

  if (WRITE_BASELINE) {
    const payload = {
      $comment:
        '前端空实现处理器棘轮基线（check-empty-handlers.mjs）。只允许下降：新增命中必须修掉或说明后显式更新本文件。',
      generated_at: new Date().toISOString().slice(0, 10),
      total: hits.length,
      entries: hits
        .map((h) => ({ fp: h.fp, file: h.file, rule: h.rule, hit: h.hit }))
        .sort((a, b) => (a.file + a.fp).localeCompare(b.file + b.fp)),
    };
    fs.writeFileSync(BASELINE_FILE, `${JSON.stringify(payload, null, 2)}\n`);
    console.log(`baseline written: ${hits.length} hits -> ${path.relative(ROOT, BASELINE_FILE)}`);
    return;
  }

  const baseline = loadBaseline();
  const known = new Set((baseline.entries || []).map((e) => e.fp));
  const fresh = hits.filter((h) => !known.has(h.fp));

  const byRule = hits.reduce((acc, h) => {
    acc[h.rule] = (acc[h.rule] || 0) + 1;
    return acc;
  }, {});

  console.log(
    `empty-handlers: scanned ${files.length} files, hits ${hits.length}` +
      (baseline.total !== undefined ? ` (baseline ${baseline.total})` : '') +
      ` | ${Object.entries(byRule)
        .map(([k, v]) => `${k}=${v}`)
        .join(' ')}`
  );

  if (fresh.length > 0) {
    console.log(`new hits (not in baseline): ${fresh.length}`);
    for (const h of fresh.slice(0, 40)) {
      console.log(`  ${h.file}:${h.line} [${h.rule}] ${h.hit}`);
    }
    if (fresh.length > 40) console.log(`  ... 还有 ${fresh.length - 40} 条`);
  }

  if (GATE && fresh.length > 0) {
    console.error('FAIL: 出现新的空实现处理器（要么接上真实调用，要么说明理由后更新基线）');
    process.exit(1);
  }
  if (GATE) console.log('PASS: 无新增空实现处理器');
}

main();
