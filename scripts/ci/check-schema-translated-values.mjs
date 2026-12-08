#!/usr/bin/env node
/**
 * Schema 选项「译名当值」棘轮守卫。
 *
 * 病灶同上一个 check-translated-form-values：`{ value: i18n.t('key'), label: ... }`
 * 这类 schema 里的静态选项，提交出去的是翻译后的文本而不是码值。
 * 命令行组件已经被上一个守卫盯住（基线已清零），但 schema DSL 里还存着一大批，
 * 逐个核对后端码值之前不能盲改，所以这里用**总数棘轮**：
 *   - 总数不得超过基线（新增即红）；
 *   - 总数下降后基线必须同步下调（防僵尸额度）。
 * 每次 CI 都会把当前总数打进日志，欠账是可见的，不是「已修复」。
 *
 * 用法：
 *   node scripts/ci/check-schema-translated-values.mjs             # 与额度比对
 *   node scripts/ci/check-schema-translated-values.mjs --selftest  # 自证判定规则（Gate ST）
 */
import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const BASELINE = 'scripts/ci/data/schema-translated-values-baseline.json';
const SCAN_DIRS = ['apps/web/src/schemas'];
const PATTERN = /\bvalue:\s*(?:i18n\.t|t)\(\s*'([^']+)'/g;

function walk(dir) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      if (ent.name === '__tests__' || ent.name === 'node_modules') continue;
      out.push(...walk(p));
    } else if (ent.name.endsWith('.ts') || ent.name.endsWith('.tsx')) out.push(p);
  }
  return out;
}

// 纯函数：给一段源码，返回「译名当值」的处数与命中的 i18n key 列表
function countSource(text) {
  const keys = [];
  PATTERN.lastIndex = 0;
  let m;
  while ((m = PATTERN.exec(text)) !== null) keys.push(m[1]);
  return keys;
}

function runSelftest() {
  const bad1 = `export const OPTIONS = [{ value: i18n.t('asset.type'), label: i18n.t('asset.type') }];`;
  const bad2 = `export const OPTIONS = [{ value: t('status.pending'), label: t('status.pending') }];`;
  const bad3 = `export const OPTIONS = [{ value: i18n.t('a.b') }, { value: t('c.d') }];`;
  const good1 = `export const OPTIONS = [{ value: row.code, label: t('asset.type') }];`;
  const good2 = `export const OPTIONS = [{ value: 'fixed', label: t('asset.fixed') }];`;

  const cases = [
    ['i18n.t() 当 value', bad1, 1],
    ['t() 当 value', bad2, 1],
    ['同段两处', bad3, 2],
    ['码值 + 译文 label', good1, 0],
    ['字面码值 + 译文 label', good2, 0],
  ];

  let ok = true;
  let passed = 0;
  for (const [name, src, want] of cases) {
    const got = countSource(src).length;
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

const perFile = new Map();
for (const dir of SCAN_DIRS) {
  for (const file of walk(path.join(ROOT, dir))) {
    const count = countSource(fs.readFileSync(file, 'utf8')).length;
    if (count) perFile.set(path.relative(ROOT, file), count);
  }
}
const total = [...perFile.values()].reduce((a, b) => a + b, 0);

const basePath = path.join(ROOT, BASELINE);
const base = fs.existsSync(basePath) ? JSON.parse(fs.readFileSync(basePath, 'utf8')) : { total: 0 };
const allowed = Number(base.total ?? 0);

console.log(`schema 译名当值棘轮：当前 ${total} 处，额度 ${allowed} 条（${perFile.size} 个文件）`);
const top = [...perFile.entries()].sort((a, b) => b[1] - a[1]).slice(0, 5);
for (const [f, n] of top) console.log(`  · ${f} — ${n}`);

if (total > allowed) {
  console.error(`\nFAIL：schema 静态选项新增 ${total - allowed} 处「译名当值」。请改用码值 + 单独取 label。`);
  process.exit(1);
}
if (total < allowed) {
  console.error(`\nFAIL：欠账已下降 ${allowed - total} 处，请把 ${BASELINE} 的 total 下调到 ${total}，不要留僵尸额度。`);
  process.exit(1);
}
console.log('PASS：与额度一致，无新增。');
