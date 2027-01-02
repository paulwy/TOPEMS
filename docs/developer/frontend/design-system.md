# TOPEMS 设计系统文档

> 统一方案入口：[`docs/design/ui-navigation-unified-plan.md`](../../design/ui-navigation-unified-plan.md)

## 概述

TOPEMS 采用 **MUI (Material UI)** 作为唯一的 UI 方案。本文档定义了统一的设计规范和组件使用指南。

## 🎉 样式系统迁移完成

**2026年6月21日** - 项目已完成从 Tailwind CSS + MUI 混合使用到纯 MUI 样式系统的迁移。

### 迁移概要

| 项目 | 迁移前 | 迁移后 |
|------|--------|--------|
| UI 方案 | MUI + Tailwind CSS | MUI (唯一) |
| 样式定义 | Tailwind className + sx prop | 统一的 sx prop |
| 布局方案 | Tailwind 工具类 | MUI Box + sx |
| 组件库 | 混合使用 | MUI 统一 |
| 维护性 | 需要维护两套样式系统 | 统一维护 |

### 迁移范围

已迁移 **39 个核心文件**，包括：

**核心组件：**
- ✅ App.tsx - 页面加载器
- ✅ Sidebar.tsx - 侧边栏导航
- ✅ HeroSection.tsx - 仪表盘 Hero 区域

**GIS 地图组件（15 个）：**
- ✅ MapView.tsx - 主地图组件
- ✅ Map3DView.tsx - 3D 地图视图
- ✅ HeatmapLayer.tsx - 热力图层
- ✅ DeviceTrackPanel.tsx - 设备轨迹面板
- ✅ 其他 MapModule、TrackModule、EvidenceModule 组件

**Dashboard 和 UI 组件（5 个）：**
- ✅ Loading.tsx - 加载组件
- ✅ LazyImage.tsx - 图片懒加载
- ✅ ModuleStatsCard.tsx - 统计卡片
- ✅ DashboardHeader.tsx - 仪表盘头部
- ✅ MobileMenu.tsx - 移动端菜单

**业务组件（15 个）：**
- ✅ ExportModal.tsx - 导出弹窗
- ✅ WorkflowDesigner.tsx - 工作流设计器
- ✅ ToastProvider.tsx - 提示提供者
- ✅ Chart 组件、Template 组件、HRM 组件、PM 组件等

## UI 技术栈

| 技术 | 版本 | 用途 | 状态 |
|------|------|------|------|
| MUI | v9.1.1 | 主 UI 组件库（全应用统一） | ✅ 唯一使用 |
| Emotion | v11.x | CSS-in-JS (MUI 内置) | ✅ 使用中 |
| Lucide React | v1.x | 图标库（全应用统一） | ✅ 使用中 |

## Token Architecture（设计令牌架构）

TOPEMS 采用三层令牌架构，确保设计值的单一数据源和跨平台一致性。

```
Layer 1 (Single Source of Truth)
  apps/web/src/theme/tokens.ts        ← TypeScript 令牌定义（唯一真实来源）
      │
      ├── scripts/generate-tokens.ts   ← 自动同步脚本
      │
      ├──→ Layer 2
      │    apps/web/src/index.css       ← CSS 自定义属性（由 generate-tokens.ts 从 tokens.ts 生成）
      │
      └──→ Layer 3
           packages/shared-constants/src/colors.ts  ← TS 常量（由 generate-tokens.ts 从 tokens.ts 生成）
```

### 各层职责

| 层级 | 文件 | 格式 | 消费者 |
|------|------|------|--------|
| Layer 1 | `apps/web/src/theme/tokens.ts` | TypeScript 对象 | Layer 2、Layer 3 的生成来源 |
| Layer 2 | `apps/web/src/index.css` | CSS `:root` 自定义属性 | 前端组件（`var(--xxx)`） |
| Layer 3 | `packages/shared-constants/src/colors.ts` | TypeScript `const` | 后端/跨应用运行时使用 |

### 自动同步

修改令牌时，只需编辑 `apps/web/src/theme/tokens.ts`，然后运行：

```bash
pnpm run generate-tokens
# 或直接执行
npx tsx scripts/generate-tokens.ts
```

该脚本会自动同步 Layer 2（CSS 变量）和 Layer 3（TS 常量），确保三层始终一致。

### 令牌分层：入口层 vs 懒加载扩展层（2026-12-27 定）

同一套令牌如果分散在不同「加载层」的 CSS 里，取值就会随访问路径变化。判定只有一条：

- **被全局组件依赖的令牌必须定义在入口 CSS 链**：`apps/web/src/index.css` 及其 `@import` 闭包
  （`theme/generated-tokens.css` → `theme/semantic-surfaces.css` → `theme/interactions.css`）。
- **`theme/redesign-tokens.css` / `theme/redesign-global.css` 属于懒加载扩展层**：只被用到它们的
  页面/组件局部 import，未访问过那些路由时这些变量**根本不存在**。
- 引用方不 import 定义它的那份 CSS 时：`var(--x)` 无值又无回退 → 整条声明被静默丢弃；
  `var(--x, 亮色回退)` 则落到回退值。结果就是「投影/文字色只在一部分路由上是对的」，
  而且只在访问顺序变化时才暴露。

迁移后的归属（2026-12-27）：

| 令牌家族 | 定义位置 |
|---|---|
| 表面层 `--surface-*`、渐变色块前景 `--surface-on-accent` / `--text-on-accent-muted` | `theme/semantic-surfaces.css` |
| 主题翻转色：`--bg-primary/-elevated`、`--text-primary/-secondary/-tertiary/-disabled/-inverse`、`--border-default/-active`、`--divider`、`--success/-warning/-error/-info-text`、`--*-500`、`--accent-*` 别名 | 同上（本轮从 redesign-tokens 迁入） |
| 阴影：`--elevation-card/-card-hover/-card-flat/-control/-control-hover/-dropdown/-panel/-tooltip/-drawer/-dialog/-command-palette/-xs..3xl/-float/-inner/-glow`、`--shadow-side/-topbar`；`--shadow-sm..xl` 由 `generated-tokens.css` 转发 `--elevation-*` | 同上 / 入口生成文件 |
| 字体：`--type-xs..4xl`、`--font-ui/-brand`、`--leading-none/-tight`、`--tracking-tight/-wide/-wider` | 同上 |
| 字族与字重：`--font-sans/-mono`、`--font-weight-light..extrabold`（六档 300–800） | `theme/generated-tokens.css`（由 `packages/tokens/src/tokens.ts` 生成，第 39 轮起字重唯一来源） |
| 布局与层级：`--topbar-height`、`--siderail-width/-expanded-width`、`--z-modal-backdrop`、`--z-toast`、`--layout-*` | 同上 |
| 色阶扩展：`--amber-50/100/200/300/800/900`、`--cyan-100/200/300/800/900`、`--bg-secondary`、`--border-hover`、`--glow-amber/-cyan*`、间距/圆角/动效 | `theme/redesign-tokens.css`（只有 redesign 页面用得到） |

门禁：`node scripts/check-css-vars.mjs --gate` 增加「定义层」检查 —— 变量若只由非入口 CSS 定义，
则所有引用它的文件都必须 import 那份 CSS（`.module.css` 按同名组件 `.tsx/.ts` 认 owner），否则判红。
历史存量登记在 `scripts/ci/css-vars-entry-baseline.json`（当前 0 条；修掉一条就必须从基线删除，
基线里留着已修复项同样判红）。

### 阴影：按「这块面是什么」选，不按「影子多深」选（2026-12-28 定）

`--elevation-*` 分两层：**数值阶梯**（xs / sm / md / lg / xl / 2xl / 3xl）只描述投影浓度；
**语义层级**才描述「这是哪一类面」。业务代码写语义层级，档位只留给主题内部做映射。

| 语义令牌 | 指向 | 用在哪 |
|---|---|---|
| `--elevation-card` | 站点自定义双段投影 | 静置卡片（`MuiCard` 默认） |
| `--elevation-card-hover` | 同上的加强版 | 可点击卡片的 `&:hover`（唯一允许的悬停投影） |
| `--elevation-control` / `--elevation-control-hover` | `sm` / `md` | 实心按钮、可切换控件的静置/悬停 |
| `--elevation-dropdown` | `lg` | Popover、Menu、Select、Autocomplete 的浮层 |
| `--elevation-panel` | `lg` | 浮在地图 / 画布 / 表格之上的工具面板（图层树、属性面板、轨迹播放器、图例统计卡） |
| `--elevation-card-flat` | `xs`（与 `--elevation-xs` 等值，语义不同） | 扁平面：统计块、工具簇、内嵌小卡等「有边框分界、影子只补厚度」的容器 |
| `--elevation-tooltip` | `sm` | Tooltip、图表悬浮框、测量浮标 |
| `--elevation-drawer` | `xl` | 抽屉（`MuiDrawer` / 自定义 Drawer） |
| `--elevation-dialog` | 站点自定义双段重投影 | 对话框、模态框 |
| `--elevation-command-palette` | `2xl` | 命令面板这类全屏浮层 |

落地位置：`theme/semantic-surfaces.css` 定义语义令牌（别名只做 `var()` 转发，不重写投影值）；
`theme/theme.ts` 在 `MuiCard / MuiDialog / MuiPopover / MuiMenu / MuiDrawer / MuiTooltip` 的
`styleOverrides` 里各钉一次，业务组件不再自行挑档位。

六条 eslint 门禁：

1. `topems-design/no-numeric-shadow`：禁止 MUI 数字阶梯（`boxShadow: 1`、`theme.shadows[n]`）。
2. `topems-design/no-tier-shadow-hover`：`&:hover` 里禁止按档位取（`shadows.xs/sm/md/lg/2xl`），
   统一 `var(--elevation-card-hover)`。反例是第 26 轮之前：同一套卡片悬停同时出现 xs / sm / md /
   lg / 2xl 五种强度，`FileCard`、`ProjectTemplateCard` 用 2xl（25px 偏移、50px 模糊），
   `MonitorAlertsPage` 只给 sm——看起来像两种交互。
3. `topems-design/no-tier-shadow-on-surface`：**任何 JSX 元素**（第 27 轮只限 `Card` / `MuiCard` /
   `Paper` / `IconButton`，第 28 轮放开到全部元素，且 `sx` 与 `style` 同等对待）的
   `sx.boxShadow` 里禁止按档位取（静置和条件表达式都算）。反例是第 27 轮之前的地图页：
   同一块工具面板在 `LayerPanel` / `Toolbar` / `DetailsPanel` / `TrackPlayer` 分别写 xs / sm / md /
   lg / xl / 2xl 六种，圆形地图控件在 5 个文件里写 xs / sm / md 三种，面板之间看不出层级。
   允许 `boxShadow: 'none'`（刻意的平面卡，靠边框分界）。
   注意 theme 的兜底只有 `MuiCard.root`（`--elevation-card`）与 `MuiButton-contained`
   （`--elevation-control`）两处；`MuiPaper` / `MuiIconButton` **没有** boxShadow 覆盖，
   删掉 `sx.boxShadow` 只会回落成 MUI `elevation` 数字档。所以这条规则的语义是
   「必须显式写语义令牌」，不是「theme 会替你补」。这条规则的正反例固定在
   `apps/web/src/__tests__/eslintRuleNoTierShadowOnSurface.test.ts`（RuleTester，6 正 10 反）。
4. `topems-design/no-numeric-elevation`：JSX 上禁止 `elevation={n}`（n ≥ 1）。它是 `boxShadow`
   收口之后**唯一还能退回数字档的入口**——`<Paper elevation={2}>` 走的是 Paper 的 prop →
   `theme.shadows[2]`，完全绕过 `sx`。存量 113 处（另有 `theme.ts` 注释里一处字样）：`{0}` 91 处**保留**（显式声明「平面」），
   其余 22 处（`{1}` 10 / `{2}` 6 / `{3}`·`{4}`·`{8}` 各 1 / 三元式 3）第 29 轮已改成
   `sx` 里的语义令牌：设计器三块面板 → `-panel`、画布节点与模块磁贴的选中态 → `-card` /
   `-card-flat`、搜索下拉 → `-dropdown`、底部标签栏 → `-panel`、移动端顶栏与页内块 →
   `-card-flat`。判据只认能静态读出的数字字面量（含三元式/逻辑式任一支），变量透传不报；
   正反例固定在 `apps/web/src/__tests__/eslintRuleNoNumericElevation.test.ts`（RuleTester，5 正 6 反）。
5. `topems-design/no-rem-keyed-font-size`：禁止用 `fontSize.scale['<刻度内 rem>']` 取字号。
   （2026-12-29 第 37 轮补：`topems-design/no-rem-font-size-literal` 禁止 `fontSize: '<n>rem'` 字面量；
   `packages/tokens/src/tokens.ts` 的 `FONT_SIZE` 是唯一允许写字面量的地方，且 `scale` 键已收紧为 `as const`。）（2026-12-29 第 38 轮再补：`topems-design/no-numeric-font-size` 禁 `sx` / `style` 里的等值 px 数字，
