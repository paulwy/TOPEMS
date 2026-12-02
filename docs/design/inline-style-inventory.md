# L14 内联样式长尾 · 分层盘点与分批路线（2026-10-19）

> 来源：根 `TODO.md` L14「P1 内联样式治理（实测 3236 处；热区 components/templates 已收敛到 token/样式常量，长尾分批，新代码禁新增）」。
> 本报告**只盘点不改代码**，给出分层、聚集分布与分批顺序，作为后续逐批收敛依据。
> 采集口径：`apps/web/src` 活代码（排除 `*.stories.*`、`__tests__`、`*.test.*`、`/docs/`、`/generated/`），`grep` 单行口径；多行 `style={{ }}` 块会被低估，故总数为约数。

## 1. 实测总览（先纠正口径）

| 指标 | 实测 | 判定 |
|---|---:|---|
| `style={{ }}` 出现（pages 单行） | 1951 | 主体 |
| `style={{ }}` 出现（components 单行） | 1145 | 主体 |
| 活代码硬编码 hex（tsx/ts，排除 token/theme/chartPalette） | **0** | 色板魔法已清零 |
| 含 MUI theme 色字符串（`'error.main'` 等）的文件 | 399 | **合法**，非债 |
| 含 `var(--token)` 的 style 行 | 756+ | **合法**，已走 token |

**核心结论**：3236 是宽口径 `style={{ }}` 计数，**不等于 3236 处魔法债**。硬编码色板（hex）在活代码已为 0；绝大多数内联是两类合规写法——① `var(--space-*)`/`var(--text-*)` 等 token 布局；② MUI theme 色字符串（`error.main`/`text.secondary`）。真正需要收敛的是**业务页面里重复出现的布局对象**与**少量脱离 token 的裸 px / 笔误值**，占比小、分散，不宜机械全量替换。

## 2. 四层分类

### A 类 · 已合规，不动（约占主体）
- redesign 基元（Avatar/StatTile/TopBar/SideRail/DataTable/Pagination 等）：尺寸阶梯、色板已抽 `sizeMap`/`colorMap` 常量，内联仅做动态组装。
- 所有 `var(--token)` 布局内联、MUI theme 色字符串。
- 固定语义尺寸（导航栏高、头像/图标尺寸、容器 minHeight/minWidth）用 px 是正确的，**不替换**。

### B 类 · 业务页面重复布局，可抽局部常量（主要工作量）
- 同一页面内反复出现的同款 flex 行、卡片容器、区块标题、空态/骨架布局，散落在 `style={{ }}`。
- 收敛方式：抽文件内 `const styles = { row: {...}, card: {...} }` 或迁入就近 CSS 类，**视觉不变**。
- 这是长尾主体，但需逐页人工核对，按域分批。

### C 类 · 真魔法 / 笔误值（量小，优先清零）
- 脱离 token 的裸 px（非固定语义尺寸）、错误的颜色字符串笔误（如 `border: '1px solid border.default'`——`border.default` 不是合法 CSS 值，应为 token/theme）。
- 集中在 BI 可视化、PM 甘特、性能测试、移动端扫描等自绘组件（见 §4）。

### D 类 · 演示 / dev-tools（低优先，随载体处理）
- `pages/RedesignDemo.tsx`、`dev-tools/MicroFrontendDevTools.tsx`、`pages/performance/PerformanceTestPage.tsx` 等演示/调试载体，不进生产关键路径，随其自身迭代处理，不专门铺改。

## 3. 域聚集分布（pages，单行口径）

| 域 | style 次数 | 备注 |
|---|---:|---|
| wms | 220 | 入库/出库/盘点/库位多页，B 类重复布局为主 |
| qms | 207 | 8D/检验/不合格/审核 redesign 页 |
| mobile | 188 | 扫码/移动页，C 类裸 px 偏多 |
| crm | 155 | 客户/商机/合同 redesign 页 |
| hrm | 147 | 员工/绩效/考勤 redesign 页 |
| erp | 140 | 销售/采购订单页 |
| admin | 123 | 管理台 |
| gis | 81 | 地图围栏（MapView 自绘） |
| mes | 77 | 工单页 |
| shared | 63 | Dashboard |
| workflow / ai / notification / finance / lims / iam / doc / performance / pm | 29–54 | 长尾 |

