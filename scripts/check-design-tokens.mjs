#!/usr/bin/env node

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const argv = process.argv.slice(2);
const rootIdx = argv.indexOf('--root');
/** 扫描根：默认当前工作目录（pre-push 从仓库根跑）；--root 供 --selftest 指向临时 fixture */
let rootDir = rootIdx >= 0 && argv[rootIdx + 1] ? path.resolve(argv[rootIdx + 1]) : process.cwd();
const scanRoots = ['apps/web/src'];
const strict = process.argv.includes('--strict');
const gate = process.argv.includes('--gate');
let baselineTotal = 0;
let baselinePath = '';
try {
  baselinePath = path.join(rootDir, 'scripts/ci/design-tokens-baseline.json');
  baselineTotal = JSON.parse(fs.readFileSync(baselinePath, 'utf8')).total ?? 0;
} catch {
  baselineTotal = 0;
}
const maxFindings = Number(process.argv.find((arg) => arg.startsWith('--max-findings='))?.split('=')[1] ?? 80);

const ignoredPathParts = [
  '/node_modules/',
  '/dist/',
  '/build/',
  '/coverage/',
  '/test-results/',
  '/playwright-report/',
  '/theme/animations/',
  '/__tests__/',
  '.stories.',
  // V215: Token 定义文件是 design token 的源头，不计为偏差
  '/theme/tokens/',
  '/design-system/tokens/',
  '/theme/generated-tokens',
  '/theme/gradients.',
  '/theme/presets.',
  '/theme/theme.',
  // redesign 体系令牌定义源（V215 同规：定义层不计偏差）
  '/theme/redesign-tokens.css',
  // 语义表面令牌定义源（--surface-* 等，与 redesign-tokens 同性质）
  '/theme/semantic-surfaces.css',
  '/theme/redesign-global.css',
  // GIS 热力色带：canvas 动态 alpha 数据可视化色带（功能映射非主题色）
  '/components/gis/',
];

const allowedFiles = new Set([
  'apps/web/src/theme/index.ts',
  'apps/web/src/theme/palette.ts',
  'apps/web/src/theme/tokens.ts',
  // G2/AntV 演示色板：Storybook 示例数据的色板定义源，与 token 定义层同性质
  'apps/web/src/components/charts/chartPalette.ts',
  // 打印导出 HTML：脱离应用样式表渲染，字号必须是具体值（第 32 轮定）；
  // 颜色自第 50 轮起由 theme/printPalette.ts 提供
  'apps/web/src/components/common/DataExport.tsx',
  // 打印/导出色值快照：与 semantic-surfaces.css 亮色档同值，由
  // __tests__/printPaletteGuard.test.ts 逐项守着（第 50 轮定）
  'apps/web/src/theme/printPalette.ts',
]);

