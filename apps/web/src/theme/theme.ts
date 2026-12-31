import type { Theme, ThemeOptions } from '@mui/material/styles';
import { createTheme } from '@mui/material/styles';
import { enUS, zhCN } from '@mui/material/locale';
import i18n from '@/i18n';
import { designTokens, semanticTokens } from './tokens';
import { gradients } from './gradients';

declare module '@mui/material/styles' {
  interface Theme {
    gradients: typeof gradients;
    customShadows: {
      card: string;
      dropdown: string;
      dialog: string;
      focus: string;
      dangerButton: string;
      dangerButtonHover: string;
    };
  }
  interface ThemeOptions {
    gradients?: typeof gradients;
    customShadows?: {
      card?: string;
      dropdown?: string;
      dialog?: string;
      focus?: string;
      dangerButton?: string;
      dangerButtonHover?: string;
    };
  }
  interface Shape {
    radii: {
      readonly xs: 2;
      readonly sm: 4;
      readonly md: 8;
      readonly lg: 12;
      readonly xl: 16;
      readonly '2xl': 24;
      readonly full: 9999;
    };
  }
  interface ShapeOptions {
    radii?: {
      readonly xs?: 2;
      readonly sm?: 4;
      readonly md?: 8;
      readonly lg?: 12;
      readonly xl?: 16;
      readonly '2xl'?: 24;
      readonly full?: 9999;
    };
  }
  // 应用自定义 zIndex 层级（与 designTokens.zIndex 一一对应）
  interface ZIndex {
    base: number;
    dropdown: number;
    sticky: number;
    fixed: number;
    popoverLayer: number;
    tooltipLayer: number;
    modalLayer: number;
    toastLayer: number;
    raised: number;
    stickyHeader: number;
    dragHandle: number;
    contentLayer: number;
    annotationPopover: number;
    annotationCard: number;
    menuBackdrop: number;
    overlay: number;
    devToolsBar: number;
    topmost: number;
    devToolsPanel: number;
    devToolsModal: number;
    floatingDock: number;
  }
}

// 扩展 Palette 颜色，增加 cyberpunk 专属字段及设计令牌扩展色组
declare module '@mui/material/styles' {
  interface PaletteColor {
    /** designTokens 提供 50-900 完整色阶 */
    [index: number]: string;
  }
  interface Palette {
    accent?: { main: string; light: string; dark: string };
    teal: typeof designTokens.colors.teal;
    orange: typeof designTokens.colors.orange;
    yellow: typeof designTokens.colors.yellow;
    blue: typeof designTokens.colors.blue;
    cyan: typeof designTokens.colors.cyan;
    purple: typeof designTokens.colors.purple;
    pink: typeof designTokens.colors.pink;
    surface: typeof designTokens.colors.surface;
  }
  interface PaletteOptions {
    accent?: { main?: string; light?: string; dark?: string };
    teal?: typeof designTokens.colors.teal;
    orange?: typeof designTokens.colors.orange;
    yellow?: typeof designTokens.colors.yellow;
    blue?: typeof designTokens.colors.blue;
    cyan?: typeof designTokens.colors.cyan;
    purple?: typeof designTokens.colors.purple;
    pink?: typeof designTokens.colors.pink;
    surface?: typeof designTokens.colors.surface;
  }
  interface TypeText {
    muted?: string;
  }
  interface PaletteText {
    muted?: string;
  }
  interface PaletteTextOptions {
    muted?: string;
  }
}

// MUI 的 shadows 是长度 25 的数组（索引 0..24），组件内部的 `elevation={n}`
// 最终都落到这张表上。这里只负责「下标 → 设计阶梯」的对齐，不承担语义：
// 卡片静置 / 卡片悬停 / 下拉 / 对话框 / 抽屉 / tooltip 这些「这块面是什么」
// 的判断在下面的 components 覆盖里用 --elevation-* 语义令牌显式写死。
// inset（--elevation-inner）表达的是凹陷面，不属于抬升阶梯，故不占任何下标。
const shadowLadder = [
  designTokens.shadows.none, // 0 无阴影
  designTokens.shadows.xs, // 1
  designTokens.shadows.sm, // 2 静置卡片
  designTokens.shadows.md, // 3 悬停
  designTokens.shadows.lg, // 4
  designTokens.shadows.xl, // 5
  designTokens.shadows['2xl'], // 6
  designTokens.shadows['3xl'], // 7
  designTokens.shadows.md, // 8 下拉（Menu/Popover/Select/Autocomplete 默认档）
  designTokens.shadows.sm, // 9
  designTokens.shadows.md, // 10
  designTokens.shadows.lg, // 11
  designTokens.shadows.xl, // 12
  designTokens.shadows['2xl'], // 13
  designTokens.shadows['3xl'], // 14
  designTokens.shadows.lg, // 15
  designTokens.shadows.sm, // 16 抽屉（Drawer 移动端默认档）
  designTokens.shadows.md, // 17
  designTokens.shadows.lg, // 18
  designTokens.shadows.xl, // 19
  designTokens.shadows['2xl'], // 20
  designTokens.shadows['3xl'], // 21
  designTokens.shadows.xl, // 22
  designTokens.shadows.sm, // 23
  designTokens.shadows.md, // 24 对话框（Dialog 默认档）
];

