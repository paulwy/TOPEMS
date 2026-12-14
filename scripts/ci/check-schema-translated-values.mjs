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
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

// 自证用：允许把扫描根目录指向临时 fixture（默认就是仓库根）
const ROOT = process.env.TSV_SELFTEST_ROOT || process.cwd();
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

function scanSchema(root) {
  const perFile = new Map();
  for (const dir of SCAN_DIRS) {
  for (const file of walk(path.join(root, dir))) {
    const text = fs.readFileSync(file, 'utf8');
    PATTERN.lastIndex = 0;
    let m;
    let count = 0;
    while ((m = PATTERN.exec(text)) !== null) count += 1;
    if (count) perFile.set(path.relative(root, file), count);
  }
  }
  return perFile;
}

const perFile = scanSchema(ROOT);
const total = [...perFile.values()].reduce((a, b) => a + b, 0);


/**
 * 自证（--selftest）：临时 fixture 里放 2 处 schema 译名当值，验证三条判据
 * ——额度相等放行、超出额度置红、额度虚高（欠账已降但基线没跟）置红。
 */
function selftest() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tsv-selftest-'));
  const baseline = path.join(dir, 'scripts/ci/data/schema-translated-values-baseline.json');
  fs.mkdirSync(path.join(dir, 'apps/web/src/schemas'), { recursive: true });
  fs.mkdirSync(path.join(dir, 'scripts/ci/data'), { recursive: true });
  fs.writeFileSync(
    path.join(dir, 'apps/web/src/schemas/a.ts'),
    "export const A = [\n  { value: t('k.a'), label: 'A' },\n  { value: i18n.t('k.b'), label: 'B' },\n];\n",
  );
  const run = (totalAllowed) => {
    fs.writeFileSync(baseline, JSON.stringify({ total: totalAllowed }));
    const r = spawnSync(process.execPath, [process.argv[1]], {
      env: { ...process.env, TSV_SELFTEST_ROOT: dir },
      encoding: 'utf8',
    });
    return r.status;
  };
  const cases = [
    ['额度相等放行', 2, 0],
    ['超出额度置红', 1, 1],
    ['额度虚高置红', 3, 1],
  ];
  let failed = 0;
  try {
    for (const [name, allowed, expect] of cases) {
      const got = run(allowed);
      const ok = got === expect;
      if (!ok) failed += 1;
      console.log(`${ok ? '✅' : '❌'} selftest: ${name}（实际退出 ${got}，期望 ${expect}）`);
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  return failed === 0 ? 0 : 1;
}

if (process.argv.includes('--selftest')) process.exit(selftest());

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
