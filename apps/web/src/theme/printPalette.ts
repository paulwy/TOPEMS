/**
 * 打印 / 导出调色板（第 50 轮）
 *
 * 为什么单独一份：`DataExport` 的 PDF 导出是 `window.open('') + document.write()`，那个窗口
 * **没有应用的样式表**，`var(--border-default)` 这类写法落进去是无效 CSS —— 第 32 轮踩过，
 * 当时写的是 `designTokens.spacing.lg` / `grey[100]` / `var(--divider)`，导出预览是一张无样式裸表。
 * 所以这里必须是具体值，不能是变量。
 *
 * 取值口径：打印不随主题切换，一律取 `theme/semantic-surfaces.css` **亮色档**的值。
 *
 *   --border-default   #e4e4e7  → border
 *   --surface-2        #f4f4f5  → headerBg
 *   --text-tertiary    #71717a  → mutedText
 *
 * 令牌侧改值时必须同步这里：`__tests__/printPaletteGuard.test.ts` 会读 CSS 逐项比对
 * （含 `[data-theme='light']` 与 `@media (prefers-color-scheme: light)` 两个亮色块），
 * 不同步就红。同一份测试还会扫 `components/**` 里的 hex 字面量，防止有人再把色值写回业务代码。
 */
export const PRINT_PALETTE = {
  /** = `--border-default`（亮）：表格线 */
  border: '#e4e4e7',
  /** = `--surface-2`（亮）：表头底色 */
  headerBg: '#f4f4f5',
  /** = `--text-tertiary`（亮）：导出时间等次要文字 */
  mutedText: '#71717a',
} as const;

export type PrintPalette = typeof PRINT_PALETTE;