const lightShadows = shadowLadder.map((shadow) => shadow ?? designTokens.shadows.none);

/**
 * Cyberpunk 赛博朋克色彩方案
 * - 基础色：深空（#0a0a1a），比暗 mode 更纯黑
 * - 主色：霓虹青（#00ffff）替换原 primary 蓝
 * - 副色：霓虹品红（#ff00ff）
 * - 强调色：霓虹金（#ffd700）
 * - 玻璃态：半透明 + backdrop-filter 组合
 */
const customShadowsLight = {
  card: designTokens.shadows.sm,
  dropdown: designTokens.shadows.lg,
  dialog: designTokens.shadows.xl,
  focus: `0 0 0 2px ${designTokens.colors.background.paper}, 0 0 0 4px ${designTokens.colors.primary[400]}`,
  dangerButton: '0 4px 12px rgba(239, 68, 68, 0.30)',
  dangerButtonHover: '0 6px 16px rgba(239, 68, 68, 0.40)',
};

const customShadowsDark = {
  ...customShadowsLight,
  card: '0 1px 2px 0 rgba(0,0,0,0.20), 0 1px 3px 0 rgba(0,0,0,0.15)',
  dropdown: '0 8px 24px rgba(0,0,0,0.35), 0 2px 6px rgba(0,0,0,0.25)',
  dialog: '0 24px 48px rgba(0,0,0,0.45), 0 8px 16px rgba(0,0,0,0.35)',
  focus: `0 0 0 2px ${designTokens.colors.grey[950]}, 0 0 0 4px ${designTokens.colors.primary[400]}`,
};

/**
 * 基础 palette 生成（shared typography/shape/spacing/zIndex/gradients 独立于 mode）
 * palette.mode 只决定 MUI 组件内置的深色样式规则切换（.Mui-selected 背景色等）
 * —— 自定义组件通过 theme.applyStyles('dark', {...}) 实现多态
 */
/**
 * 亮色方案调色板（显式定义，不依赖 MUI 默认值）
 *
 * 只 spread 令牌色阶（50~900）而不给 main/light/dark 时，MUI 会与默认调色板合并，
 * main 落回默认 #1976d2、light 落回 #42a5f5、warning 落回 #ff9800 ——
 * 表现就是「主题看起来生效了，但按钮/标签是 MUI 默认蓝、默认橙」。
 * 同一份对象同时用于顶层 palette（MuiThemeProvider 的默认/亮色解析）
 * 与 colorSchemes.light，避免两处再次漂移。
 */
const LIGHT_PALETTE = {
  // 必须显式给出 main / light / dark：只 spread 色阶（50~900）时 MUI 会与默认
  // 调色板合并，main 落回默认 #1976d2、light 落回 #42a5f5、warning 落回 #ff9800，
  // 于是「主题已生效但颜色是 MUI 默认蓝/默认橙」。暗色方案早已显式定义，亮色此前漏了。
  primary: {
    ...designTokens.colors.primary,
    main: designTokens.colors.primary[600],
    light: designTokens.colors.primary[400],
    dark: designTokens.colors.primary[700],
    contrastText: designTokens.colors.common.white,
  },
  secondary: {
    ...designTokens.colors.secondary,
    main: designTokens.colors.secondary[600],
    light: designTokens.colors.secondary[400],
    dark: designTokens.colors.secondary[700],
    contrastText: designTokens.colors.common.white,
  },
  success: {
    ...designTokens.colors.success,
    main: designTokens.colors.success[500],
    light: designTokens.colors.success[300],
    dark: designTokens.colors.success[700],
    contrastText: designTokens.colors.grey[900],
  },
  warning: {
    ...designTokens.colors.warning,
    main: designTokens.colors.warning[500],
    light: designTokens.colors.warning[300],
    dark: designTokens.colors.warning[700],
    contrastText: designTokens.colors.grey[900],
  },
  error: {
    ...designTokens.colors.error,
    main: designTokens.colors.error[600],
    light: designTokens.colors.error[400],
    dark: designTokens.colors.error[700],
    contrastText: designTokens.colors.common.white,
  },
  info: {
    ...designTokens.colors.info,
    main: designTokens.colors.info[600],
    light: designTokens.colors.info[400],
    dark: designTokens.colors.info[700],
    contrastText: designTokens.colors.common.white,
  },
  grey: designTokens.colors.grey,
  background: {
    default: designTokens.colors.background.default,
    paper: designTokens.colors.background.paper,
  },
  text: {
    primary: designTokens.colors.text.primary,
    // 亮色次要文字压到 grey.600：原先 #64748b 在浅底瓦片（grey.100 / 语义 50）
    // 上只有 4.0–4.35:1，正文 4.5 不达标；暗色另有 grey[300] 覆盖，不受影响
    secondary: designTokens.colors.grey[600],
    muted: designTokens.colors.text.muted,
  },
  divider: designTokens.colors.border.default,
};

/**
 * 语义状态色 Chip — 第 18 轮令牌（--color-*-lighter / --color-*-text）的组件层落地。
 *
 * MUI 内置的实心状态 Chip 用 palette[color].main 做底、contrastText 做字，暗色下是一整块
 * 高饱和色。这里改用令牌里的「浅底 + 同色系前景」，暗色走深底亮字、亮色走浅底深字。
 * 选择器带上 &.MuiChip-color*，一是把优先级抬到内置 color 变体之上，二是只命中带色 Chip，
 * 不影响 default 灰底 Chip。
 */
