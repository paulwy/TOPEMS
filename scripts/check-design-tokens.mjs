#!/usr/bin/env node

import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const rootDir = process.cwd();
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
];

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

    for (const pattern of patterns) {
      if (pattern.lineFilter && !pattern.lineFilter.test(trimmed)) continue;
      pattern.regex.lastIndex = 0;
      const matches = [...trimmed.matchAll(pattern.regex)];
      matches.forEach((match) => {
        // HTML 实体（&#NNN; 如 &#039;）非颜色，跳过（匹配串可能是 #039，需看前置 &）
        if (trimmed[match.index - 1] === '&') return;
        // 值本身已引用 var(--token)（如 boxShadow: '...var(--border-default)'），非硬编码
        if (pattern.id !== 'fixed-px-spacing' && match[0].includes('var(--')) return;
        if (pattern.id !== 'fixed-px-spacing' && inVarFallback(match.index)) return;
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

const files = scanRoots.flatMap((scanRoot) => walk(path.join(rootDir, scanRoot)));
const findings = files.flatMap(collectFindings);
const grouped = findings.reduce((acc, finding) => {
  acc[finding.rule] = (acc[finding.rule] || 0) + 1;
  return acc;
}, {});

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