## 4. C 类候选文件（裸 px / 笔误密集，优先人工复核）

| 文件 | px 次数 | 性质初判 |
|---|---:|---|
| `components/bi/PivotTable.tsx` | 35 | ✅ 第1批已修：失效字符串路径 `border.default/grey.400/700/text.muted/primary/common.white/lg` 全部映射到 theme.palette（divider/grey/text/common），tsc+eslint 绿；剩余 minHeight/minWidth 等固定尺寸属合理，裸 px 留 B 类抽常量 |
| `components/ErrorBoundary.tsx` | 34 | 错误页布局，多为合理固定尺寸，少量间距可抽 |
| `dev-tools/MicroFrontendDevTools.tsx` | 29 | D 类，dev 工具 |
| `pages/performance/PerformanceTestPage.tsx` | 23 | D 类，性能测试载体 |
| `microfrontend/ai-ops/AIOpsPanel.tsx` | 20 | 自绘面板，px 需区分固定/魔法 |
| `components/ui/layout/TopBar.tsx` | 20 | A 类导航固定高度，不动 |
| `pages/pm/PmProjectDetailPage.tsx` | 16 | B/C 混合 |
| `components/ui/layout/SideRail.tsx` | 16 | A 类导航固定宽度，不动 |
| `components/gis/.../MapView.tsx` | 16 | 地图自绘覆盖层，px 多为合理定位 |
| `pages/mobile/MobileScanPage.tsx` / `ScannerView.tsx` | 13 / 13 | C 类移动端自绘 |
| `components/pm/GanttChart.tsx` | 13 | 甘特固定网格 px，多数合理 |

## 5. 分批路线建议

1. **第 0 批 · 防新增门禁 ✅ 已落地（2026-10-19）**：扩展 `scripts/eslint-plugin-topems-design.cjs` 新增 `no-hardcoded-hex`（仅拦 `#rgb/#rrggbb/#rrggbbaa`，不连坐 rgb()/hsl()/命名色），`eslint.config.js` 开为 warn；豁免色板常量 `charts/chartPalette.ts` 与 `__tests__`/`*.test`（mock 示例色）。实测产品代码 hex 命中 0，探针可正确报警、放过 `var(--token)` 与合法间距。**不**一刀切禁 px（固定语义尺寸合法）。
2. **第 1 批 · C 类颜色笔误 ✅ 已落地（2026-10-19）**：`PivotTable.tsx` 失效主题路径（border.default/grey.x/text.muted/primary/common.white/非法 lg）全映射 theme.palette；全仓复查其余命中均在 sx 合法路径或 schemas 契约键，无需改。tsc 0 error、eslint 零新增。
3. **第 2 批 · B 类按域抽常量（进行中，单页样板已起）**：
   - 已起：`pages/wms/WmsInventoryPage.tsx` 详情面板重复文本样式（detailLabel×5/cellSub×2/detailValue×2）等价抽为局部 `React.CSSProperties` 常量，值逐字不变。
   - 进度：✅ wms 五、✅ qms 四、✅ crm 三、✅ hrm 三、✅ erp 两、✅ admin SystemSettings、✅ mes MesWorkOrderPage、✅ finance ConsolidationScopeTable、✅ notification NotificationCenter、✅ iam RoleManagementPage 完成。重复文本与布局（detailLabel/cellSub/detailValue/heroValue/headingReset/rowGap2/colGap4/gridTwoCol/gridTwoCol3/sectionTitle）等价抽为局部 `React.CSSProperties` 常量，值逐字不变，prettier 顺带格式化，tsc/eslint 绿。mes 页：`MesWorkOrderPage` 抽 fieldLabel×8/footerRow×3/gridTwoCol×2/columnStack×2/inlineRow×2（值逐字不变）；其余 mes 页单行口径最高重复仅 1，无同构可抽。finance `ConsolidationScopeTable` 抽 iconRow×5/centerEmpty×4；notification `NotificationCenter` 抽 sectionHeading×3/sectionStack×3；iam `RoleManagementPage` 抽 columnStack×3/inlineRow×2，均值逐字不变。剩余页（doc/workflow/lims/ai/shared）最高重复仅 2–3 且多为单色值/固定图标尺寸，按"单独弱语义跳过"标准不收。**跳过（旧 MUI 口径，待单独评估，不混入本轮）**：erp PurchaseOrderPage（裸 px12/error-500/按钮行）；admin PerformanceMonitor/TenantManagement/ConfigDebug/Dictionary 等（theme.palette 与 designTokens 对象、裸 px 尺寸、多行 style 对象、opacity）。无法定位整串的 mono 组合、单独弱语义 fontSize 跳过。跨页同构组件（详情项/统计卡）仍待视觉回归条件再沉淀。跨页同构单元（详情项 label/value、统计卡）待视觉回归条件具备时再沉淀为共享组件，不在无回归环境下盲重组。
