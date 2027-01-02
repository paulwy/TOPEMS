import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { PRINT_PALETTE } from '../theme/printPalette';

/**
 * 打印 / 导出调色板守卫（第 50 轮）
 *
 * 背景：`DataExport` 的 PDF 导出把 HTML 写进一个 `window.open('')` 的新窗口，那里没有应用
 * 样式表，只能用具体色值。第 32 轮之前写的是 `grey[100]` / `var(--divider)` 这类写法，
 * 落进打印页全是无效 CSS —— 导出预览一直是无样式裸表，而且**不报错**。第 32 轮改成三个
 * hex 字面量修好了显示，但那三个值与令牌是「同值不同源」：之后调 `--border-default` /
 * `--surface-2` / `--text-tertiary`，打印页不会跟着变，也没有任何地方会红。
 *
 * 四条判据：
 *   1. `PRINT_PALETTE` 的三项 === `semantic-surfaces.css` 里 `[data-theme='light']` 块的对应变量；
 *   2. 同上，`@media (prefers-color-scheme: light) :root:not([data-theme='dark'])` 兜底块也要相等
 *      （这两块本来就要求同步，漏一处等于某种环境下打印色不对）；
 *   3. `components/**`（排除测试、stories、图表色板）的 TS/TSX 里不得再出现 hex 字面量；
 *   4. `DataExport.tsx` 的三处打印样式确实引用 `PRINT_PALETTE`（防有人改回字面量）。
 */

const SRC = path.resolve(__dirname, '..');
const SEMANTIC = fs.readFileSync(path.join(SRC, 'theme', 'semantic-surfaces.css'), 'utf8');

function blockAfter(css: string, selector: string): string {
  const idx = css.indexOf(selector);
  if (idx < 0) throw new Error(`找不到选择器：${selector}`);
  const start = css.indexOf('{', idx);
  if (start < 0) throw new Error(`选择器后没有块：${selector}`);
  let depth = 0;
  for (let i = start; i < css.length; i += 1) {
    if (css[i] === '{') depth += 1;
    else if (css[i] === '}') {
      depth -= 1;
      if (depth === 0) return css.slice(start + 1, i);
    }
  }
  throw new Error(`块未闭合：${selector}`);
}

function varOf(block: string, name: string): string | undefined {
  const m = new RegExp(`--${name}\\s*:\\s*([^;]+);`).exec(block);
  return m?.[1].trim();
}

const SKIP_DIRS = new Set(['node_modules', 'dist', 'build', 'coverage', 'test-results', '__snapshots__']);
/** 图表色板是取色源（recharts 需要具体色值），不在本判据范围 */
const HEX_WHITELIST = new Set(['components/charts/chartPalette.ts']);

function walk(dir: string): string[] {
  const out: string[] = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name)) continue;
      out.push(...walk(path.join(dir, entry.name)));
    } else if (/\.(ts|tsx)$/.test(entry.name)) {
      out.push(path.join(dir, entry.name));
    }
  }
  return out;
}

describe('打印/导出：色值只来自 PRINT_PALETTE', () => {
  it('PRINT_PALETTE 与语义令牌亮色档同值', () => {
    const light = blockAfter(SEMANTIC, "[data-theme='light']");
    expect(varOf(light, 'border-default')).toBe(PRINT_PALETTE.border);
    expect(varOf(light, 'surface-2')).toBe(PRINT_PALETTE.headerBg);
    expect(varOf(light, 'text-tertiary')).toBe(PRINT_PALETTE.mutedText);
  });

  it('系统偏好兜底块（prefers-color-scheme: light）与 PRINT_PALETTE 同值', () => {
    const fallback = blockAfter(SEMANTIC, ":root:not([data-theme='dark'])");
    expect(varOf(fallback, 'border-default')).toBe(PRINT_PALETTE.border);
    expect(varOf(fallback, 'surface-2')).toBe(PRINT_PALETTE.headerBg);
    expect(varOf(fallback, 'text-tertiary')).toBe(PRINT_PALETTE.mutedText);
  });

  it('components 下没有散落的 hex 字面量（测试/stories/图表色板除外）', () => {
    const offenders: string[] = [];
    for (const file of walk(path.join(SRC, 'components'))) {
      const rel = path.relative(SRC, file).split(path.sep).join('/');
      if (rel.includes('__tests__')) continue;
      if (/\.(test|stories)\.(ts|tsx)$/.test(rel)) continue;
      if (HEX_WHITELIST.has(rel)) continue;

      // 只跳过「整行注释」，不剥行内注释：components 里的注释都在行首，
      // 而粗暴截 `//` 会误伤 `https://` 之类的字面量。
      const lines = fs.readFileSync(file, 'utf8').split('\n');
      lines.forEach((line, i) => {
        const trimmed = line.trim();
        if (trimmed.startsWith('//') || trimmed.startsWith('*') || trimmed.startsWith('/*')) return;
        // `&#039;` 是 HTML 实体（XSS 转义），不是色值：要求 `#` 前面不是 `&`
        if (/(?<!&)#[0-9a-fA-F]{3,8}\b/.test(line)) {
          offenders.push(`${rel}:${i + 1}  ${trimmed.slice(0, 100)}`);
        }
      });
    }
    expect(offenders).toEqual([]);
  });

  it('DataExport 的打印样式引用 PRINT_PALETTE，不写字面量', () => {
    const src = fs.readFileSync(path.join(SRC, 'components', 'common', 'DataExport.tsx'), 'utf8');
    expect(src).toMatch(/from '@\/theme\/printPalette'/);
    expect(src).toMatch(/1px solid \$\{PRINT_PALETTE\.border\}/);
    expect(src).toMatch(/background-color: \$\{PRINT_PALETTE\.headerBg\}/);
    expect(src).toMatch(/color: \$\{PRINT_PALETTE\.mutedText\}/);
  });
});