recharts 的 `tick` / `label` 与无档细值放行。）
   字号在仓库里原来有四层写法并存：语义键 `designTokens.typography.fontSize.xs|sm|…`（22 处）、
   兼容桶 `fontSize.scale['0.875rem']`（**626 处**，第 30 轮前是事实标准）、CSS 紧凑刻度
   `var(--type-xs..4xl)`（279 处，只给 redesign 页面的 CSS module 用，刻度为 11/12/14/16/18/20/24/32/48，
   与 `--font-size-*` 同名不同值）、以及 `sx` 里直接写 `fontSize: 12` 这类原始 px（835 处）。
   同一个 `sm` 因此可能是 12px（`--type-sm`）也可能是 14px（`fontSize.sm` / `--font-size-sm`）
   —— 两套刻度并存，但前缀已分开（字号 `--type-*`、前景色 `--text-*`，见第三十六轮），
   而 `fontSize.scale['0.875rem']` 读起来只有「14px」，看不出它在体系里叫 `sm`。
   规则只锁刻度内、已有等值语义键的十个 rem 值（0.75 / 0.875 / 1 / 1.125 / 1.25 / 1.5 / 1.875 /
   2.25 / 3 / 3.75rem），刻度外的精细值（`0.7rem` = 11.2px、`0.65rem` = 10.4px 这类密集表格/徽标
   用值，共 107 处）**放行**——它们没有语义名，也只能这样写。第 30 轮把 626 处全部换成语义键，
   并把十个刻度内键从 `packages/tokens/src/tokens.ts` 的 `scale` 桶里删掉（桶里只留刻度外值）。
   正反例固定在 `apps/web/src/__tests__/eslintRuleNoRemKeyedFontSize.test.ts`（RuleTester，5 正 6 反）。
6. `topems-design/no-duration-literal`：`transition` / `transitionDuration` 里禁止硬编码时长。
   时长刻度有六档：`--duration-instant` 0ms、`--duration-fast` 150ms、`--duration-normal` 200ms、
   `--duration-slow` 300ms、`--duration-deliberate` 500ms、`--duration-skeleton` 2000ms，另有
   `semantic-surfaces.css` 里的 `--duration-base` 250ms。第 31 轮前 230 处 `transition` 声明里
   214 处直接写字面量，同一类 hover 反馈在 `MetricCard` 写 `0.3s`、在 `Avatar` 写 `all`（无时长）、
   在列表表格写 `0.2s`——快慢全靠抄，改档位要全仓搜字符串。第 31 轮把刻度内 **224** 个字面量
   换成等值令牌：`0.15s` / `150ms` → `var(--duration-fast)`（27 + 27）、`0.2s` / `200ms` → `var(--duration-normal)`
   （109 + 6）、`0.25s` → `var(--duration-base)`（1）、`0.3s` / `300ms` → `var(--duration-slow)`（48 + 3）、
   `0.5s` → `var(--duration-deliberate)`（3）——**值完全相等，视觉零变化**。
   刻度外的值没有对应档，继续放行：`0.1s`（100ms）1 处、`0.4s`（400ms）5 处、`0.6s`（600ms）2 处，
   以及 `prefers-reduced-motion` 里把过渡压到不可感知的 `0.01ms`（2 处）。缓动函数本轮**不动**：
   88 处 `ease` 换成 `var(--ease-out)` 会改观感（`cubic-bezier(0.16, 1, 0.3, 1)` 起手更快），
   需要逐处判断，留作后续切片；`animation` 的时长（`1s` 32 处、`0.5s` 8 处等）同属另一套
   （循环/骨架屏节奏），第 35 轮才单列为 `--motion-*` 令牌（见下）。正反例固定在
   `apps/web/src/__tests__/eslintRuleNoDurationLiteral.test.ts`（RuleTester，5 正 6 反）。

`theme.shadows` 的 0..24 阶梯仍在（MUI 内部按 `elevation={n}` 取；业务代码已不再写 `n ≥ 1`），但修正了两处错位：
下标 8（Menu / Popover / Select / Autocomplete 的默认档）原本映射到 `inner`，而内阴影在浮层上
等于「没有影子」，现为 `md`；`inner` 不再占任何抬升档位，凹陷面只能用 `--elevation-inner` 显式写。
门禁：`apps/web/src/__tests__/elevationSemanticsTheme.test.ts`。

### 动画：工具类与关键帧只在一处定义（2026-12-29 定）

`animate-*` 工具类与 `@keyframes` 的**唯一来源是 `theme/animations.css`**，由 `index.css`
在 `interactions.css` 之后引入（最后引入 ⇒ 同名类以它为准）。规则七条：

1. TSX 里 `className` 用到的 `animate-*`，必须能在 `animations.css` 里找到定义；
2. CSS 文件之间的 `@keyframes` 名字唯一，不允许在懒加载样式表里再写同名副本；
3. 除 `animations.css` 外，任何样式表不得定义 `.animate-*` 工具类；
4. 动效时长/缓动不在懒加载层重复定义（见下）；
5. **TSX/TS 里不得出现 `@keyframes`** —— 既不许 `<style>{`…`}</style>` 注入，也不许在 `sx` 里写
   `'@keyframes xxx': {...}` 嵌套。emotion 会把这种嵌套原样输出成全局 at-rule，等于在组件里
   悄悄定义了一份全局关键帧，且随组件挂载顺序覆盖别人的同名帧；
6. TSX 里 `animation` / `animationName` 引用的名字必须真在某个样式表里定义过
   （MUI 自带的 Skeleton `wave` 在白名单里）。缺名字的动画不会报错、只是**静默不播放**；
7. `animation` / `animationDuration` 的时长必须走 `var(--motion-*)` 或 `var(--duration-*)`；
   确实需要偏离交互刻度的，按文件登记在测试的 `REGISTRY` 里（见「第三轮收口」）。

为什么要立这条：`.animate-spin` 一度**只**写在懒加载的 `redesign-global.css` 里，而它被 19 处
`className="animate-spin"`（lucide `Loader2` / `RefreshCw`）使用——只有 redesign 页面会真正加载那份
CSS，于是**其它路由上的 loading 图标一直是静止的**。同类问题还有 `fadeIn`（Modal / Drawer 入场）、
`fadeInScale`（Modal 内容）、`pulse-dot`（`StatusLight` / `Badge`）、`tab-underline`（`Tabs`）；
`animate-pulse` 与 `animate-ping` 则是**全仓从未定义过**的死类。本轮把这些帧与类一次性搬到入口，
并把 `index.css` 里 8 个零引用的 `animate-*`（fade-in / slide-up / slide-in / scale-in /
pulse-glow / float / gradient / shimmer）、`redesign-global.css` 里 8 个副本与两套 `stagger-1..8`
一并删除；同名不同值的 `pulse-glow`（入口是主色光晕 20/40px，懒加载层是琥珀 16px）随死类一起清掉。

动效令牌同样只留一套权威：**时长** `--duration-instant/fast/normal/slow/deliberate/skeleton`
（`generated-tokens.css`，0/150/200/300/500/2000ms + `semantic-surfaces.css` 的 `base` 250ms）、
**缓动** `--ease-out` / `--ease-in-out`（`semantic-surfaces.css`）。`redesign-tokens.css` 原先另写
instant 80ms / slow 400ms 与 `--ease-spring`，因只被懒加载页面引入，**同一令牌在不同路由取值不同**
（80 或 0、400 或 300）——已删除；`token-layers` 门禁的同名冲突数因此从 17 降到 15。

循环类动画另有一套节奏，不走 `--duration-*`（第 35 轮单列）：`--motion-spin` 1s、`--motion-ping` 1s、
`--motion-draw` 1s、`--motion-pulse` 2s、`--motion-pulse-slow` 1.5s、`--motion-shimmer` 1.5s、
`--motion-scan` 2s，全部在 `generated-tokens.css` 的 Motion 段。理由见下一节：`spin` 的 1s 是「转一圈
看着不晕」的观感值，跟 hover 的 150ms 不是同一把尺子；混在一起迟早为了「统一」把转圈调快或把 hover 调慢。

守卫：`apps/web/src/__tests__/animationLayer.test.ts` 七条，与上面规则一一对应。反例自证三层：
往 `redesign-global.css` 追加 `.animate-spin{}` + 重复 `@keyframes spin` → 第 2、3 条判红；
往 `MetricCard.tsx` 追加一行 `@keyframes ghostSpin` 与 `animation: 'ghostFade …'` → 第 5、6 条判红；
往 `StatCard.tsx` 注入 `animationDuration: '1.7s'`、或把一处 `spin var(--motion-spin)` 还原成 `spin 1s`
→ 第 7 条判红（两轮都实测 1 failed / 6 passed，恢复后 7/7 绿）。

**2026-12-29 第二轮收口（TSX 内联清零）**：此前 15 个组件用 `<style>` 块或 `sx` 嵌套定义关键帧，
共 15 处：

| 原本内联的名字 | 处数 | 处置 |
| --- | --- | --- |
| `spin`（`sx['@keyframes spin']`） | 8 | 直删，走入口同名帧（内容完全等价，零视觉变化） |
| `pulse`（`sx` 里 0.4 档 / GisMap 的 scale 版） | 2 | `sx` 那份直删（统一到 0.5 档）；GisMap 的是缩放脉冲，收成 `pulse-marker`（0.7 档，与 `pulse-dot` 的 0.6 档区分） |
| `fadeInUp` 20px（Login / ForgotPassword / MetricCard） | 3 | 直删，走入口 8px 版——位移收紧，观感更克制 |
| `fadeIn` 10px（PerformanceTestPage） | 1 | 改引用 `fadeInUp`（8px），删掉本地定义 |
| `pulse` + `.animate-pulse` 副本（PerformanceTestPage） | 1 | 直删，工具类走入口 |
| `drawLine` / `pulseDot`（MetricCard sparkline） | 2 | 搬进入口，`pulseDot` 改名 `dot-grow`（避免与 `pulse-dot` 混淆） |
| `scanLine`（MobileScanPage / ScannerView） | 2 | 搬进入口，同名 |
| `ripple-effect`（StatCard） | 1 | 搬进入口，同名 |
| `tab-underline-slide`（`interactions.css`） | 1 | 同内容同语义的第三份，删掉，引用入口 `tab-underline` |

**顺带修掉两个「写了但从未定义」的死动画**：`Drawer` 的面板用
`` animation: `slideIn${isRight ? 'Right' : 'Left'} …` ``，而全仓从来没有 `slideInLeft/Right` ——
抽屉从打开到关闭一直是直接出现；`NotificationProvider` 的 Toast 用 `animation: 'slideIn 0.3s ease'`，
`slideIn` 同样不存在。本轮在入口补 `slideInLeft` / `slideInRight`（`translateX(±100%) → 0`），
并把 Drawer 的拼接表达式改写成字符串字面量三元（
`` `${isRight ? 'slideInRight' : 'slideInLeft'} …` ``），让第 6 条守卫能静态看见两个名字。

`interactions.css` 里 `.interactive-tab.active::after` 的下划线动画改引用入口关键帧，
`tab-underline-slide` 那份定义删除。到第 35 轮还剩 `tab-underline` 与 `tabUnderlineSlide` 两个同内容名字，
已合并成一个 **`tabUnderlineSlide`**：`interactions.css` 与 `ui/primitives/Tabs.tsx` 都改用这个名字，
`@keyframes tab-underline` 删除（`--tab-underline` 是渐变令牌，保留，但对关键帧不再有同名干扰）。

**2026-12-29 第三轮收口（动画时长令牌化）**：前两轮回答「关键帧在哪」，这一轮回答「动画跑多久」。
全仓 `animation` 里的时长字面量原本 **83 处**（CSS 11 / TSX 72），分布极偏：`spin 1s` 独占 34 处，
`shimmer 1.5s` 2 处、`pulse 2s` 3 处、`scanLine 2s` 4 处，剩下的是 0.3–3s 的长尾。这些是**循环节奏**，
与交互反馈的 `--duration-*` 不是一套刻度。处置：

| 令牌 | 值 | 覆盖 |
| --- | --- | --- |
| `--motion-spin` | 1s | 34 处 `animation: 'spin …'` + `.animate-spin` |
| `--motion-ping` | 1s | `.animate-ping` |
| `--motion-draw` | 1s | `bi/MetricCard` 的 `drawLine` |
| `--motion-pulse` | 2s | `.animate-pulse`、`ProjectMasterDetailPage`、`LoadingSpinner`、`Stepper` |
| `--motion-pulse-slow` | 1.5s | `.animate-pulse-dot`、`RoleManagementPage`、`VideoCapture`、`DetailPageTemplate` |
| `--motion-shimmer` | 1.5s | `index.css` / `redesign-global.css` 的 `shimmer` |
| `--motion-scan` | 2s | 扫码线（2 处 CSS module + 2 处 TSX） |

