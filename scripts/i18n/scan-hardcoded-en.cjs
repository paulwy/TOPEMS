#!/usr/bin/env node
/**
 * Precise scan: only count REAL UI hardcoded English strings
 *
 * 与 scan-hardcoded-precise.cjs（中文）互补：中文清零后，另一侧漏网的是
 * 直接写死的英文 UI 文案 —— 在中文界面里会显示成英文，切换语言也不生效。
 *
 * 只认两类目标：
 *   1) UI 属性上的英文字面量：label / title / placeholder / message / subtitle /
 *      description / helperText / aria-label / alt / tooltip / confirmMessage 等
 *   2) JSX 文本节点：整行只有英文文本（≥2 个单词、以大写字母开头）
 * 排除：注释、import、t()/i18n.t() 行、URL/类名/技术串、单单词、纯代码行。
 *
 * CLI:
 *   scan-hardcoded-en.cjs [paths...]         扫给定目录/文件（默认 apps/web/src）
 *   --strict                                  total > baseline 时非零退出
 *   --json / --json-out <path>                机器可读报告
 *   --details <N>                             打印样本（0 关闭，默认 50）
 *
 * 基线：scripts/ci/i18n-hardcoded-en-baseline.json  { "count": N }
 * 白名单：scripts/ci/i18n-hardcoded-en-allowlist.json
 *   [{ file, contains, reason }]  按「文件 + 内容片段」精确放行技术标识
 */
const fs = require('fs');
const path = require('path');

const WEB_SRC = path.resolve('apps/web/src');
const SKIP_DIRS = ['node_modules', 'dist', 'build', '.git', '__tests__', '__mocks__', 'tests'];
const SKIP_EXT = ['.test.ts', '.test.tsx', '.spec.ts', '.spec.tsx', '.stories.tsx', '.d.ts'];
const WHITELIST_DIRS = ['api/', 'tmp/', 'context-engine/', 'e2e/', 'microfrontend/runtime/'];

