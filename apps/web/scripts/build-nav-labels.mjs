#!/usr/bin/env node
/**
 * 生成「导航标签字典」bundle。
 *
 * 背景：module-configs/*\/config.ts 里的路由标题来自各业务命名空间
 * （`<ns>.nav.*`、`<ns>.<camelCase>`），而这些命名空间是按路由懒加载的，
 * 渲染全局导航时它们多半还没加载，于是侧边栏直接暴露原始 key。
 *
 * 做法：把 config 里实际引用到的标题 key 抽取出来，只取这一小撮文案，
 * 合成一个极小的 `nav.json`（zh/en 各一份），放进 i18n 的 BOOTSTRAP 命名空间，
 * 保证导航在任何路由下都能立即翻译，又不必把 2MB+ 的全部业务文案塞进首屏。
 *
 * 用法：node apps/web/scripts/build-nav-labels.mjs [--check]
 *   --check  只比对，不写文件（CI / precommit 用）
 */
import { readdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const webRoot = join(here, '..');
const srcRoot = join(webRoot, 'src');
const configRoot = join(srcRoot, 'module-configs');
const localeRoot = join(srcRoot, 'i18n', 'locales');

const checkOnly = process.argv.includes('--check');

/** 递归收集 module-configs 下的 .ts 文件 */
function walk(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walk(full, out);
    else if (entry.name.endsWith('.ts') && !entry.name.endsWith('.test.ts')) out.push(full);
  }
  return out;
}

/** 已知命名空间（与 i18n/locales 目录下的 JSON 文件一一对应） */
const KNOWN_NS = new Set(
  readdirSync(join(localeRoot, 'zh'))
    .filter((f) => f.endsWith('.json') && !f.endsWith('.bak.pass2'))
    .map((f) => f.replace(/\.json$/, ''))
);

/** 配置里承载文案的字段名 */
const NAV_FIELDS = ['title', 'name', 'description', 'label'];

/** 抽取 config 中被引用的文案 key（标题 / 模块名 / 描述 / 分组标签） */
function collectKeys() {
  const keys = new Set();
  const fieldAlt = NAV_FIELDS.join('|');
  const keyRe = new RegExp(`(?:${fieldAlt}Key)\\s*:\\s*'([^']+)'`, 'g');
  // 除 module-configs 外，全局配置里的 *Key 字段（如 config/moduleTiers.ts 的
  // domain-group 分组标题）同样会出现在导航上，一并抽取。
  const extraSources = [join(srcRoot, 'config')];
  const files = [...walk(configRoot), ...extraSources.flatMap((d) => walk(d))];
  const labelKeyRe = /(?:labelKey|titleKey|nameKey|descriptionKey|subtitleKey)\s*:\s*'([^']+)'/g;

  for (const file of files) {
    const text = readFileSync(file, 'utf8');
    for (const m of text.matchAll(labelKeyRe)) {
      if (KNOWN_NS.has(m[1].split('.')[0])) keys.add(m[1]);
    }
    // 所有 i18n.t('...') 调用（含 get title() { return i18n.t(...) } 形态）
    for (const m of text.matchAll(/i18n\.t\(\s*'([^']+)'/g)) {
      const ns = m[1].split('.')[0];
      if (KNOWN_NS.has(ns)) keys.add(m[1]);
    }
    for (const m of text.matchAll(keyRe)) {
      const ns = m[1].split('.')[0];
      if (KNOWN_NS.has(ns)) keys.add(m[1]);
    }
  }
  return [...keys];
}

/** 按 key 路径从命名空间 JSON 里取值：先试扁平点号键，再按层级下钻 */
function resolveValue(nsData, key) {
  if (Object.prototype.hasOwnProperty.call(nsData, key)) return nsData[key];
  let cur = nsData;
  for (const part of key.split('.')) {
    if (cur && typeof cur === 'object' && part in cur) cur = cur[part];
    else return undefined;
  }
  return cur;
}

/** 把 "a.b.c" 写进嵌套对象 */
function assignNested(target, path, value) {
  const parts = path.split('.');
  let cur = target;
  for (const part of parts.slice(0, -1)) {
    if (typeof cur[part] !== 'object' || cur[part] === null) cur[part] = {};
    cur = cur[part];
  }
  const last = parts[parts.length - 1];
  if (typeof cur[last] !== 'object') cur[last] = value;
}

function buildLang(lang, keys) {
  const out = {};
  const missing = [];
  const cache = new Map(); // ns -> json
  for (const key of keys) {
    const ns = key.split('.')[0];
    if (!cache.has(ns)) {
      const file = join(localeRoot, lang, `${ns}.json`);
      cache.set(ns, existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : null);
    }
    const nsData = cache.get(ns);
    if (!nsData) {
      missing.push(key);
      continue;
    }
    const value = resolveValue(nsData, key);
    if (value === undefined || typeof value !== 'string') {
      missing.push(key);
      continue;
    }
    assignNested(out, key, value);
  }
  return { data: out, missing };
}

const keys = collectKeys();
const zh = buildLang('zh', keys);
const en = buildLang('en', keys);

const outputs = [
  [join(localeRoot, 'zh', 'nav.json'), zh.data],
  [join(localeRoot, 'en', 'nav.json'), en.data],
];

if (checkOnly) {
  let stale = false;
  for (const [file, data] of outputs) {
    const expected = JSON.stringify(data, null, 2) + '\n';
    const actual = existsSync(file) ? readFileSync(file, 'utf8') : '';
    if (actual !== expected) {
      console.error(`[nav-labels] stale: ${file}`);
      stale = true;
    }
  }
  if (stale) process.exit(1);
  console.log(`[nav-labels] OK (${keys.length} keys)`);
} else {
  for (const [file, data] of outputs) writeFileSync(file, JSON.stringify(data, null, 2) + '\n');
  console.log(`[nav-labels] wrote ${keys.length} keys -> zh/nav.json, en/nav.json`);
}

const missingZh = zh.missing;
const missingEn = en.missing;
if (missingZh.length) {
  console.warn(`[nav-labels] ${missingZh.length} keys unresolved (zh), 前 8 个:`);
  console.warn('  ' + missingZh.slice(0, 8).join('\n  '));
}
if (missingEn.length) {
  console.warn(`[nav-labels] ${missingEn.length} keys unresolved (en), 前 8 个:`);
  console.warn('  ' + missingEn.slice(0, 8).join('\n  '));
}
