import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-rem-font-size-literal` 的单测。
 *
 * 第 37 轮：`fontSize: '0.75rem'` 这种绕过令牌直接写字面量的写法（业务代码 7 处、tokens
 * 定义层 12 处）没有守卫。规则只判 Property 的 key 为 `fontSize`、值为静态 rem 字符串；
 * 数字、语义键、CSS 变量、带插值的模板一律放行。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-rem-font-size-literal'];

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

tester.run('no-rem-font-size-literal', rule, {
  valid: [
    {
      name: '语义键取值',
      code: 'const sx = { fontSize: designTokens.typography.fontSize.sm };',
    },
    {
      name: '刻度外走 scale 取值',
      code: "const sx = { fontSize: designTokens.typography.fontSize.scale['0.7rem'] };",
    },
    {
      name: '数字（MUI 的 px 语义）不报',
      code: 'const sx = { fontSize: 14 };',
    },
    {
      name: 'CSS 变量不报',
      code: "const sx = { fontSize: 'var(--type-sm)' };",
    },
    {
      name: '带插值的模板不做静态判定',
      code: 'const sx = { fontSize: `${size}rem` };',
    },
  ],
  invalid: [
    {
      name: '刻度内字面量',
      code: "const sx = { fontSize: '0.875rem' };",
      errors: [{ messageId: 'remLiteral', data: { value: '0.875rem' } }],
    },
    {
      name: '刻度外字面量',
      code: "const sx = { fontSize: '0.7rem' };",
      errors: [{ messageId: 'remLiteral', data: { value: '0.7rem' } }],
    },
    {
      name: '无插值模板字符串同样受管',
      code: 'const sx = { fontSize: `2rem` };',
      errors: [{ messageId: 'remLiteral', data: { value: '2rem' } }],
    },
    {
      name: 'JSX sx 属性里的字面量',
      code: "const el = <Box sx={{ fontSize: '0.625rem' }} />;",
      errors: [{ messageId: 'remLiteral', data: { value: '0.625rem' } }],
    },
    {
      name: '相邻两个 rem 值各报一次',
      code: "const sx = { fontSize: '1.125rem', '&:hover': { fontSize: '0.75rem' } };",
      errors: [
        { messageId: 'remLiteral', data: { value: '1.125rem' } },
        { messageId: 'remLiteral', data: { value: '0.75rem' } },
      ],
    },
  ],
});
