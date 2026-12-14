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
`--selftest`（8 条样例自检）。CI 挂在 `frontend-gate` job（`ci.yml`，2026-12-10 起由 `frontend-lint` 与 `design-system-check` 合并）末尾，基线只降不升。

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

## 6. 收口进度：40 → 17（2026-12-08）

先修正第 4 节的结论：当时判断 tms「后端没有端点、只能保留基线」并不准确。核实后：

- `PUT /carriers|drivers|vehicles|routes/{id}` 的更新 SQL 都是 `status = COALESCE($n, status)`，
  `req.status` 也在请求体里 —— 非审批转换**可以直接改状态**，不需要新增端点；
- `PUT /shipments/{id}` 不写 status，但 `POST /shipments/{id}/dispatch|arrive|cancel|submit-approval|approve|reject`
  覆盖了平移（arrive/cancel）与审批（submit-approval/approve/reject）；
- `svc/tms` 确实没有 transport_plan 模块，`TransportPlanDetailPage` 是运单聚合视图，
  计划状态由运单派生（有在途→active、全部完成→closed、否则 planning）。

因此按「能落实现的落地、重复/假按钮移除、需审批的只提示」三类处置，逐批把该项清零：

| 批次 | PR | 处置 | 数量 | 基线 |
| --- | --- | --- | --- | --- |
| tms 六详情页 | #764 | carrier/driver/vehicle/route 写 `status`；shipment 走 arrive/cancel；transport_plan 移除按钮改派生说明 | 6 | 40 → 34 |
| rd 八处 | #768 | 权限按钮明示缺口；版本历史/删除/详情/新增属重复入口移除；新建实验真实跳转 | 8 | 34 → 26 |
| pm 三处 | #775 | 新建项目跳转；看板新建任务接 `POST /tasks`；时间线新建里程碑接 `POST /projects/{id}/milestones` | 3 | 26 → 23 |
| qms + schema 六处 | #781 | QmsIssueDetailPage FSM 走 PUT/resolve；告警批量接 acknowledge/resolve；日志假批量删除移除；资产批量折旧接 depreciate；租户角色列改只读 Chip | 6 | 23 → 17 |

处置原则（每条都按这个判）：

1. **后端有端点**：前端接上，不新增假实现（qms、pm、告警批量、资产折旧）；
2. **转换需要审批人**：详情页只提示"走审批流程"，不绕过审批（tms 审批类、qms resolved→closed）；
3. **能力不存在**：明示缺口（doc 权限、transport_plan）或**移除**重复/假按钮（rd 多处、日志批量删除）；
4. **UI 控件不该承载写操作**：列表内联 Select 的 onChange 空 → 改只读展示（租户角色列）。

## 7. 基线剩余 17 条（截至 2026-12-08）

`void-param-stub` 已归零（7 → 0，tms 6 + qms 1）。剩余 17 条按形态：

- **empty-handler-item（9）**：`admin/TenantBillingPage`、`asset/DepreciationPage`、
  `finance/OpeningBalancePage` ×2、`help/HelpCenterPage`、`srm/SrmEvaluationPage`、
  `mobile/MobileApprovalPage` ×2、`admin/components/MonitoringAlertTable`（分页契约回调，属 #739 上下文漂移）
- **empty-handler-prop（7）**：`bi/ReportBuilderPage` ×2、`crm/CustomerDetailPage`（onEdit）、
  `gis/MapView/components/LayerPanel`、`gis/modules/MapModule/LayerManager`、
  `iam/ResourceAclPage`、`iam/RoleManagementPage`
- **empty-handler-const（1）**：`mobile/MobileTaskListPage` 的 `handleTaskClick`

下一批建议顺序：`finance/OpeningBalancePage`（2 条，同页）→ `iam` 两页（权限/角色，写端点已存在）
→ `bi/ReportBuilderPage`（可视化配置，纯前端状态）→ `asset/DepreciationPage` 与 `admin/TenantBillingPage`
（需先核后端端点）→ gis 两处 Layer 面板（图层显隐，属前端状态）→ `mobile` 三处（移动端路由）。
## 8. 收口进度：17 → 11（#786、#787）

| PR | 条目 | 处置 |
| --- | --- | --- |
| #786 | `finance/OpeningBalancePage` ×2 | 导出改为前端生成 CSV；导入接 `POST /accounts/opening-balances/batch`（CSV 表头 company_id/subject_code），按后端 success/failed 计数提示并 refetch |
| #786 | `iam/ResourceAclPage`、`iam/RoleManagementPage` | FilterChip `onClick` 为纯装饰，`onClick` 继承自 `HTMLAttributes` 且可选，直接删除 |
| #787 | `asset/DepreciationPage` | 行操作「查看详情」与 CrudPage 内置 `detail` 重复，删除 |
| #787 | `crm/CustomerDetailPage` | `onEdit` 接 `navigate(CRM_PATHS.customerEdit)`，customer 未加载时不下传 |

