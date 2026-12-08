#!/usr/bin/env node
/**
 * Schema 选项「译名当值」棘轮守卫。
 *
 * 病灶同上一个 check-translated-form-values：`{ value: i18n.t('key'), label: ... }`
 * 这类 schema 里的静态选项，提交出去的是翻译后的文本而不是码值。
 * 命令行组件已经被上一个守卫盯住（基线已清零），但 schema DSL 里还存着一大批，
 * 逐个核对后端码值之前不能盲改，所以这里用**总数棘轮**：
 *   - 总数不得超过基线（新增即红）；
 *   - 总数下降后基线必须同步下调（防僵尸额度）；
 * 每次 CI 都会把当前总数打进日志，欠账是可见的，不是「已修复」。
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

const perFile = new Map();
for (const dir of SCAN_DIRS) {
  for (const file of walk(path.join(ROOT, dir))) {
    const text = fs.readFileSync(file, 'utf8');
    PATTERN.lastIndex = 0;
    let m;
    let count = 0;
    while ((m = PATTERN.exec(text)) !== null) count += 1;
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