交互刻度内能等值的直接换：`fadeInUp 0.5s` 6 处、`dot-grow 0.5s` 1 处 → `var(--duration-deliberate)`；
`slideInRight 0.3s` → `var(--duration-slow)`。剩余 **15 处**按文件登记为偏离（`REGISTRY`），每一条都写了理由：
`PerformanceTestPage` 的级联延迟 0.5s、`DifyChatPage` 的打字光标 1s、`ProductionDashboardPage` 的 1.2s/2s、
`GisMapTemplate` divIcon 的 1s、`FormDrawer` 的 0.8s、`StatCard` 的 0.6s、`MetricCard` 的 0.6s/0.8s、
`interactions.css` 的 300ms（var fallback）、两处 0.01ms（`prefers-reduced-motion`）、`ProgressBar` 的 3s/1s。

可见变化：**无**（全部等值）。真正的变化是「转圈多久」从此只有一个数字，且新增一处字面量会当场被测试拦住。


**2026-12-29 第四轮收口（字号前缀去歧义）**：`--text-*` 此前同时承担两种含义 —— 10 个字号
（`xs` / `sm` / `base` / `compact` / `md` / `lg` / `xl` / `2xl` / `3xl` / `4xl`，引用 333 处）与 7 个
前景色（`primary` / `secondary` / `tertiary` / `disabled` / `inverse` / `on-accent` / `on-accent-muted`，
引用 520 处）；同一份 CSS 里 `var(--text-sm)` 与 `var(--text-tertiary)` 并排出现，一个指字号、一个指颜色，
读不出区别。本轮把字号侧 10 个名字**等值改名为** `--type-*`（全仓 361 处、89 文件：CSS 291、TSX 53、
TS/JS 3、文档 14），颜色侧一处未动，`semantic-surfaces.css` 的字体段补了「紧凑刻度 vs `--font-size-*`」
的说明。新增 `topems-design/no-text-font-size`（根与 `apps/web` 两份配置都注册），正反例在
`apps/web/src/__tests__/eslintRuleNoTextFontSize.test.ts`（RuleTester，5 正 5 反）；往 `StatTile.tsx`
注入一处 `var(--text-xs)` 实测判红、恢复后归零。**可见变化为零**（纯改名）。两套刻度的同名不同值
（`--type-sm` 12px 与 `--font-size-sm` 14px、`base` 14 vs 16、`xs` 11 vs 12、`3xl` 32 vs 30、
`4xl` 48 vs 36）本轮不合并，单独留作候选。

**2026-12-29 第五轮收口（字号的「第二份字面量」）**：`h1..overline` 十一个 MUI 变体在
`packages/tokens/src/tokens.ts` 里各自重写了一遍 rem 值（h1 2.5rem、h2 2rem、h3 1.5rem…），
与 `typography.fontSize` 的语义键并行存在 —— 改一档字号要改两处，两处之间没有任何编译期联系。
本轮把刻度提成模块级常量 `FONT_SIZE`（含 10 个语义键 + 14 个刻度外 `scale` 值），
`fontSize: FONT_SIZE` 与 `h1: { fontSize: FONT_SIZE['5xl'] }` 同源；`scale` 去掉了
`as Record<string, string>` 断言，键收紧为字面量，拼错键编译期报错而不是静默 `undefined`；
删掉 `0.6875rem`（全仓 0 引用）。新增 `topems-design/no-rem-font-size-literal`（只判
`fontSize` 属性上的静态 rem 字符串，数字 / 语义键 / `var(--type-*)` / 带插值模板放行），
同时清掉 stories 里 7 处字面量。可见变化零（纯同一份值的引用方式变化）。

**2026-12-29 第六轮收口（`sx` 里的 px 字号）**：字号还剩最后一层写法 —— `sx` / `style` 里的原始
px 数字（`fontSize: 12`），实测 **1024 处 / 235 文件**（第 30 轮记的 835 处已过期）。其中 917 处
/ 217 文件与令牌**等值**，本轮一次性换掉：12 → `fontSize.xs`、14 → `.sm`、16 → `.base`、
18 → `.lg`、20 → `.xl`、24 → `['2xl']`、36 → `['4xl']`、48 → `['5xl']`、32 → `scale['2rem']`、
13 → `scale['0.8125rem']`、11 → `var(--type-xs)`（11px 在 TS 侧没有等值键，`scale['0.6875rem']`
已在第 37 轮删除，故走 CSS 紧凑刻度）。**可见变化为零**：逐值等值，没有一档字号动过。
剩下 106 处数字分两类，都不是遗漏：recharts 的 `tick` / `label` 必须是 `number`（28 处，
`tick={{ fontSize: 12 }}` 这类），以及没有对应档位的细值（10 / 15 / 22 / 26 / 28 / 40 / 64 / 9 / 12.5，
78 处，登记在案）。新增 `topems-design/no-numeric-font-size`：只对**已有令牌等值**的数字判红
（12/13/14/16/18/20/24/32/36/48），动作向上 6 层找 `tick` / `label` / `ticks` / `tickProps`
（`Property` 与 JSX `JSXAttribute` 两种写法都认）后放行，细值不报。`theme.ts` 的
`typography.fontSize: 14`（MUI 类型要求 `number`）用带原因的 `eslint-disable-next-line` 单点豁免。
`apps/mobile`（React Native，`TextStyle.fontSize` 只吃 `number`）整体排除在本轮之外。
反例固定在 `apps/web/src/__tests__/eslintRuleNoNumericFontSize.test.ts`（RuleTester，5 正 5 反）。

## 组件使用规范

### 1. 优先使用 MUI 组件

```tsx
// ✅ 推荐
import { Button, TextField, Card, Dialog, Chip } from "@mui/material";

// ⚠️ 迁移中：部分页面仍在使用 shadcn/ui
import { Button } from "@/components/ui/button";
```

### 1.1 组件属性映射

| 属性 | MUI 值 | shadcn/ui 值 |
|------|--------|-------------|
| variant (Button) | "text", "outlined", "contained" | "ghost", "outline", "default", "secondary", "destructive", "link" |
| size (Button) | "small", "medium", "large" | "sm", "default", "lg", "icon" |
| variant (Chip) | "filled", "outlined" | "default", "outline", "secondary", "destructive" |
| size (Chip) | "small", "medium" | "sm", "default", "lg" |

### 1.2 组件导入统一

```tsx
// MUI 组件从 @mui/material 导入（唯一来源）
import { Button, TextField, Card, Dialog, Chip, Typography, Box, Paper, IconButton, Grid, Stack } from "@mui/material";

// ❌ 避免：从多个来源导入相似组件
// 不再从 @/components/ui/ 导入基础组件
```

### 2. 样式方案（统一）

```tsx
// ✅ 推荐：所有样式使用 MUI sx prop
<Box
  sx={{
    display: "flex",
    alignItems: "center",
    gap: 2,
    p: 2,
    bgcolor: "var(--color-background)",
    borderRadius: 1,
  }}
>
  <Button sx={{ mr: 2 }}>按钮1</Button>
  <Button>按钮2</Button>
</Box>

// ❌ 避免：混用 className
// 不再使用 Tailwind className 或 @apply
```

### 3. MUI v9 API 变更

#### Stack 组件
```tsx
// ❌ 旧 API
<Stack direction="row" alignItems="center" justifyContent="space-between">

// ✅ 新 API
<Stack sx={{ flexDirection: "row", alignItems: "center", justifyContent: "space-between" }}>
```

#### Grid 组件
```tsx
// ❌ 旧 API
<Grid item xs={12} md={6}>

// ✅ 新 API
<Grid size={{ xs: 12, md: 6 }}>
```

#### Typography 组件
```tsx
// ❌ 旧 API
<Typography fontWeight="bold" color="primary">

// ✅ 新 API
<Typography sx={{ fontWeight: "bold", color: "primary.main" }}>
```

#### TextField 组件
```tsx
// ❌ 旧 API
<TextField InputProps={{ startAdornment: <Icon /> }} InputLabelProps={{ shrink: true }}>

// ✅ 新 API
<TextField slotProps={{ input: { startAdornment: <Icon /> }, inputLabel: { shrink: true } }}>
```

#### Dialog 组件
```tsx
// ❌ 旧 API
<Dialog PaperProps={{ sx: { width: 400 } }}>

// ✅ 新 API
<Dialog slotProps={{ paper: { sx: { width: 400 } } }}>
```

## 组件映射表

| shadcn/ui | MUI 替代 | 说明 | 状态 |
|-----------|----------|------|------|
| Button | Button | variant="outline" → "outlined", "ghost" → "text", "filled" → "contained" | 迁移中 |
| Input | TextField | size="small" fullWidth, 使用 slotProps | 迁移中 |
| Textarea | TextField | multiline rows={4} | 迁移中 |
| Label | FormLabel / InputLabel | - | 迁移中 |
| Badge | Chip | size="small", 使用 label 属性而非 children | 迁移中 |
| Card | Card | - | 迁移中 |
| Dialog | Dialog | 使用 slotProps | 迁移中 |
| Select | Select + MenuItem | 需要 FormControl + InputLabel | 迁移中 |
| Tabs | Tabs + Tab | - | 迁移中 |
| Checkbox | Checkbox | - | 迁移中 |
| Table | Table | - | 迁移中 |
| Tooltip | Tooltip | - | 迁移中 |
| Switch | Switch | - | 迁移中 |
| Progress | LinearProgress / CircularProgress | - | 迁移中 |
| Skeleton | Skeleton | - | 迁移中 |
| Avatar | Avatar | - | 迁移中 |
| Pagination | TablePagination | - | 迁移中 |
| DropdownMenu | Menu | - | 迁移中 |
| AlertDialog | Dialog | - | 迁移中 |
| Sheet | Drawer | - | 迁移中 |
| ScrollArea | Box sx={{ overflow: "auto" }} | - | 迁移中 |

### 迁移状态说明

截至 **2026年6月21日**，前端项目已完成以下迁移工作：

**样式系统迁移：**
- ✅ **完全迁移**：所有 Tailwind CSS 类名已替换为 MUI sx prop
- ✅ **39 个核心文件**：所有主要组件已迁移
- ✅ **样式统一**：整个项目使用统一的 MUI 样式系统
- ✅ **TypeScript 类型检查**：通过，无类型错误
- ✅ **ESLint 检查**：通过，无 lint 错误

**MUI v9 API 兼容：**
- ✅ 所有 MUI v9 API 兼容性问题已修复
- ✅ 所有 Button 组件 variant/size 属性已统一
- ✅ 所有 Chip 组件 label 属性问题已修复
- ✅ 前端构建成功通过

**业务模块迁移：**
- ✅ HRM 模块：所有页面已完成迁移
- ✅ Finance 模块：所有页面已完成迁移
- ✅ CRM 模块：所有页面已完成迁移
- ✅ Flow 模块：所有页面已完成迁移
- ✅ GIS 模块：所有地图组件已完成迁移
- ✅ Dashboard 模块：所有组件已完成迁移
- ✅ 运营管理模块：所有页面已完成迁移

### 常见迁移问题

#### 1. Button 组件属性错误
```tsx
// ❌ 错误：混用 MUI 组件和 shadcn/ui 属性
import { Button } from "@mui/material";
<Button variant="ghost" size="sm">按钮</Button>  // 错误！

// ✅ 正确：MUI Button 使用 MUI 属性
import { Button } from "@mui/material";
<Button variant="text" size="small">按钮</Button>

// ✅ 正确：shadcn/ui Button 使用 shadcn/ui 属性
import { Button } from "@/components/ui/button";
<Button variant="ghost" size="sm">按钮</Button>
```

#### 2. Chip 组件 children 错误
```tsx
// ❌ 错误：MUI Chip 不支持 children
import { Chip } from "@mui/material";
<Chip>标签内容</Chip>  // 错误！

// ✅ 正确：使用 label 属性
import { Chip } from "@mui/material";
<Chip label="标签内容" />
```

#### 3. TextField readOnly 属性
```tsx
// ❌ 错误：旧 API
<TextField InputProps={{ readOnly: true }} />

// ✅ 正确：MUI v9 新 API
<TextField slotProps={{ input: { readOnly: true } }} />
```

## 颜色系统

### 主题色
```tsx
// 使用 MUI 主题色
<Button color="primary">主色</Button>
<Button color="secondary">次色</Button>
<Button color="success">成功</Button>
<Button color="warning">警告</Button>
<Button color="error">错误</Button>
```

