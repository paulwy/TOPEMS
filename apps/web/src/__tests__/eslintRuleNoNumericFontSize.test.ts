import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-numeric-font-size` 的单测。
 *
 * 第 38 轮把 sx / style 里 917 处等值 px 字号换成令牌，剩下的数字分两类：recharts 的
 * tick / label 必须 number、以及没有对应档位的细值（10 / 15 / 22 / 64 …）。规则只对
 * 「已有令牌等值」的数字判红，并且跳过图表配置对象内部。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-numeric-font-size'];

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

tester.run('no-numeric-font-size', rule, {
  valid: [
    {
      name: '令牌取值',
      code: 'const sx = { fontSize: designTokens.typography.fontSize.xs };',
    },
    {
      name: '无对应档位的细值放行',
      code: 'const sx = { fontSize: 10 };',
    },
    {
      name: 'recharts tick 必须 number',
      code: 'const el = <YAxis tick={{ fill: "#000", fontSize: 12 }} />;',
    },
    {
      name: 'recharts label 必须 number',
      code: 'const cfg = { label: { value: "S1", fontSize: 14 } };',
    },
    {
      name: '非 fontSize 属性不管',
      code: 'const sx = { lineHeight: 12 };',
    },
  ],
  invalid: [
    {
      name: 'sx 里写 12',
      code: 'const sx = { fontSize: 12 };',
      errors: [
        {
          messageId: 'numericFontSize',
          data: { value: '12', token: 'designTokens.typography.fontSize.xs（12px）' },
        },
      ],
    },
    {
      name: 'sx 里写 14',
      code: 'const el = <Box sx={{ fontSize: 14 }} />;',
      errors: [
        {
          messageId: 'numericFontSize',
          data: { value: '14', token: 'designTokens.typography.fontSize.sm（14px）' },
        },
      ],
    },
    {
      name: '13px 有 scale 键',
      code: 'const sx = { fontSize: 13 };',
      errors: [
        {
          messageId: 'numericFontSize',
          data: {
            value: '13',
            token: "designTokens.typography.fontSize.scale['0.8125rem']（13px）",
          },
        },
      ],
    },
    {
      name: '嵌套在 hover 里也要抓',
      code: "const sx = { '&:hover': { fontSize: 16 } };",
      errors: [
        {
          messageId: 'numericFontSize',
          data: { value: '16', token: 'designTokens.typography.fontSize.base（16px）' },
        },
      ],
    },
    {
      name: '同一个对象两个数字各报一次',
      code: 'const sx = { fontSize: 24, "& .title": { fontSize: 48 } };',
      errors: [
        {
          messageId: 'numericFontSize',
          data: { value: '24', token: "designTokens.typography.fontSize['2xl']（24px）" },
        },
        {
          messageId: 'numericFontSize',
          data: { value: '48', token: "designTokens.typography.fontSize['5xl']（48px）" },
        },
      ],
    },
  ],
});
