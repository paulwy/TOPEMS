/**
 * 共享 MUI sx 常量 — 收敛模板层重复度最高的布局取值。
 *
 * P1-2：页面左右内边距此前在 PageContainer / ListPageTemplate / PageHeader /
 * StatsCards 等模板里各写一遍 `{ xs: 2, sm: 3 }`（MUI 倍数），改一处就会与
 * 其它页面错位。这里统一走 CSS 间距令牌：xs `--space-4`(16px)、sm 及以上
 * `--space-6`(24px)，与原来的 2/3 倍数取值等价，视觉不变。
 */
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
