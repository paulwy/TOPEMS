# 组件与设计源边界（P2-11 收口结论）

> 2026-11-30 定稿。此前的状态是"两套组件库 + 四处设计源并存，靠人的自觉区分"，
> 现在把边界、唯一源和自动校验都固化下来。

## 1. 设计 token：唯一源

```
packages/tokens/src/tokens.ts          ← 唯一源码（改这里）
        │  npx tsx scripts/generate-tokens.ts
        ▼
apps/web/src/theme/generated-tokens.css  ← 生成物（勿手改，已 prettier 化、幂等）
        │  index.css @import（全局）
        ▼
        全局 CSS 变量（--space-* / --color-* / --shadow-* / --size-* ...）
```

| 位置                                      | 角色                                                                             | 状态                         |
| ----------------------------------------- | -------------------------------------------------------------------------------- | ---------------------------- |
| `packages/tokens/src/tokens.ts`           | 唯一源码（颜色/间距/阴影/层级/尺寸/语义层）                                      | **权威**                     |
| `apps/web/src/theme/generated-tokens.css` | 生成物，全局基础层                                                               | 生成                         |
| `apps/web/src/theme/tokens.ts`            | 8 行 re-export → `@topems/tokens`                                                | 转发                         |
| `apps/web/src/theme/design-tokens.ts`     | `sizeTokens` = `designTokens.size`                                               | 转发（原为本地定义，已上移） |
| `apps/web/src/theme/redesign-tokens.css`  | 重设计层：`:root` 暗色默认 + `[data-theme='light']` 亮色覆盖                     | **覆盖层，非源**             |
| `packages/shared-components/src/theme/`   | 原 `ThemeConfig/lightTheme/darkTheme/cyberpunkTheme`（33 处硬编码 hex fallback） | **已退役删除**（全仓零引用） |

### 覆盖层的规矩

`redesign-tokens.css` 是被 25 个页面**按需 import** 的 `:root` 变量集，一旦加载就全局生效。
它与生成层的同名变量必须同值，否则谁生效取决于加载顺序。

有 22 处历史冲突（如 `--z-popover` 生成层 1600 / redesign 400、`--shadow-md` 两套阴影），
已固化为基线 `scripts/ci/token-layer-conflicts.json`：

```bash
node scripts/check-token-layers.mjs          # 列出冲突
node scripts/check-token-layers.mjs --gate    # 冲突数 > 基线即失败
node scripts/check-token-layers.mjs --update  # 冲突下降后下调基线
```

新增同名不同值时二选一：

- 值应随 token 走 → 该行改成 `var(--同名)` 或直接删掉，继承基础层；
- 是 redesign 独有的暗色语义 → 起独立变量名（`--rd-*`），不要复用基础层的名字。

### 两个命名空间，别搞混

`packages/tokens/src/tokens.ts` 里是两个对象，不是一个大对象：

| 对象                               | 放什么                                                                                                                                         | 生成 CSS 变量                                                  |
| ---------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `designTokens`（第 1–714 行）      | 基础层：colors / spacing / borderRadius / shadows / typography / zIndex / breakpoints / motion / transitions                                   | ✅ `--color-*` `--space-*` `--radius-*` `--shadow-*` `--z-*` … |
| `semanticTokens`（第 724–1125 行） | 语义层：space / text / elevation / radius / layer / border / background / dashboard / sidebar / emptyState / table / layout / **size** / brand | 部分（`--tab-underline` `--focus-ring` 等）                    |

写组件代码时：`semanticTokens.sidebar.width`（侧栏宽度 280/72）、`semanticTokens.size.inputHeightMd`（40px）、
`designTokens.spacing.scale[4]`（16px）。拿错对象会直接 TS2339。

## 2. 组件：分包原则

| 位置                               | 放什么                                                                                                  | 判定    |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------- | ------- |
| `packages/shared-components/src`   | 跨 app 可复用的原子/分子，不含业务域知识（DataTable/FormField/FilterBar/Cascader…）                     | 57 文件 |
| `apps/web/src/components/ui`       | 本 app 的设计系统：primitives + layout（AppShell/PageHeader/SideRail）+ data/overlay/feedback/templates | 72 文件 |
| `apps/web/src/components/<domain>` | 业务页面与业务组件（mes/qms/erp/crm/wms…），只消费上面两层                                              | —       |

`components/redesign/` 已整体并入 `components/ui/`，入口统一为 `@/components/ui`
（P2-10，见 `docs/design/inline-style-inventory.md` §7）。

**已知重叠**（两套都存在，API 不同，暂不合并——合并需逐个组件做视觉回归）：

| 组件 | 消费分布（现状实测） | 处置 |
| --- | --- | --- |
| `EmptyState` | shared 版 10 处 + 经 `@/components` 桶 13 处（templates 层）；`ui/feedback/EmptyState` 3 处（DataTable/ListPageTemplate/RedesignDemo，CSS Modules + variant） | **两份并存**：templates/业务页用 shared 版；ui 内部组件用 feedback 版（带 `variant` 与设计系统 token），不硬合 |
| `DateRangePicker` | `ui/primitives` 1 处（MES 工单）；shared 版 **0**、`components/common` 版 **0**（仅 stories） | **shared 版与 common 版已删除（2026-11-30）**，唯一实现是 `ui/primitives` |
| `FileUpload` | `ui/primitives` 3 处（erp/oa/mes）；`components/common` 1 处（`FormPageTemplate`，`value: string[]` 旧契约） | **两份并存**：新页面用 primitives（`UploadFile[]` + `customRequest`）；表单模板继续用 common 版（string[] value），迁移时一起改 |

已删除的 3 个死实现（`packages/shared-components` 的 DateRangePicker/FileUpload、`components/common/DateRangePicker`）都是"只有测试/stories 引用"——C3 的原建议正是先查引用、零消费者再删。

新增组件时先查 `packages/shared-components` 是否已有，不要默认在 `components/ui` 再写一份。

## 3. 类型：唯一源

`packages/shared-types` 是唯一源码。`apps/web/src/types/` 只允许两种文件：

- 转发：`export type { X } from '@topems/shared-types'`（addressbook/ai/consolidation/external-erp/finance/hrm-finance 六个文件已是此形态）；
- 本 app 独有的第三方 `.d.ts` 声明（recharts/react-three-fiber/prismjs/tauri-apps/workbox/webpack-federation/lucide-react）。

业务类型（`mes.ts`/`qms.ts`/`wms.ts`/`component.types.ts`）在 shared-types 里没有对应文件，
待后端 DTO 稳定后再上移，暂留 web 侧。

## 4. 自动校验

| 门禁                                     | 命令                                                                                                   | 触发                                     |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------ | ---------------------------------------- |
| Design Token 偏差（含内联 style 字面量） | `node scripts/check-design-tokens.mjs --gate`                                                          | pre-commit（暂存文件）/ pre-push（全量） |
| Token 分层冲突                           | `node scripts/check-token-layers.mjs --gate`                                                           | pre-push                                 |
| token 生成物一致性                       | `npx tsx scripts/generate-tokens.ts` 后 `git diff --exit-code apps/web/src/theme/generated-tokens.css` | 手工/CI（生成器幂等，重复跑无 diff）     |
