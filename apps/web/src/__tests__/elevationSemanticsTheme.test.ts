import { describe, expect, it } from 'vitest';
import { createCustomTheme } from '@/theme/theme';
import { designTokens } from '@topems/tokens';

/**
 * 第 26 轮守卫：浮层与卡片的阴影必须按「这块面是什么」取语义令牌，
 * 不能按档位深浅（shadows.xs/sm/md/lg/2xl）临时决定。
 *
 * 反例是第 26 轮之前的状态：
 * - Dialog 只有圆角覆盖，阴影落回 MUI 默认的 shadows[24] = md（比卡片还弱）；
 * - Popover 反过来用了 --elevation-dialog（比对话框本尊还重）；
 * - Menu / Drawer / Tooltip 完全没有覆盖，Menu 的默认档 8 在阶梯里正好是 inset 内阴影，
 *   于是下拉菜单「没有影子」。
 */

const serialize = (value: unknown): string =>
  JSON.stringify(value ?? null, (_key, item) => (typeof item === 'function' ? String(item) : item));

const overrides = (slot: string) => {
  const theme = createCustomTheme();
  const components = theme.components as Record<string, { styleOverrides?: Record<string, unknown> }>;
  const entry = components?.[slot];
  expect(entry, `${slot} 没有 components 覆盖`).toBeTruthy();
  return serialize(entry?.styleOverrides);
};

describe('阴影语义层级化', () => {
  it.each([
    ['MuiDialog', 'var(--elevation-dialog)'],
    ['MuiPopover', 'var(--elevation-dropdown)'],
    ['MuiMenu', 'var(--elevation-dropdown)'],
    ['MuiDrawer', 'var(--elevation-drawer)'],
    ['MuiTooltip', 'var(--elevation-tooltip)'],
    ['MuiCard', 'var(--elevation-card)'],
  ])('%s 用语义令牌 %s', (slot, token) => {
    expect(overrides(slot)).toContain(token);
  });

  it('对话框不再比下拉轻、下拉不再借用对话框的投影', () => {
    expect(overrides('MuiDialog')).not.toContain('var(--elevation-dropdown)');
    expect(overrides('MuiPopover')).not.toContain('var(--elevation-dialog)');
  });

  it('MUI shadows 阶梯里没有 inset——凹陷面不属于抬升层级', () => {
    const theme = createCustomTheme();
    const shadows = theme.shadows as string[];
    expect(shadows).toHaveLength(25);
    expect(shadows[0]).toBe('none');
    for (const shadow of shadows) {
      expect(shadow).not.toContain('inset');
    }
    // 下拉默认档 8、抽屉默认档 16、对话框默认档 24 都要落在有投影的档位上
    expect(shadows[8]).toBe(designTokens.shadows.md);
    expect(shadows[16]).toBe(designTokens.shadows.sm);
    expect(shadows[24]).toBe(designTokens.shadows.md);
  });
});
