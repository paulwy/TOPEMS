/**
 * 共享 MUI sx 常量 — 收敛模板层重复度最高的布局取值。
 *
 * P1-2：页面左右内边距此前在 PageContainer / ListPageTemplate / PageHeader /
 * StatsCards 等模板里各写一遍 `{ xs: 2, sm: 3 }`（MUI 倍数），改一处就会与
 * 其它页面错位。这里统一走 CSS 间距令牌：xs `--space-4`(16px)、sm 及以上
 * `--space-6`(24px)，与原来的 2/3 倍数取值等价，视觉不变。
 */

import type { CSSProperties } from 'react';
import type { SxProps, Theme } from '@mui/material';
import { LINE_HEIGHT } from '@topems/tokens';

export const pagePadXSx = {
  px: { xs: 'var(--space-4)', sm: 'var(--space-6)' },
} as const;

/**
 * P1-3：页面纵向节奏。模板里页面模块之间的间距此前 16px / 24px 混用
 * （PageHeader 之下 `mt: 2`=16px、DetailPageTemplate 各段 `mb: 3`=24px），
 * 导致同一套模板在不同页面上下留白不一致。统一两档：
 *
 * - `sectionGapSx`：页面模块之间（头部 / 统计卡 / 工具栏 / 内容区之间）= 24px
 * - `blockGapSx`：模块内部相邻区块之间 = 16px
 */
export const sectionGapSx = { mb: 'var(--layout-section-gap)' } as const;
export const blockGapSx = { mb: 'var(--layout-block-gap)' } as const;

/**
 * P1-4：多行截断配方。
 *
 * SCM 各弹窗此前逐处手写 `display: '-webkit-box'` + `WebkitLineClamp` +
 * `WebkitBoxOrient: 'vertical'` + `overflow: 'hidden'` + `lineHeight: 1.4`
 * 五个属性（13 处），任一处漏写就不生效。收敛成一个工厂：行数显式传入，
 * 行高走 `LINE_HEIGHT.compact`。
 *
 * 三者必须同时成立才生效 —— `-webkit-box` 提供截断盒、`vertical` 决定
 * 按行截、`hidden` 负责裁掉溢出。
 *
 * 第 47 轮补两处缺口：
 * - `lineHeight` 变成可选第二参（默认 `compact`）—— 此前 15 处手写里有一处
 *   （`ModuleCard` 的卡片描述）显式取 `normal` 撑卡片高度，不能为统一而改它；
 * - 新增 `lineClampStyle`，给只能吃 React `style` 的 `<p>` 用（两处在
 *   `NotificationItem` / `ProjectTemplateCard`，`sx` 走不进去）。两者共用同一份
 *   属性定义，避免「sx 版改了、style 版忘了」。
 */
const lineClampBase = (lines: number, lineHeight: number = LINE_HEIGHT.compact) => ({
  display: '-webkit-box' as const,
  WebkitLineClamp: lines,
  WebkitBoxOrient: 'vertical' as const,
  overflow: 'hidden' as const,
  lineHeight,
});

export const lineClampSx = (lines: number, lineHeight?: number): SxProps<Theme> =>
  lineClampBase(lines, lineHeight);

export const lineClampStyle = (lines: number, lineHeight?: number): CSSProperties =>
  lineClampBase(lines, lineHeight);

/**
 * P1-4：附注小字配方。
 *
 * `caption` 变体下的整块说明文字（`display: 'block'` 让多行文案按块排版，
 * 不吃到 flex/inline 的基线），行高取 `snug`（5 处原为 1.35）。
 * 颜色仍按语义由调用处传入（`text.secondary` / `error.main` / 条件表达式），
 * 不在配方里固定。
 */
export const captionHintSx = {
  display: 'block',
  lineHeight: LINE_HEIGHT.snug,
} as const;
