# TOPEMS 设计令牌指南

## 1. 概述

### 什么是设计令牌？

设计令牌（Design Tokens）是设计系统中最基础的构建块，它们是视觉设计决策的抽象表示——如颜色、间距、字体大小、阴影等——以键值对的形式存储在代码中。TOPEMS 的设计令牌统一定义在 `src/theme/tokens.ts` 文件中。

### 为什么使用设计令牌？

- **一致性**：确保整个应用使用统一的视觉规范，避免硬编码颜色值
- **可维护性**：修改一处即可全局生效，降低维护成本
- **主题支持**：为亮色/暗色模式切换提供基础
- **跨平台复用**：同一套令牌可服务于 Web、移动端等不同平台
- **设计-开发协作**：令牌作为设计与开发之间的共同语言

### 令牌结构总览

```typescript
import { designTokens } from '@/theme/tokens';

// 完整令牌对象包含以下分类：
designTokens.colors; // 颜色
designTokens.spacing; // 间距
designTokens.borderRadius; // 圆角
designTokens.shadows; // 阴影
designTokens.darkShadows; // 暗色模式阴影
designTokens.motion; // 动效
designTokens.typography; // 排版
designTokens.zIndex; // 层级
designTokens.transitions; // 过渡
designTokens.breakpoints; // 断点
```

---

## 2. 令牌分类详解

### 2.1 颜色（Colors）

TOPEMS 的颜色系统包含语义色、中性色、背景色、文字色、边框色和操作色。

#### 语义色 - 主色

| 令牌                         | 值        | 用途                   |
| ---------------------------- | --------- | ---------------------- |
| `primary.main`               | `#3b82f6` | 主要按钮、链接、选中态 |
| `primary.light`              | `#60a5fa` | 悬停背景、柔和高亮     |
| `primary.dark`               | `#2563eb` | 按压态、深色强调       |
| `primary.contrastText`       | `#ffffff` | 主色上的文字色         |
| `primary.50` ~ `primary.900` | 渐变色阶  | 各种透明度需求         |

完整色阶：

```
50:  #eff6ff   100: #dbeafe   200: #bfdbfe
300: #93c5fd   400: #60a5fa   500: #3b82f6 (main)
600: #2563eb   700: #1d4ed8   800: #1e40af
900: #1e3a8a
```

#### 语义色 - 次要色（Secondary）

```
main:  #8b5cf6   light: #a78bfa   dark: #7c3aed
50:  #f5f3ff   100: #ede9fe   200: #ddd6fe   300: #c4b5fd
400: #a78bfa   500: #8b5cf6   600: #7c3aed   700: #6d28d9
800: #5b21b6   900: #4c1d95
```

#### 语义色 - 成功色（Success）

```
main:  #22c55e   light: #86efac   dark: #16a34a
50:  #f0fdf4   100: #dcfce7   200: #bbf7d0   300: #86efac
400: #4ade80   500: #22c55e   600: #16a34a   700: #15803d
800: #166534   900: #14532d
```

#### 语义色 - 警告色（Warning）

```
main:  #f59e0b   light: #fde68a   dark: #d97706
50:  #fffbeb   100: #fef3c7   200: #fde68a   300: #fcd34d
400: #fbbf24   500: #f59e0b   600: #d97706   700: #b45309
800: #92400e   900: #78350f
```

#### 语义色 - 错误色（Error）

```
main:  #ef4444   light: #fca5a5   dark: #dc2626
50:  #fef2f2   100: #fee2e2   200: #fecaca   300: #fca5a5
400: #f87171   500: #ef4444   600: #dc2626   700: #b91c1c
800: #991b1b   900: #7f1d1d
```

#### 语义色 - 信息色（Info）

```
main:  #0ea5e9   light: #7dd3fc   dark: #0284c7
50:  #f0f9ff   100: #e0f2fe   200: #bae6fd   300: #7dd3fc
400: #38bdf8   500: #0ea5e9   600: #0284c7   700: #0369a1
800: #075985   900: #0c4a6e
```

#### 中性色（Grey）

```
50:  #f9fafb   100: #f3f4f6   200: #e5e7eb   300: #d1d5db
400: #9ca3af   500: #6b7280   600: #4b5563   700: #374151
800: #1f2937   900: #111827   950: #030712
```

#### 背景色（Background）

| 令牌                  | 值        | 用途          |
| --------------------- | --------- | ------------- |
| `background.default`  | `#f8fafc` | 页面默认背景  |
| `background.paper`    | `#ffffff` | 卡片/面板背景 |
| `background.elevated` | `#ffffff` | 浮层/弹窗背景 |

#### 文字色（Text）

