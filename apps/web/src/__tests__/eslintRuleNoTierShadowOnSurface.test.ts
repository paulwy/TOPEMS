import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * 第 27 轮守卫的单测：`topems-design/no-tier-shadow-on-surface`。
 *
 * 这条规则靠「JSX 打开标签栈 + 属性栈」判定当前 `boxShadow` 落在哪一个元素上，
 * 比纯文本匹配脆弱，所以用 RuleTester 把正反例固定下来：
 * - 四类面/控件（Card / MuiCard / Paper / IconButton）写档位 → 必报；
 * - 同一个档位写在 Box / div 上 → 不报（扁形容器不在本轮口径内）；
 * - 语义令牌与 `'none'` → 不报；
 * - 三元式里任一支是档位 → 报（第 27 轮真实漏网的就是这种写法）。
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
      name: 'Box 不在名单内，写档位不报',
      code: 'const a = <Box sx={{ boxShadow: designTokens.shadows.xs }} />;',
    },
    {
      name: 'Box 里嵌一个不写阴影的 Paper',
      code: 'const a = <Box sx={{ boxShadow: designTokens.shadows.xs }}><Paper /></Box>;',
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
      name: '嵌在 Box 里的 Paper 写档位仍要报',
      code: 'const a = <Box sx={{ boxShadow: designTokens.shadows.xs }}><Paper sx={{ boxShadow: designTokens.shadows.md }} /></Box>;',
      errors: [{ messageId: 'tierOnSurface' }],
    },
  ],
});
