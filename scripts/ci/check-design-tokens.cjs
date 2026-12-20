#!/usr/bin/env node
'use strict';

/* ========================================================================
 *  check-design-tokens.cjs — CI Token 合规扫描脚本
 *
 *  扫描目标：apps/web/src 和 packages/shared-components/src 中的
 *  硬编码颜色、间距、字号、阴影等设计值。
 *
 *  使用方式：
 *    node scripts/ci/check-design-tokens.cjs
 *    node scripts/ci/check-design-tokens.cjs --strict
 *    node scripts/ci/check-design-tokens.cjs --changed-only    # 仅扫描 git 变更文件
 *    node scripts/ci/check-design-tokens.cjs --json            # JSON 输出
 *    node scripts/ci/check-design-tokens.cjs --max-findings=20
 *
 *  退出码：
 *    0 — 无偏差（或非 strict 模式）
 *    1 — strict 模式下发现偏差
 *    2 — 执行异常
 * ======================================================================== */

const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

const ROOT = path.resolve(__dirname, '../..');
// 扫描根可用 GATE_SCAN_ROOTS（逗号分隔）覆盖：自证喂夹具、排障时只扫一个目录
const SCAN_ROOTS = process.env.GATE_SCAN_ROOTS
  ? process.env.GATE_SCAN_ROOTS.split(',').map((x) => x.trim()).filter(Boolean)
  : ['apps/web/src', 'packages/shared-components/src'];
// 只扫样式/组件代码：locale JSON 等纯文本数据里会出现 "#003" 这类图例标签，
// 不是颜色声明，纳入扫描会产生假阳性（2026-12-09 en/gis.json 误报 3 处）。
const SCAN_EXTS = /\.(ts|tsx|css|scss|less)$/;
const ALLOWED_FILES = new Set([
  'apps/web/src/theme/index.ts',
  'apps/web/src/theme/palette.ts',
  'apps/web/src/theme/tokens.ts',
  'apps/web/src/theme/design-tokens.ts',
]);

const IGNORED_PATH_PARTS = [
  '/node_modules/',
  '/dist/',
  '/build/',
  '/coverage/',
  '/test-results/',
  '/playwright-report/',
  '/theme/animations/',
  '/__tests__/',
  '.stories.',
  '/theme/tokens/',
  '/design-system/tokens/',
  '/theme/generated-tokens',
  '/theme/gradients.',
  '/theme/presets.',
  '/theme/theme.',
  // token 定义文件本身（误报）：它们是 token 源，不是使用方
  '/theme/redesign-tokens.',
  '/theme/semantic-surfaces.css',
  '/theme/redesign-global.',
  '/theme/generated-tokens.',
  'packages/shared-components/src/theme/',
  // 非违规：图表色板 / 热力图渐变 / 全局 CSS 变量
  '/charts/chartPalette.',
  '/gis/HeatmapLayer.',
  '/gis/modules/HeatmapModule/',
  '/index.css',
  // 扫描器误报：&#039; HTML 实体（XSS 防护）被 regex 当成 #039 颜色
  '/common/DataExport.',
  '/microfrontend/runtime/cross-framework.',
  // boxShadow 用了 CSS 变量 var(--border-default)，不是硬编码
  // （2026-12-03：Avatar 已从 components/redesign/primitives 迁到 components/ui/primitives，路径同步）
  '/ui/primitives/Avatar.',
];

