/**
 * 主题预设配置（6 套主色方案）
 *
 * ⚠️ 当前状态（2026-10-27 UI 审计确认）：
 *   - 本文件定义的 6 套主色预设（default / emerald / amber / violet / rose / teal）
 *     当前**没有 UI 入口**暴露给用户。
 *   - ThemeSelector 仅提供 light / dark / system 三种模式切换。
 *   - 保留本文件是为了未来 ThemeSelector 扩展主色选择器时使用，请勿删除。
 *   - TODO: 等待 ThemeSelector 扩展主色选择器 UI 后接入（见 ui-redesign-v3.md Phase 2）。
 */
import { designTokens } from '@topems/tokens';
import i18n from '@/i18n';

export interface ThemePreset {
  id: string;
  name: string;
  nameZh: string;
  description: string;
  /** Primary color palette override */
  primary?: {
    50?: string;
    100?: string;
    200?: string;
    300?: string;
    400?: string;
    500?: string;
    600?: string;
    700?: string;
    800?: string;
    900?: string;
    main?: string;
    light?: string;
    dark?: string;
    contrastText?: string;
  };
  /** Secondary color palette override */
  secondary?: {
    50?: string;
    100?: string;
    200?: string;
    300?: string;
    400?: string;
    500?: string;
    600?: string;
    700?: string;
    800?: string;
    900?: string;
    main?: string;
    light?: string;
    dark?: string;
    contrastText?: string;
  };
  /** Accent color (used for special emphasis) */
  accent?: string;
  /** Whether this preset uses a dark background by default */
  defaultDark?: boolean;
  /** CSS gradient class name */
  gradientClass?: string;
}

export const themePresets: ThemePreset[] = [
  {
    id: 'default',
    name: 'TOPEMS Blue',
    nameZh: i18n.t('theme.presets.topems_0'),
    description: i18n.t('theme.presets.k1'),
    primary: {
      50: designTokens.colors.primary[50],
      100: '#e0ebff',
      200: 'var(--color-primary-200, #bfdbfe)',
      300: '#a4c2fc',
      400: '#769cf5',
      500: designTokens.colors.primary.main,
      600: '#365ae3',
      700: '#2a46c2',
      800: 'var(--color-primary-800, #1e40af)',
      900: designTokens.colors.primary[900],
      main: designTokens.colors.primary.main,
      light: '#769cf5',
      dark: '#365ae3',
      contrastText: designTokens.colors.background.paper,
    },
  },
  {
    id: 'green',
    name: 'Emerald',
    nameZh: i18n.t('theme.presets.k2'),
    description: i18n.t('theme.presets.k3'),
    primary: {
      50: '#f0fdf4',
      100: '#dcfce7',
      200: designTokens.colors.success[200],
      300: 'var(--color-success-light, #86efac)',
      400: 'var(--color-success-400, #4ade80)',
      500: designTokens.colors.success.dark,
      600: designTokens.colors.success.dark,
      700: designTokens.colors.success[700],
      800: '#16a34a',
      900: 'var(--color-success-900, #14532d)',
      main: designTokens.colors.success.dark,
      light: 'var(--color-success-400, #4ade80)',
      dark: designTokens.colors.success.dark,
      contrastText: designTokens.colors.background.paper,
    },
  },
  {
    id: 'orange',
    name: 'Amber',
    nameZh: i18n.t('theme.presets.k4'),
    description: i18n.t('theme.presets.k5'),
    primary: {
      50: designTokens.colors.warning[50],
      100: '#fef3c7',
      200: '#fde68a',
      300: 'var(--color-warning-300, #fcd34d)',
      400: '#fbbf24',
      500: designTokens.colors.warning.main,
      600: designTokens.colors.warning.dark,
      700: designTokens.colors.warning[700],
      800: '#9a3412',
      900: 'var(--color-warning-900, #78350f)',
      main: designTokens.colors.warning.main,
      light: '#fbbf24',
      dark: designTokens.colors.warning.dark,
      contrastText: '#000000',
    },
  },
  {
    id: 'purple',
    name: 'Violet',
    nameZh: i18n.t('theme.presets.k6'),
    description: i18n.t('theme.presets.k7'),
    primary: {
      50: '#f5f3ff',
      100: '#ede9fe',
      200: '#ddd6fe',
      300: '#c4b5fd',
      400: '#a78bfa',
      500: designTokens.colors.secondary.main,
      600: '#7c3aed',
      700: designTokens.colors.secondary[700],
      800: 'var(--color-secondary-800, #5b21b6)',
      900: 'var(--color-secondary-900, #4c1d95)',
      main: designTokens.colors.secondary.main,
      light: '#a78bfa',
      dark: '#7c3aed',
      contrastText: designTokens.colors.background.paper,
    },
  },
  {
    id: 'rose',
    name: 'Rose',
    nameZh: i18n.t('theme.presets.k8'),
    description: i18n.t('theme.presets.k9'),
    primary: {
      50: `${designTokens.colors.common.white}1f2`,
      100: 'var(--color-error-100, #fee2e2)',
      200: 'var(--color-error-200, #fecaca)',
      300: 'var(--color-error-light, #fca5a5)',
      400: 'var(--color-error-400, #f87171)',
      500: designTokens.colors.error[500],
      600: 'var(--color-error-hover, #dc2626)',
      700: 'var(--color-error-700, #b91c1c)',
      800: 'var(--color-error-800, #991b1b)',
      900: 'var(--color-error-900, #7f1d1d)',
      main: designTokens.colors.error[500],
      light: 'var(--color-error-400, #f87171)',
      dark: 'var(--color-error-hover, #dc2626)',
      contrastText: designTokens.colors.background.paper,
    },
  },
  {
    id: 'teal',
    name: 'Teal',
    nameZh: i18n.t('theme.presets.k10'),
    description: i18n.t('theme.presets.k11'),
    primary: {
      50: 'var(--color-success-50, #f0fdf4)',
      100: 'var(--color-success-100, #dcfce7)',
      200: 'var(--color-success-200, #bbf7d0)',
      300: 'var(--color-success-light, #86efac)',
      400: '#2dd4bf',
      500: '#14b8a6',
      600: '#0d9488',
      700: designTokens.colors.teal[700],
      800: 'var(--color-info-900, #0c4a6e)',
      900: 'var(--color-success-900, #14532d)',
      main: '#14b8a6',
      light: '#2dd4bf',
      dark: '#0d9488',
      contrastText: designTokens.colors.background.paper,
    },
  },
];

export const getPresetById = (id: string): ThemePreset | undefined =>
  themePresets.find((p) => p.id === id);

// 数据资产分类色板（DataAssetCatalogPage 业务辨识色；值即视觉规范）
export const assetTypeColors = {
  table: '#1976d2',
  view: '#00acc1',
  function: '#3949ab',
  api: '#7b1fa2',
  file: '#f57c00',
  report: '#388e3c',
  dashboard: '#c2185b',
} as const;