| 令牌             | 值        | 用途                         |
| ---------------- | --------- | ---------------------------- |
| `text.primary`   | `#1e293b` | 主文字，用于标题和正文       |
| `text.secondary` | `#64748b` | 次要文字，用于描述和辅助信息 |
| `text.muted`     | `#94a3b8` | 弱化文字，用于占位符         |
| `text.disabled`  | `#cbd5e1` | 禁用态文字                   |

#### 边框色（Border）

| 令牌             | 值        | 用途           |
| ---------------- | --------- | -------------- |
| `border.default` | `#e2e8f0` | 默认边框       |
| `border.light`   | `#f1f5f9` | 轻边框，分割线 |
| `border.dark`    | `#cbd5e1` | 强调边框       |

#### 操作色（Action）

| 令牌                        | 值        | 用途            |
| --------------------------- | --------- | --------------- |
| `action.hover`              | `#f1f5f9` | 悬停态背景      |
| `action.active`             | `#e2e8f0` | 按压/激活态背景 |
| `action.selected`           | `#dbeafe` | 选中态背景      |
| `action.disabled`           | `#f1f5f9` | 禁用态背景      |
| `action.disabledBackground` | `#f8fafc` | 禁用态整体背景  |
| `action.focus`              | `#dbeafe` | 焦点态边框/背景 |

#### Surface 色

```
50:  #fafafa   100: #f5f5f5   200: #e5e5e5
300: #d4d4d4   400: #a3a3a3   500: #737373
```

---

### 2.2 排版（Typography）

#### 字体族

```
fontFamily: "Inter", "Noto Sans SC", -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif
```

优先使用 Inter（英文），回退到 Noto Sans SC（中文），最终回退到系统字体。

#### 字号

| 令牌            | 值         | 对应 rem | 用途               |
| --------------- | ---------- | -------- | ------------------ |
| `fontSize.xs`   | `0.75rem`  | 12px     | 辅助说明、标签     |
| `fontSize.sm`   | `0.875rem` | 14px     | 正文小号、表格内容 |
| `fontSize.base` | `1rem`     | 16px     | 默认正文           |
| `fontSize.lg`   | `1.125rem` | 18px     | 小标题             |
| `fontSize.xl`   | `1.25rem`  | 20px     | 卡片标题           |
| `fontSize.2xl`  | `1.5rem`   | 24px     | 区块标题           |
| `fontSize.3xl`  | `1.875rem` | 30px     | 页面标题           |
| `fontSize.4xl`  | `2.25rem`  | 36px     | 大标题             |
| `fontSize.5xl`  | `3rem`     | 48px     | 展示标题           |
| `fontSize.6xl`  | `3.75rem`  | 60px     | 超大标题           |

#### 字重

| 令牌                   | 值  | 用途           |
| ---------------------- | --- | -------------- |
| `fontWeight.light`     | 300 | 装饰性文本     |
| `fontWeight.normal`    | 400 | 正文           |
| `fontWeight.medium`    | 500 | 按钮、强调文本 |
| `fontWeight.semibold`  | 600 | 小标题、导航   |
| `fontWeight.bold`      | 700 | 标题           |
| `fontWeight.extrabold` | 800 | 大标题展示     |

#### 预设排版组合

| 令牌       | 字号     | 字重 | 行高 | 用途         |
| ---------- | -------- | ---- | ---- | ------------ |
| `h1`       | 2.5rem   | 700  | 1.2  | 页面主标题   |
| `h2`       | 2rem     | 600  | 1.3  | 区块标题     |
| `h3`       | 1.5rem   | 600  | 1.4  | 子区块标题   |
| `h4`       | 1.25rem  | 600  | 1.4  | 卡片标题     |
| `h5`       | 1rem     | 600  | 1.5  | 小标题       |
| `h6`       | 0.875rem | 600  | 1.5  | 标签标题     |
| `body1`    | 1rem     | 400  | 1.5  | 正文         |
| `body2`    | 0.875rem | 400  | 1.5  | 小号正文     |
| `caption`  | 0.75rem  | 400  | 1.5  | 辅助文本     |
| `button`   | 0.875rem | 500  | 1.5  | 按钮文字     |
| `overline` | 0.75rem  | 600  | 1.5  | 大写标签文字 |

#### 行高

| 令牌                 | 值   | 用途     |
| -------------------- | ---- | -------- |
| `lineHeight.tight`   | 1.25 | 标题     |
| `lineHeight.normal`  | 1.5  | 正文     |
| `lineHeight.relaxed` | 1.75 | 宽松阅读 |

#### 字间距

| 令牌                    | 值         | 用途       |
| ----------------------- | ---------- | ---------- |
| `letterSpacing.tighter` | `-0.05em`  | 大标题     |
| `letterSpacing.tight`   | `-0.025em` | 标题       |
| `letterSpacing.normal`  | `0em`      | 正文       |
| `letterSpacing.wide`    | `0.025em`  | 按钮、说明 |
| `letterSpacing.wider`   | `0.05em`   | 标签       |