const PATTERNS = [
  {
    id: 'hardcoded-color',
    description: '硬编码颜色，优先使用 theme.palette 或 design tokens',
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
    id: 'hardcoded-rem-font',
    description: '硬编码 rem 字号，优先使用 theme.typography 或设计 Token',
    regex: /\bfontSize\s*:\s*['"]?\d+\.?\d*rem['"]?/g,
  },
  {
    id: 'box-shadow',
    description: '硬编码阴影，优先使用 theme.shadows 或设计系统 shadow token',
    regex: /boxShadow\s*:\s*['"][^'"]*(?:rgba|#|\d+px)[^'"]*['"]/g,
  },
];

const CANVAS_COLOR_API =
  /\.(fillStyle|strokeStyle|shadowColor)\s*=|\.addColorStop\s*\(/;

const args = process.argv.slice(2);
const strict = args.includes('--strict');
const changedOnly = args.includes('--changed-only');
const staged = args.includes('--staged');
const jsonMode = args.includes('--json');
const baselineIdx = args.indexOf('--baseline');
const baselinePath = baselineIdx !== -1 && args[baselineIdx + 1] ? path.resolve(args[baselineIdx + 1]) : null;
const maxFindings = Number(args.find((a) => a.startsWith('--max-findings='))?.split('=')[1] ?? 80);

function getGitChangedFiles() {
  try {
    const cmd = staged
      ? 'git diff --cached --name-only --diff-filter=ACM'
      : 'git diff --name-only --diff-filter=ACM origin/main...HEAD';
    const output = execSync(cmd, {
      cwd: ROOT,
      encoding: 'utf8',
      stdio: ['pipe', 'pipe', 'ignore'],
    });
    return output
      .split('\n')
      .map((f) => f.trim())
      .filter((f) => f.length > 0);
  } catch {
    return [];
  }
}

function isAllowedFile(relativePath) {
  return ALLOWED_FILES.has(relativePath);
}

function shouldIgnore(relativePath) {
  const normalized = `/${relativePath.replaceAll(path.sep, '/')}`;
  return IGNORED_PATH_PARTS.some((part) => normalized.includes(part));
}

function walk(dir) {
  const entries = fs.readdirSync(dir, { withFileTypes: true });
  const files = [];

  for (const entry of entries) {
    const absolutePath = path.join(dir, entry.name);
    const relativePath = path.relative(ROOT, absolutePath).replaceAll(path.sep, '/');

    if (shouldIgnore(relativePath)) continue;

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
  const relativePath = path.relative(ROOT, filePath).replaceAll(path.sep, '/');
  if (isAllowedFile(relativePath)) return [];

  const content = fs.readFileSync(filePath, 'utf8');
  const lines = content.split(/\r?\n/);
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

    // Canvas 2D 上下文的颜色是栅格化像素值（fillStyle/strokeStyle/shadowColor/
    // 渐变 addColorStop），不是主题/设计 token；对颜色规则豁免，其余规则仍照常扫描。
    const canvasColorLine = CANVAS_COLOR_API.test(trimmed);

    for (const pattern of PATTERNS) {
      if (
        canvasColorLine &&
        (pattern.id === 'hardcoded-color' || pattern.id === 'rgb-color')
      ) {
        continue;
      }
      pattern.regex.lastIndex = 0;
      const matches = [...trimmed.matchAll(pattern.regex)];
      matches.forEach((match) => {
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
 * 自证（--selftest）：GATE_SCAN_ROOTS 指向临时夹具，反证「硬编码颜色会置红」
 * 与「allowlist 允许的 theme 文件放行」。
 */
function selftest() {
  const os = require('os');
  const { spawnSync } = require('child_process');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'design-tokens-selftest-'));
  const src = path.join(dir, 'src');
  fs.mkdirSync(src, { recursive: true });
  const baseline = path.join(dir, 'baseline.json');
  const fails = [];
  const run = () =>
    spawnSync(process.execPath, [__filename, '--strict', '--json', '--baseline', baseline], {
      encoding: 'utf8',
      env: { ...process.env, GATE_SCAN_ROOTS: src },
    });
  try {
    fs.writeFileSync(baseline, JSON.stringify({ total: 0, files: {} }, null, 2));
    fs.writeFileSync(path.join(src, 'clean.tsx'), "export const A = () => <Box sx={{ color: theme.palette.primary.main }} />;\n");
    const clean = run();
    if (clean.status !== 0) fails.push(`合规写法未放行 exit=${clean.status}`);

    fs.writeFileSync(path.join(src, 'dirty.tsx'), "export const A = () => <Box sx={{ color: '#ff0011' }} />;\n");
    const dirty = run();
    if (dirty.status !== 1) fails.push(`硬编码颜色未置红 exit=${dirty.status}`);
    const dj = JSON.parse(dirty.stdout || '{}');
    if (!(dj.findings || []).some((f) => f.rule === 'hardcoded-color')) fails.push('未报 hardcoded-color 规则');

    fs.rmSync(path.join(src, 'dirty.tsx'), { force: true }); // 先清置红用例，避免残留 findings 干扰后续夹具

    // 反证 canvas 2D 上下文颜色豁免：fillStyle 硬编码白 / 渐变 addColorStop rgba
    // 是栅格化像素值，必须 0 findings；同文件不能夹带普通 UI 颜色。
    fs.writeFileSync(
      path.join(src, 'canvas.tsx'),
      [
        'const canvas = document.createElement("canvas");',
        'const ctx = canvas.getContext("2d");',
        'ctx.fillStyle = "#ffffff";',
        'ctx.fillRect(0, 0, canvas.width, canvas.height);',
        'const gradient = ctx.createLinearGradient(0, 0, 0, 100);',
        'gradient.addColorStop(0, "rgba(0, 128, 255, 0.5)");',
      ].join('\n') + '\n'
    );
    const canvasRun = run();
    if (canvasRun.status !== 0) fails.push(`canvas 上下文颜色被误报 exit=${canvasRun.status}`);
    const cj = JSON.parse(canvasRun.stdout || '{}');
    if ((cj.findings || []).some((f) => f.rule === 'hardcoded-color' || f.rule === 'rgb-color')) {
      fails.push('canvas fillStyle/addColorStop 仍被颜色规则命中');
    }
    fs.rmSync(path.join(src, 'canvas.tsx'), { force: true });

    // 反证扩展名过滤：locale/JSON 里的图例文本 "#003" 不是颜色声明，必须 0 findings。
    // 2026-12-09 en/gis.json:412-414 曾因缺该过滤在 --staged 下误报 3 处，全量模式覆盖不到。
    fs.writeFileSync(path.join(src, 'legend.json'), '{"legend":{"k1":"#003","k2":"#005"}}\n');
    const jsonRun = run();
    if (jsonRun.status !== 0) fails.push(`JSON 图例文本被当硬编码颜色 exit=${jsonRun.status}`);
    const jj = JSON.parse(jsonRun.stdout || '{}');
    if ((jj.findings || []).some((f) => f.rule === 'hardcoded-color')) fails.push('JSON 文件仍在颜色扫描范围内');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[design-tokens-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[design-tokens-selftest] SELFTEST PASS：token 写法放行 / 硬编码颜色置红 / canvas 上下文颜色豁免 / JSON 图例文本不误报');
  return 0;
}

function main() {
  if (process.argv.includes('--selftest')) process.exit(selftest());
  let files = [];

  if (changedOnly || staged) {
    const changedFiles = getGitChangedFiles();
    files = changedFiles
      .filter((f) => SCAN_ROOTS.some((root) => f.startsWith(root)))
      .filter((f) => !shouldIgnore(f))
      .filter((f) => !isAllowedFile(f))
      .filter((f) => SCAN_EXTS.test(f))
      .map((f) => path.join(ROOT, f))
      .filter((f) => fs.existsSync(f) && fs.statSync(f).isFile());
  } else {
    files = SCAN_ROOTS.flatMap((scanRoot) => walk(path.resolve(ROOT, scanRoot))).filter((f) => SCAN_EXTS.test(f));
  }

  const findings = files.flatMap(collectFindings);
  const grouped = findings.reduce((acc, finding) => {
    acc[finding.rule] = (acc[finding.rule] || 0) + 1;
    return acc;
  }, {});

  // 基线模式：按文件计数比较，只把「超出基线的新增偏差」计为阻断项
  let excessFindings = findings;
  let baselineInfo = null;
  if (baselinePath) {
    let baseline = { files: {} };
    if (fs.existsSync(baselinePath)) {
      baseline = JSON.parse(fs.readFileSync(baselinePath, 'utf8'));
    }
    const perFile = new Map();
    for (const f of findings) perFile.set(f.file, (perFile.get(f.file) || 0) + 1);
    excessFindings = [];
    for (const [file, count] of perFile) {
      const allowed = (baseline.files && baseline.files[file]) || 0;
      if (count > allowed) {
        excessFindings.push(...findings.filter((f) => f.file === file).slice(allowed));
      }
    }
    baselineInfo = {
      path: path.relative(ROOT, baselinePath),
      allowedTotal: Object.values(baseline.files || {}).reduce((a, b) => a + b, 0),
      excess: excessFindings.length,
    };
  }

  const passed = baselineInfo ? excessFindings.length === 0 : findings.length === 0;

  const result = {
    scannedFiles: files.length,
    scanScope: staged ? 'staged' : changedOnly ? 'changed-only' : 'full',
    totalFindings: findings.length,
    baseline: baselineInfo,
    excessFindings: excessFindings.length,
    passed,
    byRule: grouped,
    findings: findings.slice(0, maxFindings),
    hasMore: findings.length > maxFindings,
  };

  if (jsonMode) {
    console.log(JSON.stringify(result, null, 2));
  } else {
    console.log('========================================');
    console.log('Design Token 合规扫描（CI）');
    console.log('========================================');
    console.log(`扫描范围: ${result.scanScope}`);
    console.log(`扫描文件数: ${files.length}`);
    console.log(`发现偏差数: ${findings.length}`);
    if (baselineInfo) {
      console.log(`基线: ${baselineInfo.path}（允许 ${baselineInfo.allowedTotal} 条）`);
      console.log(`超出基线: ${baselineInfo.excess}`);
    }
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
  }

  if (strict && !passed) {
    if (!jsonMode) {
      console.error('\n❌ strict 模式失败：存在超出基线的 Design Token 偏差。');
    }
    process.exit(1);
  }

  if (!jsonMode) {
    console.log('\n✅ 扫描完成');
  }
}

main();