const UI_PROPS =
  /(label|title|subtitle|placeholder|message|description|helperText|aria-label|alt|tooltip|confirmMessage|emptyText|cancelText|confirmText|text|hint)\s*=\s*(['"])([^'"<>{}]{4,})\2/;
const TECH = /[/_={}$@#\\]|\bpx\b|\brem\b|\bem\b|\bvw\b|\bvh\b|rgba?\(|https?:|graphql|json|yaml|\bv\d+\b|\b[kK]ey\b|\bid\b|--[a-z-]+/;
const WORDISH = /^[A-Za-z][A-Za-z0-9'’，,:;.!?()\- ]*$/;

function parseArgs(argv) {
  const opts = { strict: false, jsonStdout: false, jsonOut: null, details: 50, paths: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--strict') opts.strict = true;
    else if (a === '--json') opts.jsonStdout = true;
    else if (a === '--json-out' && argv[i + 1]) opts.jsonOut = argv[++i];
    else if (a === '--details' && argv[i + 1] != null) opts.details = parseInt(argv[++i], 10) || 0;
    else if (a && !a.startsWith('-')) opts.paths.push(a);
  }
  if (opts.paths.length === 0) opts.paths.push(WEB_SRC);
  return opts;
}

const OPTS = parseArgs(process.argv.slice(2));

function loadJson(p, fallback) {
  try {
    return JSON.parse(fs.readFileSync(p, 'utf8'));
  } catch {
    return fallback;
  }
}

const BASELINE = loadJson(
  path.resolve(__dirname, '../../scripts/ci/i18n-hardcoded-en-baseline.json'),
  { count: 0 }
);
const ALLOWLIST = loadJson(
  path.resolve(__dirname, '../../scripts/ci/i18n-hardcoded-en-allowlist.json'),
  { entries: [] }
).entries;

function isWhitelisted(relPath) {
  for (const wd of WHITELIST_DIRS) {
    if (relPath.startsWith(wd) || relPath.includes('/' + wd)) return true;
  }
  return false;
}

function isMockFile(relPath) {
  const name = path.basename(relPath).toLowerCase();
  const dir = path.dirname(relPath).toLowerCase();
  return name.includes('mock') || dir.includes('mock');
}

/** 去掉行尾注释与块注释内容，保留字符串内部 */
function stripComments(line) {
  let out = '';
  let inS = false,
    inD = false,
    inT = false,
    inBlock = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i],
      nx = line[i + 1];
    if (inBlock) {
      if (ch === '*' && nx === '/') {
        inBlock = false;
        i++;
      }
      continue;
    }
    if (!inS && !inD && !inT) {
      if (ch === '/' && nx === '*') {
        inBlock = true;
        i++;
        continue;
      }
      if (ch === '/' && nx === '/') break;
    }
    if (ch === "'" && !inD && !inT) inS = !inS;
    else if (ch === '"' && !inS && !inT) inD = !inD;
    else if (ch === '`' && !inS && !inD) inT = !inT;
    out += ch;
  }
  return out;
}

const details = [];
const moduleStats = {};

function record(rel, line, content) {
  const key = rel.split('/').slice(0, 2).join('/');
  moduleStats[key] = (moduleStats[key] || 0) + 1;
  details.push({ file: rel, line, content: content.trim().slice(0, 140) });
}

function scanFile(filePath) {
  let rel = path.relative(WEB_SRC, filePath);
  if (rel.startsWith('..')) rel = path.basename(filePath);
  if (isWhitelisted(rel) || isMockFile(rel)) return;
  if (/\/(locales|i18n)\//.test(rel)) return;

  const lines = fs.readFileSync(filePath, 'utf8').split('\n');
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const trimmed = raw.trim();
    if (!trimmed) continue;
    if (trimmed.startsWith('import ') || trimmed.startsWith('//') || trimmed.startsWith('*')) continue;
    // 多行 import 的成员行（`Foo as Bar,`）与 `} from '...'`
    if (/^[A-Za-z0-9_$]+\s+as\s+[A-Za-z0-9_$]+[,;]?$/.test(trimmed)) continue;
    if (/^\}\s*from\s+/.test(trimmed)) continue;
    // `WebkitUserSelect: 'none' as const` 这类 TS 断言，属于样式而非文案
    if (/\bas const\b|\bas [A-Za-z]+[,;]?$/.test(trimmed)) continue;
    // 对象字面量的技术键（`WebkitLineClamp: 2`）如果没有引号就不是 UI 文案
    if (/^[A-Za-z][A-Za-z0-9]+:\s/.test(trimmed) && !/['"]/.test(trimmed)) continue;
    // CSS 属性/枚举：`WebkitBoxOrient: 'vertical',` 这类单单词值不是文案
    if (/^[A-Za-z][A-Za-z0-9]+:\s*['"][A-Za-z0-9-]+['"],?$/.test(trimmed)) continue;

    const line = stripComments(raw);
    if (/\bt\(|\bi18n\.|translate\(/.test(line)) continue;
    if (/\b(console|logger)\.\w+\(/.test(line)) continue;

    const prop = UI_PROPS.exec(line);
    if (prop) {
      const value = prop[3].trim();
      const words = value.split(/\s+/);
      const technical = TECH.test(value) || /\.[a-z]{1,4}$/i.test(value);
      if (words.length >= 2 && WORDISH.test(value) && /^[A-Za-z]/.test(value) && !technical) {
        record(rel, i + 1, line);
      }
      continue;
    }

    // JSX 文本节点：整行就是英文文案
    if (
      WORDISH.test(trimmed) &&
      /^[A-Z][a-z]/.test(trimmed) &&
      trimmed.split(/\s+/).length >= 2 &&
      !TECH.test(trimmed) &&
      !/=>|;|\(|\)|\$|\.[a-z]{1,4}$/i.test(trimmed)
    ) {
      record(rel, i + 1, trimmed);
    }
  }
}

function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (SKIP_DIRS.includes(entry.name)) continue;
      walk(path.join(dir, entry.name));
    } else if (/\.[mc]?[tj]sx?$/.test(entry.name)) {
      if (SKIP_EXT.some((ext) => entry.name.endsWith(ext))) continue;
      scanFile(path.join(dir, entry.name));
    }
  }
}

for (const p of OPTS.paths) {
  const abs = path.resolve(p);
  if (!fs.existsSync(abs)) continue;
  if (fs.statSync(abs).isDirectory()) walk(abs);
  else if (/\.[mc]?[tj]sx?$/.test(abs)) scanFile(abs);
}

// 白名单按「文件 + 内容片段」放行
const allowlisted = new Set();
for (const d of details) {
  const hit = ALLOWLIST.some(
    (e) => (d.file === e.file || d.file.endsWith(e.file)) && d.content.includes(e.contains)
  );
  if (hit) allowlisted.add(`${d.file}:${d.line}`);
}

const kept = details.filter((d) => !allowlisted.has(`${d.file}:${d.line}`));
const total = kept.length;
const baseline = Number(BASELINE.count || 0);

const report = {
  total,
  baseline,
  allowed: details.length - total,
  modules: Object.fromEntries(
    Object.entries(moduleStats)
      .filter(([k]) => kept.some((d) => d.file.split('/').slice(0, 2).join('/') === k))
      .sort((a, b) => b[1] - a[1])
  ),
  details: kept,
};

if (OPTS.jsonOut) fs.writeFileSync(OPTS.jsonOut, JSON.stringify(report, null, 2));
if (OPTS.jsonStdout) {
  process.stdout.write(JSON.stringify(report));
} else {
  console.log('\n=== Precise Hardcoded English Scan (UI only) ===');
  console.log(`Total: ${total} lines（白名单放行 ${report.allowed}）`);
  if (total > 0) {
    console.log('\n--- By Module ---');
    Object.entries(report.modules)
      .slice(0, 20)
      .forEach(([k, v]) => console.log(`  ${v}\t${k}`));
    if (OPTS.details > 0) {
      console.log(`\n--- Details (${Math.min(OPTS.details, total)}) ---`);
      kept.slice(0, OPTS.details).forEach((d) => console.log(`  ${d.file}:${d.line}  ${d.content}`));
    }
  }
  if (OPTS.strict) {
    if (total > baseline) {
      console.log(`\n❌ Strict mode FAILED: ${total} hardcoded EN UI strings detected (baseline ${baseline}，只降不增)。`);
      process.exit(1);
    }
    console.log(`\n✅ 棘轮通过：${total} <= baseline ${baseline}`);
  }
}
