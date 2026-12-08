#!/usr/bin/env node
/**
 * 直译名当表单值的守卫。
 *
 * 病灶：`<MenuItem value={t('some.key')}>` —— 下拉框提交出去的是**翻译后的文本**，
 * 不是码值。中文环境落库就是中文；英文环境落库就是英文；切语言后历史数据全部对不上。
 * 已收口的 invoice_type、SCM 责任人都是这一类的教训。
 *
 * 本脚本只做一件事：把这类写法数出来，和基线比对。
 * - 基线内的存量允许继续存在（逐条有说明），但不得新增；
 * - 存量条目在代码里消失后，基线必须同步删除，否则报 stale。
 *
 * 用法：
 *   node scripts/ci/check-translated-form-values.mjs             # 与基线比对
 *   node scripts/ci/check-translated-form-values.mjs --selftest  # 自证判定规则（Gate ST）
 */
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const BASELINE = 'scripts/ci/data/translated-form-values-baseline.json';
const SCAN_DIRS = ['apps/web/src'];
const PATTERN = /MenuItem\s+value=\{(?:i18n\.t|t)\(\s*'([^']+)'\s*\)/g;

function walk(dir) {
  const out = [];
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      if (ent.name === '__tests__' || ent.name === 'node_modules') continue;
      out.push(...walk(p));
    } else if (ent.name.endsWith('.tsx')) out.push(p);
  }
  return out;
}

// 纯函数：给一段源码，返回命中（file 用相对路径，便于自证与报告复用同一判定）
function scanSource(rel, text) {
  const hits = [];
  const lines = text.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    PATTERN.lastIndex = 0;
    const m = PATTERN.exec(lines[i]);
    if (m) hits.push({ file: rel, line: i + 1, key: m[1] });
  }
  return hits;
}

function runSelftest() {
  const bad1 = `<MenuItem value={t('invoice.type')}>工业</MenuItem>`;
  const bad2 = `<MenuItem value={i18n.t('goods.type')}>商品</MenuItem>`;
  const good1 = `<MenuItem value={row.code}>{t('invoice.type.' + row.code)}</MenuItem>`;
  const good2 = `<MenuItem value="fixed_asset" label={t('asset.type.fixed')} />`;
  const good3 = `<MenuItem label={t('x')} value={row.code} />`;

  const cases = [
    ['t() 当 value', bad1, 1],
    ['i18n.t() 当 value', bad2, 1],
    ['码值当 value + 译文拼 label', good1, 0],
    ['字面码值当 value', good2, 0],
    ['label 用译文、value 用码值', good3, 0],
  ];

  let ok = true;
  let passed = 0;
  for (const [name, src, want] of cases) {
    const got = scanSource('__selftest__/x.tsx', src).length;
    const pass = got === want;
    if (pass) passed += 1;
    ok = ok && pass;
    console.log(`${pass ? 'PASS' : 'FAIL'}  ${name}  want=${want} got=${got}`);
  }
  console.log(`selftest passed: ${passed}/${cases.length}`);
  console.log(ok ? 'SELFTEST_OK' : 'SELFTEST_FAIL');
  return ok ? 0 : 1;
}

if (process.argv.includes('--selftest')) process.exit(runSelftest());

const hits = [];
for (const dir of SCAN_DIRS) {
  for (const file of walk(path.join(ROOT, dir))) {
    hits.push(...scanSource(path.relative(ROOT, file), fs.readFileSync(file, 'utf8')));
  }
}

const base = fs.existsSync(path.join(ROOT, BASELINE))
  ? JSON.parse(fs.readFileSync(path.join(ROOT, BASELINE), 'utf8'))
  : { entries: [] };
const baseIds = new Set(base.entries.map((e) => `${e.file}|${e.key}`));
const hitIds = new Set(hits.map((h) => `${h.file}|${h.key}`));

const added = [...hitIds].filter((id) => !baseIds.has(id));
const stale = [...baseIds].filter((id) => !hitIds.has(id));

console.log(`译名当取值守卫：命中 ${hits.length} 处，基线 ${base.entries.length} 条`);
for (const h of hits) {
  if (added.includes(`${h.file}|${h.key}`)) console.log(`  + ${h.file}:${h.line} → ${h.key}`);
}
if (stale.length) {
  console.log(`  ! 基线过期（代码里已不存在，请删除基线条目）：${stale.join(', ')}`);
}
if (added.length) {
  console.error(`\nFAIL：新增 ${added.length} 处把翻译名当表单值，请改用码值 + 单独取 label。`);
  process.exit(1);
}
if (stale.length) {
  console.error('\nFAIL：基线存在过期条目，请同步清理基线。');
  process.exit(1);
}
console.log('PASS：没有新增，基线无过期条目。');
