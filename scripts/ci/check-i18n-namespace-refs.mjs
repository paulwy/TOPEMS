#!/usr/bin/env node
/**
 * i18n 顶层命名空间引用门禁
 *
 * 问题：页面写 `i18n.t('dashboard.dash_overview')`，但语言包里根本没有 `dashboard` 这组键
 * （工作台旧写法就是 70 条 `dashboard.dash_*` 全部落空）。i18next 找不到就原样返回 key，
 * 用户看到的是 `dashboard.dash_overview` 这种裸键——比「翻译不准」严重得多，而且不会报错、
 * 不会进任何既有门禁（缺键门禁只查「EN 空值」，不查「整组命名空间不存在」）。
 *
 * 判据（只判「整组缺失」，因此零误报面）：
 *   - 语言包已存在的顶层前缀 = locales/<lang>/*.json 的文件名 + 各文件内扁平键的首段
 *     （同一文件内既可能写 `qms.x` 也可能写 `x`，两种都算存在）；
 *   - 代码里 `i18n.t('<字面量>')` 的首段若不在上述集合里 → 判红；
 *   - 不含点号的键（如 `save`）与带命名空间分隔符的键（如 `ns:key`）不判。
 *
 * 用法：
 *   node scripts/ci/check-i18n-namespace-refs.mjs
 *   node scripts/ci/check-i18n-namespace-refs.mjs --selftest
 *   node scripts/ci/check-i18n-namespace-refs.mjs --report
 *   node scripts/ci/check-i18n-namespace-refs.mjs --root <dir>
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(HERE, '..', '..');
const LOCALES_REL = 'apps/web/src/i18n/locales';
const SRC_REL = 'apps/web/src';
const KEY_RE = /i18n\.t\(\s*(?:'([a-z][\w.]*)'|"([a-z][\w.]*)"|`([a-z][\w.]*))/g;

function walk(dir, predicate, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === 'node_modules' || entry.name === '__tests__') continue;
      walk(full, predicate, out);
    } else if (predicate(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

function flatten(obj, prefix = '', out = []) {
  if (obj && typeof obj === 'object' && !Array.isArray(obj)) {
    for (const [key, value] of Object.entries(obj)) {
      flatten(value, prefix ? `${prefix}.${key}` : key, out);
    }
  } else if (prefix) {
    out.push(prefix);
  }
  return out;
}

function knownPrefixes(srcRoot) {
  const localesDir = path.join(srcRoot, 'i18n', 'locales');
  const prefixes = new Set();
  if (!fs.existsSync(localesDir)) return prefixes;
  const files = walk(localesDir, (name) => name.endsWith('.json'));
  for (const file of files) {
    const ns = path.basename(file, '.json');
    let parsed;
    try {
      parsed = JSON.parse(fs.readFileSync(file, 'utf8'));
    } catch {
      continue;
    }
    prefixes.add(ns);
    for (const key of flatten(parsed)) {
      const head = key.split('.')[0];
      if (head) prefixes.add(head);
    }
  }
  return prefixes;
}

function references(srcRoot) {
  const srcDir = path.join(srcRoot, 'components');
  const rootDir = path.join(srcRoot);
  const files = [
    ...walk(srcDir, (name) => /\.(ts|tsx)$/.test(name)),
    ...walk(path.join(rootDir, 'routes'), (name) => /\.(ts|tsx)$/.test(name)),
    ...walk(path.join(rootDir, 'schemas'), (name) => /\.(ts|tsx)$/.test(name)),
    ...walk(path.join(rootDir, 'lib'), (name) => /\.(ts|tsx)$/.test(name)),
  ];
  const refs = [];
  for (const file of files) {
    const source = fs.readFileSync(file, 'utf8');
    KEY_RE.lastIndex = 0;
    let match = KEY_RE.exec(source);
    while (match !== null) {
      const key = match[1] ?? match[2] ?? match[3];
      if (key && key.includes('.') && !key.includes(':')) {
        refs.push({ key, file: path.relative(srcRoot, file).split(path.sep).join('/') });
      }
      match = KEY_RE.exec(source);
    }
  }
  return refs;
}

function scan(srcRoot) {
  const prefixes = knownPrefixes(srcRoot);
  const bad = new Map();
  for (const { key, file } of references(srcRoot)) {
    const head = key.split('.')[0];
    if (prefixes.has(head)) continue;
    const id = `${head}（${key}）`;
    if (!bad.has(id)) bad.set(id, new Set());
    bad.get(id).add(file);
  }
  return { prefixes, bad };
}

function report(srcRoot) {
  const { prefixes, bad } = scan(srcRoot);
  console.log(`已知顶层命名空间 ${prefixes.size} 个；整组缺失的引用 ${bad.size} 处：`);
  for (const [id, files] of bad) {
    console.log(`  ${id}`);
    for (const f of files) console.log(`      ${f}`);
  }
  return 0;
}

function check(srcRoot) {
  const { prefixes, bad } = scan(srcRoot);
  if (bad.size === 0) {
    console.log(`✓ 引用的 i18n 顶层命名空间全部存在（已知 ${prefixes.size} 个）`);
    return 0;
  }
  console.error(`✗ ${bad.size} 处 i18n 引用落在不存在的顶层命名空间上（页面会直接显示原始 key）：`);
  for (const [id, files] of bad) {
    console.error(`  ${id}`);
    for (const f of files) console.error(`      ${f}`);
  }
  console.error('  处理：把文案补进已存在的命名空间（如 pages.*）并改引用，不要新增只给单页用的顶层命名空间。');
  return 1;
}

function withTempRoot(fn) {
  const base = process.env.TMPDIR || '/tmp';
  try {
    fs.accessSync(base, fs.constants.W_OK);
  } catch {
    console.error(`✗ 自证无法创建临时目录（${base} 不可写），换 TMPDIR 后重跑 --selftest`);
    process.exit(1);
  }
  const tmp = fs.mkdtempSync(path.join(base, 'i18n-ns-'));
  try {
    return fn(tmp);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

function fixture(root, localeKeys, code) {
  const zh = path.join(root, 'i18n', 'locales', 'zh');
  const en = path.join(root, 'i18n', 'locales', 'en');
  fs.mkdirSync(zh, { recursive: true });
  fs.mkdirSync(en, { recursive: true });
  fs.writeFileSync(path.join(zh, 'pages.json'), JSON.stringify(localeKeys.zh ?? localeKeys, null, 2));
  fs.writeFileSync(path.join(en, 'pages.json'), JSON.stringify(localeKeys.en ?? localeKeys, null, 2));
  const comp = path.join(root, 'components');
  fs.mkdirSync(comp, { recursive: true });
  fs.writeFileSync(path.join(comp, 'Fixture.tsx'), code);
}

function runSelftest() {
  const cases = [];
  const pass = (name, ok, detail = '') => cases.push({ name, ok, detail });

  // 1) 引用的命名空间存在（pages.*）→ 放行
  pass(
    '命名空间存在',
    withTempRoot((root) => {
      fixture(root, { 'pages.dashboard.overview': '概览' }, "i18n.t('pages.dashboard.overview');\n");
      return scan(root).bad.size === 0;
    })
  );

  // 2) 引用了整组不存在的命名空间（dashboard.*）→ 判红
  const dangling = withTempRoot((root) => {
    fixture(root, { 'pages.dashboard.overview': '概览' }, "i18n.t('dashboard.dash_overview');\n");
    const { bad } = scan(root);
    return bad.size === 1;
  });
  pass('整组命名空间缺失判红（selftest 判红）', dangling);

  // 3) 文件内既写带前缀也写不带前缀的扁平键，两种都算存在
  pass(
    '扁平键首段也算命名空间',
    withTempRoot((root) => {
      fixture(root, { 'qms.corrective_action.status': '待处理' }, "i18n.t('qms.corrective_action.status');\n");
      return scan(root).bad.size === 0;
    })
  );

  // 4) 无点号键与 ns:key 形式不判
  pass(
    '无点号/带 ns 分隔符不判',
    withTempRoot((root) => {
      fixture(root, { 'pages.a': 'A' }, "i18n.t('save');\ni18n.t('common:save');\n");
      return scan(root).bad.size === 0;
    })
  );

  let failed = 0;
  for (const c of cases) {
    if (c.ok) {
      console.log(`  PASS（selftest 自证） ${c.name}`);
    } else {
      failed += 1;
      console.error(`  FAIL（selftest 自证判红） ${c.name}`);
    }
  }
  if (failed > 0) {
    console.error(`✗ 自证失败 ${failed}/${cases.length} 项`);
    return 1;
  }
  console.log(`✓ 自证通过 ${cases.length}/${cases.length}（命名空间存在放行 / 整组缺失判红 / 扁平键首段 / 无点号不判）`);
  return 0;
}

function main() {
  const argv = process.argv.slice(2);
  const rootIdx = argv.indexOf('--root');
  const root = rootIdx >= 0 && argv[rootIdx + 1] ? path.resolve(argv[rootIdx + 1]) : REPO_ROOT;
  const srcRoot = path.join(root, SRC_REL);

  if (argv.includes('--selftest')) return runSelftest();
  if (argv.includes('--report')) return report(srcRoot);
  return check(srcRoot);
}

process.exit(main());
