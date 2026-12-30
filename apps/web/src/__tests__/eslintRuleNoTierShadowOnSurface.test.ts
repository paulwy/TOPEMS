import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-tier-shadow-on-surface` 的单测。
 *
 * 这条规则靠「JSX 打开标签栈 + 属性栈」判定当前 `boxShadow` 落在哪一个元素上，
 * 比纯文本匹配脆弱，所以用 RuleTester 把正反例固定下来。
 * 第 27 轮只盯 Card / MuiCard / Paper / IconButton；第 28 轮放开到全部元素（Box / div 也在内，
 * 且 `style` 与 `sx` 同等对待），因为剩下 47 处档位阴影恰好全落在 Box / div 上。
 * - 任何元素在 sx / style 里写档位 → 必报（含三元式、中括号取值、嵌套在 Box 里）；
 * - 语义令牌（card / card-flat / panel / control / …）与 `'none'` → 不报；
 * - 不在 JSX 属性里的样式对象（theme 覆盖、`slotProps.paper.sx`、低代码默认样式）**也**报，
 *   因为没有标签名可指，message 里用「这个样式对象」代替元素名。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-tier-shadow-on-surface'];

RuleTester.describe = describe;
RuleTester.it = it;
RuleTester.itOnly = it.only;

const tester = new RuleTester({
  languageOptions: {
    parser: tsParser,
    parserOptions: {
      ecmaVersion: 2022,
      sourceType: 'module',
      ecmaFeatures: { jsx: true },
    },
  },
});

tester.run('no-tier-shadow-on-surface', rule, {
  valid: [
    {
      name: 'Paper 写面板语义令牌',
      code: 'const a = <Paper sx={{ boxShadow: "var(--elevation-panel)" }} />;',
    },
    {
      name: 'Card 刻意平面',
      code: 'const a = <Card sx={{ boxShadow: "none", border: "1px solid" }} />;',
    },
    {
      name: 'IconButton 写控件语义令牌',
      code: 'const a = <IconButton sx={{ boxShadow: "var(--elevation-control)" }} />;',
    },
    {
      name: 'Box 写扁平面令牌（第 28 轮放开后的正例）',
      code: 'const a = <Box sx={{ boxShadow: "var(--elevation-card-flat)" }} />;',
    },
    {
      name: 'div 在 style 里写扁平面令牌',
      code: 'const a = <div style={{ boxShadow: "var(--elevation-card-flat)" }} />;',
    },
    {
      name: '其他属性里的 shadows 不算（不是 boxShadow 键）',
      code: 'const a = <Box sx={{ border: "1px solid", color: "text.primary" }} />;',
    },
    {
      name: '样式对象里写语义令牌',
      code: 'const a = { paper: { sx: { boxShadow: "var(--elevation-dialog)" } } };',
    },
  ],
  invalid: [
    {
      name: 'Paper 写 sm 档',
      code: 'const a = <Paper sx={{ boxShadow: designTokens.shadows.sm }} />;',
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: 'Card 用中括号取 2xl 档',
      code: "const a = <Card sx={{ boxShadow: designTokens.shadows['2xl'] }} />;",
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: 'IconButton 三元式里挑档位（第 27 轮真实漏网写法）',
      code: 'const a = <IconButton sx={{ boxShadow: active ? designTokens.shadows.md : designTokens.shadows.none }} />;',
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: 'MuiCard 别名同样在名单内',
      code: 'const a = <MuiCard sx={{ boxShadow: designTokens.shadows.lg }} />;',
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: 'Box 写 xs 档（第 28 轮起也报）',
      code: 'const a = <Box sx={{ boxShadow: designTokens.shadows.xs }} />;',
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: 'div 在 style 里写 sm 档（第 28 轮起也报）',
      code: 'const a = <div style={{ boxShadow: designTokens.shadows.sm }} />;',
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: 'Box 上的三元式（sticky 条件档）',
      code: 'const a = <Box sx={{ boxShadow: sticky ? designTokens.shadows.sm : undefined }} />;',
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: '不在 JSX 属性里的样式对象也报（slotProps.paper.sx）',
      code: "const a = { paper: { sx: { boxShadow: designTokens.shadows['2xl'] } } };",
      errors: [{ messageId: 'tierOnSurface' }],
    },
    {
      name: '嵌在 Box 里的 Paper 写档位：两层各报一次',
      code: 'const a = <Box sx={{ boxShadow: designTokens.shadows.xs }}><Paper sx={{ boxShadow: designTokens.shadows.md }} /></Box>;',
      errors: [{ messageId: 'tierOnSurface' }, { messageId: 'tierOnSurface' }],
    },
  ],
});
