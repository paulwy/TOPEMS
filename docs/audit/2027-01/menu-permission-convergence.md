# 菜单权限码收敛清单（2027-01）

> 口径：菜单码 = 该页主接口后端实际挂的门码；后端只挂模块门时取 `<module>:read`；细码仅在后端真有精确门时保留（R1–R4）。

> 数据：`core_menus` active 行 506 条（本机 topems，只读）；后端精确门 166 个码、模块级门 23 个模块；提取器 = `fix/menu-permission-extractor` 分支（含包装间接传码 / `require_permission_rw` / 注释与 `#[test]` 剥离）。

> 处置合计：合规（已是模块读码）79 / 保留（后端有精确门）49 / 收敛（需改写）319 / 待确认 59 / 无权限码 0。全量逐条见同目录 `menu-permission-convergence.csv`。


## 1. 按模块汇总

| 模块 | 菜单 | 合规 | 保留 | 收敛 | 待确认 |
|---|---|---|---|---|---|
| admin | 18 | 0 | 2 | 0 | 16 |
| ai | 14 | 0 | 5 | 9 | 0 |
| aps | 12 | 0 | 0 | 0 | 12 |
| asset | 5 | 0 | 0 | 0 | 5 |
| automation | 5 | 0 | 0 | 0 | 5 |
| bi | 13 | 0 | 10 | 0 | 3 |
| crm | 15 | 4 | 0 | 11 | 0 |
| doc | 6 | 0 | 3 | 3 | 0 |
| ehs | 15 | 0 | 0 | 15 | 0 |
| erp | 23 | 0 | 0 | 23 | 0 |
| file | 1 | 1 | 0 | 0 | 0 |
| finance | 39 | 3 | 25 | 11 | 0 |
| gis | 10 | 1 | 0 | 9 | 0 |
| hrm | 22 | 7 | 0 | 15 | 0 |
| iam | 6 | 0 | 1 | 5 | 0 |
| im | 4 | 2 | 0 | 2 | 0 |
| integration | 9 | 0 | 0 | 9 | 0 |
| lims | 16 | 2 | 0 | 14 | 0 |
| master-data | 12 | 0 | 0 | 12 | 0 |
| mes | 39 | 15 | 0 | 24 | 0 |
| mobile | 13 | 0 | 0 | 13 | 0 |
| monitor | 9 | 0 | 0 | 9 | 0 |
| notification | 7 | 0 | 0 | 7 | 0 |
| oa | 5 | 0 | 0 | 0 | 5 |
| pdm | 21 | 5 | 0 | 16 | 0 |
| plugin-registry | 2 | 0 | 1 | 0 | 1 |
| pm | 12 | 6 | 0 | 6 | 0 |
| qms | 21 | 8 | 0 | 13 | 0 |
| rd | 22 | 0 | 0 | 22 | 0 |
| report | 9 | 1 | 0 | 8 | 0 |
| scm | 28 | 9 | 0 | 19 | 0 |
| srm | 14 | 1 | 0 | 13 | 0 |
| system | 5 | 3 | 2 | 0 | 0 |
| ticket | 5 | 0 | 0 | 5 | 0 |
| tms | 12 | 0 | 0 | 0 | 12 |
| wms | 26 | 11 | 0 | 15 | 0 |
| workflow | 11 | 0 | 0 | 11 | 0 |

## 2. 待确认（自前缀在后端无门，需逐页定宿主/新增码）

