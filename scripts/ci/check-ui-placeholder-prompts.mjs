#!/usr/bin/env node
/**
 * check-ui-placeholder-prompts.mjs — 用户可见「功能开发中」占位提示门禁
 *
 * 判据：`apps/web/src` 的页面/组件代码里不得再出现「功能开发中」这类占位提示。
 *
 * 为什么必须拦：
 *   - 这类占位对编译、类型、既有门禁全部透明：按钮在、点击有提示、页面不报错，
 *     但用户点完什么也没发生，等于把「没做完」伪装成「已完成」；
 *   - 2026-12-30 全仓收口前共 3 处：研发物料页「申请领用 / 编辑」、提示词库「新建模板」，
 *     三处背后的接口（`materialApi.updateMaterial`、`aiApi.createPromptTemplate`）其实早就有了；
 *   - 收口后基线恒 0：新增一处即判红，不需要维护豁免台账。
 *
 * 命中口径（只认用户可见的占位措辞，不认领域枚举）：
 *   `开发中` / `尚未开发` / `尚未开放` / `即将上线` / `敬请期待` /
 *   `coming_soon` / `not_implemented` / `under development`
 *   注意：MDM 生命周期枚举里的 `in_development`（研发中，业务状态）**不在**命中口径内，
 *   否则会把领域词表误判成占位提示。
 *
 * 排除：`__tests__/`、`*.test.*`、`*.stories.*`（演示态）、`i18n/locales/`（文案原文另有一套门禁）、
 *       `api/generated/`（生成客户端）。
 *       注释行（`//`、`/* … *\/`、块注释续行的 `*`）不判：注释不是用户可见文案，
 *       而清理占位提示时正文往往要在注释里写清「这里不再是占位」，按字面判会把正当注释误判成占位。
 *       行尾源码 + 行尾注释仍按源码部分判（注释不影响其前面的字符串/JSX）。
 *
 * 用法：
 *   node scripts/ci/check-ui-placeholder-prompts.mjs [--json] [--root=<repo>] [--selftest]
 *
 * 退出码：0 = 无占位；1 = 有占位；2 = 扫描根不存在（环境问题）
 */

import fs from 'fs';
import os from 'os';
import path from 'path';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DEFAULT_ROOT = path.resolve(__dirname, '../..');
const WEB_SRC_REL = path.join('apps', 'web', 'src');

/** 用户可见占位措辞（不含领域枚举 in_development） */
const TOKEN_RE = /(开发中|尚未开发|尚未开放|即将上线|敬请期待|coming_soon|not_implemented|under development)/i;

const EXCLUDE_DIRS = new Set(['__tests__', 'node_modules', 'generated']);
const EXCLUDE_FILE_RE = /(\.test\.(ts|tsx)|\.stories\.(ts|tsx)|\.d\.ts)$/;
const EXCLUDE_PATH_PARTS = [path.join('i18n', 'locales')];