---

### 2.3 间距（Spacing）

间距令牌采用 4px 基准倍数系统：

| 令牌           | 值  | 等价 px | 典型用途       |
| -------------- | --- | ------- | -------------- |
| `spacing.none` | 0   | 0px     | 无间距         |
| `spacing.xs`   | 4   | 4px     | 图标与文字间距 |
| `spacing.sm`   | 8   | 8px     | 紧凑元素间距   |
| `spacing.md`   | 16  | 16px    | 标准间距       |
| `spacing.lg`   | 24  | 24px    | 区块内间距     |
| `spacing.xl`   | 32  | 32px    | 区块间间距     |
| `spacing.2xl`  | 48  | 48px    | 大区块间距     |
| `spacing.3xl`  | 64  | 64px    | 页面级间距     |

---

### 2.4 阴影（Shadows）

#### 亮色模式阴影

| 令牌            | 值                                                                   | 用途       |
| --------------- | -------------------------------------------------------------------- | ---------- |
| `shadows.none`  | `none`                                                               | 无阴影     |
| `shadows.xs`    | `0 1px 2px 0 rgb(0 0 0 / 0.03)`                                      | 微弱阴影   |
| `shadows.sm`    | `0 1px 3px 0 rgb(0 0 0 / 0.04), 0 1px 2px -1px rgb(0 0 0 / 0.02)`    | 卡片       |
| `shadows.md`    | `0 4px 6px -1px rgb(0 0 0 / 0.04), 0 2px 4px -1px rgb(0 0 0 / 0.02)` | 中等层级   |
| `shadows.lg`    | `0 10px 15px -3px rgb(0 0 0 / 0.05)`                                 | 浮层       |
| `shadows.xl`    | `0 20px 25px -5px rgb(0 0 0 / 0.08)`                                 | 弹窗       |
| `shadows.2xl`   | `0 25px 50px -12px rgb(0 0 0 / 0.15)`                                | 模态框     |
| `shadows.float` | `0 25px 50px -12px rgb(0 0 0 / 0.15)`                                | 浮动面板   |
| `shadows.3xl`   | `0 35px 60px -15px rgb(0 0 0 / 0.2)`                                 | 高层级浮层 |
| `shadows.inner` | `inset 0 2px 4px 0 rgb(0 0 0 / 0.05)`                                | 内阴影     |

#### 用法口径（eslint 强制）

阴影值只写令牌，**不要用 MUI 的 0..24 数字阶梯**（`boxShadow: 1` / `theme.shadows[3]`）。
数字下标不表达层级语义，同一个 `1` 在不同组件里含义漂移，也无法让亮/暗主题各自取值。

```tsx
// ✅ 元素级令牌（背后是 --elevation-* 的亮/暗两套值）
<Box sx={{ boxShadow: designTokens.shadows.sm }} />
// ✅ 层级语义（卡片 / 卡片悬停 / 对话框）
<Card sx={{ boxShadow: 'var(--elevation-card)', '&:hover': { boxShadow: 'var(--elevation-card-hover)' } }} />
// ❌ 规则 topems-design/no-numeric-shadow 会判红
<Box sx={{ boxShadow: 2 }} />
```

#### 语义层级（第 26 轮落地，优先用这一组）

档位只回答「影子多深」，语义令牌回答「这块面是什么」。业务代码一律用下面这一组，
档位令牌只在 `theme.ts` 内部做映射：

| 语义令牌 | 指向档位 | 用在哪 |
|---|---|---|
| `--elevation-card` | 站点自定义双段 | 静置卡片 |
| `--elevation-card-hover` | 同上的加强版 | 可点击卡片 `&:hover` |
| `--elevation-control` / `-control-hover` | `sm` / `md` | 实心按钮、可切换控件 |
| `--elevation-dropdown` | `lg` | Popover / Menu / Select / Autocomplete |
| `--elevation-panel` | `lg` | 浮在地图 / 画布 / 表格之上的工具面板（图层树、属性面板、播放器） |
| `--elevation-card-flat` | `xs`（等值，语义不同） | 扁平面：统计块、工具簇、内嵌小卡等「有边框分界、影子只补厚度」的容器 |
| `--elevation-tooltip` | `sm` | Tooltip / 图表悬浮框 |
| `--elevation-drawer` | `xl` | 抽屉 |
| `--elevation-dialog` | 站点自定义双段重投影 | 对话框 / 模态框 |
| `--elevation-command-palette` | `2xl` | 命令面板 |

```tsx
// ✅ 悬停只表达「抬起来」一个语义
<Card sx={{ '&:hover': { boxShadow: 'var(--elevation-card-hover)' } }} />
// ❌ 规则 topems-design/no-tier-shadow-hover 会判红：不要在这里挑 sm / md / 2xl
<Card sx={{ '&:hover': { boxShadow: designTokens.shadows['2xl'] } }} />
```

