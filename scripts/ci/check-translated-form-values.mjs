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
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

// 自证用：允许把扫描根目录指向临时 fixture（默认就是仓库根）
const ROOT = process.env.TF_SELFTEST_ROOT || process.cwd();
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

function scanForward(root) {
const hits = [];
for (const dir of SCAN_DIRS) {
  for (const file of walk(path.join(root, dir))) {
    const text = fs.readFileSync(file, 'utf8');
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i += 1) {
      PATTERN.lastIndex = 0;
      const m = PATTERN.exec(lines[i]);
      if (m) hits.push({ file: path.relative(root, file), line: i + 1, key: m[1] });
    }
  }
}

return hits;
}


/**
 * 自证（--selftest）：临时 fixture 里放 1 处 MenuItem 译名当值，验证三条判据
 * ——基线覆盖时放行、基线为空时报新增、基线出现僵尸条目时报过期。
 */
function selftest() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tf-selftest-'));
  const rel = 'apps/web/src/a.tsx';
  const baseline = path.join(dir, 'scripts/ci/data/translated-form-values-baseline.json');
  fs.mkdirSync(path.join(dir, 'apps/web/src'), { recursive: true });
  fs.mkdirSync(path.join(dir, 'scripts/ci/data'), { recursive: true });
  fs.writeFileSync(path.join(dir, rel), "<MenuItem value={t('k.one')}>x</MenuItem>\n");
  const run = (entries) => {
    fs.writeFileSync(baseline, JSON.stringify({ entries }));
    const r = spawnSync(process.execPath, [process.argv[1]], {
      env: { ...process.env, TF_SELFTEST_ROOT: dir },
      encoding: 'utf8',
    });
    return r.status;
  };
  const cases = [
    ['基线覆盖放行', [{ file: rel, key: 'k.one' }], 0],
    ['新增译名置红', [], 1],
    ['僵尸基线条目置红', [{ file: rel, key: 'k.one' }, { file: rel, key: 'k.gone' }], 1],
  ];
  let failed = 0;
  try {
    for (const [name, entries, expect] of cases) {
      const got = run(entries);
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

const hits = scanForward(ROOT);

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