### CSS 变量颜色
```tsx
// 使用项目定义的 CSS 变量
<Box sx={{ bgcolor: "var(--color-background)" }}>
  <Typography sx={{ color: "var(--color-text-primary)" }}>
    主文本
  </Typography>
</Box>

// 可用的 CSS 变量（在 src/index.css 中定义）
// --color-primary: 主色
// --color-secondary: 次色
// --color-accent: 强调色
// --color-success: 成功色
// --color-warning: 警告色
// --color-error: 错误色
// --color-background: 背景色
// --color-surface: 表面色
// --color-text-primary: 主文本色
// --color-text-secondary: 次文本色
// --color-border: 边框色
```

### 直接颜色值
```tsx
// 也可以使用直接的颜色值
<Box sx={{ bgcolor: "#3b82f6" }}>
  <Typography sx={{ color: "#ffffff" }}>
    直接颜色
  </Typography>
</Box>
```

### 模块配色系统

每个业务模块拥有统一的渐变色标识，用于卡片、统计图、导航等视觉元素。

| 模块 | 主色 | 渐变终点 | 用途 |
|------|------|---------|------|
| HRM（人力资源） | `#22C55E` (green) | `#15803D` | HRM 模块卡片、统计图 |
| CRM（客户关系） | `#3B82F6` (blue) | `#1D4ED8` | CRM 模块卡片、统计图 |
| PM（项目管理） | `#8B5CF6` (violet) | `#7C3AED` | PM 模块卡片、统计图 |
| Finance（财务） | `#10B981` (emerald) | `#059669` | Finance 模块卡片、统计图 |
| MES（制造执行） | `#EF4444` (red) | `#B91C1C` | MES 模块卡片、统计图 |
| SCM（供应链） | `#F59E0B` (amber) | `#D97706` | SCM 模块卡片、统计图 |
| BI（商业智能） | `#6366F1` (indigo) | `#4F46E5` | BI 模块卡片、统计图 |
| IM（即时通讯） | `#10B981` (emerald) | `#059669` | IM 模块卡片、统计图 |

```tsx
// 使用模块渐变色
<Box
  sx={{
    background: "linear-gradient(135deg, #22C55E, #15803D)",
    borderRadius: 2,
    p: 2,
  }}
>
  <Typography sx={{ color: "white" }}>HRM 模块</Typography>
</Box>
```

## 间距系统

### MUI spacing
```tsx
// 使用 theme.spacing (默认 8px 单位)
// MUI spacing 使用 8 的倍数
<Box sx={{ p: 2, m: 1, gap: 2 }}>
// p: 2 = 16px, m: 1 = 8px, gap: 2 = 16px

// 常用间距值
// 0.5 = 4px
// 1 = 8px
// 2 = 16px
// 3 = 24px
// 4 = 32px
// 8 = 64px
```

### CSS 变量间距
```tsx
// 使用 CSS 变量间距（在 src/index.css 中定义）
<Box sx={{ p: "var(--spacing-md)" }}>
// var(--spacing-xs) = 0.25rem (4px)
// var(--spacing-sm) = 0.5rem (8px)
// var(--spacing-md) = 1rem (16px)
// var(--spacing-lg) = 1.5rem (24px)
// var(--spacing-xl) = 2rem (32px)
```

### 字号：CSS 里也必须走 `var(--type-*)`

`--font-size-*`（语义键，12/14/16/18/20/24/30/36/48/60）是 MUI `sx` 与 TS 侧的口径；
CSS module 里用的是**紧凑刻度** `--type-*`（11/12/13/14/16/18/20/24/32/48），两套同名不同值，
不要混用（`var(--type-sm)` = 12px，`--font-size-sm` = 14px）。字号侧前缀自 2026-12-29 起是
`--type-`，`--text-` 只留给前景色（primary / secondary / tertiary / disabled / inverse / on-accent*），
见本节末尾「第四轮收口」。

第 32 轮之前，22 个 CSS 文件里还留着 114 处 `font-size: <px>`，等于绕开两套刻度直接写字面量：
14px 36 处、13px 35 处、12px 28 处、11px 7 处、20px 3 处、16px 2 处。这轮把刻度内的 111 处换成等值令牌
（`font-size: 14px` → `var(--type-base)`），并给占 35 处的 13px 立了一档 `--type-compact`
（0.8125rem，密集页面正文：表格单元、标签、说明）。刻度外的 15px 与 14.5px 各 1 处保留。

守卫在 `scripts/check-design-tokens.mjs` 的 `fixed-px-font-size` 规则里：CSS 里出现
11/12/13/14/16/18/20/24/32/48px 的字号即红；`sx` 的 `fontSize: '14px'` 与刻度外值放行
（recharts 的 `tick.fontSize` 必须是数字，不能一视同仁）。

顺带修掉一处真 bug：`components/common/DataExport.tsx` 的打印模板里，`padding: designTokens.spacing.lg`、
`background-color: grey.100`、`var(--divider)` 这几行既没有插值、打印窗口也没有应用的样式表，
导出的预览其实是无样式裸表。已改成具体值并把该文件列入 allowedFiles（打印 HTML 必须自带具体值）。


### 字重：`--font-weight-*` 是唯一来源

`--font-*` 这个前缀在第 39 轮之前同时承担三种含义，是继 `--text-*`（第 36 轮）之后的第二处前缀歧义：

| 含义 | 旧写法 | 引用 | 现状 |
| --- | --- | --- | --- |
| 字族 | `--font-ui` / `--font-brand` / `--font-mono` / `--font-sans` | 12 / 13 / 56 / 1 | 保留（`--font-mono` 本轮修好，见下） |
| 字重 | `--font-normal` / `--font-medium` / `--font-semibold` / `--font-bold` | 3 / 20 / 49 / 36 = **108 处 / 49 文件** | 改名为 `--font-weight-*` |
| 字号 | `--font-size-*` | 0 | MUI/TS 侧口径，与 CSS 的 `--type-*` 并存 |

`generated-tokens.css` 一直在产出 `--font-weight-light/normal/medium/semibold/bold/extrabold`（300–800 六档），
但业务侧 108 处引用全用的是 `semantic-surfaces.css` 里手写的旧名 —— 改名后字重回到生成链路，
改 `typography.fontWeight` 一档全站跟随。同时 CSS 里 74 处 `font-weight: 500/600/700;`（56/17/1）也换成了
`var(--font-weight-medium|semibold|bold)`，不再散落数字。

```css
/* ✅ 第 39 轮之后 */
.title { font-weight: var(--font-weight-semibold); }   /* 600 */
.body  { font-family: var(--font-mono); }              /* 字族，前缀不同义 */
/* ❌ 旧名，topems-design/no-legacy-font-weight-var 判红 */
.legacy { font-weight: var(--font-semibold); }
/* ❌ 数字字面量，check-design-tokens 的 font-weight-literal 判红 */
.legacy2 { font-weight: 600; }
```

守卫两侧各一条：TS/CSS-in-JS 侧的 `topems-design/no-legacy-font-weight-var`（扫 `Literal` 与
`TemplateElement`，`--font-normal|medium|semibold|bold` 命中即红），CSS 侧的
`scripts/check-design-tokens.mjs` 新增 `font-weight-literal`（`font-weight: 300|400|500|600|700|800;` 判红，
六档与令牌逐档等值，没有「刻度外」余地）。

顺带修掉一处真 bug：`scripts/generate-tokens.ts` 输出 `--font-mono` 时直接插值
`designTokens.typography.fontMono`，而这个键此前不存在，生成结果是字面量 `--font-mono: undefined`，
56 处 `font-family: var(--font-mono)` 拿到无效值、整条声明被浏览器丢弃（等宽字体全部回落到继承字体）。
本轮在 `tokens.ts` 补 `typography.fontMono`（`'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo,
Monaco, Consolas, monospace`，与 `redesign-tokens.css` 存量值一致），生成器改成「缺失令牌一律跳过」，
不会再输出 `undefined`。（第 40 轮把 `redesign-tokens.css` 里那份重复定义也删了 —— `--font-mono`
现在只有生成链路一个来源。）

### 行高：值只有一份（`tokens.ts`），CSS 只做别名

比例行高的值定义在 `packages/tokens/src/tokens.ts` 的 `typography.lineHeight`，经生成器输出成
`--line-height-*`；CSS 语义层的 `--leading-*` 只是**别名转发**，不再有自己的数字：

```css
/* semantic-surfaces.css —— 只是转发，改值去 tokens.ts */
--leading-none: var(--line-height-none);
--leading-tight: var(--line-height-tight);
--leading-snug: var(--line-height-snug);
--leading-normal: var(--line-height-normal);
--leading-relaxed: var(--line-height-relaxed);
--leading-reading: var(--line-height-reading);
--leading-compact: var(--line-height-compact);
```

| 名字 | 比例（`--leading-*` ≡ `--line-height-*`） | 典型用途 |
| --- | --- | --- |
| none | 1 | 图标行、单行数字 |
| tight | 1.2 | 大标题（h1） |
| snug | 1.35 | 卡片标题、表格表头 |
| normal | 1.5 | 正文默认 |
| relaxed | 1.65 | 长段说明、卡片描述 |
| reading | 1.8 | 长文阅读区（`pre-wrap` 的通知详情、AI 文档分析、插件介绍、Markdown 预览） |
| compact | 1.4 | 正文多行截断与单行附注（与下方 `subheading` 同值、不同语义；第 46 轮补入） |

尺寸型 `--line-height-xs / sm / base / lg / xl / 2xl / 3xl`（1 / 1.25 / 1.5 / 1.75 / 1.75 / 2 / 2.25 **rem**）
是**绝对行高**，与上面的比例档用途不同，不受影响。

历史上分两轮收敛：

1. **第 40 轮（使用面）**：`--leading-snug / normal / relaxed` 原来只定义在懒加载的 `redesign-tokens.css`
   （只有加载了 redesign chunk 的路由才拿得到值），迁进入口；`index.css` 唯一一处 CSS 引用 TS 比例档的
   `var(--line-height-normal)` 改成 `var(--leading-normal)`（同为 1.5，等值）；门禁新增
   `legacy-line-height-var`，禁止在 CSS 的 `line-height:` 里写 `var(--line-height-tight|normal|relaxed)`。
2. **第 41 轮（值）**：`tokens.ts` 原先是 `tight 1.25 / normal 1.5 / relaxed 1.75`，其中 1.25 与 1.75
   **全仓零界面使用**（MUI 变体 h1..overline 用的是 1.2 / 1.3 / 1.4 / 1.5 字面量，只 `relaxed` 被
   `InteractiveCard` 的卡片描述引用）；而 CSS 语义层是 `tight 1.2 / relaxed 1.65`。本轮以
   **「界面实际在用的值」为准**把 TS 侧校正为 `none 1 / tight 1.2 / snug 1.35 / normal 1.5 / relaxed 1.65`
   （顺带补齐 TS 缺失的 none / snug），CSS 六行改成别名 —— 值只有一份，改动点只有一个文件。
   **唯一的观感变化**是 `InteractiveCard` 卡片描述的行距 1.75 → 1.65（略紧一档），其余全仓等值。

门禁 `legacy-line-height-var` 认「`--leading-*: var(--line-height-*)`」这一行是**定义**（`allowLineRegex`
放行），在 `line-height:` 里直接引用 `--line-height-tight|normal|relaxed|reading` 仍判红 —— 别名可以用，
绕过别名直接用 TS 口径不行。

**第 42 轮（标题行高）**：MUI 变体 `h1..overline` 原本各写一遍 `1.2 / 1.3 / 1.4 / 1.5`，与上面的五档没有
编译期联系 —— 其中 `1.3`（h2）与 `1.4`（h3 / h4）连名字都没有，改一档标题行高要去 11 个变体里数哪个是 1.4。
现在提成 `LINE_HEIGHT` 常量：

| 常量键 | 值 | 用在哪 |
| --- | --- | --- |
| `none` / `tight` / `snug` / `normal` / `relaxed` / `reading` | 1 / 1.2 / 1.35 / 1.5 / 1.65 / 1.8 | `typography.lineHeight` 七档（→ `--line-height-*`）；`h1` 用 `tight`，`h5..overline` 用 `normal` |
| `heading` | 1.3 | `h2` |
| `subheading` | 1.4 | `h3` / `h4` |
| `compact` | 1.4 | 正文多行截断（`lineClampSx`）与单行附注 —— 与 `subheading` 同值，但语义是正文；第 46 轮起也是 `typography.lineHeight` 七档之一，有 `--line-height-compact` / `--leading-compact` |
| `reading` | 1.8 | 长文阅读区（`pre-wrap`）—— 已进 `typography.lineHeight` 七档之一，另有 `--line-height-reading` / `--leading-reading` |