const statusChipStyleOverrides = (name: 'success' | 'warning' | 'error' | 'info') => {
  const capitalized = `${name.charAt(0).toUpperCase()}${name.slice(1)}`;
  const background = `var(--color-${name}-lighter)`;
  const foreground = `var(--color-${name}-text)`;
  return {
    [`&.MuiChip-color${capitalized}`]: {
      backgroundColor: background,
      color: foreground,
      '& .MuiChip-icon': {
        color: foreground,
      },
      '& .MuiChip-deleteIcon': {
        color: foreground,
        opacity: 0.7,
        '&:hover, &:active': {
          color: foreground,
          opacity: 1,
        },
      },
      // 可点击 Chip 的内置 hover 是 palette[color].dark 实心，改成在同色浅底上叠一层前景色
      '&.MuiChip-clickable:hover, &.MuiChip-clickable:active': {
        backgroundColor: `color-mix(in srgb, ${foreground} 18%, ${background})`,
      },
      // 描边变体保持透明底，只用同色系描边 + 文字
      '&.MuiChip-outlined': {
        backgroundColor: 'transparent',
        borderColor: `color-mix(in srgb, ${foreground} 55%, transparent)`,
        '&.MuiChip-clickable:hover, &.MuiChip-clickable:active': {
          backgroundColor: `color-mix(in srgb, ${foreground} 12%, transparent)`,
        },
      },
    },
  };
};