任何元素的 `sx` / `style` 里连**静置**阴影也不要再手写档位：`topems-design/no-tier-shadow-on-surface`（第 28 轮起覆盖全部元素，`Box` / `div` 与 `style` 属性同样在内）

字号同理：`designTokens.typography.fontSize.xs|sm|base|lg|xl|2xl|3xl|4xl|5xl|6xl` 是唯一语义刻度
（同时也产出 `--font-size-*`），**不要**再写 `fontSize.scale['0.875rem']` 这种按 rem 取值的写法
（`topems-design/no-rem-keyed-font-size` 守着；只有刻度外的精细值如 `0.7rem` 允许留在 scale 桶里）。

**2026-12-29（第 37 轮）补的三条**：

1. `fontSize: '0.875rem'` 这类**字面量**也不再放行（`topems-design/no-rem-font-size-literal`）：
   刻度内写语义键，刻度外写 `scale['0.7rem']`。业务代码原剩 7 处（全在 stories），已改完。
2. MUI 的 `typography` 变体（`h1..overline`）不再各自重写一遍 rem 值：`packages/tokens/src/tokens.ts`
   把刻度提成模块级常量 `FONT_SIZE`，`fontSize: FONT_SIZE` 与 `h1: { fontSize: FONT_SIZE['5xl'] }` 同源，
   改一档字号全站跟随。
3. `scale` 桶的键收紧为字面量（`as const`，不再 `as Record<string,string>`），拼错键在编译期报错；
   同时删掉 `0.6875rem`（全仓 0 引用的死值）。**不要再往 scale 加键** —— 新值先看能否量化到刻度。


**2026-12-29（第 38 轮）补：`sx` / `style` 里的数字字号也收口**

`sx={{ fontSize: 14 }}` 与 `fontSize: designTokens.typography.fontSize.sm` 是同一档字号，前者改了
不会跟着令牌走。本轮把 917 处等值 px 数字换成令牌（`12` → `xs`、`14` → `sm`、`16` → `base`、
`18` → `lg`、`20` → `xl`、`24` → `['2xl']`、`36` → `['4xl']`、`48` → `['5xl']`、
`32` → `scale['2rem']`、`13` → `scale['0.8125rem']`、`11` → `var(--type-xs)`），并新增
`topems-design/no-numeric-font-size`：

```tsx
// ✅ 令牌
<Box sx={{ fontSize: designTokens.typography.fontSize.sm }} />
// ❌ 规则判红：14 已有等值令牌
<Box sx={{ fontSize: 14 }} />
// ✅ recharts 的 tick / label 必须 number，规则在这里放行
<YAxis tick={{ fontSize: 12 }} />
// ✅ 没有对应档位的细值放行（10 / 15 / 22 / 26 / 28 / 40 / 64 / 9 / 12.5）
<Box sx={{ fontSize: 10 }} />
```


**2026-12-29（第 39 轮）补：字重不再走 `--font-*` 旧名**

`--font-*` 前缀此前三重歧义（字族 / 字重 / 字号），本轮把字重收口到生成链路的
`--font-weight-*`：业务侧 108 处 `var(--font-normal|medium|semibold|bold)` 全部等值改名为
`var(--font-weight-*)`，CSS 里 74 处 `font-weight: 500/600/700;` 也换成令牌。

```css
/* ✅ */
.h { font-weight: var(--font-weight-semibold); }
/* ❌ topems-design/no-legacy-font-weight-var */
.h { font-weight: var(--font-medium); }
/* ❌ scripts/check-design-tokens.mjs 的 font-weight-literal */
.h { font-weight: 600; }
```

`--font-*` 现在只表示**字族**：`--font-sans`（Inter 栈）、`--font-mono`（JetBrains Mono 栈）、
`--font-ui` / `--font-brand`。其中 `--font-mono` 此前生成成字面量 `undefined`（生成器插值了不存在的
`typography.fontMono`），56 处 `font-family: var(--font-mono)` 的整条声明被浏览器丢弃；本轮补了
`typography.fontMono` 令牌并让生成器跳过缺失键。

**2026-12-30（第 40 轮）补：行高与无单位属性**

- CSS 的比例行高只用 `--leading-none / tight / snug / normal / relaxed`（1 / 1.2 / 1.35 / 1.5 / 1.65）；
  `--line-height-tight|normal|relaxed` 是 TS 口径（1.25 / 1.5 / 1.75），CSS 里写它会被
  `check-design-tokens` 的 `legacy-line-height-var` 判红。尺寸型 `--line-height-xs..3xl`（rem）可以用。
