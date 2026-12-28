import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-rem-keyed-font-size` 的单测。
 *
 * 字号有两层：语义键（`fontSize.xs|sm|base|…`，同值也产出 `--font-size-*`）和兼容桶
 * `fontSize.scale['0.875rem']`。第 30 轮之前 626 处字号全走兼容桶，语义键只用 22 处。
 * 规则只锁「刻度内、已有语义键」的 rem 键；刻度外的精细值（0.7rem = 11.2px 这类密集
 * 表格/徽标用值）没有语义名，继续放行。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-rem-keyed-font-size'];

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

tester.run('no-rem-keyed-font-size', rule, {
  valid: [
    {
      name: '语义键（收敛后的标准写法）',
      code: 'const sx = { fontSize: designTokens.typography.fontSize.sm };',
    },
    {
      name: '带数字的语义键用方括号，同样放行',
      code: "const sx = { fontSize: designTokens.typography.fontSize['2xl'] };",
    },
    {
      name: '刻度外的精细值仍可走 scale',
      code: "const sx = { fontSize: designTokens.typography.fontSize.scale['0.7rem'] };",
    },
    {
      name: '变量键不判（由调用方负责）',
      code: 'const sx = { fontSize: designTokens.typography.fontSize.scale[size] };',
    },
    {
      name: '别的 scale 桶不受影响',
      code: "const a = designTokens.spacing.scale['0.875rem'];",
    },
  ],
  invalid: [
    {
      name: '0.875rem = sm（存量 416 处，最多的一档）',
      code: "const sx = { fontSize: designTokens.typography.fontSize.scale['0.875rem'] };",
      errors: [{ messageId: 'remKeyed' }],
    },
    {
      name: '0.75rem = xs',
      code: "const sx = { fontSize: designTokens.typography.fontSize.scale['0.75rem'] };",
      errors: [{ messageId: 'remKeyed' }],
    },
    {
      name: '1rem = base',
      code: "const sx = { fontSize: designTokens.typography.fontSize.scale['1rem'] };",
      errors: [{ messageId: 'remKeyed' }],
    },
    {
      name: '1.5rem = 2xl',
      code: "const sx = { fontSize: designTokens.typography.fontSize.scale['1.5rem'] };",
      errors: [{ messageId: 'remKeyed' }],
    },
    {
      name: '双引号写法一样判',
      code: 'const sx = { fontSize: designTokens.typography.fontSize.scale["1.125rem"] };',
      errors: [{ messageId: 'remKeyed' }],
    },
    {
      name: '一行里多处只报命中的那些',
      code: "const a = [designTokens.typography.fontSize.scale['0.6rem'], designTokens.typography.fontSize.scale['3rem']];",
      errors: [{ messageId: 'remKeyed' }],
    },
  ],
});
