#!/usr/bin/env node
/**
 * i18n 引用键存在性门禁（棘轮）
 *
 * 与 `check-i18n-namespace-refs.mjs` 分工：那条判「整组顶层命名空间不存在」，只覆盖最粗的一层
 * （70 条 `dashboard.*` 全落空）。这条再往下一层：`i18n.t('mes.material_issue.k30')` 的命名空间
 * 明明存在，但组内那一条键两个语言包都没有，页面照样显示 `mes.material_issue.k30` 裸键。
 *
 * 判据（只认字面量键，因此零误报面）：
 *   - 扫两类调用形态的**纯字面量**键：`i18n.t('…')`，以及 `useTranslation()` 之后的 `t('…')`
 *     （后者是主要形态，全仓 3 万余处；文件里没有 useTranslation 时不判）；
 *   - 键必须形如 `a.b.c`（含点号）、不含 `:`、不以点号结尾；
 *   - 语言包按 `<命名空间文件>.` 前缀展开后，zh 与 en 两侧都要有该键，任一侧缺即判红；
 *   - 命中基线里的历史欠账不判红，基线只减不增；基线外的红灯必须就地补文案。
 *
 * 用法：
 *   node scripts/ci/check-i18n-referenced-keys.mjs
 *   node scripts/ci/check-i18n-referenced-keys.mjs --selftest
 *   node scripts/ci/check-i18n-referenced-keys.mjs --report
 *   node scripts/ci/check-i18n-referenced-keys.mjs --update-baseline
 *   node scripts/ci/check-i18n-referenced-keys.mjs --root <dir>
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(HERE, '..', '..');
const BASELINE_REL = 'scripts/ci/i18n-referenced-keys-baseline.json';
const KEY_RE = /i18n\.t\(\s*(?:'([a-z][\w.]*)'|"([a-z][\w.]*)"|`([a-z][\w.]*)`)/g;
// `const { t } = useTranslation()` 之后的 `t('...')`：负向断言挡住 `i18n.t(`、`.t(`、`format.t(`，
// 并要求文件里出现 useTranslation，避免把图表/日期库里同名的 t() 当文案键。
const HOOK_RE = /(?<![\w.$])t\(\s*(?:'([a-z][\w.]*)'|"([a-z][\w.]*)"|`([a-z][\w.]*)`)/g;
const SCAN_DIRS = ['components', 'routes', 'schemas', 'lib', 'pages', 'hooks', 'api'];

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

function localeKeys(srcRoot, lang) {
  const dir = path.join(srcRoot, 'i18n', 'locales', lang);
  const keys = new Set();
  for (const file of walk(dir, (name) => name.endsWith('.json'))) {
    const ns = path.basename(file, '.json');
    let parsed;
    try {
      parsed = JSON.parse(fs.readFileSync(file, 'utf8'));
    } catch {
      continue;
    }
    for (const key of flatten(parsed)) {
      keys.add(key);
      keys.add(`${ns}.${key}`);
    }
  }
  return keys;
}

function references(srcRoot) {
  const files = [];
  for (const dir of SCAN_DIRS) {
    files.push(...walk(path.join(srcRoot, dir), (name) => /\.(ts|tsx)$/.test(name)));
  }
  const refs = [];
  const seen = new Set();
  const push = (key, file) => {
    if (!key || !key.includes('.') || key.includes(':') || key.endsWith('.')) return;
    const id = `${key}\u0000${file}`;
    if (seen.has(id)) return;
    seen.add(id);
    refs.push({ key, file: path.relative(srcRoot, file).split(path.sep).join('/') });
  };
  for (const file of files) {
    const source = fs.readFileSync(file, 'utf8');
    for (const re of [KEY_RE, HOOK_RE]) {
      if (re === HOOK_RE && !source.includes('useTranslation')) continue;
      re.lastIndex = 0;
      let match = re.exec(source);
      while (match !== null) {
        push(match[1] ?? match[2] ?? match[3], file);
        match = re.exec(source);
      }
    }
  }
  return refs;
}

function scan(srcRoot) {
  const zh = localeKeys(srcRoot, 'zh');
  const en = localeKeys(srcRoot, 'en');
  const bad = new Map();
  for (const { key, file } of references(srcRoot)) {
    const missing = [];
    if (!zh.has(key)) missing.push('zh');
    if (!en.has(key)) missing.push('en');
    if (missing.length === 0) continue;
    if (!bad.has(key)) bad.set(key, { missing: new Set(), files: new Set() });
    const entry = bad.get(key);
    missing.forEach((l) => entry.missing.add(l));
    entry.files.add(file);
  }
  return { zh, en, bad };
}

function loadBaseline(root) {
  const file = path.join(root, BASELINE_REL);
  if (!fs.existsSync(file)) return new Set();
  const parsed = JSON.parse(fs.readFileSync(file, 'utf8'));
  return new Set(Array.isArray(parsed.keys) ? parsed.keys : []);
}

function report(srcRoot, root) {
  const { bad } = scan(srcRoot);
  const baseline = loadBaseline(root);
  console.log(`引用键逐条缺失 ${bad.size} 处（基线豁免 ${baseline.size} 条）：`);
  for (const [key, entry] of [...bad].sort((a, b) => a[0].localeCompare(b[0]))) {
    const tag = baseline.has(key) ? '基线' : '新增';
    console.log(`  [${tag}] ${key} ← ${[...entry.missing].join('/')} 缺失 · ${[...entry.files].join(', ')}`);
  }
  return 0;
}

function check(srcRoot, root) {
  const { bad } = scan(srcRoot);
  const baseline = loadBaseline(root);
  const fresh = [...bad.keys()].filter((key) => !baseline.has(key));
  const stale = [...baseline].filter((key) => !bad.has(key));
  if (fresh.length === 0) {
    if (bad.size === 0) {
      console.log('✓ 所有 i18n 字面量引用键在 zh/en 两侧均存在（零欠账，无需基线豁免）');
      return 0;
    }
    const staleNote = stale.length > 0 ? `；基线中 ${stale.length} 条已无引用，请 --update-baseline 核销` : '';
    console.log(`✓ 引用但缺失的 i18n 键 ${bad.size} 处全部在基线内（基线 ${baseline.size} 条${staleNote}）`);
    return 0;
  }
  console.error(`✗ ${fresh.length} 处 i18n 引用在两个语言包里都不存在（页面会直接显示原始 key）：`);
  for (const key of fresh.sort()) {
    const entry = bad.get(key);
    console.error(`  ${key} ← ${[...entry.missing].join('/')} 缺失 · ${[...entry.files].join(', ')}`);
  }
  console.error('  处理：把文案补进 zh/en 两侧（同键同义），不要用基线吞掉新增欠账。');
  return 1;
}

function updateBaseline(srcRoot, root) {
  const { bad } = scan(srcRoot);
  const keys = [...bad.keys()].sort();
  fs.writeFileSync(path.join(root, BASELINE_REL), `${JSON.stringify({ keys }, null, 2)}\n`);
  console.log(`已写入基线 ${keys.length} 条 → ${BASELINE_REL}`);
  return 0;
}

function withTempRoot(fn) {
  const base = process.env.TMPDIR || '/tmp';
  try {
    fs.accessSync(base, fs.constants.W_OK);
  } catch {
    console.error(`✗ 自证无法创建临时目录（${base} 不可写），换 TMPDIR 后重跑 --selftest`);
    process.exit(1);
  }
  const tmp = fs.mkdtempSync(path.join(base, 'i18n-keys-'));
  try {
    return fn(tmp);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

function fixture(root, zh, en, code) {
  for (const [lang, keys] of [['zh', zh], ['en', en]]) {
    const dir = path.join(root, 'i18n', 'locales', lang);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'mes.json'), JSON.stringify(keys, null, 2));
  }
  const comp = path.join(root, 'components');
  fs.mkdirSync(comp, { recursive: true });
  fs.writeFileSync(path.join(comp, 'Fixture.tsx'), code);
}

function runSelftest() {
  const cases = [];
  const pass = (name, ok) => cases.push({ name, ok });

  pass(
    '双侧存在放行',
    withTempRoot((root) => {
      fixture(root, { 'mes.a.k1': '物料编码' }, { 'mes.a.k1': 'Material Code' }, "i18n.t('mes.a.k1');\n");
      return scan(root).bad.size === 0;
    })
  );

  pass(
    '双侧缺失判红（selftest 判红）',
    withTempRoot((root) => {
      fixture(root, { 'mes.a.k1': '物料编码' }, { 'mes.a.k1': 'Material Code' }, "i18n.t('mes.a.k9');\n");
      const { bad } = scan(root);
      return bad.size === 1 && bad.get('mes.a.k9').missing.size === 2;
    })
  );

  pass(
    '单侧缺失判红（selftest 判红）',
    withTempRoot((root) => {
      fixture(root, { 'mes.a.k2': '单位' }, { 'mes.a.other': 'Unit' }, "i18n.t('mes.a.k2');\n");
      const { bad } = scan(root);
      return bad.size === 1 && [...bad.get('mes.a.k2').missing].join() === 'en';
    })
  );

  pass(
    '动态键与模板段不判（selftest 探针）',
    withTempRoot((root) => {
      fixture(
        root,
        { 'mes.a.k3': '数量' },
        { 'mes.a.k3': 'Quantity' },
        "i18n.t(`mes.a.${x}`);\ni18n.t(prefix + '.k4');\ni18n.t('mes.a.k3');\n"
      );
      return scan(root).bad.size === 0;
    })
  );

  pass(
    'hook 形态 t() 命中（selftest 判红）',
    withTempRoot((root) => {
      fixture(
        root,
        { 'mes.a.k5': '物料编码' },
        { 'mes.a.k5': 'Material Code' },
        "const { t } = useTranslation();\n{t('mes.a.k6')}"
      );
      const { bad } = scan(root);
      return bad.size === 1 && bad.has('mes.a.k6');
    })
  );

  pass(
    '无用 useTranslation 的 t() 不判（selftest 探针）',
    withTempRoot((root) => {
      fixture(
        root,
        { 'mes.a.k7': '批次号' },
        { 'mes.a.k7': 'Batch No.' },
        "const fmt = (x) => t('mes.a.missing_probe');\n"
      );
      return scan(root).bad.size === 0;
    })
  );

  const failed = cases.filter((c) => !c.ok);
  for (const c of cases) console.log(`${c.ok ? '✓' : '✗'} ${c.name}`);
  if (failed.length > 0) {
    console.error(`✗ selftest 自证失败 ${failed.length}/${cases.length}`);
    return 1;
  }
  console.log(
    `✓ selftest 自证通过 ${cases.length}/${cases.length}（双侧存在/双侧缺失/单侧缺失/动态跳过/hook 形态/无 useTranslation 不判）`
  );
  return 0;
}

const argv = process.argv.slice(2);
const rootIndex = argv.indexOf('--root');
const root = rootIndex >= 0 ? path.resolve(argv[rootIndex + 1]) : REPO_ROOT;
const srcRoot = path.join(root, 'apps', 'web', 'src');

if (argv.includes('--selftest')) {
  process.exit(runSelftest());
} else if (argv.includes('--report')) {
  process.exit(report(srcRoot, root));
} else if (argv.includes('--update-baseline')) {
  process.exit(updateBaseline(srcRoot, root));
} else {
  process.exit(check(srcRoot, root));
}
