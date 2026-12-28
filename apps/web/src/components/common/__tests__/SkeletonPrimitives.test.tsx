import { describe, it, expect } from 'vitest';
import React from 'react';
import { renderWithProviders } from '@/__tests__/test-utils';
import {
  SkeletonAvatar,
  SkeletonBlock,
  SkeletonLine,
  SkeletonStatValue,
  SkeletonTitle,
} from '../SkeletonPrimitives';

/**
 * P2-4：骨架屏基础件的契约 —— 高度固定、圆角按档位区分、对读屏隐藏。
 */
describe('SkeletonPrimitives', () => {
  it('SkeletonLine 默认 16px 行高并对读屏隐藏', () => {
    const { container } = renderWithProviders(<SkeletonLine />);
    const el = container.querySelector('.MuiSkeleton-root') as HTMLElement;
    expect(el).not.toBeNull();
    expect(el.getAttribute('aria-hidden')).toBe('true');
    expect(el.style.height).toBe('16px');
  });

  it('SkeletonTitle / SkeletonStatValue 使用各自固定高度', () => {
    const { container } = renderWithProviders(
      <>
        <SkeletonTitle />
        <SkeletonStatValue />
      </>
    );
    const [title, stat] = Array.from(
      container.querySelectorAll('.MuiSkeleton-root')
    ) as HTMLElement[];
    expect(title.style.height).toBe('24px');
    expect(stat.style.height).toBe('32px');
  });

  it('SkeletonAvatar 为正方形圆形占位', () => {
    const { container } = renderWithProviders(<SkeletonAvatar size={28} />);
    const el = container.querySelector('.MuiSkeleton-circular') as HTMLElement;
    expect(el.style.width).toBe('28px');
    expect(el.style.height).toBe('28px');
  });

  it('SkeletonBlock 默认块高 120px，档位不同生成的样式类不同', () => {
    const { container } = renderWithProviders(
      <>
        <SkeletonBlock radius='xs' />
        <SkeletonBlock radius='md' />
      </>
    );
    const [xs, md] = Array.from(container.querySelectorAll('.MuiSkeleton-root')) as HTMLElement[];
    expect(xs.style.height).toBe('120px');
    // 圆角经 sx 生成类，令牌取值本身由设计令牌门禁（check-design-tokens）把关
    expect(xs.className).not.toBe(md.className);
  });
});