const patterns = [
  {
    id: 'hardcoded-color',
    description: '硬编码颜色，优先使用 theme.palette 或 packages/tokens',
    regex: /(?<![\w-])#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})(?![\w-])/g,
  },
  {
    id: 'rgb-color',
    description: '硬编码 rgb/rgba 颜色，优先使用 theme.palette 或 alpha(theme.palette.*)',
    regex: /\brgba?\([^)]+\)/g,
  },
  {
    id: 'fixed-px-spacing',
    description: '固定 px 间距，优先使用 MUI spacing 数字或 theme.spacing',
    regex:
      /(?:\bp\b|\bpx\b|\bpy\b|\bpt\b|\bpr\b|\bpb\b|\bpl\b|\bm\b|\bmx\b|\bmy\b|\bmt\b|\bmr\b|\bmb\b|\bml\b|\bgap\b|\browGap\b|\bcolumnGap\b)\s*:\s*['"]?\d+px['"]?/g,
  },
  {
    id: 'inline-style-literal',
    description: '内联 style 中的固定 px/rem 间距，优先使用 var(--space-*) 或 theme.spacing',
    // 只作用于含 style={ 的行（CSS 模块已由 fixed-px-spacing 覆盖；
    // MUI sx 的 mt/mb 数字是合法 spacing 语法，不在本条范围内）
    lineFilter: /style=\{/,
    regex:
      /(?:padding|paddingTop|paddingBottom|paddingLeft|paddingRight|margin|marginTop|marginBottom|marginLeft|marginRight|gap|rowGap|columnGap)\s*:\s*(?:[1-9]\d*|['"][^'"]*\d+(?:px|rem|em)[^'"]*['"])/g,
  },
  {
    id: 'box-shadow',
    description: '硬编码阴影，优先使用 theme.shadows 或设计系统 shadow token',
    regex: /boxShadow\s*:\s*['"][^'"]*(?:rgba|#|\d+px)[^'"]*['"]/g,
  },
  {
    id: 'fixed-px-font-size',
    description: 'CSS 里刻度内字号字面量，优先使用 var(--type-*) 紧凑刻度',
    // 只认 CSS 的 `font-size:` 声明；sx 里的 `fontSize: '14px'` 属第 30 轮语义键那条线，
    // 且 recharts 的 tick.fontSize 必须是数字，不能一视同仁。
    // 刻度外的 15px / 14.5px 没有对应档位（见 index.css 的两处特例），放行。
    regex: /font-size\s*:\s*(?:11|12|13|14|16|18|20|24|32|48)px\b/g,
  },
  {
    id: 'font-weight-literal',
    description: 'CSS 里字重数字字面量，改用 var(--font-weight-*)',
    // 第 39 轮：字重刻度六档 300/400/500/600/700/800，与 --font-weight-* 逐档等值，
    // 没有「刻度外」的余地 —— 数字写法一律判红。
    regex: /font-weight\s*:\s*(?:300|400|500|600|700|800)\s*;/g,
  },
  {
    id: 'unitless-px',
    description: '无单位属性被写成 px（迁移产物常见：opacity / line-height 加了 px 就整条失效）',
    // 第 40 轮：inline-style 迁移脚本把 React 的无单位数值（opacity: 0.5、lineHeight: 1.6）
    // 直接拼了 px，浏览器视为长度值 —— opacity 只吃 0–1 无单位数、line-height 的 px 是绝对长度，
    // 两条都变成无效或错误声明。这类属性一律不该带单位。
    regex:
      /(?<![\w-])(?:line-height|opacity|z-index|flex|flex-grow|flex-shrink|order|font-weight|zoom)\s*:\s*[0-9.]+px\b/g,
  },
  {
    id: 'legacy-line-height-var',
    description: 'CSS 里比例行高只认 --leading-*，--line-height-{none,tight,snug,normal,relaxed,compact,reading} 是 TS 口径',
    // 第 40 轮：两套令牌同名不同值（--leading-tight 1.2 vs --line-height-tight 1.25、
    // relaxed 1.65 vs 1.75）。值暂未合并（会改观感），但使用面先收口：CSS 里比例行高只用
    // --leading-*；--line-height-xs..3xl 是尺寸型 rem 档，允许。
    // 这条规则要抓的**就是** var(...) 引用本身，所以关掉「匹配串含 var(-- 就放过」的通用豁免。
    matchVarRefs: true,
    // 第 41 轮：CSS 语义层把 --leading-* 改成别名转发（`--leading-tight: var(--line-height-tight)`），
    // 那是**定义**、不是使用处，必须放行；在 `line-height:` 里直接写 var(--line-height-tight) 仍判红。
    // 第 44 轮：新增 reading 档（长文 1.8），别名与使用面同步纳入。
    // 第 46 轮：补 compact 档，并把「别名定义放行」与「使用处判红」的枚举收成同一个七档集合 ——
    // 此前 none / snug 只在 allowLineRegex 里、不在 regex 里，两侧枚举不一致，是第 41 轮补档时漏的。
    allowLineRegex:
      /--leading-(?:none|tight|snug|normal|relaxed|compact|reading)\s*:\s*var\(--line-height-(?:none|tight|snug|normal|relaxed|compact|reading)\)\s*;/,
    regex: /var\(--line-height-(?:none|tight|snug|normal|relaxed|compact|reading)\)/g,
  },
  {
    id: 'line-height-literal',
    description: '比例行高写了纯数字：刻度内一律令牌化，刻度外须登记豁免（第 45 轮）',
    // 第 41 轮定档、第 43 轮补 compact、第 44 轮补 reading 之后，比例行高是六档 + 三个语义档。
    // 业务里剩下的纯数字行高只有两种来路：漏换令牌，或刻度外孤例。刻度内的值写数字一律判红
    // （必须走 LINE_HEIGHT.* 或 var(--leading-*)）；刻度外的 4 处登记在 LINE_HEIGHT_LITERAL_ALLOW。
    // 只认声明本身 —— `--line-height-reading: 1.8`（生成层定义）前面是 `-`，负向断言排除；
    // `lineHeight: LINE_HEIGHT.relaxed` 不含数字，自然不命中。
    // 第 46 轮：数字后紧跟 px 的交给 line-height-absolute，这里不再重复报同一处。
    regex: /(?<![\w-])line-height\s*:\s*[\d.]+|lineHeight\s*:\s*['"]?[\d.]+(?![\d.]|px)['"]?/g,
  },
  {
    id: 'line-height-absolute',
    description: '行高写成绝对 px 或模板字符串：松紧走比例令牌，撑高用 height / stretch（第 46 轮）',
    // 第 46 轮：`line-height: 1.6px` 这类单位错 unitless-px 已经抓了，但另两种写法一直没人管：
    //   1) `lineHeight: '32px'` / `line-height: 32px` —— 把间距或尺寸当行高用。px 行高不随字号
    //      缩放，和比例档并存会让「同一视觉高度」有两套来源；
    //   2) ``lineHeight: `${designTokens.spacing.xl}px` `` —— 模板字符串，静态扫描连数字都看不出，
    //      已经绕过了 line-height-literal 的数字匹配（第 45 轮留下的那个缺口）。
    // 需要「撑到固定高度」时用 height / minHeight / alignSelf: 'stretch' 表达，行高只表达松紧。
    regex: /(?<![\w-])line-height\s*:\s*[\d.]+px\b|lineHeight\s*:\s*[`'"][^,}\n]*px\b|lineHeight\s*:\s*`/g,
  },
  {
    id: 'manual-line-clamp',
    description: '业务侧手写多行截断：改用 lineClampSx / lineClampStyle 配方（第 47 轮）',
    // 第 47 轮：多行截断要 `display: '-webkit-box'` + `WebkitLineClamp` + `WebkitBoxOrient` +
    // `overflow: hidden` + 行高 五个属性同时成立才生效，漏一个只是「不截断」，页面不报错，
    // 靠肉眼很难发现。第 43 轮已把同批 12 处收进 `lineClampSx`，第 47 轮补齐剩下 15 处；
    // 这条规则防的是「以后又在业务组件里手写一遍」。
    // 配方内部写的是 `WebkitLineClamp: lines`（变量），不含数字、自然放行 ——
    // 所以这一条**不能**靠 allowedFiles 豁免（那是全局 Set，会连其它规则一起放开）。
    // 只管 TS/TSX：CSS 侧由入口 `theme/utilities.css` 的 `.line-clamp-N` 工具类提供（第 48 轮），
    // 「`-webkit-line-clamp` 只出现在那里 / 五属性齐全 / 引用必有定义」由
    // `__tests__/lineClampLayer.test.ts` 守，不在本规则内判红。
    regex: /WebkitLineClamp\s*:\s*\d+/g,
  },
];

// 第 45 轮：比例行高「刻度外孤例」的显式豁免（文件 + 值 + 原因）。三条约束：
//   1) 只放行逐条登记的条目，不按目录或路径整片放行；
//   2) 每个条目必须真的命中一次，否则反过来报 `line-height-literal-allow-unused`（清单会腐化）；
//   3) 新增条目要说清「为什么六档里没有对应档」—— 说不出来就该并进刻度，而不是加豁免。
const LINE_HEIGHT_LITERAL_ALLOW = [
  {
    file: 'apps/web/src/components/scm/SupplierProfile360Dialog.tsx',
    value: '1.1',
    reason: 'h4 大号评分数字收紧行距，最紧的 tight 1.2 仍会把数字块撑开',
  },
  {
    file: 'apps/web/src/components/mes/ProductionDashboardPage/components/StatCard.tsx',
    value: '1.1',
    reason: 'h4 指标数字，与同页其它卡片的数字块保持同一视觉',
  },
  {
    file: 'apps/web/src/components/qms/QmsEightDDetailPage.tsx',
    value: '1.75',
    reason: '8D 问题描述长正文，比 relaxed 1.65 再松一档，六档里无对应值',
  },
  {
    file: 'apps/web/src/components/ai/copilot/AICopilotRecommendations.tsx',
    value: '1.45',
    reason: 'caption 两行说明卡在 snug 1.35 与 normal 1.5 之间，归任一侧都会改观感',
  },
];

const CANVAS_COLOR_API =
  /\.(fillStyle|strokeStyle|shadowColor)\s*=|\.addColorStop\s*\(/;

function walk(dir) {
  const entries = fs.readdirSync(dir, { withFileTypes: true });
  const files = [];

  for (const entry of entries) {
    const absolutePath = path.join(dir, entry.name);
    const relativePath = path.relative(rootDir, absolutePath);
    const normalized = `/${relativePath.replaceAll(path.sep, '/')}`;

    if (ignoredPathParts.some((part) => normalized.includes(part))) continue;

    if (entry.isDirectory()) {
      files.push(...walk(absolutePath));
      continue;
    }

    if (/\.(ts|tsx|css|scss)$/.test(entry.name)) {
      files.push(absolutePath);
    }
  }

  return files;
}

function collectFindings(filePath) {
  const relativePath = path.relative(rootDir, filePath).replaceAll(path.sep, '/');
  if (allowedFiles.has(relativePath)) return [];

  const content = fs.readFileSync(filePath, 'utf8');
  // 剥离 /* ... */ 块注释（用空格替换、保留换行，行号不变）。
  // 注释里出现的 #666/#ccc 等是说明文字，不是样式的实际取值。
  const noBlockComments = content.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '));
  const lines = noBlockComments.split(/\r?\n/);
  const findings = [];

  lines.forEach((line, index) => {
    const trimmed = line.trim();
    if (
      trimmed.startsWith('//') ||
      trimmed.startsWith('*') ||
      trimmed.includes('data:image/svg+xml') ||
      trimmed.includes('eslint-disable')
    ) {
      return;
    }

    // CSS var(--token, fallback) 兜底：已引用 token，fallback 仅为变量未定义时兜底，
    // 其中出现的颜色/阴影不算硬编码（真实值维护在 generated-tokens.css）
    const varFallbackRanges = [];
    const varRe = /var\(\s*--[\w-]+\s*,/g;
    let varMatch;
    while ((varMatch = varRe.exec(trimmed)) !== null) {
      const start = varRe.lastIndex;
      const end = trimmed.indexOf(')', start);
      if (end !== -1) varFallbackRanges.push([start, end]);
    }
    const inVarFallback = (pos) =>
      varFallbackRanges.some(([s, e]) => pos >= s && pos < e);

    // Canvas 2D 上下文颜色是栅格化像素值（fillStyle/strokeStyle/shadowColor/
    // 渐变 addColorStop），不是主题/设计 token；颜色规则对这类行豁免。
    const canvasColorLine = CANVAS_COLOR_API.test(trimmed);

    for (const pattern of patterns) {
      if (pattern.lineFilter && !pattern.lineFilter.test(trimmed)) continue;
      // 第 41 轮：别名定义行（--leading-x: var(--line-height-x)）放行，使用处仍判红
      if (pattern.allowLineRegex && pattern.allowLineRegex.test(trimmed)) continue;
      if (
        canvasColorLine &&
        (pattern.id === 'hardcoded-color' || pattern.id === 'rgb-color')
      ) {
        continue;
      }
      pattern.regex.lastIndex = 0;
      const matches = [...trimmed.matchAll(pattern.regex)];
      matches.forEach((match) => {
        // HTML 实体（&#NNN; 如 &#039;）非颜色，跳过（匹配串可能是 #039，需看前置 &）
        if (trimmed[match.index - 1] === '&') return;
        // 值本身已引用 var(--token)（如 boxShadow: '...var(--border-default)'），非硬编码
        if (pattern.id !== 'fixed-px-spacing' && !pattern.matchVarRefs && match[0].includes('var(--'))
          return;
        if (pattern.id !== 'fixed-px-spacing' && !pattern.matchVarRefs && inVarFallback(match.index))
          return;
        findings.push({
          file: relativePath,
          line: index + 1,
          rule: pattern.id,
          message: pattern.description,
          sample: match[0],
        });
      });
    }
  });

  return findings;
}

/**
 * 令牌定义文件的字面量守卫（第 42 轮）。
 *
 * `scanRoots` 只到 `apps/web/src`，`packages/` 不在扫描面里 —— 所以「tokens.ts 的变体行高不许写字面量」
 * 不能写成 pattern（写了也永远不命中，还会让 `--gate` 显示 0 偏差的假绿）。这里单列一个只读该文件的检查：
 * 只认 `lineHeight: <数字>`，注释行跳过。
 */
const TOKEN_DEF_FILE = 'packages/tokens/src/tokens.ts';

function checkTokenLineHeights() {
  const abs = path.join(rootDir, TOKEN_DEF_FILE);
  if (!fs.existsSync(abs)) return [];

  const content = fs.readFileSync(abs, 'utf8');
  const noBlockComments = content.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '));
  const findings = [];

  noBlockComments.split(/\r?\n/).forEach((line, index) => {
    const trimmed = line.trim();
    if (trimmed.startsWith('//') || trimmed.startsWith('*')) return;
    const re = /lineHeight\s*:\s*[\d.]+/g;
    for (const match of trimmed.matchAll(re)) {
      findings.push({
        file: TOKEN_DEF_FILE,
        line: index + 1,
        rule: 'numeric-line-height-in-tokens',
        message: '令牌定义里的变体行高必须来自 LINE_HEIGHT 常量，不写字面量',
        sample: match[0],
      });
    }
  });

  return findings;
}

/**
 * z 层令牌的定义源唯一性（第 49 轮）。
 *
 * `--z-*` 曾在 redesign-tokens.css（懒加载）里重复声明 8 档，其中 3 档与入口同名不同值，
 * 于是同一元素的层级随「有没有访问过 redesign 页面」变化。与 `check-token-layers` 的分工：
 * 后者只统计同名不同值的冲突总数（基线 22，允许存量），本条直接限定「`--z-*` 只许在这两个
 * 入口文件里定义」—— 不看值，新增一处即判红。
 */
const Z_LAYER_DEF_FILES = new Set([
  'apps/web/src/theme/generated-tokens.css',
  'apps/web/src/theme/semantic-surfaces.css',
]);

/**
 * 独立遍历（第 49 轮）。
 *
 * 不能复用主扫描的 `files`：`ignoredPathParts` 把 `/theme/redesign-tokens.css`、
 * `/theme/generated-tokens`、`/theme/semantic-surfaces.css`、`/theme/redesign-global.css`
 * 全排除了（它们是 token 定义源，对「硬编码色/字号」那套规则确实不该扫）。
 * 但本轮病根就在 `redesign-tokens.css` 里 —— 复用 `files` 会让这条判据对真正的病灶永久
 * 失效，还会在 `--gate` 上显示「0 偏差」的假绿。第一次注入自证（把 8 档恢复回去）就是
 * 这么被打回来的。
 */
function collectCssForZLayer(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (['node_modules', 'dist', 'build', 'coverage', 'test-results'].includes(entry.name)) continue;
    const abs = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      collectCssForZLayer(abs, out);
      continue;
    }
    if (entry.name.endsWith('.css')) out.push(abs);
  }
  return out;
}

function checkZLayerDefinitions() {
  const findings = [];
  const themeRoot = path.join(rootDir, scanRoots[0]);
  const files = fs.existsSync(themeRoot) ? collectCssForZLayer(themeRoot) : [];

  for (const abs of files) {
    const relativePath = path.relative(rootDir, abs).split(path.sep).join('/');
    if (Z_LAYER_DEF_FILES.has(relativePath)) continue;

    const content = fs.readFileSync(abs, 'utf8');
    // 剥块注释（保留换行以便行号准确）：注释里的示例值不是定义
    const noBlockComments = content.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '));

    noBlockComments.split(/\r?\n/).forEach((line, index) => {
      // 不锚行首：同一行可以写多个声明（`:root { --z-modal: 700; }`），
      // 而 `var(--z-modal)` 这种引用后面不带冒号，不会被误命中。
      for (const matched of line.matchAll(/(--z-[a-z-]+)\s*:/g)) {
        findings.push({
          file: relativePath,
          line: index + 1,
          rule: 'z-layer-definition-outside-entry',
          message: `--z-* 只允许在 ${[...Z_LAYER_DEF_FILES].join(' / ')} 定义`,
          sample: `${matched[1]}:`,
        });
      }
    });
  }

  return findings;
}

function literalValue(sample) {
  const matched = /([\d.]+)/.exec(sample);
  return matched ? matched[1].replace(/\.$/, '') : '';
}

/**
 * 第 45 轮：`line-height-literal` 的豁免清单收敛。
 *
 * 命中清单的放行并记为「已用」；清单里没被用到的条目反过来报 `line-height-literal-allow-unused`
 * —— 两边都要看得见，否则豁免会随代码改动悄悄过期。selftest 的 rootDir 指向临时目录，
 * 清单里的真实文件在那里不存在，所以只在仓库根上跑 allow-unused。
 */
function applyLineHeightAllowlist(findings) {
  const inRepoRoot = path.resolve(rootDir) === path.resolve(process.cwd());
  const used = new Set();
  const kept = [];

  for (const finding of findings) {
    if (finding.rule !== 'line-height-literal') {
      kept.push(finding);
      continue;
    }
    const key = `${finding.file}|${literalValue(finding.sample)}`;
    if (LINE_HEIGHT_LITERAL_ALLOW.some((allow) => `${allow.file}|${allow.value}` === key)) {
      used.add(key);
      continue;
    }
    kept.push(finding);
  }

  if (inRepoRoot) {
    for (const allow of LINE_HEIGHT_LITERAL_ALLOW) {
      if (used.has(`${allow.file}|${allow.value}`)) continue;
      kept.push({
        file: allow.file,
        line: 0,
        rule: 'line-height-literal-allow-unused',
        message: '豁免清单条目未命中（值已改或已收口），请删除该条',
        sample: `lineHeight: ${allow.value} — ${allow.reason}`,
      });
    }
  }

  return kept;
}

function runScan() {
  const files = scanRoots.flatMap((scanRoot) => walk(path.join(rootDir, scanRoot)));
  const findings = applyLineHeightAllowlist(
    files
      .flatMap(collectFindings)
      .concat(checkTokenLineHeights(), checkZLayerDefinitions())
  );
  const grouped = findings.reduce((acc, finding) => {
    acc[finding.rule] = (acc[finding.rule] || 0) + 1;
    return acc;
  }, {});
  return { files, findings, grouped };
}

// ---------------------------------------------------------------- selftest
// 判据：硬编码色/间距要命中，但四类必须放过——
//   var(--token, fallback) 的兜底值、块注释里的示例值、allowedFiles 里的定义源、纯 token 引用。
if (argv.includes('--selftest')) {
  const os = await import('node:os');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'design-tokens-selftest-'));
  const bad = [];
  const write = (rel, body) => {
    const abs = path.join(tmp, rel);
    fs.mkdirSync(path.dirname(abs), { recursive: true });
    fs.writeFileSync(abs, body, 'utf8');
  };
  try {
    write('apps/web/src/pages/clean.tsx', 'const s = { color: "var(--fc-primary, #abc)" };\n');
    write('apps/web/src/pages/bad.tsx', 'const s = { color: "#123456", p: "8px" };\n');
    // 第 32 轮：CSS 刻度内字号要判红；刻度外 15px 与 sx 的 fontSize 必须放过
    write('apps/web/src/pages/css-bad.css', '.a { font-size: 14px; }\n');
    write('apps/web/src/pages/css-ok.css', '.a { font-size: var(--type-base); }\n.b { font-size: 15px; }\n');
    write('apps/web/src/pages/sx-ok.tsx', 'const s = { fontSize: "14px" };\n');
    // 第 39 轮：CSS 字重数字要判红；令牌化写法必须放过
    write('apps/web/src/pages/weight-bad.css', '.a { font-weight: 600; }\n');
    write('apps/web/src/pages/weight-ok.css', '.a { font-weight: var(--font-weight-semibold); }\n');
    // 第 40 轮：无单位属性带 px 要判红；比例行高只认 --leading-*
    write('apps/web/src/pages/unit-bad.css', '.a { opacity: 0.5px; line-height: 1.6px; }\n');
    write('apps/web/src/pages/unit-ok.css', '.a { opacity: 0.5; line-height: var(--leading-relaxed); }\n.b { flex: 1; z-index: 2; }\n');
    write('apps/web/src/pages/lh-bad.css', '.a { line-height: var(--line-height-tight); }\n');
    write('apps/web/src/pages/lh-ok.css', '.a { line-height: var(--leading-tight); }\n.b { line-height: var(--line-height-base); }\n');
    // 第 41 轮：--leading-* 的别名定义行必须放过（那是定义，不是使用处）
    write(
      'apps/web/src/pages/lh-alias-ok.css',
      '.a { --leading-tight: var(--line-height-tight); }\n.b { --leading-reading: var(--line-height-reading); }\n'
    );
    // 第 42 轮：令牌定义文件里的数字行高必须判红
    write('packages/tokens/src/tokens.ts', 'const t = { h1: { lineHeight: 1.2 } };\n');
    // 第 45 轮：业务侧（TS 与 CSS）的纯数字行高同样判红；常量写法与 --leading-* 必须放过
    write('apps/web/src/pages/inline-lh-bad.tsx', 'const s = { lineHeight: 1.4 };\n');
    write('apps/web/src/pages/inline-lh-ok.tsx', 'const s = { lineHeight: LINE_HEIGHT.relaxed };\n');
    write('apps/web/src/pages/css-lh-bad.css', '.a { line-height: 1.5; }\n');
    // 第 46 轮：px 行高与模板字符串行高都要判红；撑高改用 height 的写法放过
    write('apps/web/src/pages/abs-lh-bad.tsx', "const s = { lineHeight: '32px' };\n");
    write('apps/web/src/pages/tpl-lh-bad.tsx', 'const s = { lineHeight: `${spacing.xl}px` };\n');
    write('apps/web/src/pages/abs-lh-ok.tsx', 'const s = { lineHeight: LINE_HEIGHT.none, height: 32 };\n');
    write('apps/web/src/pages/css-lh-ok.css', '.a { line-height: var(--leading-normal); }\n');
    write('apps/web/src/pages/comment.tsx', '/* color: #abcdef; p: "9px" */\nconst x = 1;\n');
    // 第 47 轮：手写多行截断判红；配方调用（含变量形式的行数）放过
    write(
      'apps/web/src/pages/clamp-bad.tsx',
      'const s = { display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" };\n'
    );
    // CSS Modules 内的原生截断声明不在本规则范围（TS 配方喂不进去），必须放过
    write('apps/web/src/pages/clamp-css-ok.css', '.a { display: -webkit-box; -webkit-line-clamp: 3; }\n');
    write('apps/web/src/pages/clamp-ok.tsx', 'const s = { ...lineClampSx(2), color: "text.secondary" };\n');
    write('apps/web/src/pages/clamp-ok2.tsx', 'const base = (lines) => ({ WebkitLineClamp: lines });\n');
    // 第 49 轮：--z-* 只许在入口两个文件定义；其它 CSS 出现即判红，块注释里的示例放过
    write('apps/web/src/pages/z-bad.css', ':root { --z-modal: 700; }\n');
    write('apps/web/src/pages/z-ok.css', '/* 曾经: --z-modal: 700; */\n.a { z-index: 2; }\n');
    write('apps/web/src/theme/generated-tokens.css', ':root { --z-modal: 1500; }\n');
    write('apps/web/src/theme/semantic-surfaces.css', ':root { --z-toast: 800; }\n');
    write('apps/web/src/theme/tokens.ts', 'export const primary = "#0f62fe";\n');
    write(
      'apps/web/src/pages/canvas.tsx',
      [
        'const ctx = document.createElement("canvas").getContext("2d");',
        'ctx.fillStyle = "#ffffff";',
        'const g = ctx.createLinearGradient(0, 0, 0, 100);',
        'g.addColorStop(0, "rgba(0, 128, 255, 0.5)");',
      ].join('\n') + '\n'
    );

    rootDir = tmp;
    const { findings, grouped } = runScan();
    const byFile = (name) => findings.filter((f) => f.file.endsWith(name));

    if (byFile('clean.tsx').length) bad.push(`var() 兜底值误报：${byFile('clean.tsx')[0].sample}`);
    if (!grouped['hardcoded-color']) bad.push('硬编码色 #123456 未命中');
    if (!grouped['fixed-px-spacing']) bad.push('固定 px 间距未命中');
    if (!grouped['fixed-px-font-size']) bad.push('CSS 刻度内字号 14px 未命中');
    if (!grouped['font-weight-literal']) bad.push('CSS 字重数字 600 未命中');
    if (byFile('weight-ok.css').length)
      bad.push(`字重令牌被误报：${byFile('weight-ok.css')[0].sample}`);
    if (!grouped['unitless-px']) bad.push('无单位属性带 px 未命中');
    if (byFile('unit-ok.css').length) bad.push(`无单位数值被误报：${byFile('unit-ok.css')[0].sample}`);
    if (!grouped['legacy-line-height-var']) bad.push('--line-height-tight 死写法未命中');
    if (byFile('lh-ok.css').length)
      bad.push(`--leading-* 或尺寸型行高被误报：${byFile('lh-ok.css')[0].sample}`);
    if (byFile('lh-alias-ok.css').length)
      bad.push(`--leading-* 别名定义被误报：${byFile('lh-alias-ok.css')[0].sample}`);
    if (!grouped['numeric-line-height-in-tokens']) bad.push('tokens.ts 里的数字变体行高未命中');
    if (!byFile('inline-lh-bad.tsx').length) bad.push('业务内联的刻度内行高 1.4 未命中');
    if (byFile('inline-lh-ok.tsx').length)
      bad.push(`LINE_HEIGHT 常量写法被误报：${byFile('inline-lh-ok.tsx')[0].sample}`);
    if (!byFile('css-lh-bad.css').length) bad.push('CSS 纯数字行高 1.5 未命中');
    if (byFile('css-lh-ok.css').length)
      bad.push(`CSS 令牌化行高被误报：${byFile('css-lh-ok.css')[0].sample}`);
    if (!byFile('abs-lh-bad.tsx').length) bad.push('业务里 px 行高 32px 未命中');
    if (!byFile('tpl-lh-bad.tsx').length) bad.push('模板字符串行高未命中');
    if (byFile('abs-lh-ok.tsx').length)
      bad.push(`LINE_HEIGHT 常量 + height 撑高被误报：${byFile('abs-lh-ok.tsx')[0].sample}`);
    if (byFile('css-ok.css').length)
      bad.push(`刻度外/已令牌化字号误报：${byFile('css-ok.css')[0].sample}`);
    if (byFile('sx-ok.tsx').length)
      bad.push(`sx 的 fontSize 被误报：${byFile('sx-ok.tsx')[0].sample}`);
    if (byFile('comment.tsx').length) bad.push(`块注释里的示例值误报：${byFile('comment.tsx')[0].sample}`);
    if (findings.some((f) => f.file.endsWith('theme/tokens.ts')))
      bad.push('allowedFiles 里的 token 定义源被误报');
    if (byFile('canvas.tsx').length)
      bad.push(`canvas 上下文颜色被误报：${byFile('canvas.tsx')[0].sample}`);
    if (!grouped['manual-line-clamp']) bad.push('手写 -webkit-box 截断未命中');
    if (!byFile('clamp-bad.tsx').length) bad.push('TSX 里手写 WebkitLineClamp 数字未命中');
    if (byFile('clamp-css-ok.css').length)
      bad.push(`CSS Modules 原生截断声明被误报：${byFile('clamp-css-ok.css')[0].sample}`);
    if (byFile('clamp-ok.tsx').length)
      bad.push(`lineClampSx 配方调用被误报：${byFile('clamp-ok.tsx')[0].sample}`);
    if (byFile('clamp-ok2.tsx').length)
      bad.push(`配方内部变量行数被误报：${byFile('clamp-ok2.tsx')[0].sample}`);
    if (!byFile('z-bad.css').length) bad.push('非入口文件里的 --z-* 定义未命中');
    if (byFile('z-ok.css').length)
      bad.push(`z 层块注释示例被误报：${byFile('z-ok.css')[0].sample}`);
    if (byFile('generated-tokens.css').length || byFile('semantic-surfaces.css').length)
      bad.push('入口文件的 --z-* 定义被误报');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  if (bad.length) {
    console.error('[Gate DESIGN-TOKENS] SELFTEST FAIL');
    for (const b of bad) console.error(`  - ${b}`);
    process.exit(1);
  }
  console.log('[Gate DESIGN-TOKENS] SELFTEST PASS：硬编码与刻度内字号/行高/手写截断/z 层越界定义命中 / var 兜底·注释·定义源·canvas·刻度外字号·sx fontSize·常量行高·令牌化行高·截断配方·z 层入口定义 放过');
  process.exit(0);
}

const { files, findings, grouped } = runScan();

console.log('========================================');
console.log('Design Token 自动化扫描');
console.log('========================================');
console.log(`扫描文件数: ${files.length}`);
console.log(`发现偏差数: ${findings.length}`);
Object.entries(grouped).forEach(([rule, count]) => {
  console.log(`- ${rule}: ${count}`);
});

if (findings.length > 0) {
  console.log('\nTop findings:');
  findings.slice(0, maxFindings).forEach((finding) => {
    console.log(`${finding.file}:${finding.line} [${finding.rule}] ${finding.sample} - ${finding.message}`);
  });
  if (findings.length > maxFindings) {
    console.log(`... 还有 ${findings.length - maxFindings} 条，使用 --max-findings=N 查看更多。`);
  }
}

if (strict && findings.length > 0) {
  console.error('\n❌ strict 模式失败：存在 Design Token 偏差。');
  process.exit(1);
}

if (gate && findings.length > baselineTotal) {
  console.error(`\n[Gate DESIGN-TOKENS] FAIL：偏差 ${findings.length} > 基线 ${baselineTotal}（${baselinePath}）`);
  console.error('  新增偏差请改为 var(--space-*)/theme.palette；修复后把基线数字下调，归零后保持 0。');
  process.exit(1);
}
if (gate) {
  console.log(`\n[Gate DESIGN-TOKENS] PASS：偏差 ${findings.length} ≤ 基线 ${baselineTotal}`);
}

console.log('\n✅ 扫描完成');