`heading` / `subheading` 单列、不塞进五档：它们回答的是「标题比同级正文紧多少」，而五档回答的是
「这块文本要多松」，混进比例档会污染 `--leading-*` 的语义。门禁 `numeric-line-height-in-tokens` 只盯
`packages/tokens/src/tokens.ts` —— `scanRoots` 到不了 `packages/`，所以它是一条**独立检查函数**而不是
pattern（写成 pattern 会永远不命中，`--gate` 反而显示 0 偏差的假绿）；业务代码里的内联 `lineHeight`
不受这条约束。本轮零观感变更：重跑生成器后 `generated-tokens.css` **零 diff**，即等值的证据。

**第 43 轮（业务侧内联行高）**：上一轮收的是 MUI 变体，业务代码里还有 60 处内联 `lineHeight` 数字。
逐处取证后按场景分七类，其中 38 处本来就落在上面已有刻度上（1.4 截断 12、1.35 附注 5、1.2 大标题 11、
1 单行盒 6、1.5 正文 2、1.3 的 h6 1、1.4 单行附注 1），全部等值换成 `LINE_HEIGHT.*`；另把两处重复
5 遍以上的写法抽成 `sharedSx.ts` 的工厂：

- `lineClampSx(lines)`：`display: '-webkit-box'` + `WebkitLineClamp` + `WebkitBoxOrient: 'vertical'` +
  `overflow: 'hidden'` + 行高。五个属性少写一个只是「文字不截断」，不报错、难发现，复制 12 份最容易连
  行数一起抄错（`MaterialPriceSpreadDialog` 就是 3 行而不是 2 行），所以行数必须显式传参。
- `captionHintSx`：`caption` 变体下的整块附注（`display: 'block'` + `snug`）；颜色不在配方里，仍由调用处
  按语义传。
- `LINE_HEIGHT` 新增 `compact: 1.4` 并从 `@topems/tokens` 导出（此前是包内常量）。

**第 44 轮（长文阅读档 + 1.6 归并）**：`LINE_HEIGHT` 加 `reading: 1.8` 并入 `typography.lineHeight`
（→ `--line-height-reading`），`--leading-reading` 同样只做别名转发；8 处长文区（`pre-wrap`）的 `1.8`
改成等值引用，零观感。8 处中文正文的 `1.6` 归并到 `relaxed` 1.65 —— **这是本轮唯一改值的动作**：
14px 正文下每行差 `14 × 0.05 = 0.7px`，肉眼几乎不可辨，但确实略增透气；涉及 EHS 隐患详情、QMS 标准 /
FMEA / 问题 / 审计计划详情页，需在这些页面实测复核。至此业务侧内联比例行高只剩刻度外的孤例
（`1.1×2` / `1.45` / `1.75`）与 `ReportBuilder` 一处 `32px` 单位错。

**第 45 轮（纯数字行高门禁）**：上一轮末句说「只剩刻度外的孤例与一处 `32px` 单位错」，但当时没有任何
门禁守着这个状态 —— 谁再随手写一个 `lineHeight: 1.5` 都不会红。本轮把这条线封住，并顺手清掉 CSS 侧
剩下的 8 处：

1. 新门禁 `line-height-literal`：业务侧（`apps/web/src`）TS/TSX 的 `lineHeight: <数字>` 与 CSS 的
   `line-height: <数字>` 一律判红。刻度内该走 `LINE_HEIGHT.*` / `var(--leading-*)`；刻度外也不允许
   「随手写个数字」，必须登记豁免。`--line-height-reading: 1.8` 这类定义前面是 `-`，负向断言排除；
   `lineHeight: LINE_HEIGHT.relaxed` 不含数字，自然不命中。
2. `LINE_HEIGHT_LITERAL_ALLOW` 清单（文件 + 值 + 原因，共 4 条）：`1.1` 两处大数字、`1.45` caption、
   `1.75` 长正文。清单**双向校验** —— 命中即放行，条目没命中就反过来报
   `line-height-literal-allow-unused`，豁免不会随代码改动悄悄过期。
3. CSS 侧 8 处收口：6 处 `1.6` → `var(--leading-relaxed)`（与第 44 轮 TS 侧同口径，仍差 0.7px/行）、
   `1.5` → `var(--leading-normal)`、`1.8` → `var(--leading-reading)`（后两处为等值）。
4. `--gate` 偏差 0（2802 文件）；`--selftest` 扩充 fixtures：业务内联刻度内命中、`LINE_HEIGHT` 常量放过、
   CSS 数字命中、CSS 令牌化放过。
5. **注入自证两组**：临时插一处 `lineHeight: 1.5` → 偏差 1 判红，删掉即 PASS；把清单里的 `1.1` 改成
   `1.15` → 同时报 `line-height-literal` 1 条 + `line-height-literal-allow-unused` 1 条（双向校验生效），
   还原即 PASS，`git status` 无残留。

**第 46 轮（绝对行高收口 + compact 补档）**：第 44 轮末句点出的「一处 `32px` 单位错」是
`ReportBuilder` 里两个「全选 / 取消全选」按钮之间的竖线分隔符：

```tsx
// ❌ 第 46 轮之前：拿 spacing 当行高，还是模板字符串 —— line-height-literal 连数字都匹配不到
<Typography sx={{ color: 'grey.400', lineHeight: `${designTokens.spacing.xl}px` }}>|</Typography>
```

本轮做两件事，均零观感：

1. **分隔符改写**：竖线要的是「跟两侧按钮一样高、自己居中」，这该由布局表达、不该由行高表达 ——
   父容器 `display:flex` 默认 `alignItems: stretch`，所以改成 `alignSelf: 'stretch'` +
   `display:'flex'` + `alignItems:'center'` + `lineHeight: LINE_HEIGHT.none`。原来 32px 行盒会让
   `|` 在 32px 内居中、而元素被 stretch 到按钮高度（MUI `small` 约 30.75px），超出部分溢出；
   改完是在按钮高度内居中，`|` 的字形高度不变、位置偏差 < 1px。
2. **新门禁 `line-height-absolute`**：`lineHeight: '32px'`、`line-height: 32px`、
   `` lineHeight: `${...}px` `` 三种写法一律判红。前两种 unitless-px 只覆盖 CSS 侧、`32px` 这种字符串
   在 TS 里一直无主；第三种是模板字符串，**`line-height-literal` 的数字正则天生抓不到**，正是这次漏掉的
   形态。判据仍是「行高只表达松紧，撑高用 `height` / `minHeight` / `alignSelf: 'stretch'`」。
   同时给 `line-height-literal` 的数字后加 `(?![\d.]|px)`，让带 px 的写法只由新规则报一条、不重复。

顺带把 TS 与 CSS 的档位表对齐：`compact`（1.4）此前只是 `LINE_HEIGHT` 常量，生成层没有
`--line-height-compact`，CSS 侧 `--leading-*` 因此少一档、与 TS 不对称。本轮把它加进
`typography.lineHeight`（→ 重跑生成器，`generated-tokens.css` **+1 行**、无其它 diff）并补
`--leading-compact` 别名转发。当前 CSS 侧 0 处使用 —— 补的是契约，不是需求：将来正文截断要行距时
有 `var(--leading-compact)` 可用，不必写 `1.4`、也不必借 `--leading-snug`（1.35，语义是标题）。

验证：`--gate` 偏差 0（2802 文件）· `--selftest` PASS（新增 px / 模板字符串命中、`LINE_HEIGHT` 常量 +
`height` 放过三组 fixture）· 注入自证四组（模板字符串 → 1、px → 1、合法写法 → 0、清单 `1.1`→`1.15`
→ 2 条双向报错，还原后 0 且 `git status` 只余本轮 6 个文件）· `semanticSurfacesStatusTokens` 档位遍历
扩到七档 · eslint 0 error / 92 warning · tsc rc=0 · vitest 4 分片 204+204+203+203 = 814 文件全过。

**第 47 轮（多行截断的最后一公里 + 防回流门禁）**：第 43 轮把 12 处 `-webkit-box` 截断收进 `lineClampSx`
时留了尾巴 —— 剩下 **15 处**同款手写还散在 15 个文件里，且其中一处（`ModuleCard` 的卡片描述）显式取
`lineHeight: 1.5`，而当时的配方把行高写死成 `compact`，用上去会把卡片压扁。于是这一轮不是「再多改几处」，
而是先补配方的两个缺口、再把剩下的都收进去：

```ts
// sharedSx.ts（第 47 轮）
const lineClampBase = (lines: number, lineHeight = LINE_HEIGHT.compact) => ({ /* 五属性 */ });
export const lineClampSx    = (lines: number, lineHeight?: number): SxProps<Theme> => lineClampBase(lines, lineHeight);
export const lineClampStyle = (lines: number, lineHeight?: number): CSSProperties  => lineClampBase(lines, lineHeight);
```

1. **两个缺口**：`lineHeight` 变可选第二参（默认仍 `compact`，不为统一而改 `ModuleCard` 的 1.5）；
   新增 `lineClampStyle` —— `NotificationItem` / `ProjectTemplateCard` 两处是原生 `<p style={...}>`，
   `sx` 走不进去。两个入口共用同一份 `lineClampBase`，测试用 `toEqual` 逐项比对，防「sx 版改了 style 版漏改」。
2. **15 处改成配方调用**（15 文件、各 1 处），顺手统一剔除 `textOverflow: 'ellipsis'` —— 它对
   `-webkit-box` 无效，写在里面只是个不起作用的安慰剂，留着会让人以为截断失败是它没生效。
3. **新门禁 `manual-line-clamp`**：业务侧再写 `WebkitLineClamp: <数字>` 判红。配方内部写的是
   `WebkitLineClamp: lines`（变量），不含数字、自然放行 —— 所以这条**不能**走 `allowedFiles`：
   那是个全局 `Set`，加进去会连其它所有规则一起放开 `sharedSx.ts`。只管 TS/TSX：CSS Modules 里的
   `-webkit-line-clamp` 是浏览器原生声明、TS 配方喂不进去，那一面只能要求「五属性写全」。

**观感影响（本轮有意接受）**：15 处里 14 处原本没有显式行高，改后统一落到 `compact` 1.4。
按原变体分三类：`caption`（MUI 默认 1.66）7 处明显变紧 −0.26，12px 下约 3.1px/行；
`body2`（1.43）6 处几乎不动（−0.03）；原生 `<p>` 继承 1.5 的 2 处变紧 0.1，14px 下 1.4px/行。
`lineClampSx` 的定位就是「两行截断固定行距」，第 43 轮已经把同批 12 处按这个口径定过。

**CSS 侧同族对齐**：`NotificationCenter.module.css` 的 `.il15`（通知列表的描述块）原本
`line-height: var(--leading-normal)`（1.5），而本轮 `NotificationItem.tsx` 里同类描述已经是 1.4 ——
同一个列表不能一段 1.5、一段 1.4，因此改成 `var(--leading-compact)`。这正是第 46 轮补
`--leading-compact` 别名时说的「补的是契约」第一次被真实用上。

验证：`--gate` 偏差 0（2802 文件）· `--selftest` PASS（新增手写 `WebkitLineClamp` 命中、
配方调用放过、CSS 原生声明放过、变量行数放过四组 fixture）· 门禁首次全仓跑就抓到一处漏网的
`-webkit-line-clamp`（即上面那处 CSS，已对齐）· eslint 0 error / 92 warning（与基线同数）·
tsc rc=0 · vitest 4 分片 814 文件全过 + `sharedSxRecipes` 新增 2 条断言（7 tests）。

**第 48 轮（CSS 侧截断工具类：把最后一处「靠肉眼」的地方交给类）**：第 47 轮末句留了半句话 ——
CSS Modules 里的 `-webkit-line-clamp` 因为「TS 配方喂不进去」只被判据要求五属性写全，没有来源约束。
`NotificationCenter.module.css` 的 `.il15` 是全仓最后一处手写，本轮给它一个 CSS 侧等价物：

```css
/* theme/utilities.css（入口层，唯一来源） */
.line-clamp-2 {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  line-height: var(--leading-compact);
}
```

```tsx
// 用法与 animate-* 同一套：全局类名拼在 CSS Modules 类名后面
<p className={`${css.il15} line-clamp-2`}>
```

三个取舍：

1. **不用 `composes: line-clamp-2 from '../theme/utilities.css'`**。全仓 `composes` 用法为 **0**，
   引入它是新范式；而 `composes ... from` 会把目标文件当 CSS Module 解析、类名参与 hash，
   与「全局工具类要在产物里保持原名」这件事直接冲突。`className` 拼接与第 33 轮定的
   `animate-*` 用法完全一致，零新概念。