export const createCustomTheme = (): Theme => {
  // MUI 组件默认文案（TablePagination/DatePicker 等）跟随应用语言
  const muiLocale = i18n.language === 'en' ? enUS : zhCN;
  return createTheme(
    {
      // 顶层 palette：亮色语义色 + 共享扩展色组（暗色专属值在 colorSchemes.dark）
      palette: {
        ...LIGHT_PALETTE,
        // 设计令牌扩展色组 — 供 sx prop 通过 token path 引用（light/dark 共用同一组）
        teal: designTokens.colors.teal,
        orange: designTokens.colors.orange,
        yellow: designTokens.colors.yellow,
        blue: designTokens.colors.blue,
        cyan: designTokens.colors.cyan,
        purple: designTokens.colors.purple,
        pink: designTokens.colors.pink,
        surface: designTokens.colors.surface,
        accent: {
          main: '#ffd700',
          light: '#fcd34d',
          dark: '#f59e0b',
        },
      },
      colorSchemes: {
        light: {
          palette: {
            mode: 'light',
            ...LIGHT_PALETTE,
          },
        },
        dark: {
          palette: {
            mode: 'dark',
            background: {
              default: designTokens.colors.grey[950],
              paper: designTokens.colors.grey[900],
            },
            text: {
              primary: '#f1f5f9',
              secondary: designTokens.colors.grey[300],
              muted: designTokens.colors.grey[500],
            },
            divider: designTokens.colors.grey[700],
            // 暗色下把灰阶整体反相：大量历史页面用 grey.100 当卡片底、grey.900 当文字，
            // 若沿用亮色灰阶，暗色里就是「浅底 + 深字」甚至同色不可见。
            // 反相后成对使用（底 grey.100 + 字 grey.900）依然成立，单边使用也不会撞色。
            grey: {
              ...designTokens.colors.grey,
              50: '#0b1220',
              100: '#111a2e',
              200: '#1a2438',
              300: '#243044',
              400: '#64748b',
              500: '#94a3b8',
              600: '#cbd5e1',
              700: '#e2e8f0',
              800: '#f1f5f9',
              900: '#f8fafc',
            },
            // 暗色下用语义色 light 变体（400 阶），保证深色背景上可读
            primary: {
              ...designTokens.colors.primary,
              50: '#121e3f',
              100: '#162553',
              200: '#1b2d6a',
              300: '#233a8b',
              600: '#a4c2fc',
              700: '#c7daff',
              800: '#e0ebff',
              900: '#eef4ff',
              main: designTokens.colors.primary[400],
              light: designTokens.colors.primary[300],
              dark: designTokens.colors.primary[500],
              // 悬停态底色是 X[500]（primary #4f78ed / secondary #8b5cf6），
              // #0f172a 压在上面只有 4.46/4.22；压到 #05080f 后 ≥4.6
              contrastText: '#05080f',
            },
            secondary: {
              ...designTokens.colors.secondary,
              50: '#1d1841',
              100: '#281c55',
              200: '#36216e',
              300: '#492891',
              600: '#c4b5fd',
              700: '#ddd6fe',
              800: '#ede9fe',
              900: '#f5f3ff',
              main: designTokens.colors.secondary[400],
              light: designTokens.colors.secondary[300],
              dark: designTokens.colors.secondary[500],
              contrastText: '#05080f',
            },
            success: {
              ...designTokens.colors.success,
              50: '#0d2927',
              100: '#0e382b',
              200: '#0f4930',
              300: '#116237',
              600: '#86efac',
              700: '#bbf7d0',
              800: '#dcfce7',
              900: '#f0fdf4',
              main: designTokens.colors.success[400],
              light: designTokens.colors.success[300],
              dark: designTokens.colors.success[500],
              contrastText: '#05080f',
            },
            warning: {
              ...designTokens.colors.warning,
              50: '#2c221c',
              100: '#412c19',
              200: '#593816',
              300: '#7c4a12',
              600: '#fcd34d',
              700: '#fde68a',
              800: '#fef3c7',
              900: '#fffbeb',
              main: designTokens.colors.warning[400],
              light: designTokens.colors.warning[300],
              dark: designTokens.colors.warning[500],
              contrastText: '#05080f',
            },
            error: {
              ...designTokens.colors.error,
              50: '#2c1521',
              100: '#411722',
              200: '#5a1a22',
              300: '#7e1d23',
              600: '#fca5a5',
              700: '#fecaca',
              800: '#fee2e2',
              900: '#fef2f2',
              main: designTokens.colors.error[400],
              light: designTokens.colors.error[300],
              dark: designTokens.colors.error[500],
              contrastText: '#05080f',
            },
            info: {
              ...designTokens.colors.info,
              50: '#0a243b',
              100: '#09304b',
              200: '#083d5f',
              300: '#06517c',
              600: '#7dd3fc',
              700: '#bae6fd',
              800: '#e0f2fe',
              900: '#f0f9ff',
              main: designTokens.colors.info[400],
              light: designTokens.colors.info[300],
              dark: designTokens.colors.info[500],
              contrastText: '#05080f',
            },
            action: {
              selected: 'rgba(148, 163, 184, 0.16)',
              hover: 'rgba(148, 163, 184, 0.08)',
              disabled: 'rgba(148, 163, 184, 0.2)',
            },
          },
        },
        // MUI v5 类型只声明 light/dark，任意字符串键在运行时均支持
      } as ThemeOptions['colorSchemes'],
      typography: {
        fontFamily: designTokens.typography.fontFamily,
        // MUI 的 theme.typography.fontSize 类型是 number（px），这里不能收 rem 字符串
        // eslint-disable-next-line topems-design/no-numeric-font-size -- MUI 类型限制，值 14 与 designTokens.typography.fontSize.sm 等值
        fontSize: 14,
        h1: designTokens.typography.h1,
        h2: designTokens.typography.h2,
        h3: designTokens.typography.h3,
        h4: designTokens.typography.h4,
        h5: designTokens.typography.h5,
        h6: designTokens.typography.h6,
        body1: designTokens.typography.body1,
        body2: designTokens.typography.body2,
        caption: designTokens.typography.caption,
        button: designTokens.typography.button,
        overline: designTokens.typography.overline,
      },
      shape: {
        borderRadius: designTokens.borderRadius.md,
        radii: {
          xs: 2,
          sm: 4,
          md: 8,
          lg: 12,
          xl: 16,
          '2xl': 24,
          full: 9999,
        } as const,
      },
      spacing: (factor: number) => `${factor * 8}px`,
      zIndex: { ...designTokens.zIndex, floatingDock: 1101 } as ThemeOptions['zIndex'],
      shadows: lightShadows as ThemeOptions['shadows'],
      customShadows: customShadowsLight,
      transitions: {
        duration: designTokens.transitions.duration,
        easing: designTokens.transitions.easing,
      },
      breakpoints: {
        values: designTokens.breakpoints.values,
      },
      gradients,
      components: {
        MuiButton: {
          defaultProps: {
            disableElevation: true,
          },
          styleOverrides: {
            root: {
              textTransform: 'none',
              borderRadius: designTokens.borderRadius.md,
              fontWeight: designTokens.typography.fontWeight.medium,
              fontSize: designTokens.typography.fontSize.sm,
              padding: `${designTokens.spacing.sm} 16px`,
              minWidth: 'auto',
              '&.MuiButton-contained': {
                // 控件面的静置/悬停走 --elevation-control*，与卡片的 card/card-hover 分开：
                // 按钮抬得比卡片轻，避免表单里一排按钮压过页面主内容
                boxShadow: 'var(--elevation-control)',
                '&:hover': {
                  boxShadow: 'var(--elevation-control-hover)',
                },
              },
              '&.MuiButton-outlined': {
                borderWidth: '1px',
              },
              '&.MuiButton-text': {
                padding: `${designTokens.spacing.sm} 12px`,
              },
            },
          },
        },
        MuiTextField: {
          defaultProps: {
            variant: 'outlined',
            size: 'small',
            fullWidth: false,
          },
          styleOverrides: {
            root: {
              '& .MuiOutlinedInput-root': {
                borderRadius: designTokens.borderRadius.md,
                '&.Mui-focused .MuiOutlinedInput-notchedOutline': {
                  borderWidth: '2px',
                },
              },
            },
          },
        },
        MuiSelect: {
          defaultProps: {
            variant: 'outlined',
            size: 'small',
          },
          styleOverrides: {
            root: {
              '& .MuiOutlinedInput-root': {
                borderRadius: designTokens.borderRadius.md,
                '&.Mui-focused .MuiOutlinedInput-notchedOutline': {
                  borderWidth: '2px',
                },
              },
            },
          },
        },
        MuiCard: {
          defaultProps: {
            elevation: 0,
          },
          styleOverrides: {
            // 边框必须跟随当前色彩方案的 divider：静态 #e2e8f0 在暗色下是近白线圈
            root: ({ theme }) => ({
              borderRadius: semanticTokens.radius.card,
              boxShadow: 'var(--elevation-card)',
              border: `1px solid ${theme.palette.divider}`,
              transition: `transform ${designTokens.motion.transition.base}, box-shadow ${designTokens.motion.transition.base}, border-color ${designTokens.motion.transition.base}`,
              // 上浮 / 按压反馈只属于可点击卡片。此前每个 Card 都会随鼠标上浮，
              // 统计卡、图表容器、表单区这些静态面板也跟着动，看上去像能点。
              // 可点击卡片在自己的 sx 里声明 cursor: pointer 与 &:hover / &:active
              // （全仓 18 处已各自有 hover 反馈）；静态卡片保持静止，触屏上也不会
              // 出现点按后残留的悬浮位移。
            }),
          },
        },
        MuiPaper: {
          styleOverrides: {
            root: {
              borderRadius: semanticTokens.radius.default,
            },
          },
        },
        MuiDialog: {
          defaultProps: {
            maxWidth: 'sm',
            fullWidth: true,
          },
          styleOverrides: {
            paper: {
              borderRadius: semanticTokens.radius.dialog,
              boxShadow: 'var(--elevation-dialog)',
            },
          },
        },
        // 浮层的阴影一律按「这块面是什么」取语义令牌，不再按档位深浅取：
        // 下拉/菜单比对话框浅一档，抽屉与对话框同级，tooltip 最轻。
        MuiPopover: {
          styleOverrides: {
            paper: {
              borderRadius: semanticTokens.radius.dialog,
              boxShadow: 'var(--elevation-dropdown)',
            },
          },
        },
        MuiMenu: {
          styleOverrides: {
            paper: {
              boxShadow: 'var(--elevation-dropdown)',
            },
          },
        },
        MuiDrawer: {
          styleOverrides: {
            paper: {
              boxShadow: 'var(--elevation-drawer)',
            },
          },
        },
        MuiTooltip: {
          defaultProps: {
            arrow: true,
            placement: 'top',
          },
          styleOverrides: {
            tooltip: {
              borderRadius: semanticTokens.radius.small,
              fontSize: designTokens.typography.fontSize.xs,
              padding: `${designTokens.spacing.sm} 12px`,
              boxShadow: 'var(--elevation-tooltip)',
            },
          },
        },
        MuiChip: {
          defaultProps: {
            size: 'medium',
          },
          styleOverrides: {
            root: {
              borderRadius: semanticTokens.radius.pill,
              fontSize: designTokens.typography.fontSize.xs,
              fontWeight: designTokens.typography.fontWeight.medium,
            },
            // P2-5：状态色 Chip 从 palette 实心底收口到令牌化「浅底 + 同色系前景」
            colorSuccess: statusChipStyleOverrides('success'),
            colorWarning: statusChipStyleOverrides('warning'),
            colorError: statusChipStyleOverrides('error'),
            colorInfo: statusChipStyleOverrides('info'),
          },
        },
        MuiTable: {
          defaultProps: {
            size: 'small',
          },
          styleOverrides: {
            root: {
              borderCollapse: 'separate',
              borderSpacing: 0,
            },
          },
        },
        MuiTableRow: {
          styleOverrides: {
            root: {
              '&:last-child td, &:last-child th': {
                borderBottom: 0,
              },
            },
          },
        },
        MuiTableCell: {
          styleOverrides: {
            root: ({ theme }) => ({
              padding: `${designTokens.spacing.md} 16px`,
              borderBottom: `1px solid ${theme.palette.divider}`,
            }),
            head: ({ theme }) => ({
              fontWeight: designTokens.typography.fontWeight.semibold,
              // 表头底色必须走调色板：硬编码 grey[50]/grey[800] 在暗色下会被
              // 反相灰阶带偏（grey[800] 反相后是近白），整行变成白底压白字。
              backgroundColor: theme.palette.grey[50],
              ...theme.applyStyles('dark', {
                backgroundColor: 'var(--surface-2)',
              }),
            }),
          },
        },
        MuiTableHead: {
          styleOverrides: {
            root: ({ theme }) => ({
              backgroundColor: theme.palette.grey[50],
              ...theme.applyStyles('dark', {
                backgroundColor: 'var(--surface-2)',
              }),
            }),
          },
        },
        MuiPagination: {
          defaultProps: {
            getItemAriaLabel: (
              type:
                'page' | 'first' | 'last' | 'next' | 'previous' | 'start-ellipsis' | 'end-ellipsis',
              page: number | null,
              selected: boolean
            ) => {
              if (type === 'page' && page !== null) {
                return selected
                  ? i18n.t('theme.pagination.go_to_page_current', { page })
                  : i18n.t('theme.pagination.go_to_page', { page });
              }
              if (type === 'start-ellipsis' || type === 'end-ellipsis') {
                return i18n.t('theme.pagination.ellipsis');
              }
              const labels: Record<string, string> = {
                first: i18n.t('theme.pagination.go_to_first'),
                last: i18n.t('theme.pagination.go_to_last'),
                next: i18n.t('theme.pagination.go_to_next'),
                previous: i18n.t('theme.pagination.go_to_previous'),
              };
              return labels[type] ?? '';
            },
          },
          styleOverrides: {
            root: {
              '& .Mui-selected': {
                backgroundColor: designTokens.colors.primary.main,
                color: designTokens.colors.primary.contrastText,
              },
            },
          },
        },
        MuiTabs: {
          defaultProps: {
            indicatorColor: 'primary',
            textColor: 'primary',
          },
          styleOverrides: {
            root: {
              minHeight: 48,
            },
            indicator: {
              height: 2,
              borderRadius: '2px 2px 0 0',
              background: semanticTokens.brand.tabUnderline,
              boxShadow: `0 -2px 8px ${designTokens.colors.primary[400]}40`,
            },
          },
        },
        MuiTab: {
          styleOverrides: {
            root: ({ theme }) => ({
              textTransform: 'none',
              fontWeight: designTokens.typography.fontWeight.medium,
              minWidth: 'auto',
              padding: `${designTokens.spacing.md} 20px`,
              transition: `color ${designTokens.motion.transition.fast}, background-color ${designTokens.motion.transition.fast}`,
              '&:hover': {
                // action.hover 必须取当前调色板：静态令牌在暗色下仍是 #f1f5f9 浅底
                backgroundColor: theme.palette.action.hover,
              },
            }),
          },
        },
        MuiCheckbox: {
          styleOverrides: {
            root: {
              '&.Mui-checked': {
                color: designTokens.colors.primary.main,
              },
            },
          },
        },
        MuiSwitch: {
          styleOverrides: {
            root: {
              '& .MuiSwitch-track': {
                borderRadius: designTokens.borderRadius.full,
              },
              '& .MuiSwitch-thumb': {
                borderRadius: designTokens.borderRadius.full,
              },
              '&.Mui-checked': {
                '& .MuiSwitch-track': {
                  backgroundColor: designTokens.colors.primary.main,
                },
              },
            },
          },
        },
        MuiRadio: {
          styleOverrides: {
            root: {
              '&.Mui-checked': {
                color: designTokens.colors.primary.main,
              },
            },
          },
        },
        MuiAppBar: {
          styleOverrides: {
            root: ({ theme }) => ({
              height: 56,
              boxShadow: 'var(--elevation-card-flat)',
              backgroundColor: semanticTokens.brand.glass.background,
              borderBottom: `1px solid ${semanticTokens.brand.glass.border}`,
              backdropFilter: semanticTokens.brand.glass.backdropFilter,
              WebkitBackdropFilter: semanticTokens.brand.glass.backdropFilter,
              ...theme.applyStyles('dark', {
                backgroundColor: semanticTokens.brand.glass.backgroundDark,
                borderBottomColor: semanticTokens.brand.glass.borderDark,
              }),
            }),
          },
        },
        MuiListItemButton: {
          styleOverrides: {
            root: ({ theme }) => ({
              borderRadius: designTokens.borderRadius.md,
              transition: `color ${designTokens.motion.transition.fast}, background-color ${designTokens.motion.transition.fast}`,
              '&.Mui-selected': {
                backgroundColor: theme.palette.action.selected,
                borderLeft: `3px solid ${theme.palette.primary.main}`,
                color: theme.palette.primary.main,
                '&:hover': {
                  backgroundColor: theme.palette.action.selected,
                },
                ...theme.applyStyles('dark', {
                  backgroundColor: designTokens.colors.brand.semantic.primarySubtle,
                  '&:hover': {
                    backgroundColor: designTokens.colors.brand.semantic.primarySubtle,
                  },
                }),
              },
            }),
          },
        },
        MuiBreadcrumbs: {
          styleOverrides: {
            li: {
              '& .MuiTypography-root': {
                fontSize: designTokens.typography.fontSize.sm,
              },
            },
          },
        },
        MuiAlert: {
          styleOverrides: {
            root: {
              borderRadius: designTokens.borderRadius.md,
              fontSize: designTokens.typography.fontSize.sm,
            },
            colorSuccess: ({ theme }) => ({
              '&.MuiAlert-standard': {
                backgroundColor: designTokens.colors.success[50],
                color: designTokens.colors.success[800],
              },
              ...theme.applyStyles('dark', {
                '&.MuiAlert-standard': {
                  backgroundColor: 'rgba(34, 197, 94, 0.15)',
                  color: designTokens.colors.success[300],
                },
              }),
            }),
            colorError: ({ theme }) => ({
              '&.MuiAlert-standard': {
                backgroundColor: designTokens.colors.error[50],
                color: designTokens.colors.error[800],
              },
              ...theme.applyStyles('dark', {
                '&.MuiAlert-standard': {
                  backgroundColor: 'rgba(239, 68, 68, 0.15)',
                  color: designTokens.colors.error[300],
                },
              }),
            }),
            colorWarning: ({ theme }) => ({
              '&.MuiAlert-standard': {
                backgroundColor: designTokens.colors.warning[50],
                color: designTokens.colors.warning[800],
              },
              ...theme.applyStyles('dark', {
                '&.MuiAlert-standard': {
                  backgroundColor: 'rgba(245, 158, 11, 0.15)',
                  color: designTokens.colors.warning[300],
                },
              }),
            }),
            colorInfo: ({ theme }) => ({
              '&.MuiAlert-standard': {
                backgroundColor: designTokens.colors.info[50],
                color: designTokens.colors.info[800],
              },
              ...theme.applyStyles('dark', {
                '&.MuiAlert-standard': {
                  backgroundColor: 'background.selectedDark',
                  color: designTokens.colors.info[300],
                },
              }),
            }),
          },
        },
        MuiAvatar: {
          styleOverrides: {
            root: ({ theme }) => ({
              fontSize: designTokens.typography.fontSize.base,
              fontWeight: designTokens.typography.fontWeight.medium,
              // 默认底是 grey.400（亮色 #94a3b8），首字母白字只有 2.45:1；
              // 统一走 text.secondary 底 + background.paper 字，明暗都 ≥6:1
              backgroundColor: theme.palette.text.secondary,
              color: theme.palette.background.paper,
            }),
          },
        },
        MuiBadge: {
          styleOverrides: {
            badge: {
              fontSize: designTokens.typography.fontSize.xs,
              fontWeight: designTokens.typography.fontWeight.semibold,
              minWidth: 18,
              height: 18,
              // 18×18 的徽标本就是药丸：radius 9 等于高度一半，统一用 full
              borderRadius: designTokens.borderRadius.full,
              padding: '0 5px',
            },
          },
        },
        MuiButtonGroup: {
          styleOverrides: {
            root: {
              borderRadius: designTokens.borderRadius.md,
            },
          },
        },
        MuiDivider: {
          styleOverrides: {
            root: ({ theme }) => ({
              borderColor: theme.palette.divider,
            }),
          },
        },
        MuiIconButton: {
          styleOverrides: {
            root: ({ theme }) => ({
              borderRadius: designTokens.borderRadius.md,
              transition: 'all var(--duration-fast) ease',
              '&:hover': {
                backgroundColor: theme.palette.action.hover,
              },
            }),
            sizeSmall: {
              padding: 6,
            },
            sizeMedium: {
              padding: 8,
            },
          },
        },
        MuiLinearProgress: {
          styleOverrides: {
            root: {
              borderRadius: designTokens.borderRadius.full,
              height: 8,
            },
            bar: {
              borderRadius: designTokens.borderRadius.full,
            },
          },
        },
        MuiMenuItem: {
          styleOverrides: {
            root: {
              fontSize: designTokens.typography.fontSize.sm,
              borderRadius: designTokens.borderRadius.sm,
              margin: `${designTokens.spacing.xs} 6px`,
              minHeight: 36,
            },
          },
        },
        MuiSkeleton: {
          defaultProps: {
            animation: 'wave',
            variant: 'rounded',
          },
          styleOverrides: {
            root: {
              borderRadius: designTokens.borderRadius.sm,
            },
            rounded: {
              borderRadius: designTokens.borderRadius.md,
            },
            rectangular: {
              borderRadius: designTokens.borderRadius.md,
            },
          },
        },
        MuiTypography: {
          styleOverrides: {
            root: {
              wordBreak: 'break-word',
            },
          },
          defaultProps: {
            variantMapping: {
              body1: 'div',
              body2: 'div',
            },
          },
        },
        MuiStepLabel: {
          styleOverrides: {
            label: {
              fontSize: designTokens.typography.fontSize.sm,
              fontWeight: designTokens.typography.fontWeight.medium,
            },
          },
        },
        MuiInputBase: {
          styleOverrides: {
            root: {
              fontSize: designTokens.typography.fontSize.sm,
            },
            input: ({ theme }) => ({
              // MUI 默认占位符是 rgba(0,0,0,0.38)（白底仅 2.7:1，暗色下也不跟随明暗），
              // 统一按当前色彩方案的次要文字取色，亮/暗都保持可读。
              '&::placeholder': {
                color: theme.palette.text.secondary,
                opacity: 1,
              },
            }),
          },
        },
        MuiInputLabel: {
          styleOverrides: {
            root: ({ theme }) => ({
              fontSize: designTokens.typography.fontSize.sm,
              fontWeight: designTokens.typography.fontWeight.medium,
              // 走调色板而非令牌常量：常量是亮色取值，暗色下标签只有 3.7:1
              color: theme.palette.text.secondary,
              '&.Mui-focused': {
                color: theme.palette.primary.main,
              },
              '&.MuiInputLabel-shrink': {
                // 2026-10-17 readability fix: MUI v7 uses MuiInputLabel-shrink
                // (v5 &.Mui-shrink no longer matches). Shrink label is scaled by
                // transform scale(0.75), so 14px x 0.75 = 10.5px visual < 12px
                // (Lighthouse legible-text audit failure). Bump to 16px -> 12px
                // visual, clears the audit with a negligible visual change.
                fontSize: designTokens.typography.fontSize.base,
              },
            }),
          },
        },
        MuiOutlinedInput: {
          styleOverrides: {
            notchedOutline: {
              // 2026-10-17 readability fix: MUI notched legend defaults to
              // 0.75em (14px x 0.75 = 10.5px < 12px, Lighthouse legible-text
              // audit failure). Override to 12px, aligned with the shrink label
              // visual (16px x 0.75 = 12px).
              '& legend': {
                fontSize: designTokens.typography.fontSize.xs,
              },
            },
          },
        },
        MuiCircularProgress: {
          styleOverrides: {
            root: {
              color: designTokens.colors.primary.main,
            },
          },
        },
        MuiBackdrop: {
          styleOverrides: {
            root: ({ theme }) => ({
              backgroundColor: designTokens.colors.cyber.glass.divider,
              backdropFilter: 'blur(4px)',
              WebkitBackdropFilter: 'blur(4px)',
              ...theme.applyStyles('dark', {
                backgroundColor: 'glass.bottomShadow',
              }),
            }),
          },
        },
        MuiSnackbar: {
          styleOverrides: {
            root: {
              bottom: 24,
            },
          },
        },
        MuiAccordion: {
          styleOverrides: {
            root: ({ theme }) => ({
              borderRadius: designTokens.borderRadius.md,
              boxShadow: 'none',
              border: `1px solid ${theme.palette.divider}`,
              '&:before': {
                display: 'none',
              },
              '&.Mui-expanded': {
                margin: 0,
              },
            }),
          },
        },
        MuiAccordionSummary: {
          styleOverrides: {
            root: {
              padding: `${designTokens.spacing.md} 20px`,
              minHeight: 48,
              '&.Mui-expanded': {
                minHeight: 48,
              },
            },
            content: {
              '&.Mui-expanded': {
                margin: `${designTokens.spacing.md} 0`,
              },
            },
          },
        },
        MuiAccordionDetails: {
          styleOverrides: {
            root: ({ theme }) => ({
              padding: `${designTokens.spacing.md} 20px 20px`,
              borderTop: `1px solid ${theme.palette.divider}`,
            }),
          },
        },
        MuiLink: {
          styleOverrides: {
            root: {
              color: designTokens.colors.primary.main,
              textDecoration: 'none',
              '&:hover': {
                textDecoration: 'underline',
              },
            },
          },
        },
        MuiSlider: {
          styleOverrides: {
            root: {
              color: designTokens.colors.primary.main,
              height: 4,
              '&:hover': {
                color: designTokens.colors.primary.dark,
              },
            },
            thumb: {
              width: 16,
              height: 16,
              boxShadow: 'var(--elevation-control)',
            },
            track: {
              height: 4,
              borderRadius: 'var(--radius-full, 9999px)',
            },
            rail: {
              height: 4,
              borderRadius: 'var(--radius-lg, 12px)',
              opacity: 0.3,
            },
          },
        },
        MuiToggleButtonGroup: {
          styleOverrides: {
            root: {
              borderRadius: designTokens.borderRadius.md,
            },
          },
        },
        MuiToggleButton: {
          styleOverrides: {
            root: {
              textTransform: 'none',
              fontSize: designTokens.typography.fontSize.sm,
              fontWeight: designTokens.typography.fontWeight.medium,
              '&.Mui-selected': {
                backgroundColor: designTokens.colors.primary.main,
                color: designTokens.colors.primary.contrastText,
                '&:hover': {
                  backgroundColor: designTokens.colors.primary.dark,
                },
              },
            },
          },
        },
        MuiAutocomplete: {
          styleOverrides: {
            root: {
              '& .MuiOutlinedInput-root': {
                borderRadius: designTokens.borderRadius.md,
              },
            },
            paper: {
              borderRadius: designTokens.borderRadius.md,
              boxShadow: 'var(--elevation-dropdown)',
            },
            option: {
              fontSize: designTokens.typography.fontSize.sm,
              minHeight: 36,
            },
          },
        },
        MuiCardHeader: {
          styleOverrides: {
            root: {
              padding: `${designTokens.spacing.md} 20px`,
            },
            title: {
              fontSize: designTokens.typography.fontSize.lg,
              fontWeight: designTokens.typography.fontWeight.semibold,
            },
            subheader: {
              fontSize: designTokens.typography.fontSize.sm,
            },
          },
        },
        MuiCardContent: {
          styleOverrides: {
            root: {
              padding: `${designTokens.spacing.md} 20px`,
              '&:last-child': {
                paddingBottom: 4,
              },
            },
          },
        },
        MuiCardActions: {
          styleOverrides: {
            root: {
              padding: `${designTokens.spacing.md} 20px 16px`,
              gap: 8,
            },
          },
        },
        // Localised table pagination display text (overrides MUI default labels)
        MuiTablePagination: {
          defaultProps: {
            labelDisplayedRows: ({
              from,
              to,
              count,
            }: {
              from: number;
              to: number;
              count: number;
            }) => {
              if (count === -1) {
                return i18n.t('theme.table_pagination.rows_range_over', {
                  from,
                  to,
                  cap: to,
                });
              }
              return i18n.t('theme.table_pagination.rows_range', { from, to, count });
            },
          },
        },
      },
    },
    muiLocale
  );
};

export default createCustomTheme;

/**
 * 按主题返回对应的 customShadows（MUI colorSchemes 不接受 customShadows，因此在组件层使用）
 *
 * - light: 基础 shadows（写入 theme.customShadows）
 * - dark: 暗色调 shadows（应用于 dark 模式）
 */
export const themeCustomShadows = {
  light: customShadowsLight,
  dark: customShadowsDark,
} as const;
