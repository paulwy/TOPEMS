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
 *       `api/generated/`（生成客户端）、**纯注释行**（`//` / `*` / `/*` 开头）。
 *
 * 为什么把注释排除掉（2026-12-31）：本门禁上线后立刻在两处**否定性说明**上判红 ——
 * `ApsSchedulingPage.tsx` 的「试算不再是『功能开发中』提示」、`ApsSimulateDialog.tsx` 的
 * 「排程模拟功能开发中，端点没有任何调用方；这里做成真实 what-if」。两处都在解释「这里
 * 已经不是占位」，是门禁想要的反例，却被关键词命中。判据要的是「用户可见」，不是「文本
 * 出现过」。仓库里已有同一口径：`check-design-tokens.mjs` 的 `collectFindings` 也跳过
 * `//` / `*` 开头的行。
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
    const lines = stripComments(fs.readFileSync(file, 'utf8')).split('\n');
    lines.forEach((line, idx) => {
      // 纯注释行不是「用户可见」：命中说明文字（尤其「这里不再是开发中」这类否定性说明）
      // 属于假红，见文件头那条记录。
      const trimmed = line.trim();
      if (trimmed.startsWith('//') || trimmed.startsWith('*') || trimmed.startsWith('/*')) return;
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

/**
 * 把注释内容替换成空格（保留换行与列位置），字符串字面量保持原样。
 *
 * 为什么要先剥注释：本门禁的判据是「用户看得见的占位措辞」。注释里写「这里不再给
 * 『功能开发中』提示」恰恰是**修好了**的证据，按原文匹配会把它判成新增占位。
 * 2026-12-31 的实例：#2337 把 APS 试算接到真实端点，同时在注释里写明「不再是功能开发中」，
 * 结果 main 上每条 PR 的 `frontend-gate` 都红了 —— 而 main 的 push run 按路径跳过该 job，
 * 所以 main 自己是绿的，红只在 PR 上出现，属于「只在必过 check 上才暴露」的假红。
 *
 * 只剥注释、不剥字符串：`{ message: '功能开发中' }` 这种**真的会弹给用户**的写法必须继续判红。
 */
export function stripComments(text) {
  const out = text.split('');
  let i = 0;
  let quote = null;
  while (i < text.length) {
    const c = text[i];
    if (quote) {
      if (c === '\\') {
        i += 2;
        continue;
      }
      // 单/双引号字符串不能跨行：遇到换行说明前面那个引号是正文里的撇号（JSX 文本 Don't），
      // 必须复位，否则后续的行尾/块注释会被当成字符串内容而不剥离，产生假红（2027-01-02 实测：
      // `const A = () => <div>Don't …</div>;` 的下一行 `x; // …「功能开发中」` 被判红）。
      if ((quote === '"' || quote === "'") && c === '\n') { quote = null; i += 1; continue; }
      if (c === quote) quote = null;
      i += 1;
      continue;
    }
    if (c === '"' || c === "'" || c === '`') {
      quote = c;
      i += 1;
      continue;
    }
    if (c === '/' && text[i + 1] === '/') {
      while (i < text.length && text[i] !== '\n') {
        out[i] = ' ';
        i += 1;
      }
      continue;
    }
    if (c === '/' && text[i + 1] === '*') {
      out[i] = ' ';
      out[i + 1] = ' ';
      i += 2;
      while (i < text.length && !(text[i] === '*' && text[i + 1] === '/')) {
        if (text[i] !== '\n') out[i] = ' ';
        i += 1;
      }
      if (i < text.length) {
        out[i] = ' ';
        out[i + 1] = ' ';
        i += 2;
      }
      continue;
    }
    i += 1;
  }
  return out.join('');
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

  // 1.5) 纯注释里的占位措辞 → 放过（否定性说明不是占位）
  make(
    'components/demo/Comment.tsx',
    '// 这里不再是「功能开发中」提示：接真实端点\n/**\n * 排程模拟功能开发中，端点无调用方\n */\nexport const B = 1;\n'
  );
  ok(
    '注释行放过',
    scan({ root: tmp }).every((h) => !h.file.endsWith('Comment.tsx'))
  );

  // 2) 中文占位 → 判红
  make('components/demo/Stub.tsx', "addNotification({ message: '功能开发中' });\n");
  ok('中文占位判红', scan({ root: tmp }).some((h) => h.token === '开发中'));

  // 3) i18n 键形态占位 → 判红
  make('pages/demo/Stub2.tsx', "t('x.coming_soon');\n");
  ok('coming_soon 判红', scan({ root: tmp }).some((h) => h.token === 'coming_soon'));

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
    hits.length === 2 && hits.every((h) => !h.file.includes('__tests__') && !h.file.includes('locales'))
  );

  // 5) 只在注释里出现 → 放行（「这里不再给占位提示」是修好了的证据，不是新增占位）
  make(
    'components/demo/Fixed.tsx',
    "// 不再是「功能开发中」提示：已接真实端点\n" +
      "/* 历史：这里曾写「即将上线」 */\n" +
      "export const B = () => <div>已接真实数据</div>;\n"
  );
  ok('注释里的措辞放行', scan({ root: tmp }).length === 2);
  // 6) 字符串里的同一句话仍判红（真的会弹给用户）
  make('components/demo/StillStub.tsx', "notify({ message: '即将上线' });\n");
  ok('字符串里的措辞仍判红', scan({ root: tmp }).some((h) => h.file.includes('StillStub')));
  // 7) 字符串里的 `//` 不能被当注释吃掉后续（`https://` 陷阱）
  make(
    'components/demo/UrlString.tsx',
    "const u = 'https://x.dev/即将上线';\nexport default u;\n"
  );
  ok('字符串内 // 不误判', scan({ root: tmp }).some((h) => h.file.includes('UrlString')));

  // 8) JSX 正文里的撇号不能把「字符串态」带到下一行（否则下一行行尾注释不被剥 → 假红）
  make(
    'components/demo/AposTrail.tsx',
    "export const A = () => <div>Don't 点这里</div>;\n" +
      'export const B = 2; // 文案不再用「功能开发中」\n'
  );
  ok(
    'JSX 撇号后的行尾注释放行',
    scan({ root: tmp }).every((h) => !h.file.includes('AposTrail'))
  );

  fs.rmSync(tmp, { recursive: true, force: true });
  const pass = results.every((r) => r.pass);
  console.log(pass ? `selftest 自证 ${results.length}/${results.length} 通过` : 'selftest 自证失败');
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