2. **只立 `.line-clamp-2`，不预置 1 / 3 / 4**。当前 CSS 侧唯一的真实使用点是通知列表描述；
   TS 侧那处 3 行截断（`SupplierRiskProfileDialog` 的 `lineClampSx(3)`）本来就在 TSX 里走配方，
   不需要 CSS 类。第 46 轮批过「补的是契约不是需求」，这里不重复那个错。
3. **行高写 `var(--leading-compact)` 而不是数字**，与 TS 配方默认档同源 —— 第 46 轮补这个别名时
   说「补的是契约」，第 47 轮第一次在 CSS 侧用上，这轮第二次。

**守卫用测试而不是改扫描器**：新增 `__tests__/lineClampLayer.test.ts`（4 条判据），与第 33 轮
`animationLayer.test.ts` 守动画层同一模式。没往 `check-design-tokens.mjs` 里加 CSS 分支，是因为
那要先给 pattern 增加「按规则生效的 allowFiles」这类框架能力 —— 为一个只有 1 处的场景扩框架不划算。

| 判据 | 抓什么 |
| --- | --- |
| `-webkit-line-clamp` 只出现在 `theme/utilities.css` | 别处再手写（含懒加载样式表） |
| 每个 `.line-clamp-N` 五属性齐全 + 行高 `--leading-compact` | 少写一条就只是「不截断」 |
| TSX / CSS 引用的 `line-clamp-N` 必须有定义 | 写了类名却没立档 |
| 档位清单恰为 `['2']` | 预置空档位（会导致「补齐」错觉） |
| `utilities.css` 由入口 `index.css` **主动**引入 | 少一次 `@import` 类名全部失效、截断静默退回 |

**注入自证（四组，全部判红后还原）**

| 注入 | 实测 |
| --- | --- |
| 从 `.line-clamp-2` 删掉 `overflow: hidden` | 五属性断言红（1 failed / 3 passed） |
| 往 `index.css` 塞 `.x { -webkit-line-clamp: 2; }` | 唯一性断言红 |
| TSX 里把 `line-clamp-2` 改成未定义的 `line-clamp-4` | 引用断言红 |
| 把 `index.css` 的 `@import './theme/utilities.css'` 注释掉 | **首次没红** → 修判据后红 |

第四组第一次跑是绿的，暴露的是判据本身的缺陷：`index.css` 用纯字符串匹配 `@import`，
被 `/* @import ... */` 注释掉的写法照样命中 —— 等于「注释掉引入」这个最容易发生的退化
测不出来。修法是先剥块注释再匹配。**守卫第一次上阵就被自己的注入自证打回一次**，
这条比它原本要抓的东西更值得记。

还原后 5 passed，`git status` 只余本轮改动。

**构建自证**：`npx vite build` 通过（10.01s），产物 `dist/assets/src-*.css` 里
`.line-clamp-2{-webkit-line-clamp:2;line-height:var(--leading-compact);-webkit-box-orient:vertical;display:-webkit-box;overflow:hidden}`
—— 类名**未被 hash**、五属性完整；全仓产物里 `webkit-line-clamp` 的计数只剩这 1 处，
`NotificationCenter` 所在 chunk 为 0（截断确实搬到了入口层）。

验证：`--gate` 偏差 0（2803 文件，新增 1 个 CSS）· `--selftest` PASS；css-vars 死引用 0 /
定义层错配 0；token-layers 14 ≤ 22；dev-only OK；i18n 7-in-1 + 命名空间 + 逐键 PASS；
`gate-selftest-coverage` 76/76 + 85/85 + 24/24 + 7/7；eslint 0 error / 92 warning；tsc rc=0；
vitest 4 分片全绿 + 新增 `lineClampLayer` **5 条**（含入口引入那条）。

### z 层：`--z-*` 只许在两处定义（2026-12-31 定）

z 层是上面「令牌分层」那条边界的最后一处违规：8 档 `--z-*` 一直重复声明在懒加载的
`theme/redesign-tokens.css` 里，而消费它们的全是全局组件（`TopBar` / `SideRail` / `Tooltip` /
`Modal` / `Toast` / `Drawer`）。

| 档位 | 入口 `generated-tokens.css` | 懒加载 `redesign-tokens.css` | 后果 |
| --- | --- | --- | --- |
| `--z-base` / `--z-dropdown` / `--z-sticky` / `--z-fixed` | 0 / 100 / 200 / 300 | 同值 | 纯冗余，删掉零影响 |
| `--z-popover` | 1600 | 400 | 无 CSS 消费点，但同名不同值 |
| `--z-tooltip` | 1200 | 500 | 访问过 redesign 页面后从 1200 掉到 500 |
| `--z-modal` | 1500 | 700 | **访问过 redesign 页面后掉到 700，`--z-toast`(800) 反而浮到弹窗之上** |
| `--z-devtools` | — | 9000 | 与入口的 `--z-dev-tools-bar`(9998) 是两个名字，0 消费 |

`redesign-tokens.css` 是 `import '@/theme/redesign-tokens.css'` 局部引入的，CSS 顺序由 import 图决定，
它注入得比 `index.css` 晚 —— 于是**同一个元素的层级随「有没有访问过 redesign 页面」变化**。这与第 33 轮
在这个文件里删掉 `80ms / 400ms` 两档时长是同一个病（那时是「时长随路由变」）。

处置：8 档整体删除，`redesign-tokens.css` 第 6 节改成一段说明（保留原因、指向守卫）。z 层只有两处：

- `theme/generated-tokens.css` —— 31 档，由 `designTokens.zIndex` 生成，不手改
- `theme/semantic-surfaces.css` —— `--z-modal-backdrop` 600 / `--z-toast` 800

顺带把 `Modal.tsx` 的兜底值从 `var(--z-modal, 700)` 改成 `var(--z-modal, 1500)`：兜底值必须等于真实值，
否则读代码的人会以为弹窗（700）比 toast（800）低。交互测试 `verify-f22-f30` 的断言与提示文案同步改。

**新门禁 `z-layer-definition-outside-entry`**：`--z-*` 出现在这两个文件之外即判红，**不看值**。与
`check-token-layers` 分工不同 —— 后者只统计同名不同值的冲突总数（基线 22、允许存量；删掉这 3 对后
从 14 降到 11），前者守住「新增一处也不行」。

**这条判据第一版是错的，值得记**：初版直接复用主扫描的 `files`，而 `ignoredPathParts` 把
`/theme/redesign-tokens.css`、`/theme/generated-tokens`、`/theme/semantic-surfaces.css`、
`/theme/redesign-global.css` 全排除了（它们是 token 定义源，对「硬编码色/字号」那套规则确实不该扫）。
于是注入自证的第 2 组（把 8 档恢复回去）**跑出来是绿的** —— 判据对真正的病灶永久失效，`--gate` 还显示
「0 偏差」的假绿。改成函数内独立遍历 `apps/web/src/**/*.css`（只跳 `node_modules` / `dist` / `build` /
`coverage` / `test-results`）后，同一组注入判红 3 条。

**注入自证（三组）**：

| 注入 | 实测 |
| --- | --- |
| 往 `TopBar.module.css` 追加 `:root { --z-modal: 700; }` | 判红 1 条 |
| 把 `redesign-tokens.css` 的 3 档恢复（`--z-base` / `--z-popover` / `--z-modal`） | 判红 3 条 —— **修独立遍历前这组是绿的** |
| 只在 CSS 块注释里写 `--z-modal: 700;` | 放过（剥块注释后不命中） |

验证：`check-design-tokens --gate` 偏差 0（2804 文件）· `--selftest` PASS（新增 4 个 fixture：非入口判红、
块注释放过、两个入口文件放行）；token-layers **14 → 11**；css-vars 死引用 0 / 定义层错配 0；dev-only OK；
i18n 7-in-1 + 命名空间 + 逐键 PASS；`gate-selftest-coverage` 76/76 + 86/86 + 24/24 + 7/7；
eslint 0 error / 92 warning（与基线同数）；tsc rc=0；vitest 4 分片全绿。

**留作后续（属观感，需单独轮次）**：全站两套阶梯并存 —— 自建的 `--z-*`（`components/ui/*`，100…10000）
与 MUI 的 `designTokens.zIndex`（1000…1800）。修完本轮后 `--z-toast`(800) < `--z-modal`(1500)、
`--z-tooltip`(1200) < `--z-modal`(1500)，即**toast 与 tooltip 都落在弹窗之下**；按 MUI 阶梯它们本该在
弹窗之上。对齐会改动实际层序，需逐屏过真实页面。

### 打印/导出：色值只来自 `PRINT_PALETTE`（2027-01-02 定）

`DataExport` 的 PDF 导出走 `window.open('')` + `document.write()`：那个窗口**没有应用的样式表**，
所以 `var(--border-default)` 之类写进去是无效 CSS（第 32 轮之前写的是 `grey[100]` / `var(--divider)`，
导出预览一直是无样式裸表，且不报错）。判据上它必须是具体值 —— 但具体值一旦散落在组件里，
就变成「与令牌同值、不同源」：改令牌不会带着打印页一起变，也没有任何地方会红。

因此打印用色单独一份：`theme/printPalette.ts` 的 `PRINT_PALETTE`。

| 键 | 值 | 对应令牌（亮色档） |
| --- | --- | --- |
| `border` | `#e4e4e7` | `--border-default` |
| `headerBg` | `#f4f4f5` | `--surface-2` |
| `mutedText` | `#71717a` | `--text-tertiary` |

规矩三条：

1. 打印/导出类模板需要颜色时，从 `PRINT_PALETTE` 取，**不在业务组件里写 hex**。
2. 令牌改值要同步这里；`__tests__/printPaletteGuard.test.ts` 会读 `semantic-surfaces.css` 的
   `[data-theme='light']` 与 `@media (prefers-color-scheme: light)` 两个亮色块逐项比对，不同步就红。
3. 打印一律取**亮色**档：纸是白的，暗色主题下打印深色底既费墨也看不清，这一点不随主题切换。

同一份测试还扫 `components/**`（排除测试、stories、`charts/chartPalette.ts`）里的 hex 字面量，
命中即红 —— 这是「别再写回去」的那道闸。

### 无单位属性不带 px（迁移产物的单位错）

`.module.css` 里有一批 `/* … inline-style migration (auto) */` 的产物 —— 迁移脚本把 React 的无单位数值
直接拼上 `px` 落成 CSS，而这类属性一律不收长度单位：

```css
/* ❌ opacity 只收 0–1 的无单位数，0.5px 是无效声明（整条被丢弃 → 元素完全不透明） */
opacity: 0.5px;
/* ❌ line-height 的 px 是绝对长度，1.6px 的行盒比字号还矮（文字互相压叠） */
line-height: 1.6px;
/* ✅ */
opacity: 0.5;
line-height: 1.6;
```

第 40 轮修了 **28 处**（`opacity` 21 处 / 19 个文件、`line-height` 7 处），另有 1 处
`NotificationCenter.module.css` 同时丢了 `-webkit-` 前缀（`webkit-line-clamp: 2px` →
`-webkit-line-clamp: 2`，`webkit-box-orient` → `-webkit-box-orient`）—— 那条两行截断从来没生效过。

门禁新增 `unitless-px`：`line-height` / `opacity` / `z-index` / `flex` / `flex-grow` / `flex-shrink` /
`order` / `font-weight` / `zoom` 写成 `<数字>px` 即红。

> 这类修复会**改变可见结果**（淡化真正淡下去、行距恢复正常），但方向是「让本来就该生效的声明生效」，
> 与改设计取值不是一回事 —— 提交说明里按「修复」记录，不按「观感调整」记录。

## 图标系统

所有图标统一使用 `lucide-react`，不再使用 `@mui/icons-material`。

### 基本使用

```tsx
import { Search, Plus, Edit, Trash2 } from "lucide-react";

// 使用 size prop 控制尺寸（单位为 px）
<Search size={20} />
<Plus size={16} />
```

### 与 MUI 的区别

| 特性 | MUI Icons | Lucide React |
|------|-----------|-------------|
| 导入路径 | `@mui/icons-material` | `lucide-react` |
| 尺寸控制 | `fontSize="small"` | `size={20}` |
| 样式控制 | 支持 `sx` prop | **不支持** `sx` prop，使用 `style` |
| 颜色控制 | `color="primary"` | `style={{ color: "#3B82F6" }}` |

### 重要：不支持 sx prop

```tsx
// ❌ 错误：Lucide 图标不支持 MUI sx prop
<Search sx={{ width: 20, color: "primary.main" }} />

// ✅ 正确：使用 style 属性
<Search style={{ width: 20, height: 20, color: "#3B82F6" }} />

// ✅ 正确：使用 size prop 控制尺寸
<Search size={20} />
```

### 动态图标渲染

当需要根据配置动态渲染图标时，使用别名模式：

