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

  it('redesign-tokens.css 的 *-text 别名指回全局令牌', () => {
    expect(redesign).toContain('--success-text: var(--color-success-text);');
    expect(redesign).toContain('--error-text: var(--color-error-text);');
  });
});
