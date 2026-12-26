import { describe, expect, it } from 'vitest';
import { createCustomTheme } from '@/theme/theme';

/**
 * P2-5 守卫：状态色 Chip 必须走第 18 轮落地的令牌（--color-*-lighter / --color-*-text），
 * 不能回退到 palette[color].main 实心底。
 */
const STATUS_COLORS = ['success', 'warning', 'error', 'info'] as const;

const chipStyleOverrides = () => {
  const theme = createCustomTheme();
  const overrides = theme.components?.MuiChip?.styleOverrides;
  expect(overrides).toBeTruthy();
  return overrides as Record<string, unknown>;
};

const serialize = (value: unknown): string =>
  JSON.stringify(value ?? null, (_key, item) => (typeof item === 'function' ? String(item) : item));

describe('状态色 Chip 令牌化', () => {
  it.each(STATUS_COLORS)('color%s 用 --color-*-lighter 做底、--color-*-text 做字', (name) => {
    const capitalized = `${name.charAt(0).toUpperCase()}${name.slice(1)}`;
    const serialized = serialize(chipStyleOverrides()[`color${capitalized}`]);

    expect(serialized).toContain(`var(--color-${name}-lighter)`);
    expect(serialized).toContain(`var(--color-${name}-text)`);
    // 只命中带色 Chip，避免把 default 灰底 Chip 一起改掉
    expect(serialized).toContain(`&.MuiChip-color${capitalized}`);
  });

  it('不再用 palette 实心底', () => {
    const serialized = serialize(chipStyleOverrides());
    for (const name of STATUS_COLORS) {
      expect(serialized).not.toContain(`palette.${name}.main`);
      expect(serialized).not.toContain(`palette.${name}.contrastText`);
    }
  });

  it('outlined 变体保持透明底，只收描边和文字', () => {
    for (const name of STATUS_COLORS) {
      const capitalized = `${name.charAt(0).toUpperCase()}${name.slice(1)}`;
      const serialized = serialize(chipStyleOverrides()[`color${capitalized}`]);
      expect(serialized).toContain('MuiChip-outlined');
      expect(serialized).toContain('"backgroundColor":"transparent"');
      expect(serialized).toContain(
        `color-mix(in srgb, var(--color-${name}-text) 55%, transparent)`
      );
    }
  });

  it('可点击状态的 hover 在同色浅底上叠前景色，而不是换成实心深色', () => {
    for (const name of STATUS_COLORS) {
      const capitalized = `${name.charAt(0).toUpperCase()}${name.slice(1)}`;
      const serialized = serialize(chipStyleOverrides()[`color${capitalized}`]);
      expect(serialized).toContain('MuiChip-clickable:hover');
      expect(serialized).toContain(
        `color-mix(in srgb, var(--color-${name}-text) 18%, var(--color-${name}-lighter))`
      );
    }
  });
});
