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