- `--leading-snug / normal / relaxed` 第 40 轮从懒加载的 `redesign-tokens.css` 迁进入口，现在五个比例档
  全部在 `semantic-surfaces.css`。
- 无单位属性不许带 `px`：`opacity: 0.5px`、`line-height: 1.6px` 都是无效/错误声明（前者整条被丢弃），
  门禁 `unitless-px` 覆盖 `line-height / opacity / z-index / flex / flex-grow / flex-shrink / order /
  font-weight / zoom`。这批错来自 `inline-style migration (auto)` 产物，修完是「恢复本该生效的样式」，
  不是改设计。

**2026-12-30（第 41 轮）补：比例行高的值只有一份**

- `typography.lineHeight` 现在是 `none 1 / tight 1.2 / snug 1.35 / normal 1.5 / relaxed 1.65`，与
  `--leading-*` 逐档等值；`semantic-surfaces.css` 那五行改成 `var(--line-height-*)` 别名，**别再把数字写回 CSS**。
- 此前 TS 侧是 1.25 / 1.5 / 1.75：1.25 与 1.75 全仓零界面使用（MUI 变体用的是 1.2 / 1.3 / 1.4 / 1.5
  字面量），只有 `relaxed` 被 `InteractiveCard` 引用 —— 所以本轮按「界面在用的值」校正，唯一观感变化是
  那张卡片描述的行距 1.75 → 1.65。
- `legacy-line-height-var` 现在放行 `--leading-x: var(--line-height-x)` 这种**定义行**（`allowLineRegex`），
  在 `line-height:` 里直接引用 `--line-height-tight|normal|relaxed` 仍判红。

**2026-12-30（第 42 轮）补：标题行高来自常量**

- `tokens.ts` 新增 `LINE_HEIGHT` 常量：五档比例 + `heading 1.3`（h2）/ `subheading 1.4`（h3、h4）。
  `h1..overline` 不再写 `1.2 / 1.3 / 1.4 / 1.5` 字面量。
- 门禁 `numeric-line-height-in-tokens` 只检查 `packages/tokens/src/tokens.ts`：该文件的变体段再出现
  `lineHeight: <数字>` 即红。`scanRoots` 只覆盖 `apps/web/src`，所以它是独立检查函数，不是 pattern。
- 本轮等值：重跑 `npm run generate:tokens` 后 `generated-tokens.css` 零 diff。

`theme.ts` 的 `typography.fontSize: 14` 是唯一豁免点（MUI 类型只接受 `number`，注释里写明原因）；
`apps/mobile` 是 React Native，`TextStyle.fontSize` 只吃 `number`，不适用本条。注意 `var(--type-xs..4xl)` 是另一套**紧凑刻度**，只给 CSS module 用，与 `--font-size-*` 同名不同值，
混用会差 1–2px（前缀是 2026-12-29 从 `--text-*` 改名而来：`--text-*` 现在只表示前景色，
`topems-design/no-text-font-size` 守着这条边界）：

| 紧凑刻度 | 值 | 用途 |
| --- | --- | --- |
| `--type-xs` | 0.6875rem（11px） | 徽标、极小说明 |
| `--type-sm` | 0.75rem（12px） | 密集表格副文本 |
| `--type-compact` | 0.8125rem（13px） | 密集页面正文（表格单元、标签、说明） |
| `--type-base` | 0.875rem（14px） | 默认正文 |
| `--type-md` | 1rem（16px） | 强调正文 |
| `--type-lg` / `-xl` | 1.125 / 1.25rem | 小标题、卡片标题 |
| `--type-2xl` / `-3xl` / `-4xl` | 1.5 / 2 / 3rem | 区块标题、页面标题 |

CSS module 里不许再写刻度内字号字面量（`scripts/check-design-tokens.mjs` 的 `fixed-px-font-size`
守着）；刻度外的 15px / 14.5px（`index.css` 两处特例）放行。

`<Paper elevation={2}>` 这类 prop 写法同理：`topems-design/no-numeric-elevation` 禁止 `elevation={n}`（n ≥ 1），它绕过 `sx` 直接落到 `theme.shadows[n]`。`elevation={0}` 保留——显式声明「这块面没有影子」。
会把 `Card` / `MuiCard` / `Paper` / `IconButton` 的 `sx.boxShadow: designTokens.shadows.*` 判红。

```tsx
// ✅ 面板就写面板
<Paper sx={{ boxShadow: 'var(--elevation-panel)' }} />
// ❌ 同一个面板原来在不同文件里分别写 xs / sm / md / lg / xl / 2xl
<Paper sx={{ boxShadow: designTokens.shadows.md }} />
// ✅ 刻意平面（靠边框分界）仍然允许
<Card sx={{ boxShadow: 'none', border: '1px solid' }} />
```

#### 暗色模式阴影（darkShadows）