4. **A 类不动；D 类随演示载体迭代。**

### 5.1 旧 MUI 口径页处置评估（本轮只评估、不改代码）

B 类等价抽取只覆盖 token 化、同构的 redesign 页。下列页口径不同，**不混入等价抽取**，按实测分三类（计数为原生 `style` 块内出现次数的粗估，需人工复核）：

| 页面 | 实测口径 | 分类 | 处置建议 |
| --- | --- | --- | --- |
| `admin/PerformanceMonitorPage` | designTokens 18 / ct(=designTokens.colors) 16 / 裸px 17 | **A·令牌对象引用（非缺陷）** | 用的是正式 `designTokens` 令牌，非硬编码；重复的 `ct.grey[500]+scale['0.875rem']` 可抽局部常量，低优先；图标 16/20 固定尺寸属合法语义尺寸，保留 |
| `admin/AccountManagementPage` | designTokens 36（图表配色双轨 `var(--…, designTokens…)`） | **A·图表色板（不动）** | chartPalette 回退体系，属数据可视化契约，禁止盲改 |
| `admin/TenantBillingPage` | designTokens 2 / ct 1 / opacity 4 | **A·令牌+透明度** | 令牌引用合法，opacity 用于层级弱化，低优先保留 |
| `admin/DictionaryManagementPage` | theme.palette 6 / ct 6 | **A·合法 MUI 主题路径** | `theme.palette.primary.dark/text.disabled/secondary` 是合法 MUI 主题取值，非硬编码，保留 |
| `erp/PurchaseOrderPage` | ~~裸px字号 11/12/14/20/24~~ ✅ 已迁 token（11→xs/12→sm/14→base/20→xl/24→2xl，px 精确等价）；avatarCircle/heroOrder/heroAmount 抽常量；13px 无档保留；固定列宽/按钮行/控件样式保留 | **B·✅ 字号迁移已完成** | 字号 px 与 token 精确相等故零视觉差异；固定列宽 150/280/140、按钮行、控件内联样式保留 |
| `admin/TenantManagementPage` | ~~裸px 12/14~~ ✅ 已迁 token（12→sm、5 个同构表单 label 14→base 抽 `formLabel`）；ct 3 保留 | **B·✅ 字号迁移已完成** | 字号精确等价；多行 label 整体抽常量 |
| `admin/ConfigDebugPage` | dt 2 / ct 8 / 裸px 27 | **C·调试工具页（低优先）** | 配置调试内部工具，随载体迭代，不单独治理 |

**结论**：真正需要后续治理的只有两张半 token 化业务页（PurchaseOrder、TenantManagement），且性质是**字号/尺寸 token 迁移 + 视觉核对**，不是本轮"值逐字不变"的等价抽取；其余均为合法令牌对象、MUI 主题路径或调试载体，保留即可。

## 6. 局限
- 单行 grep 口径低估多行 style 块；精确处数需配合 AST（如 ESLint 规则）统计。
- px 是否"魔法"需结合语义人工判断，本报告只给聚集候选，不替每处下结论。
- 本报告不改任何源码；收敛落地时以"视觉不变、可复核"为验收线。

## 7. 2026-11-30 收口（P2-10 执行记录）

本节记录实际落地结果，口径与 §1 一致（`style={{` 内联块内的字面量）。

**7.1 token 生成链修复（前置条件）**

