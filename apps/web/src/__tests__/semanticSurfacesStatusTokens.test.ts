import { describe, it, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

/**
 * P2-5：语义状态色（lighter + text）必须定义在全局入口 semantic-surfaces.css。
 *
 * 反例是第 18 轮之前的 `--color-*-lighter`：只写在 redesign-tokens.css，而那个文件
 * 被组件局部 import，没加载到对应 chunk 的路由上取值会失效，背景色静默变透明。
 * 这个用例把「单一来源」钉住：三套取值（暗色 / [data-theme='light'] /
 * prefers-color-scheme 兜底）都得有，且局部文件里不许再重复定义。
 */

const read = (rel: string) => readFileSync(fileURLToPath(new URL(rel, import.meta.url)), 'utf8');

const surfaces = read('../theme/semantic-surfaces.css');
const redesign = read('../theme/redesign-tokens.css');

const statuses = ['primary', 'secondary', 'success', 'warning', 'error', 'info'];

const blockText = (source: string, startMarker: string) => {
  const start = source.indexOf(startMarker);
  if (start < 0) return '';
  const end = source.indexOf('}', start);
  return source.slice(start, end);
};

const darkBlock = surfaces.slice(0, surfaces.indexOf('[data-theme='));
const lightBlock = blockText(surfaces, "[data-theme='light']");
const mediaBlock = blockText(surfaces, '@media (prefers-color-scheme: light)');

describe('semantic-surfaces.css 状态色令牌', () => {
  it.each(statuses)('--color-%s-lighter / -text 在三套取值里都有定义', (status) => {
    for (const [name, block] of [
      ['暗色', darkBlock],
      ['亮色', lightBlock],
      ['媒体查询兜底', mediaBlock],
    ] as const) {
      expect(block, `${name} 块缺失`).not.toBe('');
      expect(block).toContain(`--color-${status}-lighter:`);
      expect(block).toContain(`--color-${status}-text:`);
    }
  });

  it('redesign-tokens.css 不再重复定义 lighter（避免两处取值漂移）', () => {
    expect(redesign).not.toMatch(/--color-(primary|secondary|success|warning|error|info)-lighter:/);
  });

  it('*-text 别名只在全局入口定义，指回全局令牌', () => {
    expect(surfaces).toContain('--success-text: var(--color-success-text);');
    expect(surfaces).toContain('--warning-text: var(--color-warning-text);');
    expect(surfaces).toContain('--error-text: var(--color-error-text);');
    expect(redesign).not.toMatch(/--(success|warning|error|info)-text\s*:/);
  });

  // 第 25 轮：被全局组件引用的令牌不许再退回懒加载层，否则「阴影/文字色只在访问过
  // 某些页面的路由上才对」。这里钉住 78 个共享令牌里的代表项。
  const sharedTokens = [
    '--bg-primary',
    '--bg-elevated',
    '--text-primary',
    '--text-secondary',
    '--text-tertiary',
    '--text-disabled',
    '--border-default',
    '--border-active',
    '--divider',
    '--accent-primary',
    '--accent-primary-text',
    '--success-500',
    '--error-500',
    '--elevation-card',
    '--elevation-dialog',
    '--elevation-xs',
    '--elevation-2xl',
    // 第 26 轮：语义层级别名（按「这块面是什么」选）也必须在入口层
    '--elevation-card-hover',
    '--elevation-dropdown',
    '--elevation-tooltip',
    '--elevation-drawer',
    '--elevation-panel',
    '--elevation-command-palette',
    '--elevation-control',
    '--elevation-control-hover',
    '--elevation-card-flat',
    '--shadow-side',
    '--shadow-topbar',
    '--type-xs',
    '--type-4xl',
    '--font-ui',
    '--leading-tight',
    '--tracking-wider',
    '--topbar-height',
    '--siderail-width',
    '--z-modal-backdrop',
    '--z-toast',
  ];

  it.each(sharedTokens)('%s 定义在全局入口，不再出现在 redesign-tokens.css', (token) => {
    expect(surfaces).toMatch(new RegExp(`${token}\\s*:`));
    expect(redesign).not.toMatch(new RegExp(`${token}\\s*:`));
  });

  // 第 39 轮：字重从前缀歧义的 --font-* 旧名收口到生成层的 --font-weight-*
  it('字重令牌只在 generated-tokens.css，旧名不再定义', () => {
    const generated = read('../theme/generated-tokens.css');
    for (const weight of ['normal', 'medium', 'semibold', 'bold']) {
      expect(generated, `--font-weight-${weight} 缺失`).toContain(`--font-weight-${weight}:`);
      expect(surfaces).not.toMatch(new RegExp(`--font-${weight}\\s*:`));
      expect(redesign).not.toMatch(new RegExp(`--font-${weight}\\s*:`));
    }
  });

  it('--font-mono 是字体栈而不是 undefined', () => {
    const generated = read('../theme/generated-tokens.css');
    expect(generated).not.toContain('--font-mono: undefined');
    expect(generated).toMatch(/--font-mono:\s*'JetBrains Mono'/);
  });

  // 第 41 轮：比例行高的值只有一份（tokens.ts 的 typography.lineHeight），CSS 只做别名转发。
  // 断言方向是「CSS 里不许再出现数字」——有人把 1.2 写回 semantic-surfaces.css 就红。
  // 第 46 轮：档位表补 compact（1.4），CSS 侧 --leading-* 与生成层 --line-height-* 同步到七档。
  it('比例行高在 CSS 里只做别名，值以 tokens.ts 为准', () => {
    const generated = read('../theme/generated-tokens.css');
    for (const key of ['none', 'tight', 'snug', 'normal', 'relaxed', 'compact', 'reading']) {
      expect(surfaces, `--leading-${key} 未别名到生成层`).toMatch(
        new RegExp(`--leading-${key}:\\s*var\\(--line-height-${key}\\)`)
      );
      expect(generated, `--line-height-${key} 缺失`).toMatch(
        new RegExp(`--line-height-${key}:\\s*[\\d.]+;`)
      );
    }
  });

  it('--elevation-card-hover 三套取值都有定义（暗色 / 亮色 / 媒体查询兜底）', () => {
    for (const [name, block] of [
      ['暗色', darkBlock],
      ['亮色', lightBlock],
      ['媒体查询兜底', mediaBlock],
    ] as const) {
      expect(block, `${name} 块缺失`).toContain('--elevation-card-hover:');
    }
  });

  it('层级别名只做转发，不重复写投影值', () => {
    for (const [alias, target] of [
      ['--elevation-dropdown', '--elevation-lg'],
      ['--elevation-tooltip', '--elevation-sm'],
      ['--elevation-drawer', '--elevation-xl'],
      // 浮在地图/画布之上的工具面板：比卡片重一档，比抽屉轻一档
      ['--elevation-panel', '--elevation-lg'],
      ['--elevation-command-palette', '--elevation-2xl'],
      ['--elevation-control', '--elevation-sm'],
      ['--elevation-control-hover', '--elevation-md'],
      ['--elevation-card-flat', '--elevation-xs'],
    ] as const) {
      expect(surfaces).toContain(`${alias}: var(${target});`);
    }
  });

  it('--shadow-sm..xl 阶梯只保留入口 generated-tokens.css 的转发，不再被重值覆盖', () => {
    for (const token of ['--shadow-sm', '--shadow-md', '--shadow-lg', '--shadow-xl']) {
      expect(redesign).not.toMatch(new RegExp(`${token}\\s*:`));
    }
  });
});