暗色模式使用更高的 alpha 值，以确保在深色背景上清晰可见：

| 令牌                | Alpha 范围 | 说明       |
| ------------------- | ---------- | ---------- |
| `darkShadows.xs`    | 0.2        | 微弱阴影   |
| `darkShadows.sm`    | 0.25       | 小阴影     |
| `darkShadows.md`    | 0.25       | 中等阴影   |
| `darkShadows.lg`    | 0.3        | 大阴影     |
| `darkShadows.xl`    | 0.35       | 超大阴影   |
| `darkShadows.2xl`   | 0.4        | 模态框阴影 |
| `darkShadows.3xl`   | 0.45       | 最高层级   |
| `darkShadows.inner` | 0.15       | 内阴影     |

---

### 2.5 动效（Motion）

#### 持续时间（Duration）

| 令牌                         | 值       | 用途                     |
| ---------------------------- | -------- | ------------------------ |
| `motion.duration.instant`    | `0ms`    | 无延迟，即时响应         |
| `motion.duration.fast`       | `100ms`  | 微交互（开关、hover）    |
| `motion.duration.normal`     | `200ms`  | 标准过渡（展开/折叠）    |
| `motion.duration.slow`       | `300ms`  | 较慢过渡（页面切换）     |
| `motion.duration.deliberate` | `500ms`  | 有意识的动画（弹窗出现） |
| `motion.duration.skeleton`   | `2000ms` | 骨架屏闪烁               |

#### 缓动函数（Easing）

| 令牌                       | 值                             | 用途              |
| -------------------------- | ------------------------------ | ----------------- |
| `motion.easing.default`    | `cubic-bezier(0.4, 0, 0.2, 1)` | Material 标准缓动 |
| `motion.easing.decelerate` | `cubic-bezier(0, 0, 0.2, 1)`   | 入场动画（减速）  |
| `motion.easing.accelerate` | `cubic-bezier(0.4, 0, 1, 1)`   | 退场动画（加速）  |
| `motion.easing.sharp`      | `cubic-bezier(0.4, 0, 0.6, 1)` | 共享轴过渡        |

> ⚠️ TS 侧 `motion.duration.fast` 是 **100ms**，CSS 侧 `--duration-fast` 是 **150ms** —— 同名不同值，
> 属待办（第 31 轮登记）。改写这两处之前先确认要动的到底是 MUI 过渡还是 CSS 过渡。

#### CSS 侧动效令牌（唯一权威）

| 令牌 | 值 | 用在哪 |
| --- | --- | --- |
| `--duration-instant` | `0ms` | 即时态 |
| `--duration-fast` | `150ms` | 微交互 |
| `--duration-normal` | `200ms` | 标准过渡 |
| `--duration-base` | `250ms` | 入场/退场（`semantic-surfaces.css`） |
| `--duration-slow` | `300ms` | 较慢过渡、入场动画 |
| `--duration-deliberate` | `500ms` | 有意识的动画 |
| `--duration-skeleton` | `2000ms` | 骨架屏 |
| `--motion-spin` | `1s` | 循环转圈（`animate-spin`） |
| `--motion-ping` | `1s` | 扩散点（`animate-ping`） |
| `--motion-draw` | `1s` | 折线绘制（sparkline） |
| `--motion-pulse` | `2s` | 呼吸（`animate-pulse`） |
| `--motion-pulse-slow` | `1.5s` | 状态灯呼吸（`animate-pulse-dot`） |
| `--motion-shimmer` | `1.5s` | 骨架屏扫光 |
| `--motion-scan` | `2s` | 扫码线往返 |
| `--ease-out` | `cubic-bezier(0.16, 1, 0.3, 1)` | 起手快、收尾缓（默认用这个） |
| `--ease-in-out` | `cubic-bezier(0.65, 0, 0.35, 1)` | 循环动效（呼吸、扫描、状态灯） |

时长与缓动**只在这两个文件里定义**（`generated-tokens.css` / `semantic-surfaces.css`）；
`redesign-tokens.css` 里曾有的 instant 80ms、slow 400ms、`--ease-spring` 已于第 33 轮删除
（只被懒加载页面引入 ⇒ 同一令牌在不同路由取值不同）。守卫见 `__tests__/animationLayer.test.ts`。

#### 动画工具类层

`animate-spin` / `animate-pulse` / `animate-ping` / `animate-pulse-dot` / `animate-fade-in-up`
与全部 `@keyframes` 统一在 `theme/animations.css` 定义，由 `index.css` 最后引入。
不要在组件 CSS module 或懒加载样式表里重写同名关键帧或同名工具类，**也不要在 TSX 里用 `<style>` 或
`sx` 的 `'@keyframes …'` 嵌套就地定义**（第 34 轮已把这 15 处全部清零，测试第 5、6 条守着）。
`animation` 的时长走 `var(--motion-*)`（循环节奏）或 `var(--duration-*)`（一次性入场/反馈），
不再写字面量——测试第 7 条按文件登记偏离（第 35 轮，83 处字面量收敛到 7 个令牌）。