```tsx
import { Search, Plus, Edit, Trash2, Settings, type LucideIcon } from "lucide-react";

// 图标映射表
const iconMap: Record<string, LucideIcon> = {
  search: Search,
  add: Plus,
  edit: Edit,
  delete: Trash2,
  settings: Settings,
};

// 使用别名模式动态渲染
const DynamicIcon = iconMap[iconName];
if (DynamicIcon) {
  return <DynamicIcon size={20} />;
}
```

### 在 MUI IconButton 中使用

```tsx
import { IconButton } from "@mui/material";
import { Edit, Trash2 } from "lucide-react";

<IconButton onClick={handleEdit}>
  <Edit size={18} />
</IconButton>
<IconButton onClick={handleDelete}>
  <Trash2 size={18} />
</IconButton>
```

## 共享组件库（@topems/shared-components）

跨应用复用的业务组件库，从 `@topems/shared-components` 导入。

### 已有组件（16 个）

| 组件 | 用途 | 说明 |
|------|------|------|
| OrgTree | 组织架构树 | 支持懒加载、搜索、选择 |
| UserSelect | 用户选择器 | 支持多选、搜索、部门筛选 |
| NumberField | 数字输入框 | 支持精度、步长、范围限制 |
| CurrencyField | 金额输入框 | 支持千分位、货币符号、精度 |
| PercentField | 百分比输入框 | 支持精度、范围限制 |
| StatusBadge | 状态标签 | 配色方案与模块主题联动 |
| LoadingSpinner | 加载指示器 | 支持尺寸、颜色自定义 |
| EmptyState | 空状态占位 | 支持图标、标题、描述、操作按钮 |
| ActionButton | 操作按钮 | 封装常用按钮模式（新增、编辑、删除等） |
| FormField | 表单字段容器 | 统一标签、校验、错误提示 |
| FormSelect | 表单下拉选择 | 封装 FormControl + Select |
| FilterBar | 筛选栏 | 支持多条件组合筛选 |
| ProgressBar | 进度条 | 支持百分比、颜色、动画 |
| Stepper | 步骤条 | 支持水平/垂直、状态指示 |
| Pagination | 分页控件 | 支持页码、每页数量、总数 |
| RelativeTime | 相对时间显示 | 自动格式化为"刚刚"、"5分钟前"等 |

### 即将推出

- BackButton - 返回导航按钮
- ConfirmDialog - 确认弹窗

### 使用示例

```tsx
import {
  StatusBadge,
  EmptyState,
  LoadingSpinner,
  UserSelect,
} from "@topems/shared-components";

// 状态标签
<StatusBadge status="active" />

// 空状态
<EmptyState
  title="暂无数据"
  description="请先创建一条记录"
  action={<Button>立即创建</Button>}
/>

// 用户选择
<UserSelect
  value={selectedUserId}
  onChange={setSelectedUserId}
  multiple
/>
```

## 表单处理

```tsx
// 使用 react-hook-form + MUI
import { Controller } from "react-hook-form";
import { TextField } from "@mui/material";

<Controller
  name="fieldName"
  control={control}
  render={({ field, fieldState }) => (
    <TextField
      {...field}
      label="字段标签"
      error={!!fieldState.error}
      helperText={fieldState.error?.message}
      size="small"
      fullWidth
    />
  )}
/>
```

## 迁移指南

### Tailwind CSS 到 MUI 迁移对照表

#### 1. 布局类

| Tailwind | MUI sx prop | 说明 |
|----------|-------------|------|
| `flex` | `display: "flex"` | 弹性布局 |
| `grid` | `display: "grid"` | 网格布局 |
| `items-center` | `alignItems: "center"` | 垂直居中 |
| `justify-center` | `justifyContent: "center"` | 水平居中 |
| `justify-between` | `justifyContent: "space-between"` | 两端对齐 |
| `gap-2` | `gap: 2` | 间距 (16px) |
| `gap-4` | `gap: 4` | 间距 (32px) |

#### 2. 尺寸类

| Tailwind | MUI sx prop | 说明 |
|----------|-------------|------|
| `w-full` | `width: "100%"` | 全宽 |
| `h-full` | `height: "100%"` | 全高 |
| `min-h-screen` | `minHeight: "100vh"` | 最小高度 |
| `w-64` | `width: "16rem"` | 固定宽度 |
| `h-64` | `height: "16rem"` | 固定高度 |

#### 3. 间距类

| Tailwind | MUI sx prop | 说明 |
|----------|-------------|------|
| `p-2` | `p: 1` | 内边距 (8px) |
| `p-4` | `p: 2` | 内边距 (16px) |
| `px-4` | `px: 2` | 水平内边距 |
| `py-2` | `py: 1` | 垂直内边距 |
| `m-2` | `m: 1` | 外边距 (8px) |
| `mt-2` | `mt: 1` | 上外边距 |
| `mb-2` | `mb: 1` | 下外边距 |

#### 4. 文本类

| Tailwind | MUI sx prop | 说明 |
|----------|-------------|------|
| `text-sm` | `fontSize: "0.875rem"` | 小号字体 |
| `text-lg` | `fontSize: "1.125rem"` | 大号字体 |
| `font-medium` | `fontWeight: 500` | 中等字重 |
| `font-bold` | `fontWeight: 700` | 粗体 |
| `text-center` | `textAlign: "center"` | 居中 |
| `text-gray-700` | `color: "rgb(55, 65, 81)"` | 灰色文本 |
| `text-white` | `color: "white"` | 白色文本 |

#### 5. 背景和边框类

| Tailwind | MUI sx prop | 说明 |
|----------|-------------|------|
| `bg-white` | `bgcolor: "white"` | 白色背景 |
| `bg-gray-50` | `bgcolor: "rgb(249, 250, 251)"` | 浅灰背景 |
| `bg-blue-500` | `bgcolor: "rgb(59, 130, 246)"` | 蓝色背景 |
| `rounded` | `borderRadius: 1` | 圆角 |
| `rounded-lg` | `borderRadius: 2` | 大圆角 |
| `border` | `border: "1px solid"` | 边框 |
| `shadow-md` | `boxShadow: designTokens.shadows.md` | 阴影（禁用 MUI 数字阶梯） |

#### 6. 交互类

| Tailwind | MUI sx prop | 说明 |
|----------|-------------|------|
| `hover:bg-gray-100` | `"&:hover": { bgcolor: "rgb(243, 244, 246)" }` | 悬停效果 |
| `transition` | `transition: "all 0.2s"` | 过渡动画 |
| `opacity-50` | `opacity: 0.5` | 透明度 |
| `cursor-pointer` | `cursor: "pointer"` | 鼠标指针 |

### 新代码规范

1. **所有新组件使用 MUI**
   ```tsx
   import { Box, Button, Typography } from "@mui/material";
   ```

2. **样式优先使用 sx prop**
   ```tsx
   <Box
     sx={{
       display: "flex",
       gap: 2,
       p: 2,
     }}
   >
     <Button>按钮</Button>
   </Box>
   ```

3. **布局使用 MUI Box + sx**
   ```tsx
   // ✅ 推荐
   <Box
     sx={{
       display: "flex",
       alignItems: "center",
       gap: 1,
     }}
   >
     <Button>按钮1</Button>
     <Button>按钮2</Button>
   </Box>

   // ❌ 避免
   <Box className="flex items-center gap-2">
     <Button>按钮1</Button>
     <Button>按钮2</Button>
   </Box>
   ```

4. **使用 CSS 变量保持一致性**
   ```tsx
   <Box
     sx={{
       bgcolor: "var(--color-background)",
       color: "var(--color-text-primary)",
       p: "var(--spacing-md)",
     }}
   >
     内容
   </Box>
   ```

### 迁移示例

#### 示例 1: 布局组件

**迁移前 (Tailwind):**
```tsx
<div className="flex items-center justify-between p-4 bg-white rounded-lg shadow-md">
  <div className="flex items-center gap-2">
    <span className="text-gray-700 font-medium">标题</span>
  </div>
  <button className="px-4 py-2 bg-blue-500 text-white rounded hover:bg-blue-600">
    操作
  </button>
</div>
```

**迁移后 (MUI):**
```tsx
<Box
  sx={{
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    p: 2,
    bgcolor: "white",
    borderRadius: 1,
    boxShadow: designTokens.shadows.xs,
  }}
>
  <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
    <Typography sx={{ color: "rgb(55, 65, 81)", fontWeight: 500 }}>
      标题
    </Typography>
  </Box>
  <Button
    sx={{
      px: 2,
      py: 1,
      bgcolor: "rgb(59, 130, 246)",
      color: "white",
      borderRadius: 1,
      "&:hover": {
        bgcolor: "rgb(37, 99, 235)",
      },
    }}
  >
    操作
  </Button>
</Box>
```

#### 示例 2: 卡片组件

**迁移前 (Tailwind):**
```tsx
<div className="p-6 bg-white rounded-xl shadow-lg hover:shadow-xl transition-shadow">
  <h3 className="text-lg font-semibold text-gray-900 mb-2">标题</h3>
  <p className="text-gray-600">内容描述</p>
  <button className="mt-4 w-full py-2 bg-blue-500 text-white rounded-lg hover:bg-blue-600 transition-colors">
    按钮
  </button>
</div>
```

**迁移后 (MUI):**
```tsx
<Paper
  sx={{
    p: 3,
    bgcolor: "white",
    borderRadius: 2,
    boxShadow: designTokens.shadows.sm,
    transition: "box-shadow 0.2s",
    "&:hover": {
      boxShadow: "var(--elevation-card-hover)",
    },
  }}
>
  <Typography sx={{ fontSize: "1.125rem", fontWeight: 600, color: "rgb(17, 24, 39)", mb: 1 }}>
    标题
  </Typography>
  <Typography sx={{ color: "rgb(75, 85, 99)" }}>
    内容描述
  </Typography>
  <Button
    fullWidth
    sx={{
      mt: 2,
      py: 1,
      bgcolor: "rgb(59, 130, 246)",
      color: "white",
      borderRadius: 1,
      transition: "background-color 0.2s",
      "&:hover": {
        bgcolor: "rgb(37, 99, 235)",
      },
    }}
  >
    按钮
  </Button>
</Paper>
```

### 旧代码迁移检查清单

在迁移旧代码时，请检查：

1. ✅ **导入语句**
   - 是否从 @mui/material 导入所有组件
   - 是否移除了 Tailwind 相关的导入

2. ✅ **HTML 元素替换**
   - `<div>` → `<Box>` 或 `<Paper>`
   - `<span>` → `<Typography>` 或 `<Box>`
   - `<button>` → `<Button>`
   - `<aside>` → `<Paper component="aside">`

3. ✅ **样式转换**
   - 所有 className → sx prop
   - Tailwind 类名 → sx 对象属性
   - 使用 CSS 变量或直接颜色值

4. ✅ **功能保持**
   - 所有事件处理保持不变
   - 所有状态管理保持不变
   - 所有交互逻辑保持不变

5. ✅ **测试验证**
   - 运行 TypeScript 类型检查
   - 运行 ESLint 检查
   - 手动测试功能

## 文件结构

```
src/
├── components/
│   ├── ui/              # MUI 基础组件
│   ├── common/          # 公共业务组件
│   ├── charts/          # 图表组件
│   ├── dashboard/       # 仪表盘组件
│   └── [module]/        # 模块组件 (hrm, crm, finance 等)
├── pages/               # 页面组件
├── themes/              # 主题配置
└── index.css            # 全局样式和 CSS 变量定义
```

## MUI 最佳实践

### 1. Box 组件使用

```tsx
// ✅ 使用 Box 作为通用容器
<Box
  sx={{
    display: "flex",
    flexDirection: "column",
    gap: 2,
  }}
>
  内容
</Box>

// ✅ Box 支持 sx prop
// ✅ Box 可以作为任何 HTML 元素的包装器
// ✅ Box 默认渲染为 div 元素
```

### 2. Paper 组件使用

```tsx
// ✅ 使用 Paper 作为卡片容器
<Paper
  sx={{
    p: 3,
    borderRadius: 2,
    boxShadow: designTokens.shadows.sm,
  }}
>
  卡片内容
</Paper>

// ✅ Paper 提供背景和阴影
// ✅ 适合作为卡片、面板等容器
```

### 3. Typography 组件使用

```tsx
// ✅ 使用 Typography 处理文本
<Typography
  variant="h4"
  sx={{ fontWeight: 600, color: "text.primary" }}
>
  标题
</Typography>

// ✅ 支持 variant 属性定义预定义样式
// ✅ 支持 sx prop 自定义样式
```

### 4. 响应式样式

```tsx
// ✅ 使用响应式断点
<Box
  sx={{
    // 默认样式（移动端）
    display: "flex",
    flexDirection: "column",
    p: 2,

    // 平板及以上
    "@media (min-width: 900px)": {
      flexDirection: "row",
      p: 4,
    },

    // 桌面及以上
    "@media (min-width: 1200px)": {
      gap: 4,
    },
  }}
>
  内容
</Box>
```