| 模块 | 菜单 | 当前码 | 建议目标 | 依据 |
|---|---|---|---|---|
| admin | `admin-account` | `admin:account:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-audit-log` | `admin:audit:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-config-debug` | `admin:debug:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-dashboard` | `admin:dashboard:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-database` | `admin:database:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-dictionary` | `admin:dictionary:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-migration` | `admin:migration:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-monitor` | `admin:monitor:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-monitoring-alert` | `admin:monitor:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-performance` | `admin:monitor:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-permission-audit` | `admin:audit:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-rate-limit` | `admin:system:write` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-system` | `admin:system:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-system-settings` | `admin:system:write` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-tenant` | `admin:tenant:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| admin | `admin-tenant-billing` | `admin:tenant:read` | `system:read` | admin 系统面由 system 模块门兜底；IAM 子页另有 admin:iam:read |
| aps | `aps-analytics-capacity-utilization` | `aps:capacity:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-analytics-forecast-accuracy` | `aps:forecast:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-analytics-material-shortage` | `aps:material_plan:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-analytics-oee-dashboard` | `aps:dashboard:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-analytics-plan-adherence` | `aps:dashboard:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-analytics-schedule-gantt` | `aps:schedule:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-capacities` | `aps:capacity:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-dashboard` | `aps:dashboard:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-forecasts` | `aps:forecast:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-material-plans` | `aps:material_plan:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-production-plans` | `aps:production_plan:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| aps | `aps-schedules` | `aps:schedule:read` | `mes:read` | aps 路由并入 mes 服务，门是 mes 模块门 |
| asset | `asset-categories` | `asset:category:read` | `erp:read` | asset 路由在 erp 服务，门是 erp 模块门 |
| asset | `asset-dashboard` | `asset:dashboard:read` | `erp:read` | asset 路由在 erp 服务，门是 erp 模块门 |
| asset | `asset-depreciation` | `asset:depreciation:read` | `erp:read` | asset 路由在 erp 服务，门是 erp 模块门 |
| asset | `asset-list` | `asset:list:read` | `erp:read` | asset 路由在 erp 服务，门是 erp 模块门 |
| asset | `asset-transfers` | `asset:transfer:read` | `erp:read` | asset 路由在 erp 服务，门是 erp 模块门 |
| automation | `automation-dashboard` | `automation:dashboard:read` | `system:automation:read` | unified-core 自动化组挂 require_permission_rw 精确门 |
| automation | `automation-designer` | `automation:rule:write` | `system:automation:read` | unified-core 自动化组挂 require_permission_rw 精确门 |
| automation | `automation-rules` | `automation:rule:read` | `system:automation:read` | unified-core 自动化组挂 require_permission_rw 精确门 |
| automation | `automation-runs` | `automation:run:read` | `system:automation:read` | unified-core 自动化组挂 require_permission_rw 精确门 |
| automation | `automation-variables` | `automation:variable:read` | `system:automation:read` | unified-core 自动化组挂 require_permission_rw 精确门 |
| bi | `bi-gis` | `bi:gis:read` | `bi:read` | bi 有模块门但库里缺 <m>:read，需新增 |
| bi | `bi-index` | `bi:index:read` | `bi:read` | bi 有模块门但库里缺 <m>:read，需新增 |
| bi | `bi-permission` | `bi:dashboard:admin` | `bi:read` | bi 有模块门但库里缺 <m>:read，需新增 |
| oa | `oa-announcements` | `oa:announcement:read` | `mobile:read` | oa 页面走 mobile/erp 客户端，待逐页确认宿主 |
| oa | `oa-dashboard` | `oa:dashboard:read` | `mobile:read` | oa 页面走 mobile/erp 客户端，待逐页确认宿主 |
| oa | `oa-documents` | `oa:document:read` | `mobile:read` | oa 页面走 mobile/erp 客户端，待逐页确认宿主 |
| oa | `oa-meetings` | `oa:meeting:read` | `mobile:read` | oa 页面走 mobile/erp 客户端，待逐页确认宿主 |
| oa | `oa-vehicles` | `oa:vehicle:read` | `mobile:read` | oa 页面走 mobile/erp 客户端，待逐页确认宿主 |
| plugin-registry | `plugin-registry-marketplace` | `plugin-registry:marketplace:read` | `admin:plugin:read` | 插件端点挂 admin:plugin:* 精确门 |
| tms | `tms-carrier-performance` | `tms:analytics:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-carriers` | `tms:carrier:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-dashboard` | `tms:dashboard:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-driver-performance` | `tms:analytics:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-drivers` | `tms:driver:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-freight-cost` | `tms:analytics:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-route-efficiency` | `tms:analytics:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-routes` | `tms:route:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-shipment-trend` | `tms:analytics:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-shipments` | `tms:shipment:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-vehicle-utilization` | `tms:analytics:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |
| tms | `tms-vehicles` | `tms:vehicle:read` | `tms:read` | tms 有模块门但库里缺 <m>:read，需新增 |

## 3. 保留的细码（后端确有精确门，不动）

| 模块 | 菜单 | 权限码 |
|---|---|---|
| admin | `admin-plugin` | `admin:plugin:read` |
| admin | `plugin-registry-upload` | `admin:plugin:write` |
| ai | `ai-assistant` | `ai:dashboard:read` |
| ai | `ai-businessCopilot` | `ai:dashboard:read` |
| ai | `ai-dashboard` | `ai:dashboard:read` |
| ai | `ai-settings` | `ai:dashboard:admin` |
| bi | `bi-analytics` | `bi:analytics:read` |
| bi | `bi-comparison` | `bi:comparison:read` |
| bi | `bi-dashboard` | `bi:dashboard:read` |
| bi | `bi-data-analysis` | `bi:analytics:read` |
| bi | `bi-data-source` | `bi:data_source:read` |
| bi | `bi-dataset` | `bi:dataset:read` |
| bi | `bi-drilldown` | `bi:drilldown:read` |
| bi | `bi-report` | `bi:report:read` |
| bi | `bi-report-builder` | `bi:report:write` |
| bi | `bi-visualization` | `bi:visualization:read` |
| doc | `doc-dashboard` | `doc:dashboard:read` |
| doc | `doc-knowledge-base` | `doc:dashboard:read` |
| doc | `doc-list` | `doc:dashboard:read` |
| finance | `erp-financial-analysis` | `finance:report:read` |
| finance | `finance-account-balance-report` | `finance:report:read` |
| finance | `finance-approval-config` | `finance:approval_config:read` |
| finance | `finance-audit-v52` | `finance:audit:read` |
| finance | `finance-balance-sheet-report` | `finance:report:read` |
| finance | `finance-budget` | `finance:budget:read` |
| finance | `finance-cash-pools` | `finance:treasury:read` |
| finance | `finance-expense` | `finance:expense:read` |
| finance | `finance-expense-approval` | `finance:expense_approval:read` |
| finance | `finance-expense-limits` | `finance:expense_approval:read` |
| finance | `finance-forecast-v53` | `finance:report:read` |
| finance | `finance-income-statement-report` | `finance:report:read` |
| finance | `finance-liquidity` | `finance:treasury:read` |
| finance | `finance-loans` | `finance:loan:read` |
| finance | `finance-opening-balance` | `finance:opening_balance:read` |
| finance | `finance-payments` | `finance:payment:read` |
| finance | `finance-prepayments` | `finance:receivable:read` |
| finance | `finance-receivable-payable` | `finance:receivable:read` |
| finance | `finance-refunds` | `finance:receivable:read` |
| finance | `finance-report-subscriptions` | `finance:report:read` |
| finance | `finance-reports` | `finance:report:read` |
| finance | `finance-reports-v57` | `finance:report:read` |
| finance | `finance-risk-control` | `finance:risk:read` |
| finance | `finance-settlement-v55` | `finance:settlement:read` |
| finance | `finance-vouchers` | `finance:voucher:read` |
| iam | `iam-resource-acl` | `iam:resource_acl:read` |
| plugin-registry | `plugin-registry-dashboard` | `plugin-registry:dashboard:read` |
| system | `admin-business-tools` | `system:permission:read` |

## 4. 已知限制

- `require_scope_write(module, WRITE_SCOPES)` 的写码是「路径前缀 → 资源域」表 + 模块名拼出来的，源码里没有完整字面量，因此**写码可能有假阴性**（被误判成需收敛）。读码不受影响（读走 `require_module_access` 模块门）。

- OpenAPI 注解只算文档声明，不进门；`tms` / `aps` 等只有注解的模块因此落在「待确认」。

- 「收敛」会把菜单可见性放宽到「持模块读码即可见」，与后端读接口口径一致；若某页面需要更严格可见性，只能靠后端补精确门后回到「保留」。

- 写库角色必须是迁移角色：2027-01-02 用应用角色（`topems_app`）跑收敛迁移时，`core_menus` 的 RLS 让 UPDATE **静默命中 0 行且不报错**。迁移因此加了「残量必须恰好 59 条」的收尾自检，命中这种情况直接 `RAISE EXCEPTION`；线上若报「仍未生效」，先查执行角色，别改数据。


## 5. hrm-setup 的处理（有意留白，已登记豁免）

`hrm-setup` 的 DB 行原写 `hrm:read`，但前端 route 与 navItem 都不挂码（`hrm/config.ts` 注释：建号前的引导页，
避免新库尚无 hrm 权限时被 ModuleGate 拦截），两侧口径不一致——后端 `my_menu_tree` 按 `core_menus.permissions`
过滤可见性，所以新租户的向导会从侧边栏消失。

处置：迁移 `20270102193427` 摘掉该行的 `permission` 键（`permissions` 其它键保留），
并在 `config/menu-permission-map.json` 的 `exempt_no_permission` 登记原因；门禁对登记项放行且计「有意豁免」，
未登记的空码仍判红，豁免过期（菜单已有码或已不存在）也判红。

## 6. 待确认 59 条已收口（迁移 20270102202153）

按宿主模块读码收敛，并把 `tms:read`、`bi:read` 补齐（两模块都有 `require_module_access`，只缺两段读码）：

| 原自前缀 | 条数 | 目标 | 依据 |
|---|---:|---|---|
| admin | 16 | `system:read` | admin 系统面并入 unified-core 的 system 域 |
| aps | 12 | `mes:read` | APS 路由在 mes 服务 |
| tms | 12 | `tms:read` | 本批补码 + 按 tms 现有码持有者授权 |
| asset | 5 | `erp:read` | 资产路由在 erp 服务 |
| automation | 5 | `system:automation:read` | unified-core 自动化组有 `require_permission_rw` 精确门 |
| oa | 5 | `mobile:read` | OA 页面走 mobile 客户端 |
| bi | 3 | `bi:read` | 本批补码 + 按 bi 现有码持有者授权 |
| plugin-registry | 1 | `admin:plugin:read` | 插件端点挂 `admin:plugin:*` 精确门 |

`config/menu-permission-map.json` 的 `pending` 已清空，`host_map` 的 `bi`/`tms` 去掉 `needs_seed`；
系统级精确门码（`system:automation|rate-limit|audit-log|business-tool:read|write`、`system:permission:write`）
并入 `enforced`，使 automation 菜单可直接使用 `system:automation:read`。

收口后门禁口径：`菜单 506 / 精确门 42 码 / 过渡登记 0 / 有意豁免 1 / 页面数组 581（非 read 待办 1）`。

## 7. 最后一条非 read 待办：`finance:settlement:approve`（登记为保留细码）

页数组里唯一的非 read 残留是 `finance/config.ts`「费用审批」页的
`['finance:expense_approval:read', 'finance:read', 'finance:settlement:approve']`。

它**不是**该收敛的粗码：`svc/finance/src/modules/settlement_center/routes.rs` 给 4 条审批路由
（reconciliation / settlement / difference 的 approve、difference 的 reject）挂了
`require_permission("finance:settlement:approve")` 精确门，而按第二步口径它要收敛到的
`finance:approve` 在 `core_permissions` **不存在**（finance 模块按 2027-01 定稿口径保留细粒度码）。

处置：在 `config/menu-permission-map.json` 新增 `fe_fine_grained` 登记该码（含依据），
门禁对登记项放行，并加两条反向判据——登记后页面数组不再引用它判「过期登记」，
登记的码在 `core_permissions` 不存在判红；`--selftest` 补了对应三条反证。

## 8. owner 口径确认与三处收口（2027-01-03）

**可见性放宽已确认**：把 319 条菜单码从细码收敛为 `<module>:read`，等于把页面**可见性**放宽到
「持该模块读码即可见」。接口侧本来就是模块门（`require_module_access`），**可达性没有变化**——
放宽的只是侧边栏是否显示。这是产品口径决定，owner 于 2027-01-03 明确同意，不是缺陷。
按此口径，本清单里的「收敛」列即最终态，后续门禁不得再要求细码，也不得为此改基线。

**两处判据/接线收口**（同期）：

1. `erp-general-ledger`（ERP 侧边栏里的凭证入口）落点已切到 finance 权威页
   `FinanceVoucherPage`，后端 `/finance/vouchers` 挂的是 `require_permission("finance:voucher:read")`
   精确门。因此该 navItem 的 `permission` 必须是 `finance:voucher:read`，不是 `erp:read`；
   否则「菜单按 erp 码可见、路由按 finance 码鉴权」→ 可见但 403。
   `finance:voucher:read` 本就在 `enforced` 清单里，门禁 `classify()` 直接放行，无需另开例外。
   同一收敛迁移 `20270102093450` 的目标值同步改为 `finance:voucher:read`（该码在「未挂门 3 段
   细码」统计的排除数组里，59 条残留断言不受影响）。
2. `ci-heavy.yml` 的 MENU-PERM-ALIGN 步骤加 DSN 守卫：门禁在 `--gate` 下遇空 DSN 会
   `SKIP` 退出 0（照顾离线开发），而 CI 里 DSN 由 job 自己创建，空值只可能是配置被改坏——
   那一步现在先 `test -n "$DATABASE_URL"`，为空直接判红，避免「门禁没跑=绿」。
