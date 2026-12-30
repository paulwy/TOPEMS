import { createRequire } from 'node:module';
import { RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import { describe, it } from 'vitest';

/**
 * `topems-design/no-text-font-size` 的单测。
 *
 * 第 36 轮把字号侧 10 个令牌（xs/sm/base/compact/md/lg/xl/2xl/3xl/4xl）从 `--text-*` 改名为
 * `--type-*`，因为 `--text-*` 已被前景色（primary/secondary/tertiary/disabled/inverse/
 * on-accent*）占着，同一份 CSS 里两个 `var(--text-*)` 一个指字号、一个指颜色，读不出区别。
 * 规则禁止再写旧名字（静态字符串），颜色名照旧放行。
 */

const require = createRequire(import.meta.url);
// eslint-disable-next-line @typescript-eslint/no-var-requires
const plugin = require('../../scripts/eslint-plugin-topems-design.cjs');
const rule = plugin.rules['no-text-font-size'];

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

tester.run('no-text-font-size', rule, {
  valid: [
    {
      name: '改名后的字号写法',
      code: "const sx = { fontSize: 'var(--type-sm)' };",
    },
    {
      name: '颜色侧 --text-* 照旧放行',
      code: "const sx = { color: 'var(--text-secondary)' };",
    },
    {
      name: '颜色名与字号名同文件出现，只放行颜色',
      code: "const sx = { color: 'var(--text-tertiary)', fontSize: 'var(--type-base)' };",
    },
    {
      name: '前缀相近但不在名单里（如 --text-on-accent-muted）不报',
      code: "const sx = { color: 'var(--text-on-accent-muted)' };",
    },
    {
      name: '变量拼接不做静态判定',
      code: 'const sx = { fontSize: sizeVar };',
    },
  ],
  invalid: [
    {
      name: '对象字面量里写旧字号名',
      code: "const sx = { fontSize: 'var(--text-sm)' };",
      errors: [{ messageId: 'textFontSize', data: { name: 'sm' } }],
    },
    {
      name: '模板字符串里写旧字号名',
      code: 'const css = `font-size: var(--text-base);`;',
      errors: [{ messageId: 'textFontSize', data: { name: 'base' } }],
    },
    {
      name: '数字开头的档位名同样受管',
      code: "const sx = { fontSize: 'var(--text-4xl)' };",
      errors: [{ messageId: 'textFontSize', data: { name: '4xl' } }],
    },
    {
      name: '一字符串里两个旧名各报一次',
      code: "const css = 'font-size: var(--text-xs); line-height: var(--text-lg)';",
      errors: [
        { messageId: 'textFontSize', data: { name: 'xs' } },
        { messageId: 'textFontSize', data: { name: 'lg' } },
      ],
    },
    {
      name: 'compact 这类非标准后缀也要抓',
      code: "const sx = { fontSize: 'var(--text-compact)' };",
      errors: [{ messageId: 'textFontSize', data: { name: 'compact' } }],
    },
  ],
});
