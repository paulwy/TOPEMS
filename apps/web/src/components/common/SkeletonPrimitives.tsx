import React from 'react';
import { Skeleton } from '@mui/material';
import type { SxProps, Theme } from '@mui/material/styles';

/**
 * P2-4：骨架屏基础件。
 *
 * 之前各处的 `<Skeleton width={…} height={…} />` 是手写的：同一类占位（一行正文、
 * 一个统计数字、一个头像）在不同组件里高度从 14 到 40 不等，圆角有的走令牌、
 * 有的留 MUI 默认，首屏加载完切到真实内容时会明显跳一下。这里把五类占位收敛成
 * 固定高度 + 令牌圆角，视觉高度与真实排版对齐：
 *
 * - `SkeletonLine`：正文一行，16px 行高（对齐 `body2`）
 * - `SkeletonTitle`：标题一行，24px（对齐 `h6`）
 * - `SkeletonStatValue`：统计数字，32px
 * - `SkeletonAvatar`：头像/图标位，圆形
 * - `SkeletonBlock`：块级占位（图表、表单控件、表格行），圆角按令牌档位
 *
 * 全部 `aria-hidden`，读屏不会把占位当成内容念出来。
 */

type SkeletonCommonProps = {
  width?: number | string;
  height?: number | string;
  sx?: SxProps<Theme>;
};

const hiddenProps = { 'aria-hidden': true } as const;

export const SkeletonLine: React.FC<SkeletonCommonProps> = ({
  width = '100%',
  height = 16,
  sx,
}) => (
  <Skeleton
    variant='text'
    width={width}
    height={height}
    sx={{ borderRadius: 'var(--radius-xs)', ...sx }}
    {...hiddenProps}
  />
);

export const SkeletonTitle: React.FC<SkeletonCommonProps> = ({
  width = '50%',
  height = 24,
  sx,
}) => (
  <Skeleton
    variant='text'
    width={width}
    height={height}
    sx={{ borderRadius: 'var(--radius-xs)', ...sx }}
    {...hiddenProps}
  />
);

export const SkeletonStatValue: React.FC<SkeletonCommonProps> = ({
  width = 80,
  height = 32,
  sx,
}) => (
  <Skeleton
    variant='rounded'
    width={width}
    height={height}
    sx={{ borderRadius: 'var(--radius-sm)', ...sx }}
    {...hiddenProps}
  />
);

export const SkeletonAvatar: React.FC<{ size?: number; sx?: SxProps<Theme> }> = ({
  size = 40,
  sx,
}) => (
  <Skeleton
    variant='circular'
    width={size}
    height={size}
    sx={sx}
    {...hiddenProps}
  />
);

const blockRadius: Record<'none' | 'xs' | 'sm' | 'md' | 'lg', string> = {
  none: '0',
  xs: 'var(--radius-xs)',
  sm: 'var(--radius-sm)',
  md: 'var(--radius-md)',
  lg: 'var(--radius-lg)',
};

export const SkeletonBlock: React.FC<
  SkeletonCommonProps & { radius?: keyof typeof blockRadius }
> = ({ width = '100%', height = 120, radius = 'sm', sx }) => (
  <Skeleton
    variant='rectangular'
    width={width}
    height={height}
    sx={{ borderRadius: blockRadius[radius], ...sx }}
    {...hiddenProps}
  />
);
