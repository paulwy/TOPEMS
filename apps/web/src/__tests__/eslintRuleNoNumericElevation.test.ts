import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-numeric-elevation` 的单测。
 *
 * `<Paper elevation={2}>` 走的是 Paper 的 `elevation` prop → `theme.shadows[2]`，完全不经过 `sx`，
 * 是第 24~28 轮收口之后最后一条能退回数字档的路。判据只认能静态读出的数字字面量（含三元式、
 * 逻辑式的任一支），变量透传不报；`elevation={0}` 保留——它显式声明「这块面没有影子」。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-numeric-elevation'];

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

tester.run('no-numeric-elevation', rule, {
  valid: [
    {
      name: 'elevation={0} 显式写平面',
      code: 'const a = <Paper elevation={0} sx={{ border: "1px solid" }} />;',
    },
    {
      name: '完全不写 elevation',
      code: 'const a = <Paper sx={{ boxShadow: "var(--elevation-card-flat)" }} />;',
    },
    {
      name: '变量透传不报（由调用方负责）',
      code: 'const a = <Paper elevation={elevation} />;',
    },
    {
      name: 'Card 写 0 并配语义令牌',
      code: 'const a = <Card elevation={0} sx={{ boxShadow: "var(--elevation-card)" }} />;',
    },
    {
      name: '其他属性里的数字不管',
      code: 'const a = <Paper square tabIndex={2} />;',
    },
  ],
  invalid: [
    {
      name: 'elevation={1}（存量最多的非零档）',
      code: 'const a = <Paper elevation={1} />;',
      errors: [{ messageId: 'numericElevation' }],
    },
    {
      name: 'elevation={2}',
      code: 'const a = <Paper elevation={2} sx={{ p: 2 }} />;',
      errors: [{ messageId: 'numericElevation' }],
    },
    {
      name: 'elevation={8}',
      code: 'const a = <Paper elevation={8} sx={{ position: "fixed", bottom: 0 }} />;',
      errors: [{ messageId: 'numericElevation' }],
    },
    {
      name: '三元式挑档位（画布节点选中态）',
      code: 'const a = <Paper elevation={isSelected ? 3 : 1} />;',
      errors: [{ messageId: 'numericElevation' }],
    },
    {
      name: '三元式另一支是 0 也报',
      code: 'const a = <Paper elevation={sticky ? 4 : 0} />;',
      errors: [{ messageId: 'numericElevation' }],
    },
    {
      name: '逻辑式里出现数字档',
      code: 'const a = <Paper elevation={raised && 2} />;',
      errors: [{ messageId: 'numericElevation' }],
    },
  ],
});