### 5. 主题值访问

```tsx
import { useTheme } from "@mui/material";

// ✅ 在组件中访问主题
const theme = useTheme();
<Box sx={{ color: theme.palette.primary.main }}>
  内容
</Box>

// ✅ 使用 CSS 变量（推荐）
<Box sx={{ bgcolor: "var(--color-background)" }}>
  内容
</Box>
```

## 常见问题

### Q: 何时使用 Box vs Paper？

**Box:**
- 需要灵活布局和样式
- 作为通用容器
- 需要自定义背景、边框等

**Paper:**
- 卡片、面板等容器
- 需要预定义的背景和阴影
- 固定的内容区域

### Q: 如何保持样式一致性？

**使用 CSS 变量:**
```tsx
<Box sx={{ bgcolor: "var(--color-surface)" }}>
  <Typography sx={{ color: "var(--color-text-primary)" }}>
    内容
  </Typography>
</Box>
```

**使用主题:**
```tsx
<Button color="primary">按钮</Button>
<Button sx={{ color: "error.main" }}>错误按钮</Button>
```

### Q: 如何处理复杂布局？

**使用 Grid:**
```tsx
<Grid container spacing={2}>
  <Grid item size={{ xs: 12, md: 6 }}>
    左栏
  </Grid>
  <Grid item size={{ xs: 12, md: 6 }}>
    右栏
  </Grid>
</Grid>
```

**使用 Stack:**
```tsx
<Stack direction="row" spacing={2}>
  <Box>项1</Box>
  <Box>项2</Box>
</Stack>
```

## 参考资料

- [MUI 官方文档](https://mui.com/)
- [MUI v9 迁移指南](https://mui.com/material-ui/migration/migration-grid-v2/)
- [MUI sx prop 文档](https://mui.com/system/the-sx-prop/)
- [Lucide 图标库](https://lucide.dev/)
- [Emotion CSS-in-JS](https://emotion.sh/)

## 更新日志

### 2026-06-28
- 新增 Token Architecture 三层令牌架构文档（tokens.ts -> index.css -> colors.ts）
- 图标系统全面更新为 lucide-react，新增动态图标渲染、sx prop 限制说明
- 新增共享组件库 @topems/shared-components 文档（16 个组件）
- 新增模块配色系统文档（8 个模块的统一渐变色映射）
- MUI 版本更新为 v9.1.1（全应用统一）

### 2026-06-21
- ✅ 完成从 Tailwind CSS + MUI 混合使用到纯 MUI 样式系统的迁移
- ✅ 更新设计系统文档，移除 Tailwind 相关内容
- ✅ 添加完整的 Tailwind 到 MUI 迁移对照表
- ✅ 添加 MUI 最佳实践和常见问题解决方案
- ✅ 添加样式迁移检查清单和示例代码
- ✅ **硬编码修复第二轮**：修复了约 **150+ 处 console 调用**，分布在 **100+ 个文件**
- ✅ **plugin.ts 超时硬编码修复**：将 `timeout: 5000` 和 `timeout: 30000` 替换为 `PLUGIN_TIMEOUT.DEFAULT` 和 `PLUGIN_TIMEOUT.LONG`
- ✅ **统一日志系统**：所有业务代码现在使用 `logger`、`apiLogger`、`authLogger`、`errorLogger`
- ✅ **TypeScript 类型检查通过**：所有修改无类型错误

### 历史版本

## 🎯 硬编码修复指南

**2026年6月21日** - 项目已完成第一轮硬编码修复工作，建立了统一的常量管理系统。

### 硬编码问题概述

前端项目存在以下主要类型的硬编码问题：

| 类型 | 严重程度 | 数量 | 影响范围 |
|------|---------|------|----------|
| 颜色值硬编码 | 🔴 高 | 100+ 处 | 所有组件 |
| API 地址硬编码 | 🔴 高 | 20+ 处 | 地图、测试等 |
| 超时时间硬编码 | 🟡 中 | 15+ 处 | API 客户端 |
| 魔法数字 | 🟡 中 | 30+ 处 | 各模块 |
| 中文字符串 | 🟡 中 | 50+ 处 | 页面和组件 |
| console.log 硬编码 | 🟢 低 | 20+ 处 | 各页面 |

### 已创建的统一常量文件

#### 1. 颜色常量 - `src/constants/colors.ts`

```tsx
// 导入方式
import { COLORS, STATUS_COLORS, GRADIENTS, SIDEBAR, getStatusColorConfig } from "@/constants/colors";

// 使用示例
<Box sx={{ bgcolor: COLORS.primary.DEFAULT }}>
  内容
</Box>

// 状态颜色
const statusStyle = getStatusColorConfig("进行中");
<Chip sx={{ bgcolor: statusStyle.bgcolor, color: statusStyle.color }}>
  进行中
</Chip>

// 渐变色
<Box sx={{ background: GRADIENTS.primary }}>
  内容
</Box>
```

#### 2. 数字常量 - `src/constants/numbers.ts`

```tsx
// 导入方式
import { EARTH, REFRESH_INTERVAL, PAGINATION, MAP } from "@/constants/numbers";

// 使用示例
// 地球相关
const distance = EARTH.RADIUS_METERS; // 6371000
const km = meters / EARTH.METERS_PER_KILOMETER; // 1000

// 时间间隔
const interval = REFRESH_INTERVAL.MINUTE; // 60000ms
const fiveMinutes = REFRESH_INTERVAL.MINUTE_5; // 300000ms

// 地图配置
const zoom = MAP.DEFAULT_ZOOM; // 13
const center = MAP.DEFAULT_CENTER; // { lat: 39.9042, lng: 116.4074 }
```

#### 3. 超时常量 - `src/constants/timeouts.ts`

```tsx
// 导入方式
import { API_TIMEOUT, PLUGIN_TIMEOUT, WS_TIMEOUT, withTimeout } from "@/constants/timeouts";

// 使用示例
// API 超时
const timeout = API_TIMEOUT.DEFAULT; // 60000ms
const aiTimeout = API_TIMEOUT.AI; // 120000ms

// 带超时的请求
const result = await withTimeout(
  fetchData(),
  API_TIMEOUT.UPLOAD,
  "上传超时"
);
```

#### 4. 标签常量 - `src/constants/labels.ts`

```tsx
// 导入方式
import { LABELS, MODULE_LABELS, MESSAGES } from "@/constants/labels";

// 使用示例
// 通用标签
<Typography>{LABELS.STATUS}</Typography>
<Button>{LABELS.ADD}</Button>

// 模块标签
<Typography>{MODULE_LABELS.HRM}</Typography>
<Typography>{MODULE_LABELS.GIS}</Typography>

// 消息
<Alert>{MESSAGES.SUCCESS.DELETE}</Alert>
<Alert severity="error">{MESSAGES.ERROR.SAVE}</Alert>
```

#### 5. 日志系统 - `src/utils/logger.ts`

```tsx
// 导入方式
import logger, { apiLogger, authLogger, errorLogger } from "@/utils/logger";

// 使用示例
// 默认日志器
logger.debug("调试信息");
logger.info("普通信息");
logger.warn("警告信息");
logger.error("错误信息");

// 专用日志器
apiLogger.info("API 请求", { url, method });
authLogger.error("认证失败", { userId, error });
errorLogger.error("未捕获错误", { error: err, stack });

// 创建子日志器
const pageLogger = logger.child({ prefix: "PAGE" });
pageLogger.info("页面加载完成");
```

### 已修复的文件

#### 1. LimsTaskPage.tsx - 状态颜色硬编码 ✅

**修复前：**
```tsx
const getStatusColor = (status: string) => {
  if (!status) return { bgcolor: "#f1f5f9", color: "#475569" };
  switch (status) {
    case "进行中":
      return { bgcolor: "#dbeafe", color: "#1d4ed8" };
    case "已完成":
      return { bgcolor: "#dcfce7", color: "#15803d" };
    // ...
  }
};
```

**修复后：**
```tsx
import { STATUS_COLORS } from "@/constants/colors";

const getStatusColor = (status: string) => {
  if (!status) return STATUS_COLORS.pending;
  switch (status) {
    case "进行中":
      return STATUS_COLORS.inProgress;
    case "已完成":
      return STATUS_COLORS.completed;
    // ...
  }
};
```

#### 2. Sidebar.tsx - 侧边栏颜色硬编码 ✅

**修复前：**
```tsx
sx={{
  color: "rgb(96, 165, 250)",
  bgcolor: "rgb(17, 24, 39)",
  "&:hover": {
    color: "rgb(243, 244, 246)",
    bgcolor: "rgba(255, 255, 255, 0.05)",
  },
}}
```

**修复后：**
```tsx
import { SIDEBAR, COLORS } from "@/constants/colors";

sx={{
  color: COLORS.primary.rgb,
  bgcolor: SIDEBAR.default.bgcolor,
  "&:hover": {
    color: SIDEBAR.default.hover.color,
    bgcolor: SIDEBAR.default.hover.bgcolor,
  },
}}
```

#### 3. MapView.tsx - 魔法数字硬编码 ✅

**修复前：**
```tsx
const R = 6371000;
const formatDistance = (meters: number): string => {
  if (meters < 1000) {
    return `${meters.toFixed(2)} 米`;
  }
  return `${(meters / 1000).toFixed(2)} 公里`;
};
```

**修复后：**
```tsx
import { EARTH } from "@/constants/numbers";

const R = EARTH.RADIUS_METERS;
const formatDistance = (meters: number): string => {
  if (meters < EARTH.METERS_PER_KILOMETER) {
    return `${meters.toFixed(2)} 米`;
  }
  return `${(meters / EARTH.METERS_PER_KILOMETER).toFixed(2)} 公里`;
};
```

### 修复检查清单

在修复硬编码时，请检查：

#### 1. 颜色值
- ✅ 是否使用了 `COLORS` 常量
- ✅ 是否使用了 `STATUS_COLORS` 状态颜色
- ✅ 是否使用了 `GRADIENTS` 渐变色
- ✅ 是否使用了 `SIDEBAR` 侧边栏颜色

#### 2. 数字常量
- ✅ 是否使用了 `EARTH` 地球常量
- ✅ 是否使用了 `REFRESH_INTERVAL` 时间间隔
- ✅ 是否使用了 `PAGINATION` 分页常量
- ✅ 是否使用了 `MAP` 地图配置

#### 3. 超时配置
- ✅ 是否使用了 `API_TIMEOUT` API 超时
- ✅ 是否使用了 `PLUGIN_TIMEOUT` 插件超时
- ✅ 是否使用了 `WS_TIMEOUT` WebSocket 超时

#### 4. 标签常量
- ✅ 是否使用了 `LABELS` 通用标签
- ✅ 是否使用了 `MODULE_LABELS` 模块标签
- ✅ 是否使用了 `MESSAGES` 消息常量

#### 5. 日志系统
- ✅ 是否使用了 `logger` 日志系统
- ✅ 是否移除了 `console.log`
- ✅ 是否移除了 `console.error`
- ✅ 是否移除了 `console.warn`

### 后续修复计划

#### 第二优先级（建议修复）
- [x] 修复 `client.ts` 中的 API 超时配置
- [x] 修复 `useAuth.tsx` 中的超时常量
- [x] 修复 `useServiceStatus.ts` 中的刷新间隔
- [x] 修复各页面的 console.log 调试代码 ✅ 已完成

#### 第三优先级（可选修复）
- [ ] 集成 i18n 系统处理中文硬编码
- [ ] 创建统一的 API 配置管理
- [ ] 添加 ESLint 规则检测硬编码

### 最佳实践

1. **优先使用常量**：所有硬编码值都应该提取为常量
2. **语义化命名**：常量名称应该清晰表达其用途
3. **分组管理**：按功能模块分组常量文件
4. **文档注释**：为常量添加 JSDoc 注释说明用途
5. **类型安全**：使用 TypeScript 的 `as const` 确保类型安全

### 相关文件路径

```
src/
├── constants/
│   ├── index.ts           # 统一导出
│   ├── colors.ts          # 颜色常量
│   ├── numbers.ts         # 数字常量
│   ├── timeouts.ts        # 超时常量
│   └── labels.ts          # 标签常量
└── utils/
    └── logger.ts          # 日志系统
```

### 参考资料

- [TypeScript const 断言](https://www.typescriptlang.org/docs/handbook/2/everyday-types.html#literal-types)
- [MUI sx prop 文档](https://mui.com/system/the-sx-prop/)
- [Emotion CSS-in-JS](https://emotion.sh/)
- [React 日志最佳实践](https://react.dev/learn/you-might-not-need-an-effect)

- 2026-06-13: 添加 shadcn/ui 迁移指南
- 2026-06-11: 初始文档创建