| 关键帧 | 用途 | 谁在用 |
| --- | --- | --- |
| `spin` | 转圈 | 19 处 `animate-spin` + 34 处 `animation: 'spin var(--motion-spin) …'` |
| `fadeIn` / `fadeInScale` / `fadeInUp` | 入场 | Modal / Drawer、`animate-fade-in-up`、Login / ForgotPassword / MetricCard |
| `pulse` / `ping` / `pulse-dot` | 呼吸 / 扩散点 / 状态灯 | `animate-pulse`、`animate-ping`、StatusLight、Badge |
| `shimmer` | 骨架屏扫光 | `SkeletonPrimitives` |
| `tabUnderlineSlide` | 滑动下划线（第 35 轮把同内容双名合并为单名） | `.interactive-tab`、`ui/primitives/Tabs`、`ui/Tabs` |
| `drawLine` / `dot-grow` | 折线绘制 + 端点长出（SVG 属性动画） | `bi/MetricCard` 的 sparkline |
| `scanLine` | 扫码线往返 | `mobile/MobileScanPage`、`mobile/components/ScannerView` |
| `ripple-effect` | 点击涟漪 | `common/StatCard` |
| `pulse-marker` | 地图轨迹点脉冲（缩放 + 淡出） | `templates/GisMapTemplate` 的 divIcon |
| `slideInLeft` / `slideInRight` | 抽屉与 Toast 滑入 | `ui/overlay/Drawer`、`notification/NotificationProvider` |

注意 `dot-grow` 动画的是 SVG 属性 `r`（不是 `transform`），只有 SVG `<circle>` 上生效；
`pulse-marker` 用在 `divIcon` 的 `html` 字符串里，必须写成完整 `animation: pulse-marker 1s infinite`。

---

### 2.6 层级（Z-Index）

| 令牌                     | 值   | 用途         |
| ------------------------ | ---- | ------------ |
| `zIndex.mobileStepper`   | 1000 | 移动端步骤条 |
| `zIndex.snackbar`        | 1100 | 消息条       |
| `zIndex.tooltip`         | 1200 | 工具提示     |
| `zIndex.appBar`          | 1300 | 顶部导航栏   |
| `zIndex.drawer`          | 1400 | 抽屉         |
| `zIndex.modal`           | 1500 | 模态框       |
| `zIndex.popover`         | 1600 | 弹出层       |
| `zIndex.snackbarContent` | 1700 | 消息条内容   |
| `zIndex.tooltipContent`  | 1800 | 工具提示内容 |

---

### 2.7 过渡（Transitions）

#### 持续时间

| 令牌                                  | 值  | 用途 |
| ------------------------------------- | --- | ---- |
| `transitions.duration.shortest`       | 150 | 极短 |
| `transitions.duration.shorter`        | 200 | 较短 |
| `transitions.duration.short`          | 250 | 短   |
| `transitions.duration.standard`       | 300 | 标准 |
| `transitions.duration.complex`        | 375 | 复杂 |
| `transitions.duration.enteringScreen` | 225 | 入场 |
| `transitions.duration.leavingScreen`  | 195 | 退场 |

---

### 2.8 圆角（Border Radius）

| 令牌                | 值   | 用途            |
| ------------------- | ---- | --------------- |
| `borderRadius.none` | 0    | 无圆角          |
| `borderRadius.xs`   | 4    | 小元素（Badge） |
| `borderRadius.sm`   | 6    | 按钮            |
| `borderRadius.md`   | 8    | 输入框、卡片    |
| `borderRadius.lg`   | 12   | 大卡片          |
| `borderRadius.xl`   | 16   | 浮层            |
| `borderRadius.2xl`  | 20   | 弹窗            |
| `borderRadius.3xl`  | 24   | 大弹窗          |
| `borderRadius.full` | 9999 | 圆形            |

---

### 2.9 断点（Breakpoints）

| 令牌                    | 值   | 范围      |
| ----------------------- | ---- | --------- |
| `breakpoints.values.xs` | 0    | 0px 起    |
| `breakpoints.values.sm` | 600  | >= 600px  |
| `breakpoints.values.md` | 900  | >= 900px  |
| `breakpoints.values.lg` | 1200 | >= 1200px |
| `breakpoints.values.xl` | 1536 | >= 1536px |

```tsx
// MUI 主题断点用法
const theme = useTheme();
const isMobile = useMediaQuery(theme.breakpoints.down('md'));
const isTablet = useMediaQuery(theme.breakpoints.between('md', 'lg'));
const isDesktop = useMediaQuery(theme.breakpoints.up('lg'));
```

