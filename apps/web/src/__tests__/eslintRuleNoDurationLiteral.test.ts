import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-duration-literal` 的单测。
 *
 * 时长有六档：instant 0ms / fast 150ms / normal 200ms / slow 300ms / deliberate 500ms /
 * skeleton 2000ms（另有 base 250ms）。第 31 轮把刻度内 224 个字面量换成等值令牌，
 * 视觉零变化。规则只锁 transition / transitionDuration 的字符串时长；刻度外的
 * 0.1s / 0.4s / 0.6s 与 prefers-reduced-motion 的 0.01ms 放行，animation 不在本片范围。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-duration-literal'];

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

tester.run('no-duration-literal', rule, {
  valid: [
    {
      name: '令牌化写法（收敛后的标准形态）',
      code: "const sx = { transition: 'opacity var(--duration-normal) ease' };",
    },
    {
      name: '刻度外 0.4s 没有对应档，放行',
      code: "const sx = { transition: 'all 0.4s cubic-bezier(0.175, 0.885, 0.32, 1.275)' };",
    },
    {
      name: 'prefers-reduced-motion 的 0.01ms 放行',
      code: "const css = { transition: 'none 0.01ms' };",
    },
    {
      name: 'animation 时长不在本片范围',
      code: "const sx = { animation: 'spin 1s linear infinite' };",
    },
    {
      name: '非字符串取值（变量/函数）不做静态判定',
      code: 'const sx = { transitionDuration: durationFromProps };',
    },
  ],
  invalid: [
    {
      name: '0.2s 应换 normal',
      code: "const sx = { transition: 'all 0.2s ease' };",
      errors: [{ messageId: 'durationLiteral', data: { value: '0.2s' } }],
    },
    {
      name: '0.15s 应换 fast',
      code: "const sx = { transition: 'opacity 0.15s ease-out' };",
      errors: [{ messageId: 'durationLiteral', data: { value: '0.15s' } }],
    },
    {
      name: '毫秒写法 300ms 应换 slow',
      code: 'const sx = { transition: `transform 300ms ease` };',
      errors: [{ messageId: 'durationLiteral', data: { value: '300ms' } }],
    },
    {
      name: 'transitionDuration 单属性同样受管',
      code: "const sx = { transitionDuration: '0.25s' };",
      errors: [{ messageId: 'durationLiteral', data: { value: '0.25s' } }],
    },
    {
      name: '一行里两段时长各报一次',
      code: "const sx = { transition: 'transform 0.2s ease, box-shadow 0.3s ease' };",
      errors: [
        { messageId: 'durationLiteral', data: { value: '0.2s' } },
        { messageId: 'durationLiteral', data: { value: '0.3s' } },
      ],
    },
    {
      name: '缓动函数里的小数不误报，只报时长',
      code: "const sx = { transition: 'all 0.5s cubic-bezier(0.4, 0, 0.2, 1)' };",
      errors: [{ messageId: 'durationLiteral', data: { value: '0.5s' } }],
    },
  ],
});
