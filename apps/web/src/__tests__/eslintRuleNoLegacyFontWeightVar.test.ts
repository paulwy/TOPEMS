import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-legacy-font-weight-var` 的单测。
 *
 * 第 39 轮把 `var(--font-medium)` 这类旧名（108 处 / 49 文件）等值改名成
 * `var(--font-weight-medium)`：`--font-*` 前缀此前同时是字族、字重与字号三种含义。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-legacy-font-weight-var'];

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

tester.run('no-legacy-font-weight-var', rule, {
  valid: [
    {
      name: '新名字重',
      code: "const s = { fontWeight: 'var(--font-weight-semibold)' };",
    },
    {
      name: '字族不受影响',
      code: "const s = { fontFamily: 'var(--font-mono)' };",
    },
    {
      name: '字号不受影响',
      code: "const s = { fontSize: 'var(--font-size-sm)' };",
    },
    {
      name: '数字字重（MUI sx 常用）',
      code: 'const s = { fontWeight: 600 };',
    },
    {
      name: '前缀相近但不匹配',
      code: "const s = { fontFamily: 'var(--font-ui), var(--font-brand)' };",
    },
  ],
  invalid: [
    {
      name: '模板字符串里的旧名',
      code: 'const s = `font-weight: var(--font-medium);`;',
      errors: [{ messageId: 'legacyFontWeightVar', data: { name: 'medium' } }],
    },
    {
      name: 'semibold 旧名',
      code: "const s = { fontWeight: 'var(--font-semibold)' };",
      errors: [{ messageId: 'legacyFontWeightVar', data: { name: 'semibold' } }],
    },
    {
      name: 'bold 旧名带兜底',
      code: "const s = 'var(--font-bold, 700)';",
      errors: [{ messageId: 'legacyFontWeightVar', data: { name: 'bold' } }],
    },
    {
      name: 'normal 旧名',
      code: "const s = { fontWeight: 'var(--font-normal)' };",
      errors: [{ messageId: 'legacyFontWeightVar', data: { name: 'normal' } }],
    },
    {
      name: '一行两处各报一次',
      code: "const s = 'var(--font-medium) var(--font-bold)';",
      errors: [
        { messageId: 'legacyFontWeightVar', data: { name: 'medium' } },
        { messageId: 'legacyFontWeightVar', data: { name: 'bold' } },
      ],
    },
  ],
});