---

## 3. 使用指南

### 在代码中引用令牌

#### 直接引用 tokens 对象

```typescript
import { designTokens } from '@/theme/tokens';

// 引用颜色
const primaryColor = designTokens.colors.primary.main; // '#3b82f6'

// 引用间距
const gap = designTokens.spacing.md; // 16

// 引用阴影
const shadow = designTokens.shadows.md;
```

#### 在 MUI sx 属性中使用

```tsx
import { designTokens } from '@/theme/tokens';

<Box
  sx={{
    color: designTokens.colors.text.primary,
    p: designTokens.spacing.md,
    borderRadius: designTokens.borderRadius.md,
    boxShadow: designTokens.shadows.sm,
    transition: `all ${designTokens.motion.duration.normal} ${designTokens.motion.easing.default}`,
  }}
>
  内容
</Box>;
```

#### 在 MUI 主题中配置

令牌已被集成到 MUI 主题中，可直接通过 `theme.palette`、`theme.spacing` 等引用：

```tsx
import { useTheme } from '@mui/material';

function MyComponent() {
  const theme = useTheme();

  return (
    <Box
      sx={{
        color: theme.palette.primary.main,
        p: theme.spacing(2),
        boxShadow: theme.shadows[1],
      }}
    >
      内容
    </Box>
  );
}
```

---

## 4. CSS 变量映射（index.css）

TOPEMS 在 `index.css` 中定义了全局 CSS 变量，与设计令牌对应。以下是主要映射关系：

| CSS 变量                 | 对应令牌                    |
| ------------------------ | --------------------------- |
| `--color-primary`        | `colors.primary.main`       |
| `--color-primary-light`  | `colors.primary.light`      |
| `--color-primary-dark`   | `colors.primary.dark`       |
| `--color-success`        | `colors.success.main`       |
| `--color-warning`        | `colors.warning.main`       |
| `--color-error`          | `colors.error.main`         |
| `--color-info`           | `colors.info.main`          |
| `--color-bg`             | `colors.background.default` |
| `--color-paper`          | `colors.background.paper`   |
| `--color-text-primary`   | `colors.text.primary`       |
| `--color-text-secondary` | `colors.text.secondary`     |
| `--color-border`         | `colors.border.default`     |

```css
/* 在 CSS 中使用 */
.my-component {
  color: var(--color-primary);
  background-color: var(--color-paper);
  border: 1px solid var(--color-border);
  padding: var(--spacing-md, 16px);
}
```

> **注意**：优先使用 MUI 主题对象或 tokens 直接引用，CSS 变量主要用于非 React 环境（如纯 CSS 动画、第三方库覆盖等场景）。

### 4.1 分层口径（门禁强制）

CSS 变量的「有没有值」不只取决于写没写，还取决于**那份 CSS 有没有被加载**：

| 层 | 文件 | 加载时机 | 允许放什么 |
| --- | --- | --- | --- |
| 入口层 | `src/index.css` + `theme/generated-tokens.css` / `theme/semantic-surfaces.css` / `theme/interactions.css` | 应用启动即加载（`main.tsx` 动态 import `index.css`） | 被全局组件（AppShell / TopBar / SideRail / ErrorBoundary / Toast / Drawer / 模板 / 骨架）依赖的一切令牌 |
| 扩展层 | `theme/redesign-tokens.css`、`theme/redesign-global.css` | 只在 import 它们的页面/组件 chunk 里加载 | 只有 redesign 页面子树用到的色阶扩展、间距、圆角、动效 |

判断方法：问一句「引用它的组件是否都在 import 了这份 CSS 的子树里」。答不上来就放入口层。

```css
/* ✅ 放入口层：全局组件都在用 */
/* theme/semantic-surfaces.css */
:root {
  --text-secondary: #a1a1aa;
  --elevation-card: 0 1px 2px rgba(0, 0, 0, 0.4), 0 4px 12px rgba(0, 0, 0, 0.35);
}

/* ❌ 放扩展层：ErrorBoundary 这类全局组件引用它，但用户可能从没打开过 redesign 页面 */
/* theme/redesign-tokens.css */
:root {
  --text-secondary: #a1a1aa;
}
```

门禁：`node scripts/check-css-vars.mjs --gate`。变量只由非入口 CSS 定义、而引用方没 import 那份 CSS
即判红（带回退值的引用只提示）。历史存量写在 `scripts/ci/css-vars-entry-baseline.json`，当前为空。

---

## 附录：令牌类型定义

```typescript
export type DesignTokens = typeof designTokens;
```

完整的 TypeScript 类型定义可通过 `import type { DesignTokens } from '@/theme/tokens'` 获取，支持 IDE 自动补全和类型检查。
