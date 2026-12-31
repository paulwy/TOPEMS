import js from '@eslint/js';
import ts from 'typescript-eslint';
import jsxA11y from 'eslint-plugin-jsx-a11y';
import reactHooks from 'eslint-plugin-react-hooks';
import reactRefresh from 'eslint-plugin-react-refresh';
import prettier from 'eslint-plugin-prettier';
import prettierConfig from 'eslint-config-prettier';
import globals from 'globals';
import { createRequire } from 'node:module';

// eslint.config.js 是 ESM，而设计系统插件是 CommonJS；用 createRequire 复用同一份插件实现，
// 避免 CI 的根 `pnpm lint`（走本配置）与 apps/web 内的 eslint 出现两套规则口径。
const requireLocal = createRequire(import.meta.url);
const topemsDesignPlugin = requireLocal('./apps/web/scripts/eslint-plugin-topems-design.cjs');

export default ts.config(
  {
    ignores: [
      '**/dist/**',
      '**/node_modules/**',
      '.trae-cn/**',
      '.uploads/**',
      '**/*.cjs',
      '**/*.js',
      '**/generated/**',
      '**/setupTests.ts',
      '**/playwright.config.*.ts',
      'apps/web/src/api/ai/generated/**',
      'apps/web/src/components/bff/**',
      'apps/web/src/components/ai/knowledge-graph/**',
      'apps/web/src/components/ai/multi-agent/**',
      'apps/web/src/components/ai/rag/**',
      'apps/web/src/design-system/**',
      'apps/web/src/hooks/bff/**',
      'apps/web/src/modules/_archive/**',
      'apps/web/src/api/erp/index.ts',
    ],
  },
  js.configs.recommended,
  ...ts.configs.recommended,
  {
    files: ['**/*.{ts,tsx}'],
    languageOptions: {
      parserOptions: {
        projectService: false,
        project: false,
      },
    },
  },
  {
    files: ['**/*.test.{ts,tsx}', '**/*.spec.{ts,tsx}'],
    languageOptions: {
      globals: {
        ...globals.vitest,
        ...globals.jest,
      },
    },
  },
  {
    // Node ESM 测试文件（node --test，如 packages/*/tests/*.test.mjs）
    files: ['**/*.test.mjs', '**/*.spec.mjs'],
    languageOptions: {
      globals: {
        ...globals.node,
      },
    },
  },
  {
    files: ['**/*.{ts,tsx}'],
    plugins: {
      'react-hooks': reactHooks,
      'react-refresh': reactRefresh,
      prettier,
    },
    settings: {
      react: { version: 'detect' },
    },
    rules: {
      ...reactHooks.configs.recommended.rules,
      'react-hooks/set-state-in-effect': 'off',
      'react-refresh/only-export-components': ['warn', { allowConstantExport: true }],
      '@typescript-eslint/no-unused-vars': ['warn', { argsIgnorePattern: '^_' }],
      '@typescript-eslint/no-explicit-any': 'warn',
      '@typescript-eslint/no-empty-object-type': 'off',
    },
  },
  {
    files: ['**/*.{ts,tsx}'],
    plugins: {
      'jsx-a11y': jsxA11y,
    },
    rules: {
      // Enable recommended rules with some relaxed settings
      'jsx-a11y/anchor-is-valid': 'warn',
      'jsx-a11y/alt-text': 'warn',
      'jsx-a11y/aria-props': 'warn',
      'jsx-a11y/heading-has-content': 'off', // Too noisy for dashboard pages
      'jsx-a11y/img-redundant-alt': 'warn',
      'jsx-a11y/no-onchange': 'off', // MUI Select uses onchange
      'jsx-a11y/click-events-have-key-events': 'warn',
      'jsx-a11y/no-static-element-interactions': 'warn',
    },
  },
  {
    // W4-D：页面实现属于路由层，业务代码不得跨层直接 import `@/pages/*`。
    // 例外仅限路由装配（module-configs / routes / DynamicRoutes）与测试。
    files: ['apps/web/src/**/*.{ts,tsx}'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          paths: [
            {
              name: '@mui/material',
              importNames: ['Skeleton'],
              message:
                '骨架占位统一走 components/common/SkeletonPrimitives（SkeletonLine / SkeletonTitle / SkeletonStatValue / SkeletonAvatar / SkeletonBlock），不要再用 MUI 的 Skeleton 手搓尺寸与圆角。',
            },
          ],
          patterns: [
            {
              group: ['@/pages/*'],
              message:
                '禁止跨层 import 页面实现；请在 components/ 或 api/ 中抽取共享实现，仅 module-configs/routes 可装配页面。',
            },
          ],
        },
      ],
    },
  },
  {
    // 阴影统一走 --elevation-* 令牌：禁止 MUI 的 shadow 数字阶梯（boxShadow: 1..24 / theme.shadows[n]）。
    // 数字下标不表达层级语义，亮/暗主题也无法各自调整，故在 CI 侧判红。
    files: ['apps/web/src/**/*.{ts,tsx}'],
    plugins: { 'topems-design': topemsDesignPlugin },
    rules: {
      'topems-design/no-numeric-shadow': 'error',
      // 悬停态只表达「抬起来」一个语义：档位取值会让同一套卡片出现 xs..2xl 五种强度。
      'topems-design/no-tier-shadow-hover': 'error',
      'topems-design/no-tier-shadow-on-surface': 'error',
      'topems-design/no-numeric-elevation': 'error',
      'topems-design/no-rem-keyed-font-size': 'error',
      'topems-design/no-duration-literal': 'error',
      'topems-design/no-text-font-size': 'error',
      'topems-design/no-rem-font-size-literal': 'error',
      'topems-design/no-numeric-font-size': 'error',
      'topems-design/no-legacy-font-weight-var': 'error',
    },
  },
  {
    // 共享组件包同样渲染在 Web 里，阴影口径必须一致（第 26 轮发现 CommandPalette
    // 还在用 `boxShadow: 24` 的数字阶梯，规则当时只覆盖了 apps/web）。
    files: ['packages/*/src/**/*.{ts,tsx}'],
    plugins: { 'topems-design': topemsDesignPlugin },
    rules: {
      'topems-design/no-numeric-shadow': 'error',
      'topems-design/no-tier-shadow-hover': 'error',
      'topems-design/no-tier-shadow-on-surface': 'error',
      'topems-design/no-numeric-elevation': 'error',
      'topems-design/no-rem-keyed-font-size': 'error',
      'topems-design/no-duration-literal': 'error',
      'topems-design/no-text-font-size': 'error',
      'topems-design/no-rem-font-size-literal': 'error',
      'topems-design/no-numeric-font-size': 'error',
      'topems-design/no-legacy-font-weight-var': 'error',
    },
  },
  {
    // 唯一允许直接使用 MUI `Skeleton` 的地方：基础件自身。
    files: ['apps/web/src/components/common/SkeletonPrimitives.tsx'],
    rules: { 'no-restricted-imports': 'off' },
  },
  {
    files: [
      'apps/web/src/module-configs/**/*.{ts,tsx}',
      'apps/web/src/routes/**/*.{ts,tsx}',
      'apps/web/src/components/DynamicRoutes.tsx',
      'apps/web/src/**/__tests__/**/*.{ts,tsx}',
      'apps/web/src/**/*.test.{ts,tsx}',
      'apps/web/src/**/*.spec.{ts,tsx}',
    ],
    rules: { 'no-restricted-imports': 'off' },
  },
  prettierConfig
);
