# 前端空实现处理器审计与门禁（2026-12-08）

> 绑定池（`scripts/rebuild-to-bind-pool.py`）只回答「后端这条路径+方法，前端 api 层有没有调用」。
> 它**看不到**「api 层方法一直在，页面把方法接到按钮那一行是空的」——qms 检验单 FSM 六个按钮、
> mobile 任务右滑删除都是这样漏的。本文记录这类缺陷的扫描口径、存量清单、已修项与门禁落地。

## 1. 口径

门禁脚本：`scripts/ci/check-empty-handlers.mjs`（基线 `scripts/ci/empty-handlers-baseline.json`）。
扫描 `apps/web/src` 的 `.ts/.tsx`，排除 `__tests__`、`__mocks__`、`*.test.*`、`*.stories.*`、`mock*`、`fixtures`、`RedesignDemo`。

| 规则 | 命中形态 | 含义 |
|---|---|---|
| `empty-handler-prop` | `onXxx={ () => {} }` | 按钮/输入框绑了空回调 |
| `empty-handler-item` | `onXxx: () => {}` | SwipeAction / MenuItem / toolbar 配置项空回调 |
| `empty-handler-const` | `const handleXxx = (...) => {}` | 空函数定义 |
| `void-param-stub` | `=> { void a; void b; }` | 用 `void` 吞掉参数骗过 lint 的占位实现 |

用法：`--gate`（非基线命中即失败）、`--write-baseline`（登记存量）、`--changed-only`（只判本次 diff）、
`--selftest`（8 条样例自检）。CI 挂在 `frontend-lint` job 末尾（`ci.yml`），基线只降不升。

基线 42 条（2026-12-08 首次登记，模板 4 条已在本批修掉后登记）。

## 2. 存量分布

| 模块 | 条数 | 形态 | 判定 |
|---|---|---|---|
| tms 六个详情页 | 6 | `void-param-stub` | FSM 表超前于后端端点（见 §4） |
| qms APQP / 8D / Issue 详情页 | 3 | `void-param-stub` | APQP / 8D 端点齐（`transition_project_status`、`approve`、`complete`、`cancel`；8D 有 `approve`/`close`/各阶段提交），可照检验单方式接线；issue 域待核实 |
| rd 七个页面 | 7 | `empty-handler-item` | 页面动作（审核/发布/导入等）未接 api，`api/rd/*` 方法多已存在 |
| mobile | 3 | 2 条 `empty-handler-item` + 1 条 `empty-handler-const` | `MobileApprovalPage` 两条动作、`MobileTaskListPage` 的 `handleTaskClick`（任务详情页未建） |
| pm | 3 | `onAdd` + 2 条 item | 项目主数据「新增」、任务看板/时间轴行操作 |
| iam | 2 | `empty-handler-prop` | 角色管理、资源 ACL 页顶部按钮 |
| gis | 2 | `onChange` | 图层面板 / 图层管理里的开关类控件 |
| finance | 3 | item + fixedAsset schema | 期初余额两条、固定资产 schema |
| monitor schema | 3 | item | 告警表两条、日志表一条（`logs.tsx`、`alert.tsx`） |
| 其他 | 5 | — | `TenantBillingPage`、`MonitoringAlertTable` 的 `onPageSizeChange`、`DepreciationPage`、`HelpCenterPage`、`SrmEvaluationPage`、`CustomerDetailPage` 的 `onEdit`、`ReportBuilderPage` 两处 `onChange`、`tenantUser` schema |

## 3. 本批已修（模板级 4 条，影响面最大）

`FormPageTemplate`（27 个使用方）与 `SettingsPageTemplate` 的空按钮，修法不是硬接一个回调，而是**把不可达的分支关掉**：

- `mode` 是受控 prop，模板自己切不了态 → 新增可选 `onEdit`，只有传了才渲染「编辑」按钮；
  原来 `mode==='view' && permissions.canEdit` 就渲染、`onClick` 是空 —— 任何传 `mode='view'` 的详情页
  都会出现一个点了没反应的「编辑」按钮。
- `error`/`success` 由使用方持有，模板无法清空 → 新增可选 `onDismissAlert`，只有传了才渲染关闭按钮；
  否则 `Alert` 不显示 action，避免死按钮。

没有新增 i18n key（复用 `k11`/`k12`/`k9`），没有改任何使用方的调用签名。

## 4. tms 九条 FSM 占位的根因

`svc/tms/src/shared/fsm.rs` 为 VEHICLE / DRIVER / CARRIER / ROUTE / SHIPMENT 定义了完整状态机，
但 `modules/*.rs` 的 `create_routes()` 只有零星审批端点：

- 有：`/vehicles/{id}/submit-inspection|approve|reject`、`/drivers/{id}/approve|reject`、`/carriers/{id}/approve|reject`、`/shipments/{id}/dispatch|arrive|cancel|submit-approval|approve|reject`
- 没有：vehicle 的 `active→maintenance/inactive`、driver 的 `active→on_leave` 等、ROUTE 的全部转换、TRANSPORT PLAN 的全部转换

所以前端六个详情页的 `handleAction = (targetStatus, requiresApproval) => { void ... }` 卡在**后端没有端点**，
不是前端漏接。处置需要产品拍板：**补后端端点**，或**收敛前端 FSM_TRANSITIONS 表**（把不可达转换从 UI 移除）。
在此之前这 6 条保留在基线里，不做假实现。

## 5. 与绑定池的关系

绑定池 v108 P1 仍 64，本类缺陷全部不计入池。两者口径互补：

- 池：后端有、前端 api **一次都没调**（含 verb 维度，v106 已归真）
- 本门禁：前端 api 调了，但**页面没有把调用接到交互上**

因此池清零不等于「点了都有反应」，后续每批仍需跑 `--gate`。