基线 `total` 13 → **11**，当前按规则分类：empty-handler-item 6 / empty-handler-prop 4 / empty-handler-const 1。

剩余 11 条：
- **empty-handler-item（6）**：`admin/TenantBillingPage`（发票下载，后端无下载端点待核）、`help/HelpCenterPage`、`srm/SrmEvaluationPage`、`mobile/MobileApprovalPage` ×2、`admin/components/MonitoringAlertTable`（分页契约回调）
- **empty-handler-prop（4）**：`bi/ReportBuilderPage` ×2（可视化配置字段）、`gis/MapView/components/LayerPanel`、`gis/modules/MapModule/LayerManager`（图层显隐，纯前端状态）
- **empty-handler-const（1）**：`mobile/MobileTaskListPage` 的 `handleTaskClick`（移动端路由）

下一批建议顺序：`bi/ReportBuilderPage`（纯前端配置状态，零后端依赖）→ gis 两处 Layer 面板（同上）
→ `help/HelpCenterPage` / `srm/SrmEvaluationPage`（需先核后端能力）→ `mobile` 三处（路由与详情跳转）
→ `admin/TenantBillingPage`（发票下载端点缺失，倾向改提示或下线按钮）。
## 9. 收口进度：11 → 7

| 条目 | 处置 |
| --- | --- |
| `bi/ReportBuilderPage` ×2 | 数据集 / 执行频率下拉原为常量 value + 空 onChange，改受控 state；同块时间、收件邮箱两个硬编码输入一并受控 |
| `gis/MapView/components/LayerPanel` | 新增 `showDrawFeatures` / `onToggleDrawFeatures`，绘制要素真正可显隐 |
| `gis/modules/MapModule/LayerManager` | 同上，`MapModule/MapView` 用 state 控制绘制要素与预览渲染，`onToggleDrawFeatures` 必填 |

基线 `total` 11 → **7**（empty-handler-item 6 / empty-handler-const 1）。

剩余 7 条：`admin/TenantBillingPage`（发票下载，后端无端点待核）、`help/HelpCenterPage`、`srm/SrmEvaluationPage`、`mobile/MobileApprovalPage` ×2、`mobile/MobileTaskListPage`（`handleTaskClick` 移动端路由）、`admin/components/MonitoringAlertTable`（分页契约回调，属 #739 上下文漂移维护项）。
## 10. 收口进度：7 → 5

| 条目 | 处置 |
| --- | --- |
| `help/HelpCenterPage` | 卡片动作「联系技术支持」空 onClick → `navigate(TICKET_PATHS.center)`（`/ticket/center`） |
| `srm/SrmEvaluationPage` | 行操作「查看详情」与 CrudPage 内置 detail 重复 → 删除，清理 RowAction import |

基线 `total` 7 → **5**（empty-handler-item 4 / empty-handler-const 1）。剩余：`admin/TenantBillingPage`（发票下载，后端无端点待核）、`mobile/MobileApprovalPage` ×2、`mobile/MobileTaskListPage`（`handleTaskClick`）、`admin/components/MonitoringAlertTable`（分页契约回调维护项）。
## 11. 收口进度：5 → 2

| 条目 | 处置 |
| --- | --- |
| `mobile/MobileApprovalPage` ×2 | 右滑通过/拒绝由空回调改为按审批项生成 `getSwipeActions(approval)`，接真实 approve/reject mutation |
| `mobile/MobileTaskListPage` | `handleTaskClick` 空实现 → 打开任务详情 Dialog（列表内数据，不新增请求） |

基线 `total` 5 → **2**（均为 empty-handler-item）：`admin/TenantBillingPage`（发票下载，后端无端点）、`admin/components/MonitoringAlertTable`（分页契约回调，维护项）。
## 12. 收口完成：2 → 0

| 条目 | 处置 |
| --- | --- |
| `admin/TenantBillingPage` | 「下载发票」空 onClick；后端无发票表（`GET /tenant/{id}/invoices` 恒空、详情回「发票不存在」、无下载端点）→ 删除行操作 |
| `admin/components/MonitoringAlertTable` | 无生产引用的组件，`onPageSizeChange: () => {}` 删除（模板该字段可选，由默认行为接管） |

基线 `total` 2 → **0**，`node scripts/ci/check-empty-handlers.mjs --gate` → hits 0，PASS。

**空实现存量债收口完成：40 → 0。** 全部批次：#764（tms 6）、#768（rd 8）、#775（pm 3）、#781（qms+schema 6）、#786（finance/iam 4）、#790（asset/crm 2）、#795（bi/gis 4）、#798（help/srm 2）、#801（mobile 3）、本批（admin 2）。其中 3 条属"重复 UI 删除"、1 条属"无端点诚实下线"、其余为接真实后端或真实前端状态。