function shouldSkip(file) {
  if (EXCLUDE_FILE_RE.test(file)) return true;
  return EXCLUDE_PATH_PARTS.some((part) => file.includes(part + path.sep));
}

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (EXCLUDE_DIRS.has(entry.name)) continue;
      walk(full, out);
    } else if (/\.(ts|tsx)$/.test(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

export function scan({ root = DEFAULT_ROOT } = {}) {
  const webSrc = path.join(root, WEB_SRC_REL);
  if (!fs.existsSync(webSrc)) {
    const err = new Error(`扫描根不存在：${webSrc}`);
    err.code = 'ENO_SCAN_ROOT';
    throw err;
  }
  const hits = [];
  for (const file of walk(webSrc)) {
    if (shouldSkip(file)) continue;
    const lines = fs.readFileSync(file, 'utf8').split('\n');
    let inBlockComment = false;
    lines.forEach((line, idx) => {
      const trimmed = line.trim();
      // 注释行不算用户可见文案：块注释整体跳过，行注释/块注释续行整体跳过
      const isCommentLine = inBlockComment || trimmed.startsWith('//') || trimmed.startsWith('/*') || trimmed.startsWith('*');
      if (inBlockComment && trimmed.includes('*/')) inBlockComment = false;
      else if (!inBlockComment && trimmed.startsWith('/*') && !trimmed.includes('*/')) inBlockComment = true;
      if (isCommentLine) return;
      const m = line.match(TOKEN_RE);
      if (!m) return;
      hits.push({
        file: path.relative(root, file),
        line: idx + 1,
        token: m[1],
        text: line.trim().slice(0, 160),
      });
    });
  }
  return hits;
}

function printHits(hits, { json = false } = {}) {
  if (json) {
    process.stdout.write(`${JSON.stringify({ hits: hits.length, items: hits }, null, 2)}\n`);
    return;
  }
  if (!hits.length) {
    console.log('✓ 页面/组件里已无「功能开发中」占位提示（基线恒 0）');
    return;
  }
  console.log(`✗ 发现 ${hits.length} 处「功能开发中」占位提示`);
  for (const h of hits) console.log(`  ${h.file}:${h.line}  [${h.token}]  ${h.text}`);
  console.log('  处置：要么把背后的接口接上（多数情况接口已存在），要么把入口撤掉，不要留「点了没反应」的按钮');
}

function runSelftest() {
  const results = [];
  const ok = (name, cond) =>
    results.push({ name, pass: Boolean(cond) }) &&
    console.log(`${cond ? '✓' : '✗'} probe ${name}`);
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'ui-placeholder-'));
  const make = (rel, content) => {
    const full = path.join(tmp, WEB_SRC_REL, rel);
    fs.mkdirSync(path.dirname(full), { recursive: true });
    fs.writeFileSync(full, content);
  };

  // 1) 干净页面 → 放行
  make('components/demo/Clean.tsx', "export const A = () => <div>已上线</div>;\n");
  ok('干净页面放行', scan({ root: tmp }).length === 0);

  // 2) 中文占位 → 判红
  make('components/demo/Stub.tsx', "addNotification({ message: '功能开发中' });\n");
  ok('中文占位判红', scan({ root: tmp }).some((h) => h.token === '开发中'));

  // 3) i18n 键形态占位 → 判红
  make('pages/demo/Stub2.tsx', "t('x.coming_soon');\n");
  ok('coming_soon 判红', scan({ root: tmp }).some((h) => h.token === 'coming_soon'));

  // 3b) 注释里的同名词不算占位（注释非用户可见；清理占位时正文需要在注释里写清「不再是占位」）
  make(
    'components/demo/Commented.tsx',
    [
      "// 这里不再是「功能开发中」提示，已接真实接口",
      '/**',
      ' * 「功能提示 / 某个功能开发中」，端点没有调用方；这里做成真实 what-if：',
      ' */',
      'export const B = () => <div>已接真实接口</div>;',
      "const tip = '功能开发中'; // 行尾注释不影响源码部分判定",
      '',
    ].join('\n')
  );
  const commentHits = scan({ root: tmp }).filter((h) => h.file.endsWith('Commented.tsx'));
  ok('注释行不判红', commentHits.length === 1 && commentHits[0].line === 6);

  // 4) 测试/故事/语言包/领域枚举 → 不判
  make('components/demo/Stub.stories.tsx', "title: '开发中',\n");
  make('components/demo/__tests__/x.test.tsx', "expect('coming_soon').toBeTruthy();\n");
  make(
    path.join('i18n', 'locales', 'zh.json'),
    '{ "a": "功能开发中" }\n'
  );
  make('api/erp/core/lifecycle.ts', "export type S = 'in_development';\n");
  const hits = scan({ root: tmp });
  ok(
    '测试/故事/语言包/枚举不判',
    hits.length === 3 && hits.every((h) => !h.file.includes('__tests__') && !h.file.includes('locales'))
  );

  fs.rmSync(tmp, { recursive: true, force: true });
  const pass = results.every((r) => r.pass);
  console.log(pass ? 'selftest 自证 5/5 通过' : 'selftest 自证失败');
  return pass ? 0 : 1;
}

function main(argv) {
  if (argv.includes('--selftest')) return runSelftest();
  const json = argv.includes('--json');
  const rootArg = argv.find((a) => a.startsWith('--root='));
  const root = rootArg ? path.resolve(rootArg.split('=')[1]) : DEFAULT_ROOT;
  let hits;
  try {
    hits = scan({ root });
  } catch (err) {
    console.error(`✗ ${err.message}`);
    return 2;
  }
  printHits(hits, { json });
  return hits.length ? 1 : 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url))) {
  process.exit(main(process.argv.slice(2)));
}