- `scripts/generate-tokens.ts` 在 `"type": "module"` 下用 `__dirname` 直接崩（ReferenceError），即"tokens 唯一源"链条早已断裂——改 `packages/tokens/src/tokens.ts` 无法重生成。已改 `fileURLToPath(import.meta.url)`；生成后按 `apps/web/.prettierrc.json` 格式化（`resolveConfig` 显式解析，否则退回默认值导致 `--check` 不通过）。
- 因此 `generated-tokens.css` 与实际 token 源**长期脱节**：重生成后补出了已定义但从未下发的 `--elevation-*` 引用（`--shadow-*` 走 `var(--elevation-*, 原值)`）、12 个 `--z-*` 层级变量。亮色主题下 `[data-theme='light']` 有覆盖、取值与原值一致，视觉不变；暗色下阴影本就该更重。重跑两次输出一致（幂等）。
- `spacing.scale` 补三档亚格：`'0-5'=2px`、`'0-75'=3px`、`'1-5'=6px`（生成 `--space-0-5`/`--space-0-75`/`--space-1-5`），供徽标/图标等 4px 网格内微间距使用。

**7.2 门禁偏差 44 → 0**

| 规则 | 处理前 | 处理 | 处理后 |
|---|---:|---|---:|
| `fixed-px-spacing` | 36 | 17 个 CSS Module 的 `gap: 2/3/4/6/8/12/16px` 全部改 `var(--space-*)`，像素值精确等价 | 0 |
| `hardcoded-color` | 8 | `index.css` 3 处是**块注释文字**里的 `#666/#ccc/#09090b` → 扫描器加入块注释剥离（保留行号）；`chartPalette.ts` 5 处是 G2 演示色板定义源 → 与 `theme/palette.ts` 同级豁免 | 0 |

**7.3 内联 style 字面量 45 处 → token**

实测：`style={{` 内真正的硬编码间距 49 处（37 处裸数字、12 处 px/rem 字符串），`margin: 0` 不计。已改 45 处为 `var(--space-*)`（裸数字需加引号：`marginTop: 2` → `marginTop: 'var(--space-0-5)'`）；其余为 `0` 或已是 `var(--space-*)`。涉及 26 个文件（AssetListPage 9、MarkdownPreview 6、DependencyGovernance 3 等）。

新增门禁规则 `inline-style-literal`：只扫含 `style={` 的行，匹配属性 + 裸数字或带 px/rem/em 的字符串，排除值 `0`；MUI `sx` 的 `mt: 2` 是合法 spacing 语法，不在范围内。全量当前 0 偏差。

**7.4 门禁化**

- `check-design-tokens.mjs` 新增 `--gate`：偏差数 > 基线（`scripts/ci/design-tokens-baseline.json` 的 `total`）即 FAIL；基线已归 0，任何新增偏差阻断。
- pre-commit `design-tokens-changed`（暂存文件 vs 基线）保留；pre-push 新增 `design-tokens-all`（全量 `--gate`），防止绕过钩子或跨文件累积漏网。

**7.5 组件目录收敛：`components/redesign/` → `components/ui/`**

- 原 `components/ui/` 只有 1 个 `Tabs.tsx`（业务域切换用 `TabGroup`），而 `components/redesign/` 是完整的 72 文件设计系统（primitives/layout/data/overlay/feedback/templates）。已整体 `git mv` 并入 `components/ui/`，`ui/index.ts` 为唯一入口（六大类 `export *` + `TabGroup`；`TabItem` 类型重名，入口侧改名为 `TabGroupItem`，需要原名的直接从 `@/components/ui/Tabs` 导入）。
- 引用改写 67 个文件：`@/components/redesign` → `@/components/ui`，含 4 处深路径。`RedesignDemo.tsx` 因与入口同目录，改为按分组相对导入，避免自引用循环。
- 活文档同步：`docs/design/ui-redesign-v3.md`、本文件路径表述。

**7.6 复跑**

```
npx tsx scripts/generate-tokens.ts            # 幂等，产物已 prettier 化
node scripts/check-design-tokens.mjs --gate   # 期望：偏差 0 / PASS
cd apps/web && npx tsc --noEmit               # 类型
```
