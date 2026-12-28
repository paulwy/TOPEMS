# 闲置能力清单（v95，主池 P1 共 92 条）

这些端点是「后端已实现、前端无调用」的写端点，**不是缺口**（反向核对为 0）。收口只有两条路：
前端接线，或业务确认后下线。本清单给业务拍板用，不代表可以删除。

生成方式：`python3 scripts/rebuild-to-bind-pool.py --tag v95` 后的 `artifacts/audit/orphan-review/v95-rebuild-master.csv` 中 `priority=P1` 行。
分类依据是路径语义，D/E 两类的取舍需要业务判断。

## A 网关兼容（4 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| unified-core | DELETE | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |
| unified-core | PATCH | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |
| unified-core | POST | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |
| unified-core | PUT | `/api/core/iam/auth/verify` | 保留：Traefik jwt-auth forwardAuth 需要任意方法，不是冗余注册 |

## B 内部/服务间（5 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| lims | POST | `/api/lims/api/internal/lims/samples/integration` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| lims | POST | `/api/lims/api/internal/lims/tasks/integration` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| qms | POST | `/api/qms/api/internal/qms/actions/integration` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| qms | POST | `/api/qms/api/internal/qms/inspections/{inspection_no}/result` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |
| unified-core | POST | `/internal/usage/collect` | 不应由前端调用：建议隔离到 internal 前缀并加服务间鉴权，勿当业务端点接线 |

## C 平台运营（10 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| unified-core | POST | `/api/core/business-tools/permissions/batch` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/api/core/business-tools/permissions/bulk` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/api/core/business-tools/permissions/import` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/login-log/logs` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/login-log/logs/batch-delete` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/tenant/onboard` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/tenant/tenants/{tenant_id}/modules/{module_code}/activate` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | POST | `/tenant/tenants/{tenant_id}/modules/{module_code}/deactivate` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | PUT | `/api/core/business-tools/audit-logs/retention/policy` | 平台管理 UI 未接：待接线，或业务确认后下线 |
| unified-core | PUT | `/api/core/business-tools/permissions/{tenant_id}/{user_id}` | 平台管理 UI 未接：待接线，或业务确认后下线 |

## D 通讯录批量能力（18 条）

**诊断修正（2026-12-08，核实后）**：这 18 条并非「前端改用单项接口」，而是 **ERP 通讯录前端整体未建设**：
`apps/web/src/routes/dashboard.ts` 只有 `addressbook: '/addressbook'` 路径常量，**没有对应路由与页面组件**；
`api/erp/addressbook.ts` 的 `addressBookApi`（export / batch-delete）和 `api/erp/writeOps2.ts` 的 `import/execute` **零引用**；
`erp:addressbook:{read,create,update,delete}` 四个权限码没有任何页面使用；
仪表盘「常用联系人 · 查看全部」原本直接 `navigate('/addressbook')`，实际是**死链**（本次改为跳 `/hrm/employees`，该卡片数据本来也取自 HRM 员工库）。
后端 40 个 `/addressbook` 端点（含这 18 条）目前**没有 UI 消费方**。

**处置（2026-12-08，按方案 ② 已执行）**：ERP 通讯录后端整组下线，数据表保留。

- 源码：删 `svc/erp/src/modules/addressbook.rs`（735 行）与 `addressbook_graph.rs`（2414 行），摘 `mod.rs` 的 `pub mod`/`.merge(create_routes())`，摘 `openapi.rs` 里 40 个 handler 的 `paths(...)` 注册与 6 个 `_doc_addressbook_*` 占位注解。
- 契约：`docs/api/openapi.json` 删 43 条路径 / 56 个操作（实测 4252/5784 → 4209/5728，仍高于地板线 4126/5598，**未下调地板**）；`packages/shared-types` 重新生成，手写的 `addressbook.ts` 与 7 个导出类型一并删除。
- 前端：删 `api/erp/addressbook.ts`、`types/addressbook.ts`（两者零引用），`api/erp/writeOps2.ts` 摘掉 `/addressbook/import/execute` 方法。
- 门禁：`check-api.cjs` 的 `NON_NAV_WHITELIST`、`check-api-domain-uniqueness.mjs` 的 `SUBDOMAINS` 同步移除 addressbook；`doc-placeholders` 重写（269 条）。
- 数据：`addressbook_*` 表与迁移**不动**，历史数据保留；确需物理清理时另开 down 迁移，并先跑导出备份。
- 保留未动：`erp` 的 `WRITE_SCOPES` 里 `("/addressbook","addressbook")` 映射（棘轮测试只校验「每条路由有 scope 覆盖」，多余映射无害）与 `erp:addressbook:{read,create,update,delete}` 四个权限码（`core_permissions` 里可能有历史记录，权限码与端点是两回事）。

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| erp | DELETE | `/erp/addressbook/contacts/{id}/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | DELETE | `/erp/addressbook/groups/{id}/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/batch/groups` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/batch/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/contacts/{id}/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/export/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/favorites` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/favorites/sort` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/move` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/sort-batch` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/{id}/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/{id}/contacts/batch` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/groups/{id}/copy` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/import/validate` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/tags` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | POST | `/erp/addressbook/tags/{id}/contacts` | 前端仅用单项接口：待接线，或确认不需要批量操作 |
| erp | PUT | `/erp/addressbook/groups/{id}/sort` | 前端仅用单项接口：待接线，或确认不需要批量操作 |

## E 业务功能未接（55 条）

| 域 | 方法 | 路径 | 处理建议 |
|---|---|---|---|
| ai | DELETE | `/dsh/copilot/admin/faqs/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| analytics | POST | `/drilldown/drill-down` | 待前端接线；若产品无此计划则业务确认后下线 |
| communication | POST | `/im/locations/message` | 待前端接线；若产品无此计划则业务确认后下线 |
| communication | POST | `/notification/notifications/{id}/unarchive` | 待前端接线；若产品无此计划则业务确认后下线 |
| crm | DELETE | `/customers/{id}/profile/tags` | 待前端接线；若产品无此计划则业务确认后下线 |
| crm | POST | `/customers/{id}/profile/tags` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | DELETE | `/erp/system/company-settings/{key}` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/confirm` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/dispute` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | PUT | `/erp/system/company-settings` | 待前端接线；若产品无此计划则业务确认后下线 |
| erp | PUT | `/erp/system/company-settings/{key}` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/approve` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/cash-flow/generate` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/lock` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/reject` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/submit-approval` | 待前端接线；若产品无此计划则业务确认后下线 |
| finance | POST | `/reports/unlock` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | DELETE | `/maps/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | POST | `/locations/create` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | POST | `/maps/create` | 待前端接线；若产品无此计划则业务确认后下线 |
| gis | PUT | `/maps/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| hrm | POST | `/payroll-details` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | DELETE | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | DELETE | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | POST | `/api/integration/external-erp/connections/{id}/company-mappings` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | POST | `/api/integration/external-erp/connections/{id}/mappings/{entity}/batch` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | POST | `/api/integration/external-erp/sync/{entity}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/toggle` | 待前端接线；若产品无此计划则业务确认后下线 |
| lims | POST | `/barcodes/{id}/print` | 待前端接线；若产品无此计划则业务确认后下线 |
| lims | POST | `/lims/calibration-records` | 待前端接线；若产品无此计划则业务确认后下线 |
| lims | POST | `/rfid-tags/{tag_id}/assign/{sample_id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| master-data | POST | `/api/master-data/metadata` | 待前端接线；若产品无此计划则业务确认后下线 |
| mes | PUT | `/api/mes/orders/{id}/resume` | 待前端接线；若产品无此计划则业务确认后下线 |
| mobile | DELETE | `/api/mobile/mobile-tasks/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| mobile | DELETE | `/approvals/delegations/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| mobile | POST | `/offline/sync` | 待前端接线；若产品无此计划则业务确认后下线 |
| qms | POST | `/audit-plans/{id}/schedule` | 待前端接线；若产品无此计划则业务确认后下线 |
| qms | POST | `/audit-plans/{plan_id}/tasks` | 待前端接线；若产品无此计划则业务确认后下线 |
| qms | POST | `/audit-tasks/{task_id}/findings` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | DELETE | `/patents/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | DELETE | `/research-costs/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | PUT | `/patents/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| rd | PUT | `/research-costs/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| scm | DELETE | `/mrp/suggestions/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| scm | POST | `/dashboard/replenishment-snapshots` | 待前端接线；若产品无此计划则业务确认后下线 |
| scm | PUT | `/mrp/suggestions/{id}` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/instances/{id}/approve` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/instances/{id}/reject` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/monitor/instances/{id}/complete` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/workflows/{id}/publish` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | POST | `/api/core/flow/workflows/{id}/unpublish` | 待前端接线；若产品无此计划则业务确认后下线 |
| unified-core | PUT | `/iam/users/{user_id}/company-scopes` | 待前端接线；若产品无此计划则业务确认后下线 |
| wms | POST | `/api/wms/stock-takes/{id}/cancel` | 待前端接线；若产品无此计划则业务确认后下线 |


**处置结论（2026-12-08）**：55 条逐条核实完，**后端全部是真实现**（handler 行数 33–279，多数含 SQL/事务，无一 stub / TODO / contract_fallback），所以这一组不是「死代码清理」，而是「产品排期 / 前端入口缺失」。逐条明细见 `docs/design/bind-pool-idle-capability-e-triage.md`，分三组：

- **A 等价形态 7 条**：前端已用形态不同的端点覆盖同一能力（`/barcodes/{id}/print` vs `/barcodes/print`、任务级审批 vs 实例级审批、逐记录同步 vs 整批同步、`/customers/{id}/profile/tags` vs `/customers/{id}/tags`）。登记进 `docs/design/fe-bind-pool-equivalent-paths.json`，池脚本按显式条目（含 `segments` 段折叠）判定为「等价形态」，不计缺口（v99 起 P1 71）。
- **B 页面在、缺动作 5 条**：逐条验过页面真实性后只剩 5 条（scm mrp-suggestions PUT/DELETE 2、wms stock-takes cancel 1、workflow publish/unpublish 2）；finance 6、scm 2、wms 1 已接线。复核改判 C 共 14 条：gis 3 / rd 4 / mes orders 1 / ai faq 1 / mobile delegations 1 / iam company-scopes 1（同名能力落在第二套实体上），erp consolidation 2（内部交易 API 只在文件里导出、全仓无页面）、flow monitor complete 1（monitorApi 无调用，近似名字的 MonitorAlertsPage 走的是告警 API）。
- **C 无同资源 UI 43 条**：前端整块没建，`integration external-erp` 8 条与 `qms audit-plans/audit-tasks` 3 条最像模块未建。按 D 类判法：要么建页面，要么业务确认后下线后端。

**B 组第一批已接线（2026-12-08）**：finance `/reports/*` 6 条（`submit-approval` / `approve` / `reject` / `lock` / `unlock` / `cash-flow/generate`）已进前端 —— `api/finance/report.ts` 补齐 6 个方法，新增 `statutory/ReportLifecycleBar.tsx`（状态徽章 + 按状态给动作 + 驳回理由弹窗），接到法定资产负债表、利润表两页（由生成接口 envelope 里的 `id`/`status` 驱动，动作后 refetch）。状态机与后端 SQL 的 WHERE 条件逐条对齐：draft/rejected → 提交审批 → pending → 审批通过/驳回 → approved → 锁定 → locked → 解锁 → approved。v98 池 P1 79 → 73。

**B 组第二、三批已接线（2026-12-08）**：
- scm `mrp-suggestions` PUT/DELETE：api 补 `update`（数量/供应商/提前期/日期/备注）与 `remove`，MRP 建议页加「调整建议」（对话框四字段）与「删除建议」（二次确认）行动作，仅对 pending/draft 开放。
- wms `stock-takes/{id}/cancel`：**修的是真 bug** —— 盘点详情页原先用 `PUT /stock-takes/{id}` 带 `status='cancelled'`，而后端 `update_stock_take` 明确 `if req.status.is_some() { return 400 "盘点单状态请使用开始/取消/完成/调整接口" }`，这个「取消」按钮必然失败。已改为 `POST /stock-takes/{id}/cancel`。
v100 池 P1 71 → 68。

**C 组单点录入已接线 / 改判（2026-12-08）**：
- **lims `POST /calibration-records`（真接线）**：仪器详情页校准 section 加「登记校准记录」按钮 + 六字段对话框（校准人 / 校准日期 / 下次校准日期 / 校准结果 / 证书号 / 备注），提交 `limsApi.createCalibrationRecord` 后 refetch。同时修掉一处**既有字段错位**：前端 `CalibrationRecord` 原按 `calibration_type / result / performed_by / cost` 定义，后端 `qa_lab_calibration_records` 实际返回 `calibrated_by / calibration_result`（无 type、无 cost），表格列因此一直取不到值；已按后端严格对齐类型与列。
- **master-data `/api/master-data/metadata`（等价形态）**：`create_metadata` 在 master-data 里有两处注解/挂载（`/mdm-v60` nest 的 `metadata_v60::create_metadata` 与 `/master-data` 的 `create_metadata_compat`），前端 `dataAssetCatalogV66` 已走 `/mdm-v60/metadata`（`DataAssetCatalogPage` 在役）。登记进等价表，不重复建入口。
- **hrm `POST /payroll-details`（维持 C）**：前端 `payrollApi.get` / `payrollItemApi` 在 tsx 中零使用（仅测试 mock 引用），薪资单详情页不存在，明细表无处挂载 —— 属于「要先建详情页」而非单点录入，不进本批。

v101 池 P1 68 → 66（等价形态 8 条）。

**B 组第四批已接线（B 组清零，2026-12-08）**：`unified-core` 流程定义 `POST /api/core/flow/workflows/{id}/publish|unpublish` 2 条。
- 流程定义页（`WorkflowDefinitionsPage`）加两个行操作：**发布流程**（仅 `draft` 可见）、**取消发布**（仅 `published` 可见 + 二次确认）。
- 后端这两条是**无状态机校验的裸 UPDATE**（publish 任意状态→`published` 且 `published_at=NOW`；unpublish 任意状态→`draft` 且 `published_at=NULL`），所以约束放在 UI 侧，避免把 `active` 的流程误打回草稿。
- 同时把既有「启动流程」（activate）的显示条件从 `status !== 'active'` 收紧为 `status === 'published'` —— 否则草稿可以跳过发布直接激活，与刚接的发布动作语义冲突。
- 核实后确认：发起流程处**并不校验** workflow 的 `published` 状态，因此取消发布的确认文案只写「回到草稿状态，已运行的实例不受影响」，不承诺「无法发起新实例」。

v102 池 P1 66 → 64；B 组（页面在、缺动作）**5 条全部接线完毕，清零**。

**C 组第二批：qms 审核 3 条已接线 + 两处 GET 假写修复（2026-12-08）**：
- `POST /audit-plans/{id}/schedule`（`schedule_audit_plan`）：计划详情页 `FSMActionButtons` 的 `handleAction` 原本是空函数（`void targetStatus`），FSM 按钮点了没反应。现按状态接：`scheduled`→排期、`in_progress`→开始、`completed`→完成；`cancelled` 因后端**未注册** `/audit-plans/{id}/cancel`，前端只提示「无法取消」，不假装成功。排期接口无 body，只做 draft→scheduled 的状态迁移，不改 `scheduled_start/end`。
- `POST /audit-plans/{plan_id}/tasks`（`create_audit_task`）与 `POST /audit-tasks/{task_id}/findings`：**这两个是真 bug** —— api 层原先写成 `GET /audit-tasks` / `GET /audit-findings` 并在 query 里塞写字段，注释还写着「后端仅注册 GET，写语义待后端补路由」，但后端两条 POST 明明在（`audit.rs:545` / `795`），query 里的字段全被忽略，等于「点了没创建」。已改回 POST 并接进详情页两个 tab 的对话框（任务：title/description/auditor；发现项：先选任务再填 severity/category/recommendation/responsible/target_date）。
- 顺带对齐两处字段错位：`AuditTask` 原按 `assigned_to/assignee/priority/due_date/findings_count` 定义，后端实际是 `auditor/finding_count`；`AuditFinding` 原按 `assigned_to/due_date/resolved_at`，后端是 `responsible/target_date/verified_at`。类型、表格列与 mock 数据一并修正。

v103 池 P1 64 → 61。P2 9→11 是口径归真：去掉两条 GET 假写后，`/audit-tasks`、`/audit-findings` 的列表调用退回「变量拼接的弱引用」判定，不是新增缺口。

**integration `external-erp` 8 条：结论是「第二套实现未切前端」，不接线、不下线（专项待排）**：
- 该服务里 ERP 集成有**两套并行实现**：旧版 `/api/integration/erp/{connections,mappings}`（`handlers/erp_connections.rs`、`erp_mappings.rs`）与新版 `/api/integration/external-erp/*`（`external_erp.rs`，2722 行，覆盖连接开关、公司级映射、实体映射批量/自动匹配、预览、同步任务与日志、统计、导出、取消同步）。
- 前端 `api/integration/{connection,mapping,sync}.ts` 全部指向**旧版**；新版无任何前端调用，也无内部服务消费方（仅 `scopes.rs` 登记）。
- 所以这 8 条写操作不是「页面在、缺按钮」，而是**旧版没有的能力**（company-mappings / toggle / batch / 实体同步）。硬接等于凭空造一套 ERP 集成管理页；下线又会让 `external-erp` 独有能力消失。
- 处置：保留双轨、不硬改数字，登记为「ERP 集成 API 二合一」专项（前端整组迁移到 `external-erp`，或反过来删新版保留旧版），需单独一批做，不在本批硬接。

**gis 14 条（v103 口径）：结论是「三对双实体 + 无消费方能力」，本批不接线（专项待排，2026-12-08）**：
- gis 服务里同一能力有两套实现，前端全部接在新实体上：`gis.maps`+`gis.map_layers`（底图/图层，`modules/map.rs`）vs `gis.factory_maps`（厂区图片地图，`modules/factory_map.rs`、前端 `api/gis/map.ts` 全部走 `/factory-maps`）；`gis.locations`（`modules/location.rs`）vs `gis.business_locations`（`modules/business.rs`，前端 `api/gis/business.ts` 有完整 CRUD）；`gis.map_markers`（手工标注，前端在用）vs `gis.gis_map_markers`（`event_handlers` 事件写入，本来就无 CRUD 需求）。
- 池里 14 条 P1 按处置分三组：
  - **底图/图层 5 条**（`/maps/create`、`/maps/{id}` PUT/DELETE、`/maps/{id}/layers` POST、`/maps/{id}/layers/{layer_id}` DELETE）：缺的是整套「底图 + 图层管理」UI。注意 `gis.pipelines.map_id` 是 NOT NULL，而前端真实读取 `listPipelines` 并渲染到地图 —— `gis.maps` 数据侧可能在役、管理侧无入口，所以不能当死表删掉。需产品决定：**建底图管理页**（顺带让管线能选底图）或**随旧实体退役**。
  - **旧点位 1 条**（`/locations/create`）：`gis.locations` 零消费，与 integration external-erp 同型，建议退役旧实体（保表不保端点）。
  - **无 UI 能力 5 条**（`/spatial/buffer|intersect|union`、`/geodata/{id}` PUT/DELETE）：空间分析与地理数据集管理，前端、移动端、内部服务三方零调用，建议进入「下线候选」评审，不排前端。
  - **设备/移动端通道 3 条**（`/devices/{id}/location`、`/sync/positions/batch`、`/sync/evidence/batch`）：服务端接收口，Web 前端只读轨迹。**未登记豁免** —— `apps/mobile/src/services/syncService.ts` 只有泛化模块同步流程，未显式调用这两条路径，证据不足；且 `svc/gis/src/modules/sync.rs` 对应 handler 残留 `#[allow(dead_code)]`（虽然 `embedded.rs:414/418` 已注册），属待清理项。需与移动端确认接入计划后再定性。
- 处置：本批**不动 gis 任何代码**（无一条可直接接线，硬接等于凭空造制图管理模块），结论写入 `docs/design/bind-pool-idle-capability-e-triage.md` 的「gis 组 14 条核实」小节，等产品定方向后整组推进。

**移动任务删除接线 + ehs 体检记录假写修复 + 池口径归真（2026-12-08）**：
- **`DELETE /mobile-tasks/{id}` 已接线**（`delete_task`，软删 `deleted_at`，SQL 自带 `assignee = 当前用户 OR assignee IS NULL` 约束）：`api/mobile/index.ts` 补 `deleteMobileTask`；`MobileTaskListPage` 的右滑动作原来是 `onClick: () => {}` 空函数（"完成""删除"点了没反应），现改为按任务构造 `getSwipeActions(task)`：删除走确认弹窗 + Snackbar 反馈（失败文案写明"只能删自己负责或未指派的"）；"完成"只对 `in_progress` 可见（后端状态机 `pending → completed` **不允许**，硬发会被 400 拒）。同批把 `statusMap` 补 `on_hold → paused`（后端状态是 `on_hold`，原映射缺失会把待定任务显示成待办）。
- **`POST /health-monitor` 假写修复**（真 bug）：`api/ehs/healthMonitoring.ts` 的 `createHealthRecord` 原写成 `GET /health-monitor` + `params: data`，注释还写着"后端支持 POST，写语义恢复前保持 GET 兼容"，但 `svc/ehs/src/modules/health.rs:39` 的 `get(list_records).post(create_record)` 一直在，页面上"新增体检记录"点了不会落库。已改回 POST（入参 `CreateHealthRecordRequest` 与后端逐字段一致），并同步两条测试断言。
- **池口径归真（重要）**：`_bound()` 原来只看归一化路径、不看方法 —— 一条 `DELETE mobile-tasks/${id}` 会把同路径的 GET/PUT 一起判成已绑；rd `/patents` 这类"前端只有 GET 列表、没有 POST 创建"的写端点同样被掩盖。现要求 **verb 一致**（refs 里本来就记了 verb）。归真后 v106：**P1 65**（v105 的 60 + 新暴露 5 条：qms `POST /defect-records`、rd `POST /patents|/material-tests|/change-requests|/research-costs`）、P2 18、下线候选 554、候选 637、P0 0（ehs 那条修复后即时消化）。这不是新增缺口，是原先被"方法无关绑定"少报的缺口。

**qms 缺陷记录上报接线（2026-12-08）**：`POST /defect-records`（`report_defect`）接进检验单详情页。
- 该端点与 `/checks/{id}/submit`（`submit_result`）语义不同：submit 是一次性提交数量 + 全部结果项并把状态推到 `pending_audit`；`report_defect` 是检验过程中追加单条不合格项、**不改状态**（SQL 直接把 `is_qualified` 置 false）。前端此前只读 `/checks/{id}/results`，没有逐条上报入口。
- 实现：`api/qms/inspection.ts` 加 `reportDefect`（入参 `ReportDefectRequestBackend{inspection_id 必填, item_name, standard_value?, measured_value?, remark?}`）；详情页结果 tab 加「上报缺陷」按钮（终态 `completed` 隐藏）+ 对话框（项目名称必填）+ Snackbar，提交后重拉结果列表。
- 已知遗留：同页 `handleAction` 仍是空函数（`// 实际项目应调用审批 API；此处仅占位`），FSM 六个按钮点了无反应；`api/qms/inspection.ts` 的 `approveInspection`/`rejectInspection` 还调 POST 不带 body，而后端 `ApprovalRequest` 要求 `operator`（签名是必填）—— 这两处要一起改，列为下一批的 qms 检验单 FSM 接线。

v107 池 P1 65 → 64。

**qms 检验单 FSM 接线（2026-12-08）**：`QmsInspectionDetailPage` 的 `handleAction` 原来是空函数（`// 实际项目应调用审批 API；此处仅占位`），FSM 六个按钮点了全无反应。现按 `svc/qms/src/shared/fsm.rs` 的 INSPECTION 表逐条接：

| FSM 转换 | 端点 | 对话框字段 |
|---|---|---|
| `pending → in_progress` | `POST /checks/{id}/assign`（`assign_inspection` 内部校验 can_transition 并置 in_progress） | 检验员（必填） |
| `rejected → in_progress` | `POST /checks/{id}/rework` | 审批意见 |
| `in_progress → pending_audit` | `POST /checks/{id}/submit` | 合格数量 / 不合格数量 / 检验员；前端先拦「两者之和 ≤ 检验数量」（后端同样校验） |
| `pending_audit → completed` | `POST /checks/{id}/approve` | 审批意见 |
| `pending_audit → rejected` | `POST /checks/{id}/reject` | 审批意见 |

- `operator` 取 `useAuth().user.username`（`authStore` 已废弃，不能再新增使用）。
- 同时修掉 `approveInspection`/`rejectInspection` 的签名缺陷：原来调 `POST /checks/{id}/approve|reject` **不带 body**，而后端 body 是 `ApprovalRequest{operator, comment?}` 且 `operator` 必填（`String` 非 `Option`），这样调必被 422 拒 —— 已补 `ApprovalRequestBackend` 入参。
- **口径洞察（重要）**：这类缺陷池扫不出来 —— `_bound` 认的是「前端 api 层有没有这个路径+方法的调用」，api 层方法一直存在，缺的是页面把方法接到按钮上。v108 池 P1 仍 64（本批不计入池变化）。所以「api 有、页面是空函数」需要另一套扫描（可作下一步门禁：扫 `onClick: () => {}` 与 `void targetStatus` 这类空实现），不能只靠绑定池。

**口径修正（同一批）**：#636 在 ehs 引入 `*_alias` 后缀的「别名挂载包装」，池脚本原先只认 `_doc_`/`_alias_` 前缀，导致 10 条真挂载别名被误判成「下线候选」（删了前端/契约路径立刻 404）。已把 `*_alias` 纳入占位/别名判定，占位/别名回到 100、下线候选回到 511。

**本轮未做**：没删任何端点；cash-flow/generate 的方法层已接，独立页面（法定现金流量表）尚未建。


## B 类整改记录（2026-12-08）

整改过程中核实出两个真实问题 —— 这一组不是「前端没接」，而是**这条链路本身不成立**：

1. **认证分支漏判**：`auth_middleware` 用 `path.starts_with("/api/internal/")` 判内部端点，但 LIMS/QMS/EHS 的集成路由注册为
   `/api/internal/<svc>/...`，又被 `nest("/api/lims")` 包了一层，实际路径是 `/api/lims/api/internal/lims/...`，
   不匹配 → 掉进 JWT 分支（调用方只带 `X-Internal-Token` 时 401）。
   修为 `is_internal_path()`：`contains("/api/internal/")` 或 `starts_with("/internal/")`；补 3 条单测，
   含 `/api/internalized/report` 这种形近但不命中的反例。
2. **调用路径缺服务前缀**：`svc/integration/src/qms_lims_ehs.rs` 拼 `{base}/api/internal/lims/...`，而服务端实际路径含 `/api/lims`，
   直连 404；`deploy/docker/traefik/dynamic.yml` 只有 `PathPrefix('/api/lims'|'/api/qms'|'/api/ehs')`，
   没有 `/api/internal/*` 规则，走网关同样 404。新增 `svc_base()`：`*_SERVICE_URL` 无论带不带 `/api/<svc>` 都规范成带前缀，10 处调用路径随之正确。

**未验证**：没有起 lims/qms/ehs + integration 做端到端（需 4 个服务 + `INTERNAL_API_TOKEN` + 库）。
剩余待确认项：LIMS 集成 handler 依赖 `RlsTxnCell` 注入，无租户上下文时是否可用未实测，需在有环境时跑一次真实集成调用。

**空实现处理器门禁落地（2026-12-08）**：上一条「口径洞察」里提的「api 有、页面空函数需要另一套扫描」已做成门禁：

- 新脚本 `scripts/ci/check-empty-handlers.mjs`，四条规则（`onXxx={ () => {} }` / `onXxx: () => {}` / `const handleXxx = () => {}` / `=> { void a; void b; }`），
  基线 `scripts/ci/empty-handlers-baseline.json` 42 条，CI 挂 `frontend-gate` job（原 `frontend-lint`，2026-12-10 合并）末尾，`--gate` 只降不升，`--selftest` 8 条样例自检通过。
- 首批修掉模板级 4 条（影响 27 个使用方）：`FormPageTemplate` 的「编辑」按钮与 error/success 关闭按钮、
  `SettingsPageTemplate` 的 success 关闭按钮，原来都是空 `onClick`。修法是新增可选 `onEdit` / `onDismissAlert`，
  **不传就不渲染**（`mode`、`error`、`success` 都是受控 prop，模板自己切不了态也清不了提示），避免把死按钮换成另一个假按钮。
- 存量分类与处置写进 `docs/design/empty-handler-audit.md`：tms 6 条是 FSM 表超前于后端端点（需产品定「补端点 or 收敛 FSM 表」），
  qms APQP/8D 端点齐可参照检验单方式接线，rd 7 条多为 api 方法已在、页面动作未接。

**池口径归真②：`/api/internal/*` 一律豁免（2026-12-08，v110）**：v109 的 P1 里混进了 5 条服务间内部端点 —— lims `POST /api/lims/api/internal/lims/samples|tasks/integration`、qms `POST /api/qms/api/internal/qms/actions/integration` 与 `inspections/{no}/result`、unified-core `POST /internal/usage/collect`。核实结论：

- 前四条路由按 `/api/internal/<svc>/...` 注册，又被 `nest("/api/<svc>")` 包一层，实际路径是 `/api/<svc>/api/internal/<svc>/...`；豁免表原先只登记了理论路径（`POST /api/internal/qms/...`），匹配不上。
- 消费方是服务而不是浏览器：`svc/integration/src/qms_lims_ehs.rs`、`scripts/dev/collect-usage-daily.sh`（每日采集）、`scripts/dev/domain-probe.sh`。
- `apps/web/src` 对 `api/internal` 零引用（全仓 grep 证据）。

修法是在豁免表 `contains` 增加 `/api/internal/`（并给 `POST /internal/usage/collect` 单列 extra_path）：这是按语义归类（internal 前缀本就是服务间契约），不是为消数字放宽路径匹配。归真结果：**P1 64 → 59**、非前端绑定 45 → 53、下线候选 554 → 551。剩余 P1 分布：unified-core 16、gis 14（已定性待产品）、integration 8、rd 8、erp 5、其余 6。

**APQP 项目详情页 FSM 接线（2026-12-08，v111）**：`QmsApqpProjectDetailPage` 的 `handleAction = (targetStatus, requiresApproval) => { void … }` 是空实现，`FSMActionButtons` 的 apqp 表挂了 8 个转换按钮，点了全无反应。后端四个写端点语义不同，不能一律走 transition：

| FSM 转换 | 端点 | 说明 |
|---|---|---|
| `planning → in_design`、`in_design → in_pilot` | `POST /apqp/projects/{id}/transition`（body `{target_status, operator, comment?}`） | 任意目标状态 |
| `in_pilot → in_production`（requires_approval） | `POST /apqp/projects/{id}/approve`（body `{operator, comment?}`） | handler 固定写 in_production，不接受 target_status |
| `in_production → completed`（requires_approval） | `POST /apqp/projects/{id}/complete` | 同上 |
| 各非终态 → `cancelled` | `POST /apqp/projects/{id}/cancel` | 同上 |

- `api/qms/apqp.ts` 补 `approveApqpProject` / `completeApqpProject` / `cancelApqpProject`（`transitionApqpStatus` 原有）。
- 页面统一先弹「审批意见」对话框，再按目标状态分派；`operator` 取 `useAuth().user.username`；成功后 `setReloadKey` 触发整页重拉 + Snackbar。
- 测试补 `vi.mock('@/hooks/useAuth')`（组件现在依赖它）。
- 空实现门禁基线 42 → 41（`void-param-stub` 9 → 8）。池不变（APQP 端点本不在池内）。

**未接、列入下一批的重大发现：integration 的「连接管理」整页是假实现**。核实链路：

1. `api/integration/connection.ts` 自述 `@deprecated 无页面消费（预埋），后端 integration 服务未提供对应路由`，实际调 `/erp/connections`、`/erp/connections/{id}`、`/erp/connections/{id}/…`、`/erp/connections/test` —— `svc/integration` 里**根本没有** `/erp/connections`（只有 `/erp/mappings` 的 GET/POST）。
2. 真实路由是 `/api/integration/external-erp/connections…`（`svc/integration/src/external_erp.rs::create_routes`，已 nest 到 `/external-erp`，表 `integration.erp_connections`）。
3. `IntegrationConnectionsPage` 的 `apiAdapter` 是硬编码假数据：`list: { data: [], total: 0 }`（注释「占位实现」）、`create` 生成 `conn-${Date.now()}` 本地对象、`update`/`delete` 只弹通知，`handleTest` 注释「测试连接占位调用（原页面同样为空实现）」。
4. `schemas/integration/connection.tsx` 的字段（`sync_frequency` / `success_count` / `error_count` / `description`）后端一个都没有；真实字段是 `name/type/api_url/api_version/app_key/app_secret/sync_direction/sync_mode/sync_interval/status/isactive/last_sync_at`。
5. 池里 external-erp 共 21 条：8 条 P1（`toggle`、`sync/{entity}`、`company-mappings` 写、`mappings/{entity}/{mapping_id}` 写、`mappings/{entity}/batch`）+ 12 条下线候选 + 1 条占位，**全部零调用**，因为前端连 base 路径都是错的。

处置建议：这一块不是「漏接一行」而是**整页虚构**，需要一步到位的重建 —— 改 base 到 `/external-erp`、按真实字段重写 schema（`app_secret` 不进列表列）、adapter 真调 api、补 toggle/同步/公司映射/实体映射四块 UI。工作量约半个页面工程，单独一批做，不要拆碎了接。

**处置结果（2026-12-08，v112）—— 连接管理部分已重建，映射区块留待下一批**：

- `api/integration/connection.ts` base 改为 `/external-erp/connections`，补 `toggleConnection(id, enabled)`（`PUT …/{id}/toggle`）与 `syncEntity(entity, {connection_id?, direction?})`（`POST /external-erp/sync/{entity}`）；测试连接走真实的 `/external-erp/connections/test`。
- `ErpConnection` 类型按 `ErpConnectionResponse` 重写：加 `tenant_id` / `secret_masked`，去掉响应里不存在的 `app_secret`；`type` / `status` 由窄枚举放宽为 string（后端是自由文本列，status 实际只有 `active` / `inactive`，见 `svc/integration/src/erp_status.rs::DB_VALUES`）。
- `schemas/integration/connection.tsx` 全量重写字段：`name / type / api_url / api_version / app_key / app_secret / secret_masked / sync_direction / sync_mode / sync_interval / status / isactive / last_sync_at`，表单分成「基本信息 / 认证信息 / 同步配置 / 状态与开关」四段；`app_secret` 只写不读（编辑留空表示不改），列表只显示掩码。
- `IntegrationConnectionsPage` 删掉假 adapter（原来 `list` 返回 `{data:[], total:0}`、`create` 生成 `conn-${Date.now()}`、`update/delete` 只弹通知），改为真调 api 并在写操作后 invalidate 查询；行操作补「启停」（toggle）与「立即同步」（Dialog 选实体 customers/suppliers/orders/inventory/employees）。
- 池：P1 59 → **57**（`toggle` 与 `sync/{entity}` 转为已绑）；`POST /connections` 从占位转为绑定（占位/别名 63 → 62）；候选 628 → 625，下线候选 551 → 550。external-erp 剩余 6 条 P1 全是映射 CRUD（company-mappings 增删改、entity mappings 改删、batch），需要一个映射管理表格区块，下一批做。

**处置结果续（2026-12-08，v113）—— 映射 CRUD 全部接完，external-erp P1 归零**：

- 新增 `api/integration/externalErpMappings.ts`：company-mappings 的 list/create/update/delete + `mappings/{entity}` 的 list/create/update/delete + `mappings/{entity}/batch`（body `{items: [...]}`）。刻意与 `api/integration/mapping.ts`（走 `/erp/mappings` 的通用字段映射、由 `IntegrationMappingsPage` 使用）分开，两套映射语义不同。
- 新增 `IntegrationErpMappingsDialog`：从连接列表行操作「映射」打开，Company Mappings / Entity Mappings 两个 Tab；实体 Tab 带 customers/suppliers/orders/inventory/employees 选择器；表格 + 内联新增/编辑表单（本地编码/名称 ↔ 外部编码/名称），行内删除带确认。读写全走真 api，保存后重载。
- 池 v113：P1 57 → **51**（integration 6 条 P1 清零）、候选 618、下线候选 549、占位/别名 62、P0 0。external-erp 现在的残余全是「下线候选」的 GET/导出/日志/auto-match/cancel 类端点（无前端入口，按需再议）。
- P1 分布（v113）：unified-core 16、gis 14、rd 8、erp 5、communication 2、ai/analytics/hrm/mes/mobile/scm 各 1。

### 8D 详情页 FSM 接线（2026-12-08，v114）

`QmsEightDDetailPage` 的 `handleAction = (targetStatus, requiresApproval) => { void …; void … }` —— 点击 8 个阶段按钮没有任何反应。核实出的问题不止这一处：

1. **三个审批端点缺 body**：`approveEightd` / `closeEightdApproval` / `cancelEightd` 发空 body，但后端签名是 `EightDApprovalRequest { operator: String, comment: Option<String> }`，`operator` 必填 → serde 反序列化失败直接 400。与 #670 的 approve/reject 缺 body 是同一类缺陷（重演）。
2. **按钮文案整体错位**：8D 的 8 个按钮复用了 `fsm_action_buttons.k30–k40`，实际取值是「计算 / 验证 / 重新计算 / 采纳 / 替代 / (审批) / 分配」——与 8D 阶段毫无关系，所以从 UI 上根本看不出按钮该干什么。
3. **`initiated → in_progress` 后端无端点**：`d1-team` 要求当前状态已是 `in_progress`，8D 没有「开始处理」类端点，这个按钮永远点不动。

修法：
- api 三个审批方法补 `EightDApprovalPayload { operator, comment? }`；
- `handleAction` 改为打开统一确认 Dialog（阶段内容 / 审批意见二选一 label），按 targetStatus 分派：`containment→d3`、`root_cause→d4`、`permanent_action→d5`、`verified→approve`（后端同时置 `d6_verified_at`）、`closed→close-approval`、`cancelled→cancel`；成功 `setReloadKey` 重载 + Snackbar；
- FSM 表 `eight_d` 删掉 `initiated → in_progress`，只留「取消」；
- 8 个按钮文案改成真实语义（提交临时遏制措施 / 提交根因分析 / 提交永久对策 / 验证有效性 / 结案），测试同步；
- 空实现基线 41 → 40。

### 发票类型码值（他人跟进，本批不动）

`main` 上 `tsc` 曾因 `SalesInvoice.invoice_type`（`'tax' | '普通发票' | '专用发票'`）与
`FinanceInvoicePage` 的码值入参不兼容而红灯，#692 已用「码值 + 老中文值」的兼容 union 收口；
CRM 客户详情页的两个选择器仍以中文作 value。为避免与在途改动冲突，本批不碰这块，只在文档留档：
`initiated → in_progress` 类似地属于「前端有、后端无」的按钮，其余发票 options 收敛由 #692 线继续。

### 「按钮弹成功、库里没变」这一类（2026-12-08，v115）

池只比对 API 层是否引用，看不到「页面写了 onClick 但里面只 pushToast」这种假动作，这几处是顺着 edges 人工核出来的：

- **MES 工单页四个状态按钮**（`MesWorkOrderPage`）：开工 / 暂停 / 完成 / 恢复 全部是 `onClick={() => pushToast('success', …)}`，后端 `/work-orders/{id}/{start|pause|complete|resume}` 与前端 `mesApi.workOrders` 都齐全，就是没接。已改为 `transitionMutation`（按 action 分派四个方法，成功后 invalidate + 成功 toast，失败 toast 带后端消息），并给 `api/mes/productionOrder.ts` 补上缺失的 `pause` / `resume`（后端 `production_order.rs` 有，前端一直没写）。
- **通知归档页「恢复」**（`NotificationArchivePage`）：行操作只 `success('恢复成功：xxx')`，没有调接口。已补 `api/notification/index.ts` 的 `archiveNotification` / `unarchiveNotification`，页面改为 mutation → 成功后 invalidate。
- 池：P1 51 → **49**（`PUT /api/mes/orders/{id}/resume`、`POST /notification/notifications/{id}/unarchive` 转绑定），候选 616、P0 0。

其余零星 P1 目前都是「前端没有对应页面」：erp `company-settings`（3 条，系统设置页无此区块）、erp 合并内部往来 `confirm`/`dispute`（2 条，无页面）、ai `admin/faqs` DELETE（无 FAQ 管理页）、mobile `approvals/delegations/{id}` DELETE（无委托页）、analytics `drilldown/drill-down`（疑似页内联动接口）、scm `replenishment-snapshots`（疑似定时/后台生成）、hrm `payroll-details` POST（薪资明细无新建入口）。这些要么建页、要么定性为内部调用，等下一步按主题成批处理。

### RD 专利页（建页，2026-12-08，v116）

RD 的 `patents` 只有 GET（`readOps2.ts` 里登记三条读路由），`POST /patents`、`PUT/DELETE /patents/{id}` 三个写端点前端一直没接，页面也不存在。本批补一个完整的专利台账页：

- `api/rd/patent.ts`：list（解包 `{patents, total}`）/ get / create / update / delete / by-project。
- `schemas/rd/patent.ts`：字段对齐 `rs.patents`（name、patent_number、type、status、application_date、grant_date、inventors、assignee、abstract、description、project_id），status 用下拉 + Chip 渲染。
- `components/rd/RsPatentListPage.tsx`：CrudPage + schema，路由 `/rd/patent`（`RD_PATHS.patent`），导航项 `rd-patent`（group master，权限 `rd:patent:read`，权限码在 `20261204192000_rd_scope_write_permissions.sql` 已注册）。
- 两处请求体整形（后端类型严格，不整形会插入失败）：
  - `inventors` 库列是 JSONB 数组（`Vec<String>`），表单里是逗号分隔文本 → 提交前 split；
  - `created_by` 库列是 `uuid`（handler 里写死 `$13::uuid`）→ 取当前用户 `user.id`，传用户名必然失败。
- 池：P1 49 → **46**（三条 patents 写端点转绑定），候选 612。

rd 剩余 5 条 P1：`POST /material-tests`、`POST /change-requests`、research-costs 的 POST/PUT/DELETE —— 都是同类「只有 GET、没有页面」的缺口，按同一套（api + schema + 页 + 路由 + 菜单）继续补。

### RD 研发费用页（建页，2026-12-08，v117）

`research-costs` 同理：前端只有两条 GET（`readOps.ts` 的 by-project、`readOps2.ts` 的列表），`POST /research-costs`、`PUT/DELETE /research-costs/{id}` 三条写端点从未接，页面不存在。

- `api/rd/researchCost.ts`：list（解包 `{costs,total}`）/ get / create / update / delete / by-project。
- `schemas/rd/researchCost.ts`：字段对齐 `rs.research_costs`，category / currency / payment_method / status 走下拉，status 用 Chip。
- `components/rd/RsResearchCostListPage.tsx`：路由 `/rd/research-cost`，导航 `rd-research-cost`（order 10），权限 `rd:research_cost:read`。
- 后端行为配合点（不配合会静默出错）：
  - `cost_date` 只接受 RFC3339（`DateTime::parse_from_rfc3339`），传纯 `YYYY-MM-DD` 会被静默丢弃 → create 落 NOW()、update 保留旧值。schema 用 `valueFormat: 'iso-datetime'`，adapter 再补一次 `T00:00:00Z` 兜底；
  - `created_by` 是 uuid 列 → 传 `user.id`；
  - `status` 在 create 里写死 `pending`，只有 update 能改（表单里新增不提交 status）。
- 池：P1 46 → **43**，候选 608。

rd 只剩 2 条 P1：`POST /material-tests`、`POST /change-requests`。

### RD 材料试验 + 变更请求页（建页，2026-12-08，v118），rd P1 归零

rd 最后两条 P1 一次收掉：

- `POST /material-tests`：前端只有 GET（列表 / 按项目 / 详情），没有写入口；实验详情页也没有材料试验区块。
  新建 `api/rd/materialTest.ts` + `schemas/rd/materialTest.ts` + `RsMaterialTestListPage`，路由 `/rd/material-test`，
  导航 `rd-material-test`（权限 `rd:material:read`，权限码已存在）。
  后端配合点：`tested_by` 是 uuid（`$9::uuid`）且拒绝空串 → 取 `user.id`；`test_results` 是 JSONB（`serde_json::Value`）
  → 表单填 JSON 文本，adapter 解析成对象，非法 JSON 直接抛错，不静默提交字符串。
- `POST /change-requests`：前端只有详情 / 流转 / 建变更单三个调用，列表与新增页都没有。
  补 `changeRequestApi` 的 list / create / update / delete，新建 `schemas/rd/changeRequest.ts` + `RsChangeRequestListPage`，
  路由 `/rd/change-request`，导航 `rd-change-request`（权限 `rd:change:read`）。
  `status` 设为只读展示：后端改状态只认 `/transition`（body `{to}`），表单里放开就成了假编辑；`tenant_id` 由后端从 claims 取。

同时修掉前两批（#700 / #703）留下的真缺陷：

- `renderCell` 写成单参数 `(row) =>` 时，`toColumnDef` 会按「单元格值」语义调用（`fnLength === 1` 分支只传 value），
  回调里 `row.status` / `row.currency` 取到 undefined → Chip 列在真实环境渲染成空白。
  四个新 schema（patent / researchCost / materialTest / changeRequest）的 renderCell 统一改成 `(row, _index) =>`，
  与 `schemas/pm/project.ts` 既有写法一致。
- 测试环境里 `@/schema-dsl` 的 `getColumns` 被全局 mock 成 `() => []`（`src/__tests__/setup-mocks.ts:1514`），
  所以页面测试看不到 renderCell 效果，只能断言标题与纯文本列——Chip 列的空渲染问题靠读代码修，不能靠测试发现。

池：P1 43 → **41**（rd 两条转绑定）、候选 606；rd 服务 P1 清零。

### ERP 公司参数 + 财务内部交易页（建页，2026-12-08，v119），erp P1 归零

erp 最后 5 条 P1 分属两个「后端有、前端完全没入口」的层面：

- `/erp/system/company-settings`（列表 / 批量保存 / 单键读写删，共 5 路由）：前端只有平台层
  `admin/SystemSettingsPage` 走 `/system/settings`，公司作用域这一层全仓零引用。
  新建 `api/erp/companySettings.ts` + `components/erp/ErpCompanySettingsPage.tsx`，
  路由 `/erp/company-settings`、导航 `erp-company-settings`（权限 `erp:system_settings:read`，写操作 `…:update`，
  与后端 `FinanceRead` / `FinanceWrite` 对应层）。
  后端配合点：`source` 三态 `company`（本司覆盖，可写）/ `master` / `platform`（只读），只对 `company` 行展示删除覆盖；
  每次写入后端都过 `require_company_context`，缺公司上下文 400 fail-closed —— 前端不伪造上下文，依赖后端按用户默认公司兜底。
- `/erp/consolidation/internal-transactions/{id}/confirm|dispute`：`api/consolidation/index.ts` 早有查询函数但无人使用，
  两条写端点前端从未接通。新建 `InternalTransactionsPage`（路由 `/finance/consolidation/internal-transactions`，
  导航可见、order 5）。
  后端配合点：confirm 无 body、权限 `erp:consolidation-ledger:approve`，已 `eliminated` 的记录会被 conflict 拒 → 前端对该状态锁按钮；
  dispute 必填 `reason`（1–1000 字）、权限 `erp:consolidation-ledger:write`，用 Dialog 收集后提交，不在按钮上静默补默认理由。
  两个写按钮按权限码显隐（`useOptionalPermission`，无缓存时放行，不影响测试与首屏）。

测试基建盲区补记：`@/components/common` 的 `PageContainer` 在 `setup-mocks.ts:1441` 被 mock 成只渲染 children，
页面测试拿不到页头标题（对硬编码 title 也不渲染），因此新页测试只断言行数据、来源徽章与工具按钮/写操作调用。

池：P1 41 → **36**、候选 599；erp 服务 P1 清零。剩余 P1 分布：unified-core 16、gis 14、ai/analytics/communication/hrm/mobile/scm 各 1。

### AI Copilot FAQ 管理页（建页，2026-12-08，v120）

`/dsh/copilot/admin/faqs` 四条（GET 列表 / POST 新建 / PUT 部分更新 / DELETE 软删）后端齐全、权限统一 `ai:admin`，
前端零入口。注意这里同时暴露一个**池口径失真点**：`api/ai/readOps2.ts` 里有个 v74 占位 `listAdminFaqs`（GET 字符串在），
池据此把该 GET 判成「已绑定」，但全仓没有任何页面调用它 —— 属于「字符串在、界面无」的假绑定。
本次两件事一起做：建真页 + 删占位函数，避免占位继续掩盖缺口。

- 新增 `api/ai/adminFaq.ts`（`remove` 按 204 处理，不读 body）、`schemas/ai/adminFaq.ts`、`components/ai/CopilotFaqAdminPage.tsx`
  （CrudPage + 真 adapter：keywords JSONB ↔ 逗号文本；新建不提交 status，后端写死 active）。
- 路由 `/ai/copilot-faq`（`template: list`、group business）、导航 `ai-copilotFaq`（order 6、`ai:admin`）。
- 池：P1 36 → **35**，候选 599 → 597。ai 服务 P1 清零。

### SCM 补货建议快照（补按钮，2026-12-08，v121）

`POST /dashboard/replenishment-snapshots`（`scm:dashboard:write`）按最新库存快照重算当日 `draft` 补货建议，
幂等（先删当日 draft 再插入），返回 `{generated}`。前端此前只有 KPI / 概览 / 供应商绩效等只读接口，没有生成入口。

- `api/scm/supplyChainDashboard.ts` 加 `generateReplenishmentSnapshots`。
- 概览页 quickActions 加「生成补货建议快照」（权限码控制显隐），成功后按 `{{count}}` 提示条数并 invalidate 概览查询。
- 既有 `DashboardPage.test.tsx` 只 mock 了 `useQuery`，补 `useMutation` / `useQueryClient` / 新 api 命名导出，
  并新增一条用例断言按钮真的打到该端点。
- 池：P1 35 → **34**，候选 596。scm 服务 P1 清零。

**口径风险（待后续决策）**：`api/*/readOps2.ts` 这类「v74 占位文件」只写了 URL 但无页面调用，池会把相应端点判成已绑。
本次已清掉一条（ai FAQ GET）。全仓还有若干类似占位（见 `docs/developer/api-contract-audit-20261126.md`），
建议后续给池加一条「api 函数无 import 引用即视为未绑」的判定，但那会让 P1 数字大幅反弹，需要单独评估后再动。

### HRM 工资明细页 + 修「请求体形状不对」的真缺陷（2026-12-08，v122）

`POST /payroll-details`（`hrm:write`）前端零入口，`GET /payroll-details` 虽在池里算「下线候选」，
但前端只有一个类型对不上、也没有页面用它。两处真缺陷一起修：

1. **后端请求体语义错**：`create_payroll_detail` 直接 `Json<PayrollDetail>` 反序列化，
   `PayrollDetail` 含 `id` / `created_at` 且都不是 Option —— 客户端必须伪造这两个字段才能过 serde，
   而 handler 又会忽略 `id`（自己生成）并用 SQL `NOW()` 覆盖 `created_at`。
   新增 `CreatePayrollDetailRequest{payroll_item_id,item_type,category,description,amount}`，只收业务字段。
   `cargo check -p topems-hrm` 22s 通过。
2. **前端类型错**：`api/hrm/types.ts` 里 `PayrollDetail` 写成 `payrollitem_id / item_name / is_deduction / is_tax`，
   与后端 `payroll_item_id / item_type / category / description / amount` 完全不一致 —— 即使接入也拿不到值。
   按后端结构重写，并补 `CreatePayrollDetailRequest`。

- 新增 `api/hrm/payroll.ts` 的 `payrollDetailApi`（list / create，`api/hrm/index.ts` 导出）。
- 新增 `schemas/hrm/payrollDetail.ts` + `components/hrm/HrmPayrollDetailPage.tsx`，路由 `/hrm/payroll-details`，
  导航 `hrm-payroll-details`（order 5、`hrm:payroll:read`）。
- 页面 `actions={['create']}`：后端只有 GET / POST，编辑与删除按钮会是假按钮，一律不开放。
- 池：P1 34 → **33**，候选 596 → 594（GET 也从「下线候选」转为绑定）。hrm 服务 P1 清零。

### BI 下钻路径执行台 + 清掉 `visualization.ts` 占位（2026-12-08，v123）

`POST /drilldown/drill-down`（`analytics:viz:write`）在池里一直是 P1：前端只有 `api/bi/visualization.ts`
里那批 v74 占位函数（`rollUp` / `createDrilldownPath` 等），整份文件无人 import —— 于是 `GET /drilldown/path`
和 `POST /roll-up` 因「字符串在」被判已绑，唯独 drill-down 没有对应函数才留成 P1。典型的池口径失真。

- 新增 `api/bi/drilldown.ts`：`listPaths`（`GET /drilldown/path`）、`drillDown`（`POST /drilldown/drill-down`）、
  `rollUp`（`POST /drilldown/roll-up`）。响应形状按 analytics 服务真值声明 `{success,message,data}`，
  `apiClient.bi` 泛型返回 `ApiResponse<T>` 与之不同构，故按 `unknown` 断言收口，不伪造 `data` 字段。
- 新增 `components/bi/DrilldownPathPage.tsx`（`/bi/drilldown`，权限 `bi:drilldown:read`，执行按钮按 `analytics:viz:write` 显隐）：
  - 路径列表展示层级链（`levels` 是 JSON 数组，元素可能是字符串或对象，取 `name/dimension/field/label`）；
  - 下钻 / 上卷同一个 Dialog：当前层级、下钻维度、下钻值（可选）、过滤条件（JSON，可选）；
  - **前端先做层级校验**：后端 `next_level >= levels.length` 会直接报 `Already at the lowest drill level`（HTTP 500 体），
    所以 `current_level + 1 >= levels.length` 在本地就拦下，单层路径的下钻按钮直接禁用，不把必然失败的请求打出去；
  - 过滤条件非法 JSON / 非对象在本地拦下，不静默把字符串提交成 `filters`。
- 路由与导航：`BI_PATHS.drilldown = '/bi/drilldown'`，`biDrilldownRoute`（template `list`、group `analytics`），
  导航 `bi-drilldown`（order 8）。
- 桩件行为差异备注：测试替身 `useMutation` 会把 mutationFn 的错误再抛一次，页面统一 `Promise.resolve(mutate(...)).catch()` 吞掉，
  失败提示仍由 `onError` → 对话框内 Alert 承担，不吞用户可见反馈。
- 池：P1 33 → **32**，候选 594 → 593。analytics 服务 P1 清零。

### Mobile 审批委托页 + 隔离死文件假绑定（2026-12-08，v124）

`DELETE /approvals/delegations/{id}` 一直是 P1，根因是一份**死文件**：`api/mobile/approvalEnhanced.ts`
里写了 templates / history / cc / approvers / batch / escalate / delegations / stats 十来个端点，
但整份文件**没有任何 import** —— 委托列表和新建在文件里有函数、没有调用点，`DELETE` / `PUT` 连函数都没写。

- 新增 `api/mobile/delegations.ts`（独立文件，**特意不 import `approvalEnhanced.ts`**）：list / create / update / remove。
  `GET` 返回数组（非分页）、每条带后端算出的 `direction`；`DELETE` 是软删且仅限发起人本人；`PUT` 的 status 只接受 `revoked`。
- 新增 `components/mobile/MobileDelegationPage.tsx`（`/mobile/delegations`、导航 `mobile-delegations`）：
  状态筛选、方向 chip（我发起 / 受托给我）、生效区间与范围、撤回（PUT status=revoked）与删除（DELETE，二次确认）。
  **撤回与删除不合并**：后端 PUT 只接受 revoked，DELETE 才是软删，合并会做出一个语义错误的按钮。
  写操作只对「我发起 + 生效中」的行开放，与后端「只允许发起人本人」的约束对齐。
- 权限命名不一致（既有问题，记一笔）：后端注解是 `mobile:approvals:write`（复数），
  前端 `config/permissions.ts` 只有 `mobile:approval:write`（单数）。UI 用前端枚举控制显隐，后端仍是最终边界。
- 池：P1 32 → **31**；本批干净树上候选 591 / 下线 541，rebase 到含他人合并的 main 后重跑为候选 601 / 下线 551
  （占位/别名 62 → 52，属别人改动带来的口径内变化）。mobile 服务 P1 清零。

**遗留（需专项评估，本批不动）**：`api/mobile/approvalEnhanced.ts` 整份无人引用，其 URL 会让
templates / history / cc / approvers / batch / escalate / stats 等 10+ 端点被池判成「已绑定」。
删掉它等于让这些假绑定回归真相，P1 会明显反弹；不删则口径继续失真。与 `readOps2.ts` 类占位文件同一性质，
合并到「api 函数无 import 引用即视为未绑」的统一改造里一起做，不在单条功能里擅自删。

### IM 位置消息（发送 + 会话内展示）（2026-12-08，v125）

`POST /im/locations/message` 是 last 一条 communication P1：前端 `api/im/*` 完全没有位置消息，
聊天页也只有一个纯文本输入框。

- `api/im/index.ts` 补 `LocationMessage` / `SendLocationMessageRequest` 与两个方法：
  `listLocationMessages(chatId)`（`GET /im/locations/rooms/{chat_id}/messages`，返回 `{items}`）、
  `sendLocationMessage(payload)`（`POST /im/locations/message`，返回 `{message, geofence_alerts}`）。
  `apiClient.im` 前缀是 `/im`，所以路径写 `/locations/...` 才是后端全路径，不重复拼 `/im`。
- 新增 `components/im/LocationMessageDialog.tsx`：地点名 / 地址 / 备注 / 经纬度 + 「使用当前位置」（`navigator.geolocation`）。
  前端先做非空 + 范围校验（lat -90~90、lng -180~180），后端 `parse_coordinates` 只认
  `{lat,lng}` / `{lat,lon}` / `{latitude,longitude}`，非法值一律在本地拦下。
- `ChatPage` 接线：头部加「发送位置」，并新增位置消息查询（`GET /im/locations/rooms/{id}/messages`）。
  **位置消息落在独立表 `core_location_messages`**，不并进 `core_messages`，所以必须单独拉取并与文字消息
  按 `created_at` 混排渲染，否则发完就等于丢进黑洞；卡片附 OSM 链接（经纬度直接构造，不依赖地图 SDK）。
- 测试：`ChatPage` 补 mock 并新增「位置消息进时间线 + 地图链接」用例（10 passed）；
  新增 `LocationMessageDialog` 3 例（空坐标拦截、越界拦截、正常发送的参数形状）。
- 池：P1 31 → **30**；本地快照候选 605 / 下线 556，rebase 到含他人合并的 main 后为候选 614 / 下线 565（占位 46→36）。communication 服务 P1 清零，剩余 P1 只有 unified-core 16 + gis 14。

## v126 · unified-core 租户「开通 + 模块启停」（admin 模块 /admin/tenant）

**定性**：v125 时 unified-core 16 条 P1 中，`POST /tenant/onboard`、`POST /tenant/tenants/{tenant_id}/modules/{module_code}/activate`、`.../deactivate` 三条是真缺口（后端有完整实现与权限，前端零调用）。

**关键发现（避免重复造页）**：`admin` 模块**已有** `components/admin/TenantManagementPage.tsx`（路由 `/admin/tenant`，`ADMIN_PATHS.tenant`），走 `api/tenant` 旧别名（`/tenant/list`、`/tenant/create`…）。原计划新建 `TenantAdminPage`，核实后改为在既有页面补齐，因此**未新增任何页面/路由**。

**改动**
- `api/tenant/types.ts`：新增 `TenantModule`、`OnboardTenantRequest`、`OnboardTenantResponse`（字段与后端 `OnboardTenantRequest` 完全对齐：`name/code/tenant_type/plan/license_type/admin_username/admin_email/admin_password/default_department_name/default_department_description?`）。
- `api/tenant/index.ts`：新增 `onboardTenant`(POST `/tenant/onboard`)、`listTenantModules`(GET `/tenant/tenants/{id}/modules`，data 为数组)、`activateTenantModule` / `deactivateTenantModule`(POST，**无请求体**，路径带 tenant_id+module_code)。
- `components/admin/TenantManagementPage.tsx`：页头新增「开通租户」，Modal 内 `OnboardTenantForm`（名称/编码/类型/套餐/管理员用户名+邮箱+初始密码/默认部门，全部必填，前端先做非空校验）；列表操作列新增「模块」，Modal 列出该租户模块并支持逐模块开通/停用，写操作按 `admin:iam:tenant:write` 权限收敛。
- `zh|en admin.json`：补 26 个 `admin.tenant_management_page.*` 键。
- 测试：`components/__tests__/AdminTenantManagementPage.test.tsx` 补 4 个新 API mock + 2 条用例（onboard 提交载荷、模块列表加载与停用调用），4 passed。

**注意**
- 临时创建过的 `api/unified-core/tenantAdmin.ts` 已删除，避免多一个无人 import 的裸 URL 文件。
- 租户模块激活/停用后端无请求体，前端不再拼 `{}` body。
- unified-core 剩余 13 条另议：`/api/core/iam/auth/verify` 四方法（同路径四动词，疑兼容桩）、`POST /login-log/logs`（服务端内部记录）走非前端豁免评估；`company-scopes`、`login-log/logs/batch-delete`、`flow/monitor/instances/{id}/complete`（force_complete）、`business-tools` 权限四法 + `audit-logs/retention/policy` 需建 UI 或接既有页。

## v127 · 登录日志页 + 流程监控强制完成 + 两条豁免取证

**登录日志（`POST/GET/DELETE /login-log/*`）**
- 后端早已有完整 CRUD：`GET /login-log/logs`（分页 + username/status/user_id/ip_address/start_time(RFC3339)/end_time 过滤，返回 `{items,total,page,page_size}`）、`GET|DELETE /login-log/logs/{id}`、`POST /login-log/logs/batch-delete`（body `{ids}`）；整棵 audit 路由树由 `system:audit` 保护（`modules/audit/mod.rs:103`）。
- 前端此前对该前缀零调用，也没有任何页面。新建 `api/admin/loginLogs.ts`（list/get/remove/batchRemove）+ `components/admin/LoginLogPage.tsx`（`/admin/login-logs`，nav `admin-login-logs`，perm `system:audit`）：条件检索、分页、行详情、单条软删、多选批量删，全部带二次确认；时间入参按后端要求把 datetime-local 转成 RFC3339（`toISOString()`），非法值直接丢弃而不是发空串。
- `POST /login-log/logs`（record_login）**不进前端**：服务端登录流程内部直接调用 `record_login_event`（`modules/iam/auth.rs:128`），前端登录只调 `/iam/auth/login`。已登记进非前端豁免清单并附证据。
- 测试 4 例（列表渲染、筛选参数、单删、批量删）。

**流程监控强制完成（`POST /flow/monitor/instances/{id}/complete`）**
- 根因是**假绑定**：`api/workflow/monitor.ts` 早就有 `forceComplete`，但 `WorkflowMonitorPage` 从没有调用点（与 `api/mobile/approvalEnhanced.ts` 同类问题）。页面补 `强制完成` 行操作（reason 写入审计，二次确认提示不可撤销），成功后刷新 error/overdue 两个列表。
- 路径保持 `/force-complete`：后端**两条都注册**（`routes/flow.rs:818` A 套 `.../complete` 委托 `force_complete`，`:831` B 套 `.../force-complete` 委托 `force_complete_instance` → 同一 handler 逻辑），前端用 B 套不算假路径；A 套属同能力别名，不进"再调一次"的缺口。

**`/api/core/iam/auth/verify` 五方法豁免（取证）**
- handler 注释明确「供 API 网关 Traefik jwt-auth forwardAuth 调用，回写 X-Auth-* 透传头」（`modules/iam/auth.rs:1823-1830`），GET/POST/PUT/PATCH/DELETE 全部委托同一个 `verify_token`，无业务语义。消费方是网关中间件，不是浏览器。已按逐条证据登记豁免（不是放宽匹配）。

**池 v127**：候选 604、P1 21、下线候选 564、占位/别名 35、非前端豁免 58、P0 0。P1 余量：gis 14 + unified-core 7（company-scopes 1、flow complete 1、business-tools 权限四法+retention 5）。

## v128 · IAM 主体范围 + 业务工具权限整页（unified-core P1 清零）

**用户 ↔ 法人主体范围（`PUT /iam/users/{user_id}/company-scopes`）**
- 后端 GET/PUT 齐全（`modules/iam/company_scope.rs`）：GET 返回 `{user_id,tenant_id,scopes:[{company_id,company_code,company_name,access_level}]}`，PUT 全量替换、`scopes:[]` 清空；`access_level` 只认 `read/write/consolidate`，同一公司不可重复。
- 前端此前零调用。新增 `api/iam/companyScopes.ts` + `components/iam/CompanyScopeDialog.tsx`（挂在 `UserManagementPage` 行操作「主体范围」）：拉取现有范围与 HRM 公司档案（`companyApi.list`，公司来自 `hrm.companies`），可增删行、改级别；空范围时明确提示「fail-closed，该用户在主体端点会被拒」。保存前前端也校验级别枚举（后端同样会 400）。测试 3 例。

**业务工具权限（`/api/core/business-tools/*`）**
- 后端是完整管理面：`GET|PUT|DELETE /permissions/{tenant}/{user}`、`GET /permissions/tenant/{tenant}`、`POST|PUT|DELETE /permissions/bulk`、`POST /permissions/batch`（同构冗余）、`GET|POST /permissions/export|import`、`GET|PUT /audit-logs/retention/policy`、`POST /cleanup`、`GET /stats`。读门 `system:permission:read`，写门 `system:permission:write`；保留策略子组另用 `system:audit-log:read|write`。权限模型 = 租户角色 + 每工具 `max_permission(read/write/admin)` + `allowed_operations`。
- 前端此前零接入。新增 `api/admin/businessTools.ts` + `components/admin/BusinessToolPermissionPage.tsx`（`/admin/business-tools`，nav `admin-business-tools`，perm `system:permission:read`）：
  - 单条权限：tenant/user → GET 回显 → 角色/启用态/工具行（工具名、最高级别、允许操作 CSV）→ PUT 全量。
  - 批量：粘贴 JSON（兼容 `{permissions:[…]}` 导出格式与裸数组）、导入模式 create/update/upsert → `POST /permissions/import`；另有「批量新建」→ `POST /permissions/bulk`。
  - 保留策略：GET 回显（后端返回 `{policy:{…}}`，前端解包）、PUT 保存，保留天数/单次条数/间隔强制正整数（后端对 `retention_days=0` 直接 400）。
- **batch 与 bulk 的定性**：`permission_batch_api.rs` 与 `permission_api.rs` 的 bulk 请求体同构（`permissions:[PermissionRequest]`）、动作一致、权限门一致 —— 同一能力的第二套实现。前端只用 bulk，batch 三条（POST/PUT/DELETE）登记「等价形态」，没有为了消数字放宽任何匹配。
- 测试 3 例。

**池 v128**：候选 591、P1 **14**、P0 0、下线候选 557、占位/别名 36、等价形态（新增 4 条：business-tools batch 三动词 + flow monitor `.../complete`）、非前端豁免 58。**unified-core P1 已清零**，余下 14 条全在 gis。

## v129 · GIS 三页：空间数据 / 底图定义 / 空间分析（gis P1 14→4，总池 15→5）

**空间数据（`PUT|DELETE /geodata/{id}` + 顺带激活 list/get/create）**
- 后端 `svc/gis/src/modules/geodata.rs` 是一套完整 CRUD：`GET /geodata`（`{geodata,total}`）、`POST /geodata`（`CreateGeoData{name,data_type,format,geojson_data?,metadata?}`）、`GET|PUT|DELETE /geodata/{id}`（`UpdateGeoData{name,data_type,metadata?,status?}`）、`POST /geodata/upload`、`POST /geodata/{id}/convert`、`GET /geodata/{id}/features`。前端此前对该前缀**零调用**（只有 `api/client.ts` 一条 csrf 正则提到 geodata）。
- 新增 `api/gis/geodata.ts` + `components/gis/GeoDataPage.tsx`（`/gis/geodata`，nav `gis-geodata`，perm `gis:geodata:read`）：列表（名称/类型/格式/要素数/状态/时间）、新建（GeoJSON 文本域本地校验 JSON）、编辑（后端 PUT **不含** format/geojson，因此这两项在编辑态只读并明示）、详情（extent + GeoJSON 预览）、删除二次确认。测试 3 例。

**底图定义与图层（`POST /maps/create`、`PUT|DELETE /maps/{id}`、`POST /maps/{id}/layers`、`DELETE /maps/{id}/layers/{layer_id}`）**
- 这是 `gis.maps` + `gis.map_layers` 旧实体的管理面（`svc/gis/src/modules/map.rs`），`map_type/projection/bounds/center/zoom_level` 一应俱全；前端 `api/gis/map.ts` 全部走 `/factory-maps`（另一张表），所以 `/maps` 整组零调用。注意 `gis.pipelines.map_id` NOT NULL 指向 `gis.maps`，数据侧仍在用，因此补管理入口而不是退役。
- 新增 `api/gis/baseMaps.ts` + `components/gis/BaseMapPage.tsx`（`/gis/base-maps`，nav `gis-base-maps`，perm `gis:map:read`）：底图 CRUD（code 创建后只读、center/bounds 走 JSON 校验、zoom 数值校验）+ 图层弹窗（`{layers,total}` 加载、新增（layer_type/source_type/source_url/opacity 0~1/z_index/visible）、删除二次确认）。测试 3 例。

**空间分析（`POST /spatial/buffer|intersect|union`）**
- 后端 `svc/gis/src/modules/spatial.rs` 六个分析端点，本轮接三个：`BufferRequest{geometry,distance,unit?}`、`IntersectRequest{geometry1,geometry2}`、`UnionRequest{geometries[]}`，统一返回 `{result,execution_time_ms}`，结果落 `gis.spatial_analysis`。handler 运行时权限是 `GisPermission::All`，utoipa 声明 `gis:geodata:write`。
- 新增 `api/gis/spatial.ts` + `components/gis/SpatialAnalysisPage.tsx`（`/gis/spatial`，nav `gis-spatial-analysis`，perm `gis:geodata:read`）：三 Tab 切换，几何输入为 GeoJSON Geometry 文本（union 接受单 Geometry 或数组），本地校验 JSON/距离/单位，结果区展示 `execution_time_ms` 与格式化 JSON。测试 3 例。

**池 v129**：候选 508、P1 **5**（gis 4 + qms 1）、P0 0、下线候选 483、占位/别名 33、契约兜底桩 0、非前端豁免 58。gis 余下 4 条均有定性障碍，不在本批：
- `POST /locations/create`：`gis.locations` 旧实体，前端全部接 `gis.business_locations`（`api/gis/business.ts`）；`/locations` 组其余端点也零调用，需产品拍板「建页」或「退役保表」。
- `POST /devices/{id}/location`、`POST /sync/positions/batch`、`POST /sync/evidence/batch`：设备 GPS 与离线批上报通道，Web 只读轨迹；mobile `syncService` 未显式调用、后端 handler 仍带 `#[allow(dead_code)]`，需与移动端确认接入计划后才能定「通道」或「下线」。
- qms `PUT /api/qms/quality-tasks/{id}/status` 由并行会话合并引入，不属本轮范围。

## v130 · 地点库页（`/locations` 组激活，P1 5→4）

- 后端 `svc/gis/src/modules/location.rs` 是一套独立的「地点库」：`POST /locations/create`（`CreateLocation{name,code?,location_type,position,address?,description?,properties?}`）、`GET /locations`（`{locations,total}`）、`GET|PUT|DELETE /locations/{id}`、`POST /locations/search`（`{query,location_type?,bounds?}` → `{locations,total,query}`）、`POST /locations/nearby`、`POST /locations/route`。它与 `gis.business_locations`（`api/gis/business.ts`）**不是同一张表**：前者是厂区地点（建筑/车间/仓库/门岗 + 坐标），后者是业务地点（客户/供应商地址）。
- 新增 `api/gis/locations.ts` + `components/gis/GisLocationPage.tsx`（`/gis/locations`，nav `gis-locations`，perm `gis:read`）：关键字走 `POST /locations/search`、清空关键字回 `GET /locations`；新建/编辑（`code` 创建后只读，`position` 为 GeoJSON Point 文本、本地校验 JSON）、删除二次确认。测试 4 例。
- `nearby` / `route` 本轮未接（属 P2 能力，不在「未绑 P1」范围），留给后续按需接入，不在此处假装已覆盖。

## v131 · 设备位置记录入口（`POST /devices/{id}/location`，P1 4→3）

- 后端 `update_device_location`（`modules/device.rs`）向 `gis.device_location_records` 写一条位置记录，Web 端 `DeviceTrackPanel` 通过 `GET /devices/{id}/tracking` 读同一张表。此前设备页（`DevicePage`，`/gis/devices`）只有注册/编辑/删除，没有写位置记录的入口 —— 是「读轨迹有页面、写轨迹无入口」的单向缺口。
- `api/gis/devices.ts` 加 `recordLocation`（`DeviceLocationPayload{position,accuracy?,speed?,direction?,altitude?,battery_level?,signal_strength?}`）；`DevicePage` 行操作加「记录位置」（经度/纬度必填、其余可选，提交前把经纬度组装成 `{type:'Point',coordinates:[lng,lat]}`）。测试补 1 例（`DevicePage` 7 passed）。
- 定性说明：这是人工补录/校正点位，不是设备自动上报通道；设备自动上报走 `POST /devices/{device_code}/report`（另一条已在役）。

**池 v131**：候选 505、P1 **3**、P0 0、P2 20、下线候选 482、占位/别名 33、非前端豁免 58。**gis 侧 P1 已清零**，剩 3 条均非本轮可闭环：
- `POST /sync/positions/batch`、`POST /sync/evidence/batch`：离线批量上报通道（`modules/sync.rs`，handler 带 `#[allow(dead_code)]`）。`apps/mobile/src/services/syncService.ts` 目前只注册 attendance/task/approval 三类，没有 gis 位置/证据批量上报 —— 属设备端/移动端接入计划未落地，需与移动端确认后再定「接入」或「下线」，本轮不登记豁免（不给已绑口径造假）。
- `PUT /api/qms/quality-tasks/{id}/status`：由并行会话合入页面引入的下游缺口，不属本轮范围（`api/qms/readOps.ts` 是只写 URL 的死封装，`MobileQualityPage` 走的是 `/mobile/quality/tasks` 另一套路由）。

## v132 · 池口径归真：删除 36 个零引用 `readOps*` 死封装（P1 3→13，P0 0→1 已核为等价）

**背景**：`apps/web/src/api/*/readOps*.ts`（v74 时期"BIZ 接入候选"批量产物）只把 URL 写进对象、从不被任何页面 import，却被池当成「前端已绑定」。这类文件是「死文件假绑定」的根源，掩盖了真实未绑缺口。

**取证与删除**
- 对 38 个候选文件逐个提取 `export const` 名并全仓 grep：36 个的导出名**只出现在自己的定义行**（0 外部引用），另 2 个（`api/ai/dshEnhanced.ts`、`api/mobile/approvalEnhanced.ts`）经 `api/ai/index.ts` 的 `export *` 与 `api/mobile/index.ts` 的再导出被真实使用，保留。
- 删除后 `tsc --noEmit` 通过（无任何 import 断链）。

**归真后的池（v132）**
- 候选 505 → **604**（+99）、P1 3 → **13**、P2 20 → 23、下线候选 482 → 567、占位/别名 33 → 35。
- 新增 P0 1 条：`integration POST /api/integration/erp/connections`（前端被降级为 `weak`）。核实为**等价形态**：`handlers/erp_connections.rs` 与 `external_erp.rs` 两套 `create_connection` 写同一张 `integration.erp_connections`，INSERT 列与默认值逐字一致，前端只用 `/external-erp/connections`；区别仅鉴权码（`integration:erp_connections:write` vs `integration:external_erp:write`）。已登记等价形态表，登记后 P0 归零。

**P1 13 条（归真后的真实队列）**
- erp 2：`POST /erp/master-data/gateway/route`、`POST /erp/master-data/gateway/batch`（mdm_gateway_route/mdm_gateway_batch）
- gis 2：`POST /sync/positions/batch`、`POST /sync/evidence/batch`（设备端通道，待移动端接入计划）
- qms 1：`PUT /api/qms/quality-tasks/{id}/status`（他人并行引入）
- srm 1：`POST /supplier-contracts/{id}/terms`
- ticket 3：`POST /api/ticket/feedbacks`、`PUT|DELETE /feedbacks/{id}`
- unified-core 4：`POST /iam/users/{user_id}/positions`、`POST /iam/users/batch-positions`、`POST /iam/users/{id}/enable|disable`

这批删除让数字**变差**但更真实：此前 P1「3」之所以低，是因为 36 个死文件把 90+ 条端点误算成已绑。后续按上表逐批补。

## v133 · IAM 岗位分配与用户启停（unified-core P1 4→0，总池 13→9）

- 后端 `modules/iam/user_position.rs`：`GET|POST /iam/users/{user_id}/positions`（`{position_id}`，`ON CONFLICT (user_id,position_id) DO NOTHING` 幂等）、`POST /iam/users/batch-positions`（`{user_ids[],position_id}`）；读门 `iam:read`，写门 `admin:iam:write`。`modules/iam/user/status.rs`：`POST /iam/users/{id}/disable|enable`（无请求体）。**无解除分配端点** —— 因此页面只做追加，不假装支持移除。
- 新增 `api/iam/positions.ts`（`positionApi{list,userPositions,assign,batchAssign}`）、`api/iam/user.ts` 补 `disableUser/enableUser`。
- 新增 `components/iam/PositionDialog.tsx`（当前岗位表格 + 选择岗位追加）、`BatchPositionDialog.tsx`（粘贴 user_ids，按行/逗号/空格解析，非法 ID 提示，识别数量回显）。
- `UserManagementPage`：行操作加「岗位」「停用/启用」，工具栏加「批量分配岗位」，启停走二次确认弹窗，成功后 invalidate 用户列表。
- 测试 `UserManagementPagePositions.test.tsx` 4 例。**池 v133**：P1 13 → **9**。

## v134 · 客户反馈页（ticket P1 3→0，总池 9→6）

- 后端 `svc/ticket/src/feedback_compat.rs`：反馈以 `ticket_type='customer_feedback'` 落 `ticket.core_tickets`，满意度/截图/回复存 metadata。`POST /feedbacks`（任何人可提交）、`GET /feedbacks`（非超管只看自己提交的）、`PUT /feedbacks/{id}`（`{response}`，**is_superuser 限定**，置 status=resolved）、`DELETE /feedbacks/{id}`（本人或超管，软删 status=cancelled）。
- 新增 `api/ticket/feedback.ts` + `components/ticket/FeedbackPage.tsx`（`/ticket/feedbacks`，nav `ticket-feedbacks`，perm `ticket:read`）：列表 + 状态筛选；提交弹窗（类型/标题/描述/截图 URL/满意度 1-5）；回复弹窗（仅未回复条目出现）；取消二次确认。后端超管限定不做前端越权假装。
- 测试 `FeedbackPage.test.tsx` 4 例。**池 v134**：P1 9 → **6**。

## v135 · 合同条款区块与批量新增（srm P1 1→0，总池 6→5）

- 后端 `POST /supplier-contracts/{id}/terms` 已能批量写 `srm.contract_terms`，但前端只有 `GET .../terms` 调用（事实上一条都没有），新增无入口。请求体是 `CreateContractTermsRequest{terms:[{contract_id,term_type,title,content?,sort_order}]}` —— `contract_id` 是 **必填字段**，因此前端逐项用路径 id 补齐，否则 serde 反序列化 400。
- `api/srm/index.ts` 增 `ContractTerm`/`CreateContractTermInput` 类型与 `getContractTerms`/`createContractTerms`。
- `SrmContractDetailPage` 加「合同条款」section（表格 + 新增按钮）与多行录入弹窗（增删行、排序号默认当前条款数+1）。
- 测试 `SrmContractDetailPage.test.tsx` 2 例。**池 v135**：P1 6 → **5**。
- 附带观察：空实现门禁 `hits 41 / baseline 40` 由 #739 的 `MonitoringAlertTable.onPageSizeChange: () => {}` 造成，与本批无关，未改基线。

## v136 · MDM 网关联调台（erp P1 2→0，总池 5→3）

- 后端 `modules/master_data_gateway.rs` 四条（route/batch/aggregate/stats，`erp:mdm:admin` / `erp:mdm:read`）。实现是 `lazy_static` 的进程内内存网关：路由表硬编码、响应不落库、不真正转发下游。
- 新增 `api/erp/mdmGateway.ts` + `components/erp/MdmGatewayPage.tsx`（`/erp/master-data/gateway`，nav `erp-mdm-gateway`，perm `erp:mdm:admin`，`showInSidebar=false`）：顶部 Alert 明示内存态实现与「仅联调/自测」，三块：统计+路由表、单条路由（path/method/JSON body → status/latency/body）、批量路由（每行一个 path）。
- **口径说明**：本批只补「前端有入口 + 页面不夸大」，未改后端行为。这两条端点的后端实现是演示级，后续若要生产化需另行建设（不在本池收口范围）。
- 测试 `MdmGatewayPage.test.tsx` 3 例。**池 v136**：P1 5 → **3**。

## 当前 P1 余 3 条（v136，全部有定性阻塞）

- gis 2：`POST /sync/positions/batch`、`POST /sync/evidence/batch` —— 离线批量上报通道，`syncService` 未注册 gis 通道，需与移动端确认「接入」或「下线」。
- qms 1：`PUT /api/qms/quality-tasks/{id}/status` —— 并行会话引入的下游缺口，不属本轮范围。

## v137 · tms 空实现清零（池口径不变：P1 仍 3）

- 6 个 tms 详情页的 `handleAction` 是 `void targetStatus; void requiresApproval`（void-param-stub），FSM 按钮点击完全无效果。核定后按可达转换分别落地：
  - carrier/driver/vehicle/route：非审批转换走 `PUT /{resource}/{id}` 的 `status`（四个 update handler 的 SQL 都是 `status = COALESCE($n, status)`）；审批类只提示，不绕过审批；
  - shipment：`PUT /shipments/{id}` 不写 status，`delivered → POST /shipments/{id}/arrive`、`cancelled → /cancel`；`draft→pending`（submit-approval）与 `pending→in_transit`（approve）需要审批人，详情页只提示；
  - transport_plan：**后端没有 transport_plan 资源**（`svc/tms/src/modules/` 无此模块），本页是运单聚合视图，计划状态由运单派生 → 移除状态变更按钮，改为一行说明。
- 空实现门禁 40（含 #739 引入的指纹漂移）→ **34**；`MonitoringAlertTable.onPageSizeChange` 的 fp 按上下文变化更新（同一行同一命中，不是新增）。
- 测试 `TmsDetailFsmAction.test.tsx` 3 例。**池 v137**：候选 546 → 543（新增 3 条 tms 绑定），P1 仍 3。

## v138 · rd 空实现 8 条（池口径不变）

- RsDocPage「权限」：后端只有 `/documents` CRUD，没有权限端点 → 点击改为明示缺口；
- RsFormulaDetailPage「版本历史」：页面已用 `formulaApi.listVersions` 展示版本列表 → 移除重复按钮；
- RsFormulaListPage / RsMaterialListPage 行内「删除」：schema.actions 已含 delete，CrudPage 内置删除真实可用 → 移除重复空壳；
- RsReleasePage / RsReviewPage「查看详情」：两页都传了 `detailContent`，内置 detail 已渲染 → 移除重复空壳；
- RsProjectDetailPage「新建实验」→ `navigate(RD_PATHS.experimentCreate)`；
- RsSettingsPage 仓库 Tab「新增」：CrudPage 内置 create（本地 adapter 真实持久化）→ 移除重复空壳。
- 空实现 34 → **26**；测试 `RdEmptyActions.test.tsx` 2 例。**池 v138**：候选 543，P1 3（无变化）。

## v139 · pm 空实现 3 条（池口径不变）

- MasterDetail「新增项目」→ `navigate('/pm/projects/create')`；
- Kanban「新建任务」→ 新增 `taskApi`（`POST /tasks`，字段对齐后端 `CreateTaskRequest`：project_id/title 必填），弹窗选项目+标题+描述+优先级+负责人，成功后 invalidate；
- Timeline「新建里程碑」→ 弹窗（项目+名称+日期+描述），走已有 `milestoneApi.create`，成功后 invalidate。
- 空实现 26 → **23**；测试 `PmEmptyActions.test.tsx` 3 例。**池 v139**：候选 543 → 534（pm 任务与里程碑端点转为前端已绑），P1 3。

## v140 · qms + schema 空实现 6 条（池口径不变）

- `QmsIssueDetailPage`（void-param-stub）：open/in_progress 的普通转换走 `PUT /issues/{id}`（`status = COALESCE`），`resolved` 优先走专用 `POST /issues/{id}/resolve`（写 resolved_at），`resolved → closed` 需审批只提示；
- monitor alert schema 批量确认/解决接 `POST /alerts/acknowledge|resolve` + invalidate；monitor logs schema 移除假批量删除（后端无日志删除端点）；finance fixedAsset schema 批量折旧接 `POST /fixed-assets/depreciate`；admin tenantUser 角色列由空 onChange 的 Select 改为只读 Chip。
- 空实现 23 → **17**（void-param-stub 归零）；测试 `QmsIssueFsmAction.test.tsx` 3 例 + `SchemaBatchActions.test.tsx` 4 例。**池 v140**：候选 534，P1 3。

## 当前状态（v140）

- 池：候选 **534**、P0 0、**P1 3**（gis sync 2 + qms quality-tasks 1，均有定性阻塞）、P2 21、下线候选 510、占位/别名 35、契约兜底桩 0、非前端绑定豁免 52。
- 空实现：**17** 条（基线同数），分布见 `docs/design/empty-handler-audit.md` 第 6 节。
## v141 · finance 期初导入/导出 + IAM/asset/crm 空壳（池口径不变）

- `OpeningBalancePage`「导出」→ 纯前端按期间生成 CSV（带 BOM）；「导入」→ 隐藏 file input + CSV 解析（表头要求 company_id、subject_code），调早已存在但页面未接的 `openingBalanceApi.import` → `POST /accounts/opening-balances/batch`（后端逐行 SAVEPOINT，回 success/failed 计数），按计数提示并 refetch；
- IAM `ResourceAclPage`「总计 N」与 `RoleManagementPage` 搜索筛选 Chip 的 `onClick` 是纯装饰，FilterChip 的 `onClick` 继承自 `HTMLAttributes` 且可选，直接删除（cursor 由 onRemove 决定）；
- `asset/DepreciationPage` 行操作「查看详情」与 CrudPage 内置 `detail` 重复 → 删除；
- `crm/CustomerDetailPage` `onEdit` 空实现 → `navigate(CRM_PATHS.customerEdit.replace(':id', customer.id))`（编辑页已存在），customer 未加载时不下传 onEdit。
- 空实现 17 → **11**；PR #786（空实现 17→13）、#787（13→11）。**池 v141**：候选 534、P1 3、P2 21、下线候选 510、占位/别名 35、非前端绑定豁免 52（与 v140 一致）。rebase 到含 #787（communication 好友分组后端）的 main 后重建 **v142**：候选 535、下线候选 511（+1 来自他人新增端点，非本批口径变化），P1 3、P2 21 不变。

## 当前状态（v142）

- 池：候选 **535**、P0 0、**P1 3**（gis sync 两批 + qms quality-tasks status，均有定性阻塞待对齐）、P2 21、下线候选 511、占位/别名 35、契约兜底桩 0、非前端绑定豁免 52。
- 空实现：**11** 条（基线同数），剩余集中在 admin/tenant 发票下载、bi ReportBuilder×2、gis 图层面板×2、help/HelpCenter、mobile×3、srm 评价、tenant 计费。
## v143 · bi 配置下拉 + gis 绘制要素开关（11 → 7，池口径不变）

- `bi/ReportBuilderPage`：数据集下拉原本 `value=''` 常量 + `onChange={() => {}}`，执行频率下拉 `value='daily'` 常量，属不可交互的假下拉；改为受控本地 state（`selectedDataset` / `scheduleFrequency`），同块内的「执行时间」「收件邮箱」两个硬编码 TextField 一并受控（`scheduleTime` / `scheduleEmail`）。报表创建 API 只收 `config`，数据集绑定与调度在执行侧（`/schedules`）管理，页面说明文案已写明，故不伪造写入。
- `gis` 两处图层面板（`MapView/components/LayerPanel`、`modules/MapModule/LayerManager`）的「绘制要素」开关原本 `checked={true}` + 空 onChange（假开关）：新增 `showDrawFeatures` 状态贯穿 `MapView` → `MapLayers` / `LayerManager`，开关真正控制绘制要素与当前绘制预览的显隐（`LayerManager.onToggleDrawFeatures` 改为必填，避免默认空回调）。
- 空实现 11 → **7**；测试 `LayerDrawToggle.test.tsx` 3 例。**池 v143**：候选 524、P1 3、P2 21、下线候选 500、占位/别名 35、非前端绑定豁免 52（较 v142 的 535/511 下降 11，来自期间他人合入的前端绑定/下线处置，本批全为前端本地状态）。

## 当前状态（v143）

- 池：候选 **524**、P0 0、**P1 3**（gis sync 两批 + qms quality-tasks status，均有定性阻塞待对齐）、P2 21、下线候选 500、占位/别名 35、契约兜底桩 0、非前端绑定豁免 52。
- 空实现：**7** 条（基线同数）：admin/TenantBillingPage（发票下载）、help/HelpCenterPage、srm/SrmEvaluationPage、mobile/MobileApprovalPage ×2、mobile/MobileTaskListPage（handleTaskClick）、admin/MonitoringAlertTable（分页契约回调）。
## v144 · help 联系支持 + srm 评价详情（7 → 5，池口径不变）

- `help/HelpCenterPage` 卡片动作「遇到问题？联系我们的技术支持团队」原为 `onClick: () => {}`：help 模块无 contact/support 页，改为导航到工单中心 `TICKET_PATHS.center`（`/ticket/center`，真实可提交工单的入口）。
- `srm/SrmEvaluationPage` 自定义行操作「查看详情」与 CrudPage 内置 `detail`（未覆盖 actions，默认含 detail）完全重复 → 删除该行操作，清理 `RowAction` import。
- 空实现 7 → **5**；**池 v144**：候选 524、P1 3、P2 21、下线候选 500、占位/别名 35、非前端绑定豁免 52（不变）。

## 当前状态（v144）

- 池：候选 **524**、P0 0、**P1 3**（gis sync 两批 + qms quality-tasks status，均有定性阻塞待对齐）、P2 21、下线候选 500、占位/别名 35、契约兜底桩 0、非前端绑定豁免 52。
- 空实现：**5** 条（基线同数）：admin/TenantBillingPage（发票下载）、mobile/MobileApprovalPage ×2、mobile/MobileTaskListPage（`handleTaskClick`）、admin/MonitoringAlertTable（分页契约回调）。
## v145 · mobile 审批右滑与任务点击（5 → 2，池口径不变）

- `mobile/MobileApprovalPage` 右滑「通过 / 拒绝」原为全局 `rightSwipeActions` 的 `onClick: () => {}`（且 `SwipeActionItem` 的回调不带 item，无法判断是哪一条）→ 改为按当前审批项生成 `getSwipeActions(approval)`，直接调用已有的 `handleApprove` / `handleReject`（落 approve/reject mutation，带错误提示）。
- `mobile/MobileTaskListPage` `handleTaskClick = (_task: Task) => {}` → 点击任务打开详情 Dialog（标题/描述/优先级 Chip/标签/负责人与截止日期），关闭按钮 `detail_close`，数据取自列表内已有对象，不额外请求、不伪造详情接口。
- 空实现 5 → **2**；**池 v145**：候选 524、P1 3、P2 21、下线候选 500、占位/别名 35、非前端绑定豁免 52（不变）。

## 当前状态（v145）

- 池：候选 **524**、P0 0、**P1 3**（gis sync 两批 + qms quality-tasks status，均有定性阻塞待对齐）、P2 21、下线候选 500、占位/别名 35、契约兜底桩 0、非前端绑定豁免 52。
- 空实现：**2** 条：`admin/TenantBillingPage`（发票下载，后端无下载端点，待定"改提示/下线按钮"）、`admin/components/MonitoringAlertTable`（分页契约回调，属 #739 上下文漂移的维护项，非真实空实现）。
## v146 · 空实现清零（2 → 0，池口径不变）

- `admin/TenantBillingPage`「下载发票」空 onClick：核实后端 `GET /tenant/{id}/invoices` 恒返回空数组（`let invoices: Vec<TenantInvoice> = Vec::new()`）、`GET /tenant/{id}/billing/invoices/{invoice_id}` 直接回「发票不存在」、无任何下载端点，即发票表真实不存在 → 删除该行操作与 `customRowActions`/`RowAction`/`Download` 残留，不伪造下载地址。
- `admin/components/MonitoringAlertTable` 分页配置里的 `onPageSizeChange: () => {}`：该组件当前无生产引用（仅测试使用），且 `ListPageTemplate.pagination.onPageSizeChange` 为可选 → 删除该键，由模板默认行为接管，避免"点了页大小没反应"的假回调。
- 空实现 2 → **0**（基线清零，`check-empty-handlers.mjs --gate` hits 0 PASS）；`AdminAuditMonitoringComponents.test.tsx` 10 passed。**池 v146**：候选 524、P1 3、P2 21、下线候选 500、占位/别名 35、非前端绑定豁免 52（不变）。

## 当前状态（v146 · 空实现收口完成）

- 池：候选 **524**、P0 0、**P1 3**（gis sync 两批 + qms quality-tasks status，均有定性阻塞待对齐）、P2 21、下线候选 500、占位/别名 35、契约兜底桩 0、非前端绑定豁免 52。
- 空实现：**0**（原基线 40，历时 #764/#768/#775/#781/#786/#790/#795/#798/#801/本批十次合入清零）。
- 后续重点：P1 三条定性（需移动端接入方确认）、P2 21 条按产品优先级逐条接。
## v147–v149 · P2 起手：rd 项目导出 + downloadBlob 服务名真 bug（候选 524 → 522）

- rd `GET /projects/export`（P2）：后端 `export_projects` 用 `csv::Writer` 全量导出项目，前端 `projectApi.exportProjects` 早已存在但页面从未接 → `schemas/rd/project.ts` 增加 `exportConfig`（`enabled` + `onExport` 落地 CSV 文件 `rd-projects-YYYY-MM-DD.csv`），CrudPage 的导出入口自动出现。
- 顺带发现真 bug：`downloadBlob(serviceName, url)` 的第一参数是 `apiClient.getClient` 的 **clients key**（`'rd'`/`'lims'`/`'erp'`/`'doc'`），但有 6 处传的是 `baseURL` 或 `config.services.x` —— `getClient(url)` 返回 `undefined`，点击导出即 `TypeError`。全部改为服务名：`api/rd/project.ts`、`api/lims/sample.ts`、`api/lims/audit.ts`、`api/doc/index.ts`、`api/consolidation/index.ts` ×2；`api/client.ts` 的 `downloadBlob` 增加未知服务名的显式报错，避免再次静默拿 `undefined`。
- **池 v147/v148**（修复前）候选 524、P2 21；**v149**（修复后）候选 **522**、P2 **20**、下线候选 499（rd `/projects/export` 与另一条导出路径由弱引用转为已绑定）。
## v150–v151 · 池口径归真：变量形态端点还原（候选 522 → 514，P2 20 → 12）

- 扫描器此前只认 `apiClient.<svc>.get('/literal')`，对「先拼 `const url` 再 `get(url)`」的常见写法识别不到，
  把 rd `listBugs/listBuilds/listDeploys/listTests/listExperiments`、qms `listAuditTasks/listAuditFindings`、
  srm `listQuotations` 这些**页面早已消费**的端点误判为 weak。
- `scripts/rebuild-to-bind-pool.py` 增加同文件变量还原：三元（`qs ? \`/x?${qs}\` : '/x'`）、模板、字面量三类常量，
  按变量名收集**全部**候选（同名变量在不同函数里可指向不同端点，后者不再覆盖前者）。
- 结果：v150 先把 6 条转已绑定（rd ×4、qms findings、srm quotations）；v151 再补 2 条（rd experiments、qms audit-tasks）。
  **候选 522 → 514、P2 20 → 12**；P1 3、下线候选 499 不变；**没有新增行**（未引入假绑定）。
- 未放宽匹配：只还原真实前端调用里的变量，不改路径折叠/尾段模糊规则。
## v155 · 撤回 v154 误判（finance 前缀不是 bug，是两套实现并存）

- v154 把 `forecastV53` 的 `BASE='/forecast-v53'` 当成错误前缀改成 `/forecasting`，**这是错的**：
  `svc/finance/src/modules/forecast_v53.rs` 明确注册 9 条 `/forecast-v53/*` 路由（predict/predictions/
  retrain/accuracy/budget 系列），前端 9 个方法与之一一对应，原本就是通的。
- 改完后池反而从 514 涨到 521（后端 `/forecast-v53/*` 8 条变未绑定、P2 11 → 19），立刻暴露误判 ——
  已开 revert PR 撤销。
- 真正的 P2 那条 `GET /api/finance/forecasting/cash-flow/accuracy` 属 forecasting 模块并行遗留实现
  （`forecasting.rs::create_routes` 12 条，另含 alerts/budget-variance），前端消费的是 forecast-v53 版本。
  按「等价形态」显式登记（entries 13 → 14），不放宽任何规则。
## v157 · qms 缺陷记录列表接后端（P2 11 → 10）

- 后端 `GET /defect-records`（`quality_task::list_defect_records`，数据源 `qms.qa_inspection_results` 中
  `is_qualified = false` 的行，支持 page/page_size）此前只有 POST 在用，前端无列表入口。
- `api/qms/inspection.ts` 新增 `listDefectRecords`，`QmsInspectionRedesignPage` 工具栏加「缺陷记录」按钮，
  打开抽屉展示检验项 / 标准值 / 实测值 / 备注 / 检验单 ID + 时间，分页 10 条，抽屉首次打开才查询。
- i18n：zh 扁平键、en 嵌套，8 个新键；新增 `QmsInspectionDefectDrawer.test.tsx`（1 passed）。
## v159 · erp 内部交易台账录入接前端（P2 10 → 9）

- 后端 `POST /erp/consolidation/internal-transactions`（`create_internal_transaction`，
  权限 `erp:consolidation-ledger:write`）此前前端只有列表/详情/确认/争议，没有录入入口。
- `api/consolidation/internalTransactions.ts` 新增 `create()` + `CreateInternalTransactionPayload`
  （period / transaction_date / from_company_id / to_company_id / transaction_type / description /
  amount / currency，与 `models/consolidation.rs` 的请求结构逐字段对齐）。
- `InternalTransactionsPage` 工具栏加「新建内部交易」（受同一写权限控制），Dialog 表单：
  会计期间（YYYYMM 校验）、交易日期、转出/转入公司（下拉取 erp `/hr/companies`，与后端校验的
  `hrm.companies` 同表）、交易类型（往来/购销）、金额（>0）、币种、描述；前端先做同公司/金额/期间
  三项校验，后端错误原样展示。
- 测试：`InternalTransactionsPage.test.tsx` 新增弹窗用例（2 passed）；i18n zh/en 各 17 键。
## v164 · 501「未实现」handler 归为契约兜底桩（P2 9 → 8）

- `POST /api/core/iam/permissions` 的 handler `modules::iam::permission::create_permission` 直接返回
  `error_value(501, "权限创建未实现：权限为系统种子数据…")`，注册处注释也写着「契约兜底 stub」。
  这类端点契约在、实现没做，前端不该接，也不该算 P2 缺口。
- 扫描器此前只把 `.route(..., get(ok|list|array))` 认成契约兜底桩，且字符串匹配写死
  `error_value(501`，而实际源码是 `error_value(\n 501,` 换行写法 → 漏识别。
  改为正则 `error_value\s*\(\s*501` + 「未实现」字样。
- 结果：只有这一条改变（P2 → 契约兜底桩 1 条），候选 511 → 510、P2 9 → 8，其余行零变化。
- 注：unified-core 另有同名 `create_permission`（`routes/business_tools/permission_api.rs`）是真实实现，
  但挂在别的路径；`/iam/permissions` POST 的挂载点是 501 那一版。
## v166–v167 · P2 定性收口（8 → 1）

- **等价形态 4 条**（entries 14 → 18）：
  - unified-core `GET|POST /api/core/registry` ↔ 前端 `/api/mf/registry`（`routes/host.rs`「网关根前缀别名」节，
    薄包装同一 get_registry/push_registry；前端 `microfrontend/registry/registry-api.ts` 走 `fetch('/api/mf/registry')`）。
  - mes `ANY /api/mes/forecasts` ↔ 前端 `/api/mes/demand-forecasts`（`aps_compat` 兼容重定向层，模块头注释「平滑迁移」；
    `/forecasts/{id}` 同族一并覆盖）。
  - integration `GET /api/integration/erp/connections` ↔ 前端 `/external-erp/connections`（与已登记的 POST 同源，
    两套实现读写同一张 `integration.erp_connections`）。
- **非前端豁免 3 条**（52 → 55）：
  - erp `POST /api/erp/master-data/graphql`：MDM GraphQL 统一入口，消费方是数据域/第三方集成与脚本，前端零引用；
    `docs/architecture/modular-monolith-design.md` 明确与 portal BFF GraphQL「服务对象不同」。
  - unified-core `GET /api/core/business-tools` + `POST /api/core/business-tools/{tool}/execute`：工具清单与执行网关
    （`state.business_tool_registry`），前端只用同前缀下的 `/permissions/*` 权限 CRUD，清单/执行零引用。
- **保留 P2 1 条**：portal `POST /quick-actions/{id}/execute` —— handler 是**假实现**
  （`State(_state)` 未用，直接返回 `{id, executed:true}`，不查库、无任何真实执行），前端快捷操作是前端路由跳转，
  全模块（list/favorites/favorite）另 3 条都在下线候选。该条应随 quick-actions 模块整体重做/下线处理，
  现在硬接只会得到一个假的「执行成功」。
- 口径：候选 510 → **502**、P2 8 → **1**、P1 3、下线候选 498（mes `{id}` 兼容路由由下线候选并入等价形态）、
  等价形态 19、非前端豁免 55、契约兜底桩 1。
## v168 · finance 报表对比/趋势接线（下线候选 498 → 496）

`FinancialAnalysisPage` 此前只接了资产负债表/利润表/现金流量表/账龄/预算 5 个页签，
后端 `financial_reports.rs` 的 Phase 3 报表分析三件套（对比 / 趋势 / 同比 / 环比）一条都没消费，
在池里沉淀为「下线候选」（读 + 前端零引用）。

本批接 2 条（其余同族留待下批）：

- `GET /reports/comparison`（`get_report_comparison`）：上一月 vs 本期各期的借/贷/净额 + 变动与增长率。
  新增页签「期间对比与趋势」的四张指标卡直接吃 `current/previous/changes` 三段。
- `GET /api/finance/reports/trend`（`get_report_trend`，与 `/reports/trend` 同一 handler 的双挂载）：
  逐期净额 + 环比，页签里画折线图 + 明细表（期间 / 净额 / 环比）。

口径要点：`decimal_growth_rate` 已乘 100，前端不再二次放大；period 一律 YYYYMM（`trendRange` 由选中的
YYYY-MM 推出「上一月 / 近 12 个月」两端）。回归测试 `api/finance/__tests__/report-analysis.test.ts`
锁死两条路径与参数名。
## v170 · finance 三表历史接线（下线候选 496 → 493）

后端三表 history 不是"实时汇总"，而是 `finance.financial_reports` 里**已生成报表的存档列表**
（`fetch_history` 按 report_type + period 区间 + company_id 查，回 items/total/page/page_size），
前端三张主表页签从来没展示过自己生成过的历史，这三条在池里是「下线候选」。

- `GET /reports/balance-sheet/history`、`GET /reports/income-statement/history`、
  `GET /reports/cash-flow/history`（第三条文档路径带 `/api/finance` 前缀，注册处为 `/reports/cash-flow/history`）。
- 每个主表页签下方挂一张「{{页签}}历史报表」表：期间 / 状态 / 生成时间，近 12 个月、每页 10 条；
  `company_id` 必传（单公司租户也不省略）。
- `status` 直接显示后端枚举原值，不做前端臆造的翻译映射；`generated_at` 为空落 `—`。

同族仍待处理的 4 条：`/reports/item-details`、`/reports/item-vouchers`（明细钻取）、
`/reports/consolidated/{id}`、`/reports/consolidated/elims`（合并报表，前端另有 `ConsolidationReportsPage`
走 erp 侧，需先确认是否同一能力）；`/reports/period-over-period`、`/reports/year-over-year` 与已接的
`/reports/comparison` 是同一算法三入口，按冗余实现留作下线候选，不再重复接线。

## v173（api 层 A 档第一批下线，497 → 608）

按 `docs/design/fe-api-unused-methods-triage.md` 的 A 档清单开工，第一批只删「整文件都是死对象、
类型不外引、且除 `index.ts` 再导出外零 import」的文件：

- 删除 21 个 api 文件 / 21 个导出对象 / 127 个方法：`finance/writeOps.ts`、`finance/settlementCenter.ts`、
  `erp/writeOps.ts`、各模块 `writeOps*.ts`（erp/integration/monitor/unified-core/scm/ai/ehs/pdm/wms/finance/hrm/mes）、
  `ticket/automationRule.ts`、`ticket/knowledgeArticle.ts`、`admin/operationAudit.ts`、`scm/deliveryReliability.ts`；
- 同步清理 `api/finance/index.ts` 的两处 `settlementCenter`（import + 聚合成员）。

池联动（正确回落，不是口径抖动）：

- 候选 497 → **608**，下线候选 493 → **594**（+111 条：这些端点的唯一前端引用就在被删的写接口聚合对象里）；
- P1 3 → **14**（+11：finance `/reports/subscriptions`、monitor `/api/monitor/suppression` ×3、
  ticket `/automation-rules` ×3 与 `/knowledge-articles` ×3、unified-core `/api/core/flow/instances/{id}/start`
  —— 它们原本靠写接口对象"已绑定"，前端引用消失后按 P1 待定性）；
- P2 1 → **0**：portal `quick-actions/{id}/execute` 的 `weak` 引用源在被删文件里，现在落到下线候选；
  该端点本身仍是假实现（固定返回、不查库），结论不变；
- P0 仍 0，占位/别名 35、契约兜底桩 1、非前端绑定豁免 55 不变。

门禁：tsc 0、eslint 0 errors、i18n 7-in-1 PASS、empty-handlers PASS。

## v174（api 层 A 档第二批下线，608 → 649）

第二批收窄到「整文件死 + 无内部 import + 短名零痕迹」：

- 删除 9 个 api 文件 / 19 个对象 / 52 方法：`qms/alertRule.ts`、`pm/quality.ts`、`pm/settlement.ts`、
  `pm/acceptance.ts`、`unified-core/doc.ts`、`unified-core/file.ts`、`monitor/settings.ts`、
  `bi/sync.ts`、`rd/ai.ts`；
- 清掉 qms / pm / bi / unified-core / monitor / rd 六个 `index.ts` 的 import、再导出与聚合成员。

池联动：候选 608 → **649**（下线候选 594 → **610**，P1 14 → **39**、P2 0）。
P1 新增集中在 pm 19 条（settlements / settlement-items / 质量检查）、qms 6 条（quality-tasks 相关）、
ticket 6 条；这些端点的前端引用原本就挂在被删的写接口/聚合对象上。P0 仍 0。

门禁：tsc 0 / eslint 0 errors（3 个既有 unused-warning）/ i18n PASS / empty-handlers PASS。

## v175（api 层 A 档第三批：函数式死代码摘除，649 → 661）

第三批处理「文件里还有活对象、只能摘掉死函数」的情况。判定加函数级引用检查：
函数名在 api 层全量文本里只出现 1 次（即只有定义、没有任何内部调用）才可摘。

- 摘除 111 个函数 / 14 文件：`wms/` 下 audit、inbound、inventory、location、outbound、
  replenishment、stocktake、sync、transfer、warehouse 的函数式旧 API；`bi/` 的 analytics、
  dashboard、visualization；`consolidation/index.ts`；
- 这些是各模块早期 `export function listInventory()` 式实现，模块改走对象式 api 后成为孤儿。

池联动：候选 649 → **661**（+12），P1 39 → **46**、P2 0 → **2**（analytics `/visualization`
两条读端点转为弱引用）、下线候选 610 → **613**。新增全部是 analytics/bi 与 erp consolidation。

门禁：tsc 0 / eslint 0 / i18n PASS / empty-handlers PASS。

## v176（api 层 A 档第四批：对象形态 + 五维校验，661 → 700）

第四批处理剩余 A 档（对象字面量里有活成员、需逐对象摘除）并加第五维「薄壳判定」：

- 删 8 个 pm 死对象（`documentFolderApi`、`documentVersionApi`、`reportTemplateApi`、`budgetItemApi`、
  `projectContractApi`、`notificationSettingApi`、`notificationTypeApi`、`riskEventApi`）、
  `unified-core/form.ts` 整文件、`bi/{analytics,dashboard,permission,visualization}.ts` 24 个死函数、
  `wms` 7 文件 19 个旧式函数、`scm/inquiry.ts` 的 `purchaseInquiryApiCompat`；
- 同步清 `pm/index.ts` 聚合成员、`bi/index.ts` 24 条再导出、`wms/outbound.ts` 10 条 wavePick 再导出。
  合计 19 文件 / 56 对象 / 73 方法（净删，`contractMilestoneApi` 与 `contractPaymentApi` 被 tsc 抓回后恢复）。

**薄壳判定（第五维）**：删前复盘方法体，只删 ≤8 行、单次 `apiClient.*` 调用、无分支/映射的薄壳；
含参数重组、分页拼装、字段映射的转 review。qms 的 29 个 `adapt*` 属字段映射层，按此保留。

**聚合路径精确匹配（脚本修复）**：`PmContractDetailPage` 用 `pmApi.contracts.milestones.list(id)`，
四段链、且聚合 key（`milestones`）与对象短名（`contractMilestone`）不同，旧脚本判死并删掉。
改为 `collectAggrPaths` 递归展开嵌套对象字面量反查目标对象名后：`used-app` 2215 → **2377**（+162）、
`cleanDead` 52 → **42**、`aggrPathHits` 466。另把 `client.ts / utils.ts / registry.ts / index.ts`
标为 infra（104 个对象）不参与判死——它们是 axios 工厂、CRUD 工厂、插件注册与聚合入口。

池联动：候选 661 → **700**（+39），P1 46 → **61**（+15）、P2 2、下线候选 613 → **637**、
占位/别名 37、非前端绑定 55。P1 新增来自 pm contracts/document、bi dashboard/permission/visualization、
wms wavePick/transfer/sync 的写端点——这些端点前端引用原本只挂在本批删掉的封装上。

门禁：tsc 0（两次打回后修复）/ eslint 0 errors / i18n PASS / empty-handlers PASS。

## v178（api 层 B 档单函数 + 第六维 shorthand，700 → 705）

B 档 13 个「文件里含死函数、但导出的类型被外部引用」的单元：`ai/businessCopilot.ts` 2 个、
`ai/businessIntelligence.ts` 3 个、`ai/governanceDashboard.ts` 7 个、`tms/analytics.ts` 1 个。

**口径纠正**：原计划"先迁类型到 `api/ai/types.ts` 再删"是错的——那前提是整文件删。
本次删的是文件内函数，文件与导出类型原地保留，外部 `import type` 不受影响，tsc 一次通过。
只额外清了一个私有类型 `StatusDistributionItem`（仅被删掉的函数使用）。

**第六维（对象字面量 shorthand）**：`tmsAnalyticsApi = { getStatusDistribution, ... }` 的 `{ x }`
缩写同样是对函数的引用，首版未识别，删函数后编译报 `No value exists in scope for the shorthand property`。
补上后 `used-api-internal` 1068 → 1115、`review` 256 → 207、`cleanDeadTypesLeaked` 13 → 0。

池联动：候选 700 → **705**（+5），P1 61 → **63**、P2 2 → **3**、下线候选 637 → **639**。
新增来自 ai governance 与 tms analytics 的读端点回落。

门禁：tsc 0 / eslint 0 errors / i18n PASS / empty-handlers PASS。

## v180（C 档接线第一批：widget 4 个方法，705 持平）

产品裁决 C 档（有单测、页面不接）为「接线」而非删除。第一批把 `api/bi/widget.ts` 的 4 个
未接线方法接进 `BIVisualizationPage`：

- `fetchWidgetsByDashboard` → 工具栏仪表盘下拉，选中后按仪表盘拉组件；
- `fetchWidget` → 选中组件时拉服务端详情，面板显示 `updated_at`；
- `updateWidget` → 编辑坐标/标题后「保存到服务端」（此前改动刷新即丢）；
- `fetchWidgetData` → 「预览数据」拉组件数据并在面板展开。

扫描器验证：4 个方法全部 `test-covered` → `used-app`，C 档从 15 降到 **11**。
池数字持平（705/63/3/639）——这些 widget 端点此前已被 `/widget` 主路径计入绑定，本次只是补全参数化子路径的前端调用。

同时修了判定第七维：直接函数调用 `foo(...)`（`CallExpression.callee` 为 Identifier）此前未登记，
导致 131 个被 import 后直接调用的函数被判"没人用"。修后 `used-app` 2380 → 2479、
`cleanDead` 29 → 3、`review` 207 → 114、`api-only` 147 → 174。

D 档人工扫描结论：review 114 中 `appMentions` 命中的 46 个全部真实在用（`realCode=0` 的对象为 0），
引用形式为「传给通用封装 / 作为对象成员 / 别名调用」，该层无可删候选。

门禁：tsc 0 / eslint 0 / i18n PASS / empty-handlers PASS。

## v181（C 档接线第二批：dashboard 4 + comparison 3，705 持平）

- `fetchDashboard`：进入编辑器前先拉服务端详情覆盖列表摘要，避免用过期 layout 打开编辑器；
- `fetchPublicDashboards`：新增「公开仪表盘」Tab（公共画廊）；
- `fetchUserDashboards(ownerId)`：在公开画廊点「查看该负责人的仪表盘」，按负责人列出全部仪表盘；
- `fetchDashboardTemplate`：模板编辑对话框打开时拉详情，补齐列表摘要缺的字段；
- `createComparison` / `updateComparison` / `deleteComparison`：对比分析页新增「新建对比」「重命名」「删除」对话框（页面此前只有空态提示"请先创建"却没有创建入口）。

扫描器验证：7 个方法全部 `test-covered` → `used-app`，C 档 11 → **4**。
`fetchModuleAnalytics` 判为重复壳（与 `fetchModuleData` 同打 `GET /api/bi/{module}`），不接线，转下线。
池 v181 持平（705/63/3/639）。

## v182（C 档收尾：下线 2 个重复壳，705 持平）

接线到位后复核发现 C 档里有两类"假待接"：

- `fetchModuleAnalytics(moduleId)` 与 `fetchModuleData(moduleId)` 打同一 `GET /api/bi/{module}`
  （前者直连 rs/qms，后者做 development/quality 映射后落到同一路由），属重复封装 → 删函数 + 删单测；
- `getDatasetPreview(id)` 的 `/datasets/{id}/preview` 与 `queryDataset` 在数据集"查看"弹窗里是同一用途
  （弹窗已用 queryDataset 结果）→ 删函数 + 删单测。

保留两条零入口封装（`ai getDocument`、`wms getAuditLog`）：后端有端点、产品侧无对应页面，
删除会丢掉将来接线的唯一入口，归 to_bind 域等待产品定页面。

扫描器验证：`test-covered` 4 → **2**，`used-app` 2486 → 2490（删掉的 2 个方法此前计入 test-covered）。
单测：`bi-api.test.ts` 51 → 50 条全通过。池 v182 持平（705/63/3/639）。

## v183（PM 结算只读接入，705 → 697）

`settlementApi` 四个读方法（list/get/items/adjustments）落到项目详情页结算 Tab（#940）。
候选 697：P1 59 / P2 3 / 下线候选 635。

## v184（PM 结算写入口，697 → 695）

结算 create/update/明细增删改/调整单六个写方法 + 面板组件（#943）。
候选 695：P1 57 / P2 3 / 下线候选 635。

## v185（PM 结算审批，695 → 693）

`approve` 接入 + `pm:settlement:write` 权限门控（#945）。
候选 693：P1 56 / P2 3 / 下线候选 634。

## v186（PM 验收全链路，693 → 681）

验收计划/条目/记录 11 个方法 + 验收 Tab（#946，S4+S5 合并）。
候选 681：P1 49 / P2 3 / 下线候选 629。P1 自 63 降至 49，差 14 正好等于结算 7 + 验收 7 条写端点。

## v187（PM 缺陷接入，681 → 676）

缺陷 create/update/delete 三个写方法 + 项目详情页第 8 Tab（#954）。
候选 676：P1 46 / P2 3 / 下线候选 627。

## v188（PM 质量检查接入，676 → 672）

质检 create/update 两个写方法 + 第 9 Tab，并补后端 `UpdateQualityCheckRequest.result`（#955）。
候选 672：P1 44 / P2 3 / 下线候选 625。

## v189（移除误提交的 node_modules 符号链接，672 不变）

删掉仓库里 7 个指向 `/Users/xingzhai/TOPEMS` 的 type-120000 链接（#959）。它们让
`tsc --noEmit` 抛 47 条 TS2307（axios / @mui/material 解析不到），门禁无法运行；
纯仓库卫生修复，不影响池口径与候选数。
## v190（PM 风险事件 + 预算明细，672 → 668）

`POST /risks/{id}/events` 与 `POST /budgets/{id}/items` 绑定，风险/预算两个 Tab 落地（#966）。
候选 668：P1 42 / P2 3 / 下线候选 623。

## v191（rebase 复核，668 不变）

#966 rebase 到最新 main 后重跑，口径与候选数不变。

## v192（PM 合同，668 → 666）

项目级合同列表与创建（`POST /projects/{id}/contracts`）绑定（#967）。
候选 666：P1 41 / P2 3 / 下线候选 622。

## v193（PM 文档文件夹 + 通知设置，666 → 660）

`POST /projects/{id}/folders`、`POST /projects/{id}/notification-settings`、
`PUT /notification-settings/{id}` 三条绑定（#970）。候选 660：P1 38 / P2 3 / 下线候选 619。

## v194（rebase 复核，660 不变）

#970 rebase 到 #969 之后重跑，口径不变。

## v195（PM 报告模板，660 → 655）

`POST/PUT/DELETE /report-templates` 三条绑定，新增独立页 `/pm/report-templates`（#975）。
候选 655：P1 35 / P2 3 / 下线候选 617；pm 的 P1 归零。

## v197（BI 下钻路径 + 看板分享/刷新，655 → 646）

`PUT/DELETE /drilldown/path/{id}`、`POST /dashboard/{id}/refresh`、`POST /dashboard/{id}/share`、
`DELETE /dashboard/share/{share_id}` 五条绑定（#980）。下钻路径编辑/删除接在 `/bi/drilldown` 页，
看板刷新/分享/撤销分享接在 BI 看板卡片动作上。
候选 646：P1 30 / P2 3 / 下线候选 613；analytics 剩 7 条。

## v199（空壳 handler 识别，646 → 636，P1 30 → 26）

`svc/analytics/src/modules/bi/visualization.rs` 里 links PUT / annotations DELETE / widget export /
widget drilldown PUT 四个 P1 端点（连同 GET links / drilldown / annotations / fullscreen 共 10 条）
形参 `State(_state)` / `Json(_config)` 未使用、函数体无 `.await`、只回 success/message ——
契约通了、落库没做。池脚本补了该类形态的识别（形参下划线 + 无 await + 只回 message + 无 sqlx），
归「契约兜底桩」。候选 636：P1 26 / P2 3 / 下线候选 596；契约兜底桩 1 → 11。

## v200（BI 调度开关 + 看板导入，636 → 634）

`POST /schedules/{id}/toggle`（报表调度页行内启用/暂停）、`POST /dashboard/import`（看板页导入 JSON）绑定。
候选 634：P1 24 / P2 3 / 下线候选 596；analytics 只剩 `POST /visualization/gauge` 1 条。

## v202（BI 仪表盘服务端生成，634 → 633）

`POST /visualization/gauge` 绑定：可视化设计器选中 gauge 组件后填当前值/最小值/最大值/标题，
「服务端生成」调后端返回 ChartResult 并写入组件 config（预览与保存都随 widget 落库）。
候选 633：P1 23 / P2 3 / 下线候选 596；analytics 的 P1 归零。

## v204（ticket 自动化规则 + 知识库文章，633 → 623）

`POST/PUT/DELETE /automation-rules` 与 `POST/PUT/DELETE /knowledge-articles` 六条写端点绑定（#989）：
新建 `api/ticket/automation.ts`、`api/ticket/knowledge.ts`，落点 `/ticket/automation-rules`
（规则列表 + 新建/编辑/删除）与 `/ticket/knowledge-articles`（文章列表 + 预览/编辑/删除）两页，
同时带动 `GET /automation-rules`、`GET /automation-rules/{id}`、`GET /knowledge-articles`、
`GET /knowledge-articles/{id}` 四条读端点转已绑定。候选 623：P1 17 / P2 3 / 下线候选 603；
ticket 不再出现在候选中。

## v206（qms 质检任务 + 质量告警，623 → 613）

`PUT /api/qms/quality-tasks/{id}/status`、`POST/PUT/DELETE /alert-rules`、
`POST /alert-messages`、`POST /alert-messages/{id}/acknowledge` 六条写端点绑定（#990）：
新建 `api/qms/qualityTasks.ts`、`api/qms/alert.ts`，落点 `/qms/quality-tasks`
（质检单台账 + 状态流转）与 `/qms/alerts`（预警规则 CRUD + 告警消息登记/确认）两页，
带动 `GET /quality-tasks`、`GET /quality-tasks/{id}`、`GET /alert-rules`、`GET /alert-rules/{id}`、
`GET /alert-messages` 五条读端点转已绑定。同批修掉三个真实后端缺口：告警确认写
`status='acknowledged'` 违反库 CHECK（改为归档并落确认人）、告警规则「无筛选」分支与
告警消息四个分支漏 `deleted_at IS NULL`。候选 613：P1 11 / P2 3 / 下线候选 597。

## v208（monitor 告警抑制，613 → 608）

`POST/PUT/DELETE /api/monitor/suppression` 三条写端点绑定（#996）：新建
`api/monitor/suppression.ts` 并挂到 `monitorApi.suppression`，落点 `/monitor/suppression`
（抑制规则列表 + 新建/编辑/删除；PUT 全量覆盖、conditions 用 JSON 编辑并前端校验形态），
带动 `GET /api/monitor/suppression`、`GET /api/monitor/suppression/{id}` 两条读端点转已绑定。
候选 608：P1 8 / P2 3 / 下线候选 597；monitor 的 P1 归零。

## v210（gis 离线数据同步，607 → 605）

`POST /sync/positions/batch`、`POST /sync/evidence/batch` 两条写端点绑定（#998）：新建
`api/gis/sync.ts`（`syncApi.uploadPositions/uploadEvidence`，挂 `gisApi.sync`），落点 `/gis/sync`
「离线数据同步」——位置批量上报（设备 UUID + 点位数组 JSON，整批同一设备，`position` 按 jsonb
原样落库）与取证批量上传（取证数组 JSON，逐条回传 success / server_id / error，失败项不阻断），
两条通道都要求 `gis:geodata:write`。前端只校验结构（合法 JSON、是数组、必填字段齐全、设备 ID
为 UUID），字段映射与坐标写法交给采集端，不臆造。
候选 605：P1 6 / P2 4 / 下线候选 595；gis 的 P1 归零。

## v212（ai copilot 会话上下文，605 → 603）

`PUT /api/ai/dsh/copilot/sessions/{session_id}/records`、`.../context` 两条写端点绑定（#1000）：
`api/ai/businessCopilot.ts` 增 `getSessionInfo`、`updateSelectedRecords`、`setContextData`，
`useBusinessCopilot` 把原先只改本地 state 的 `updateRecords` 改为落库成功才更新本地，
并新增 `setContextField`（按 key 合并）与 `refreshSession`；落点是已有 `BusinessCopilotPage`
会话信息卡的上下文面板（字段 Chip + 字段名/JSON 值写入 + 选中记录整表编辑提交）。
同时修掉读缺口：`GET /dsh/copilot/sessions/{id}` 原本不回 `selected_records`/`context_data`，
写进去的内容前端无法读回，现两列 jsonb 一并返回。
候选 603：P1 4 / P2 4 / 下线候选 593；ai 的 P1 归零。

## v214（unified-core 流程实例启动，603 → 602）

`POST /api/core/flow/instances/{id}/start` 绑定（#1004）：`api/workflow/instance.ts` 增
`startInstance`，落点是已有 `/workflow/instances` 列表的行操作「启动」（`show` 条件为
pending / suspended / error）。实例创建时默认即 running，所以「启动」的真实语义是
「把待启动 / 已挂起 / 异常拉回运行中」。
同批修掉后端状态缺口：原实现无条件 `SET status='running', started_at=NOW()`，
已取消 / 已完成实例也能被"重启"且首次启动时间被覆盖；现 SQL 限定
`status IN ('pending','suspended','error')`、`started_at = COALESCE(started_at, NOW())`，
状态不允许时回「实例当前状态为 X」的校验错误。
候选 602：P1 3 / P2 4 / 下线候选 595；unified-core 的 P1 归零。

## v216（rd AI 分析，602 → 600）

`POST /ai/analyses` 与其同域 `GET /ai/analyses` 绑定（#1005）：新建 `api/rd/aiAnalysis.ts`
（`list` / `create`，挂 `rdApi.listAiAnalyses` / `rdApi.createAiAnalysis`），落点
`/rd/ai-analyses`「AI 分析」页（分页列表 + 发起分析弹窗 + 结果详情）。后端是真调用：
读 `AI_SERVICE_URL`（缺省 `http://localhost:8013`）生成结果后写 `rs.ai_analyses`。
实体类型 / 分析类型后端只存字符串不校验枚举，界面自由输入并明示。
同批修掉 `created_by` 必填的硬约束：改为可选，留空取当前登录用户（`claims.user_id()`），
显式传入先校验 UUID，非法值返回 400 而不是 500。
候选 600：P1 2 / P2 4 / 下线候选 594；rd 的 P1 归零。

## v218（finance 报表订阅，600 → 598）

`POST /reports/subscriptions` 与同域 `GET` 列表绑定（#1008），`PUT` / `DELETE` 同页接线但这两条在池里原本未计候选：
新建 `api/finance/reportSubscription.ts`（`list` / `create` / `update` / `remove`，挂
`financeApi.reportSubscription`），落点 `/finance/report-subscriptions`「报表订阅」页。
后端读写真实表 `finance.finance_report_subscriptions`（`tenant_id` + `deleted_at` 软删 + FORCE RLS），
`report_type` / `frequency` / `format` 三项是真白名单（界面用下拉而非自由输入），
`org_ids` / `periods` / `recipients` 后端逐项校验必须是 JSON 字符串数组（界面按行填写后转数组）。
权限分开：GET 是 `finance:report:read`，POST/PUT/DELETE 都是 `finance:admin`，路由与侧栏都要求
`finance:admin`，非管理员不进页面，写入口不向无权限用户摆空壳。`send-now` 与 `history` 后端已按
`.not_implemented` 诚实下线（501），页面不提供这两个按钮。
候选 598：P1 1 / P2 4 / 下线候选 593（总数 722 → 720）；finance 的 P1 归零。

v218 之后池里只剩 1 条 P1：`POST /erp/consolidation/reports/{reportId}/submit`。它不接线的原因是
上游阻塞——`submit_report` 本身是真实现，但 `consolidation/reports/generate`、`publish`、`export`
都按 P0 止血返回 501（法人主体账簿归集与内部交易匹配未落地），报表无法生成，前端
`ConsolidationReportsPage` 以 `CONSOLIDATION_MODULE_AVAILABLE = false` 关闭操作入口。此时接线
要么按钮永不渲染（池里却记成已绑定），要么把历史假数据推进审批流，两者都不做，故池内保留 1 条。

## v219（ai 治理报表导出，720 → 719）

`GET /dsh/governance/export` 绑定：`api/ai/governanceDashboard.ts` 增 `exportGovernanceReport`
（`downloadBlob('ai', '/dsh/governance/export', { params: { time_range } })`），落点
`/ai/governance` 治理看板页工具栏「导出报告」。后端按 `time_range` 现算仪表盘并以
`Content-Disposition` 下发 `governance-report.json`；`export_governance_report` 不读 `format`、
固定 JSON，generated client 里 `pdf/excel/json` 的签名是错配，页面只提供 JSON 导出。
候选 597：P1 1 / P2 3 / 下线候选 593；剩下 3 条 P2 定性为上游 X-Stub（finance u8 状态）、
空壳（analytics GET /visualization）、等价形态（analytics POST /visualization），均不接线。

## v220（BI 假成功桩诚实化，719 → 719，结构变化）

`svc/analytics/src/modules/bi/visualization.rs` 里 11 个 handler 此前是假成功：`list_visualizations`
回 `data: []`，`get/update_chart_link_config` 回空 links / 成功、`delete_chart_annotation` 与
`get/update_drilldown_config` 回成功、`export_chart` 回 `/download/placeholder` 假 URL、
`execute_drilldown` 回 `rows: []`、`get_chart_annotations`/`create_chart_annotation` 回空数组与随机 UUID、
`get_fullscreen_chart` 回指向 export 的假 URL。全部改为 `error_value(501, "…未接入…")`，
并在日志里标注 `(not implemented)`。前端与 svc 内部对这批端点零调用、无集成测试覆盖。
池结构：契约兜底桩 11 → 1（只剩 unified-core `POST /iam/permissions` 的诚实 501），
下线候选 593 → 603；P1 1 / P2 3 不变，总数仍 719。


## v222（BI 图表注释落库（PR #1032），719 → 716，-3；rebase 到 #1027 后重跑为 v223，数字一致）

`bi.analytics_chart_annotations` 新表（`20261209200000_bi_chart_annotations.sql`，严格 B RLS）+
`svc/analytics` 三个 handler 真读写 + 前端 `api/bi/annotation.ts` 与 `BIVisualizationPage`
属性面板「图表注释」区块。池里 `GET/POST /widgets/{widget_id}/annotations`、
`DELETE /api/bi/annotations/{annotation_id}` 三条从候选转为已绑定，总 719 → 716（候选 604）：
P1 2 / P2 3 / 下线候选 599 / 契约兜底桩 1 / 非前端绑定 55 / 占位别名 37。

P1 由 1 变 2 的是 `PUT /api/bi/dashboards/{dashboard_id}/links`：后端仍是本波次没动的 501，
脚本分类随相邻窗口文案变化而漂移（v221 桩 → v221b 下线候选 → v222 P1）。它不是漏接，
而是第二批「联动配置」的目标端点，函数体仍是 501，不做假绑定。注释三条之所以能离开候选，
是前端 `annotationApi` 的模板路径被池的路径匹配识别，不是靠改措辞。

剩余 7 条 BI 端点分布：links 读写 2 条（第二批，dashboard 落 jsonb 配置列）、drilldown 配置 2 条 +
execute 1 条（第三批，配置同 widget 级 jsonb，execute 依赖 `ChartService` 查询链路）、
export 1 条与 fullscreen 1 条（第四批，前端渲染能力，后端端点应下线而非补实现）。

## v224（BI 看板图表联动配置，716 → 714，-2；rebase 后重跑为 v225，数字一致）

`bi.analytics_dashboards.chart_link_config jsonb NOT NULL DEFAULT '[]'`（`20261209210000_bi_dashboard_chart_links.sql`，
ADD COLUMN 常量默认值不重写表，dashboards 既有 RLS 策略不动）+ `visualization.rs` 两个 links handler 真读写 +
`api/bi/chartLink.ts`（list/save）+ `DashboardEditor` 工具栏「图表联动」对话框 +
`BIDashboardPage` 进入编辑态前先读回配置。池里 `GET /dashboards/{dashboard_id}/links`（原下线候选）与
`PUT /api/bi/dashboards/{dashboard_id}/links`（原 P1）两条转为已绑定，候选 604 → 602、下线 599 → 598、
P1 2 → 1、总 716 → 714。

PUT 的请求体是**裸规则数组**（不是 `{ links: [...] }`），后端校验数组≤50、元素为对象、source/target 非空且不同、
id 与 field ≤64、同源同目标同字段不重复，规范化后只保留四个键整体覆盖写；GET 回 `data.links`。
前端在进入编辑态前先 GET，读不到就提示并取消进入编辑 —— 否则用户保存会把服务端规则静默覆盖成空。
新建看板必然无组件、无联动，保存时跳过 links 写入。

## v226（BI 组件级下钻配置，714 → 712，-2；rebase 后重跑为 v227，数字一致）

`bi.analytics_widgets.drilldown_config jsonb NOT NULL DEFAULT '{}'`（`20261209220000_bi_widget_drilldown_config.sql`）
+ `visualization.rs` 两个 drilldown config handler 真读写 + `api/bi/widgetDrilldown.ts` +
`BIVisualizationPage` 属性面板「下钻设置」区块（启用开关 + 路径下拉 + 保存）。池里
`GET/PUT /widgets/{widget_id}/drilldown` 两条（原下线候选）转为已绑定，下线候选 598 → 596、总 714 → 712。

配置形状 `{ enabled, path_id, levels }`：`path_id` 只存对 `bi.analytics_drilldown_paths` 的引用（UUID），
不复制 levels —— 路径改了组件侧不会看到旧副本；levels 只作展示层（≤8 层、每层 name 非空≤64、field ≤64）。
handler 校验：enabled 布尔、path_id 为 UUID 或 null、启用时 path_id 与 levels 至少一个；组件软删/不存在回 404。

没做的两条（本批不碰）：`POST /widgets/{id}/drilldown/execute` 依赖 `ChartService` 的真实查询链路，
`POST /widgets/{id}/export` 与 `GET /widgets/{id}/fullscreen` 本质是前端渲染 / 全屏视图能力，服务端没有
渲染管线，正确处置是把端点下线而不是补一个假 URL，留到下一批按「下线」处理。

## v229（BI 组件实时数据接线，600 → 599，-1，#1055）

`GET /widget/{id}/data/realtime`（`svc/analytics/src/modules/bi/widget.rs:765`）此前无前端入口：
属性面板的「预览数据」走的是 `/widget/{id}/data`。本批新增 `fetchWidgetRealtimeData`
（`apps/web/src/api/bi/widget.ts`，`WidgetRealtimeData{widget_id,payload,cached,cached_at}`），
在 `BIVisualizationPage` 属性面板加「实时数据」块：手动加载/刷新、`cached` 命中 Chip + `cached_at`、
payload JSON 预览；切换选中组件时清空上一个组件的结果，避免面板串数据。不做自动轮询。

池：候选 600 → 599、下线候选 596 → 595。

备注：`POST /widget/{id}/cache/invalidate` 与 `/cache/invalidate-all` 虽然也在这批候选里，但不做接线也不做
「保留」——它们清的是进程内 `WIDGET_CACHE`，多实例部署下只清本实例，且无租户隔离（任何租户可清掉全部租户的
缓存），属不安全能力，处置方向是下线；下线要动 `generated/openapi.d.ts`，等独立批次。

## v231（诊断残留 6 条下线，599 → 593，-6，#1079）

| 端点 | 判据 |
|---|---|
| finance `GET /events/published` | 内存事件管道自省，全仓 grep 除定义 + openapi 注册外零引用 |
| finance `POST /api/finance/events/route` | 手动事件路由，tag `Auto-Backfill`（文档自动补产物），零消费方 |
| finance `GET /finance/cqrs/views/voucher-summary` | CQRS 投影读视图，与已绑定业务查询并行，零消费方 |
| finance `GET /finance/cqrs/projection-progress` | 投影进度自省 |
| analytics `POST /widget/{id}/cache/invalidate` | 清进程内 `WIDGET_CACHE`，多实例只清本实例，无租户隔离 |
| analytics `POST /widget/cache/invalidate-all` | 同上，清全部组件缓存 |

四件套同批删：handler + `.route()` 挂载 + `openapi.rs` 注册 + DTO/roundtrip 测试（finance 顺带清
4 个未使用 import）。契约用 `cargo run -p topems-server --bin openapi-gen`（prune）重生成：
4267 → 4263 paths / 5794 → 5790 ops；analytics 两条原本未入权威 spec，故 paths 只减 4。
`scripts/ci/spec-floor.json` 手改下调并补审计说明（脚本 `--update` 只抬不降，降线必须手改+写理由）。

本地门禁全过：annotation-path 一致 5802 / 漂移 0、legacy 差额一致、doc-placeholder 三方一致、
operationId 5790 唯一、floor OK、两 crate `cargo check` 0 warning。

`generated/openapi.d.ts` 本批不动：仓库这份来自聚合产物（2440 paths / 1018 schemas），与权威
（4263 / 821）已漂移，`--authoritative` 重生成是 16k 行不可评审 diff，留给聚合产物统一批次。

## v233（finance 报表同比接线，593 → 592，-1，#1087）

| 能力 | 处理 | 说明 |
|---|---|---|
| finance `GET /api/finance/reports/year-over-year` | 接线 | 真实现（`financial_reports.rs:522`）：两期 `period_net_total` 汇总 `core_finance_ledger` 借贷净额，回 `current` / `previous_year` / `changes`（`net_change` + `growth_rate`）。新增 `reportApi.getReportYearOverYear` + `FinanceReportsPage`「同比净额」柱图，期间下拉为 `YYYY-MM` 且能解析出去年同月才发请求 |

同批比对但**不接线**的报表组条目：`period-over-period` 与已接 `/reports/comparison`+`/reports/trend` 等价
（单点 vs 区间，池脚本等价登记表只支持同路径骨架变体，跨路径登记不生效）；`item-details` 与已接
`/reports/account-ledger` 等价且后者字段更全；`financial-analysis/{period}` 是真实分析报告，接它属
「替换前端自算」的能力升级，单独排期；`comparative/{period}`、`export`、`export/batch`、
`consolidated/{id}/export` 为诚实 501（缺多期汇总或文件落盘）；`subscriptions/{id}/send-now` 是
admin-only 且无投递通道（501）；`subscriptions/{id}/history` 执行记录表未接通，返回空集。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第七批」。

## v237（analytics 导出任务 / 自助报表真实性，582 → 578 下线候选，#1106）

| 端点 | 处理 | 说明 |
|---|---|---|
| analytics `GET /reports/{id}/exports` | 假成功→501 | 原固定回空列表，导出任务表与文件存储均未接入 |
| analytics `GET /reports/exports/{job_id}` | 假成功→501 | 原对任意 job_id 编造 `status:"completed"` + `/download/placeholder` |
| analytics `GET /api/bi/reports/exports/{job_id}/download` | 假成功→501 | 原对任意 job_id 回 success 但无文件字节 |
| analytics `GET /report/{id}/query` | 假值→真值 | SQL 真执行但回填全 Null；改用 `shared::wrap_rows_as_json` + `read_json_rows` 按维度/指标投影真实值 |
| analytics `GET /report/{id}/export` | 仅表头→真实数据行 | 原来从不查 `bi.analytics_data`；改为同源取数（租户过滤 + 字段白名单 + 10,000 行上限）逐行写 CSV，`format=excel/xlsx` 明确 400 |

顺带把第十批写在本地的 `wrap_as_json_agg` / `read_json_rows` 提到 `svc/analytics/src/shared/mod.rs`
（`pub(crate)`，列名统一 `__bi_rows`），多维分析 5 条改为引用，消除跨模块复制漂移。

未改（核查结论）：`POST /api/bi/permission/filter` 已是诚实 501；`GET /drilldown/history` 是真 SQL 实现；
8 条业务专版（rs/lims/qms/ehs/pdm）走 `degraded_analytics` 统一 501。
`/dashboard/{id}/realtime` 与 `/dashboard/{id}/export|export/pdf|export/excel` 留下一批。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十一批」。

## v238（BI dashboard 实时/导出核查，582/578 不变，#1107）

| 端点 | 处理 | 说明 |
|---|---|---|
| analytics `GET /dashboard/{id}/realtime` | 核实为真实现 | 租户事务 + `ChartService` 真执行，失败 payload 带 error 不静默 |
| analytics `GET /dashboard/{id}/export` | 修 format 误读 | 只接受 `format=json`，pdf/excel 400 指路专用端点 |
| analytics `GET /dashboard/{id}/export/pdf` | 修静默降级 | widgets 查询失败原 `vec![]` 仍回 200 残文件，改 500 |
| analytics `GET /dashboard/{id}/export/excel` | 修静默降级 | 同上；并更正日志措辞（实际产出 CSV） |
| analytics `GET /visualization` | 已是诚实 501 | 无持久化可视化对象存储 |

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十二批」。

## v239（可视化创建 501 + U8 导入状态 404 语义，582/578 不变，#1110）

| 端点 | 处理 | 说明 |
|---|---|---|
| analytics `POST /visualization` | 假创建→501 | 只跑一次 `generate_chart` 并返回结果，不落任何对象、无 id；无持久化存储，与 GET 501 对齐 |
| finance `GET /api/finance/u8-import/{import_id}/status` | 真实现，修 404 | 真查 `finance.finance_u8_import_records`；`fetch_one` 遇不存在落 500，改 `fetch_optional` + `NotFound` |

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十三批」。

## v240（BI dashboard 克隆带组件，582/578 不变，#1125）

| 端点 | 处理 | 说明 |
|---|---|---|
| analytics `POST /dashboard/{id}/clone` | 假克隆→真克隆 | 原来只 INSERT 看板壳，widgets 不复制；改为同事务 `INSERT ... SELECT` 复制有效组件，失败回滚 |

核查未改：dashboard 列表三条（DB 真状态过滤已删）、get/patch/delete、create/import、share 四条
（含归属校验与过期过滤）、templates 五条都是从库读写的真实现。
已知缺陷登记：`get/update/clone` 的 `query!` SQL 未加 `deleted_at IS NULL`，需带库环境更新 `.sqlx` 才能改。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十四批」。

## v241（widget 缓存空实现修复，582/578 不变，#1128）

| 位置 | 处理 | 说明 |
|---|---|---|
| `WidgetCache::invalidate_by_dashboard` | 空实现→删除 | 原 `filter(|_entry| false)` 恒空转且零调用；改由 `delete_dashboard` 按组件 id 逐个真失效 |
| analytics `GET /widget/{id}/data` | 假成功→500 | 查询失败原回 `success:true` + payload.error，改 500，与 realtime 分支一致 |

登记局限：`/widget/{id}/data/realtime` 缓存命中不校验租户；`WIDGET_CACHE` 进程内、多实例仅清本实例；
widget 四条 SQL 缺 `deleted_at IS NULL`（等带库环境修）。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十五批」。

## v242（dashboard 刷新失败语义，582/578 不变，#1136）

| 端点 | 处理 | 说明 |
|---|---|---|
| analytics `POST /dashboard/{id}/refresh` | 假成功→500 | 组件缓存失效阶段的 txn 打开失败原来仍回 `success:true`；组件查询失败 `vec![]` 后仍回 `widgets_refreshed:true`。两处改 500 |

核查未改：`query_dashboard_realtime_data` 失败分支已正确；`bi/websocket.rs` 为真实现（归属校验 + 平台读通道 + 真图表查询 + 定时刷新）。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十六批」。

## v243（finance 报表导出真实化，582/578 不变，#1138）

| 端点 | 处理 | 说明 |
|---|---|---|
| finance `GET /reports/export` | 501→真实 CSV | 原来拼不存在的 `/exports/...`；改用共享 `build_report_csv`，返回 `text/csv` 附件 |
| finance `POST /api/finance/reports/export` | 501→真实 CSV | 原来返回编造的 file_size/download_url；同上，支持 balance_sheet / income_statement |

支持范围：`balance_sheet`（五段科目 + 7 合计）、`income_statement`（科目明细 + 8 指标）；其余类型 400（无真实数据源）。
契约无变化（`openapi-gen` 新增 0 条）。前端 finance 侧尚无导出入口，留下一批接线。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十七批」。

## v244（报表导出口径统一 + 前端接线，582/578 不变，#1141）

第十七批（#1138）的增强版 CSV 与页面法定报表不是同一套取数（增强版按租户全量、不看公司），
本批把四个导出入口统一到一个实现 `financial_reports::build_statutory_report_csv`：

| 端点 | 现状 |
|---|---|
| `POST /api/finance/reports/export` | 真实 CSV（法定报表、company_id 必传） |
| `GET /reports/export` | 同上（补 `company_id`/`period`/`currency_code`/`format` 等参数注解） |
| `GET /reports/balance-sheet/export` | 假 JSON → 真实 `text/csv` 附件 |
| `GET /reports/income-statement/export` | 假 JSON → 真实 `text/csv` 附件 |
| `GET /reports/cash-flow/export` | 假 JSON → 诚实 501（现金流分类数据源未接通） |

取数路径与页面 `GET /reports/balance-sheet` 完全一致：先取 `finance.financial_reports` 存档，
无存档才 `get_statutory_reports` 实时聚合。

前端 `FinancialAnalysisPage` 资产负债/利润表 tab 的「导出」按钮改调后端真文件（原来只拼 3～5 行汇总）。
`ReportQueryParams` 放宽 `org_id`、新增 `company_id`。

契约：单服务提取后精确替换 5 个 operation，paths/ops 仍 4254/5780，逐端点比对其余部分完全一致。
遗留：`check-openapi-coverage` 在 main 上即有 1 条 ERP 漂移（consolidation generate 未注册），非本批。

## v245（finance 明细账真实现 + 交易对手/维度明细诚实化，582/578 不变，#1143）

| 端点 | 现状 |
|---|---|
| `GET /reports/account-ledger` | 恒空 → 真实明细账（`finance.core_finance_ledger`，科目 + 期间闭区间，分页） |
| `GET /reports/dimension-detail` | 恒空数组 → 诚实 501（无按维度归集的余额/发生额表） |
| `GET/PUT /counterparty/customers(/{id})` | 空列表/原样回显 → 诚实 501（客户主数据在 CRM） |
| `GET/PUT /counterparty/suppliers(/{id})` | 空列表/原样回显 → 诚实 501（供应商主数据在 SRM/MDM） |

明细账新增 `FinanceService::get_account_ledger_range`：`account_id` / `account_code` 过滤 +
`period` 闭区间（`start_period`/`end_period`，单 `period` 等价同起同止），`ORDER BY voucher_date, id`；
handler 要求科目与期间范围必传（缺失 400，不返回全库流水），返回 `items/total/page/pagesize/total_pages`。

池数字不变：`reportApi.getAccountLedger` 仍无页面调用点，交易对手前端方法只在单测里被引用。

契约：同步 8 个 operation 的 `responses`（200 描述 + 新增 400/501），paths/ops 仍 4254/5780，其余 4246 个 operation 逐 leaf 比对零改动。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第十九批」。

## v246（forecasting 整模块内存桩诚实化，582/578 不变，#1146）

`svc/finance/src/modules/forecasting.rs` 文件内 `sqlx::` 出现 0 次，12 条端点全部内存现编：现金流预测写死金额（乐观 1,920,000 / 中性 1,420,000 / 悲观 1,520,000 一类）、预测准确度写死 87/89/85 + sample_count 180、预算差异硬编码「环比 12%」、智能告警用 `default_rules()` 每次现生成新 UUID 告警且创建/确认/解决均不落库（确认还会回填随机 `rule_id`）。

| 组 | 端点 | 现状 |
|---|---|---|
| 现金流预测 | `/forecasting/cash-flow/{period}`、`/scenarios`、`/accuracy` | 写死金额 → 诚实 501 |
| 预算差异 | `/forecasting/budget-variance/{period}`、`/trend`、`significant` | 写死差异项 → 诚实 501 |
| 智能告警 | `/forecasting/alerts`、`/alerts/summary`、`/alerts/rules` POST/PUT、`/alerts/{id}/acknowledge`、`/resolve` | 内存规则现编 → 诚实 501 |

12 条统一 `ApiResponse::not_implemented`，三组文案写明缺口。内部模拟算法与单测保留（pub 项不触发 dead_code），登记待整模块下线批次清理；不删路由以免契约一次掉 12 条 path。

契约：同步 12 个 operation 的 `responses`（200 改写 + 新增 501），paths/ops 仍 4254/5780，逐 leaf 比对零越界。两条注解 path 缺 `/api/finance` 前缀（既有缺陷），本次按仓库 spec 已有 path 对齐，不改 path。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十批」。

## v247（erp 主数据治理看板整模块诚实化，582/578 不变，#1148）

`svc/erp/src/modules/master_data_dashboard.rs` 文件内 `sqlx` 出现 0 次，8 条端点全部读写进程内 `LazyLock<GovernanceDashboardStore>`（HashMap）：widget 数据写死（客户 1280 / 供应商 860 / 物料 2100 / 产品 1540，合格率 92.5%，责任人张三李四王五），KpiCard 的 value 用 `refresh_interval × 0.3` 算出，`refresh` 只改时间戳，库里无治理看板表。

| 端点 | 现状 |
|---|---|
| `GET /api/erp/master-data-refs/dashboard/{id}` | 内存 store → 诚实 501 |
| `POST /api/erp/master-data-refs/dashboard` | 内存写入（重启即丢）→ 诚实 501 |
| `PUT /api/erp/master-data-refs/dashboard/{id}` | 内存更新 → 诚实 501 |
| `DELETE /api/erp/master-data-refs/dashboard/{id}` | 内存删除 → 诚实 501 |
| `GET /dashboard/{id}/data` | 写死 widget 数据 → 诚实 501 |
| `GET /dashboard/kpi/summary` | 写死 KPI 汇总 → 诚实 501 |
| `POST /dashboard/{id}/refresh` | 假刷新（只改时间戳）→ 诚实 501 |
| `GET /dashboard/stats` | 内存统计 → 诚实 501 |

删除 164～588 行内部实现段（内存 store + 写死生成器），只留请求 DTO 与 handler；types 保留待整模块下线清理。

契约：同步 8 个 operation 的 `responses`（200 改写 + 新增 501），paths/ops 仍 4254/5780，逐 leaf 比对零越界。

附带结论：settlement_center 的 `/api/finance/api/core/settlement-center/...` 双前缀是**真实对外路径**（`nest("/api/finance")` + 模块内完整路径），`check-route-annotation-paths` 确认一致，注解未改；改相对路径属接口迁移，需单独评估。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十一批」。
## v248（erp 主数据质量闭环整模块诚实化，582/578 不变，#1150）

`svc/erp/src/modules/master_data_quality_loop.rs`（1737 行）文件内 `sqlx` 出现 0 次，26 条端点全部读写进程内 `OnceLock<Arc<QualityLoopStore>>`（`Mutex<Vec>` / `Mutex<HashMap>`）：建工单直接 push 内存并回「质量工单创建成功」，状态流转只改内存，历史首条写死 `actor: "system"`；修复流执行结果内存拼接；数据域与所有权矩阵存 HashMap；闭环统计对内存计数、重启归零。

| 组 | 端点 | 现状 |
|---|---|---|
| 质量工单 | `tickets` 的 create/list/get、`{id}/assign|start|submit|verify|close|reject|escalate|history` | 内存 push / 假成功 → 诚实 501 |
| 修复工作流 | `repair-workflows` create/list/get、`{id}/execute|approve|verify`、`{id}/steps/{idx}/execute` | 内存执行（legacy 表已下线）→ 诚实 501 |
| 所有权 | `domains` CRUD 4 条、`ownership-matrix/{entity_type}` get/put、`entities/{entity_type}/owner` | 内存 HashMap → 诚实 501 |
| 统计 | `quality/loop-stats` | 内存计数 → 诚实 501 |

`erp.repair_workflows` / `erp.repair_steps` 已在 `database/migrations/20261207190000_drop_legacy_erp_repair_tables.sql` 下线（本地 0 行、生产从未存在、代码零 SQL 引用），迁移注释即写明「修复流实际落在内存 OnceLock」。

26 条统一 `ApiResponse::not_implemented`（四组文案），删除「内存存储」段与不再使用的 `Arc` / `Mutex` 导入，types 与请求 DTO 保留待整模块下线清理。

契约：同步 26 个 operation 的 `responses`（保留原 200 的 content，新增 501/500 纯描述），paths/ops 仍 4254/5780，逐 leaf 比对 52 处差异全部落在目标 op 内。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十二批」。
## v249（erp 质量 AI 诚实化 + 质量报告/趋势吞错修复，582/578 不变，#1153）

`svc/erp/src/modules/master_data_quality_ai.rs`（1239 行）`sqlx` 0 次，6 条端点全部对着 `build_entity_profiles()` 硬编码的 6 域样本（C001 优质客户A、C002 盛达贸易集团…）做评分/异常检测/线性回归预测，结果存 `LazyLock<QualityAiStore>`；注释声称「真实数据由 MDM_GRAPHQL_STORE 派生」但代码无派生逻辑。

| 端点 | 现状 |
|---|---|
| `GET /api/erp/master-data/quality-ai/anomalies` | 写死样本检测 → 诚实 501 |
| `GET /api/erp/master-data/quality-ai/predict/{id}` | 写死样本线性回归 → 诚实 501 |
| `POST /api/erp/master-data/quality-ai/predict/{id}` | 同上 → 诚实 501 |
| `GET /api/erp/master-data/quality-ai/stats` | 内存计数 → 诚实 501 |
| `POST /api/erp/master-data/quality-ai/score/{id}` | 写死样本评分（不在池）→ 诚实 501 |
| `POST /api/erp/master-data/quality-ai/batch-score` | 同上（不在池）→ 诚实 501 |

同批修两处「错误当成功 + 缺数据现编」（都是真 SQL，不改查询）：
- `get_quality_trend`（`master_data_quality_trend.rs`）：原 `if let Ok(rows)` 吞查询错误，且无报告日期用 `85.0 + (i%5)*3.0`、`(timestamp%100)/5.0` 现编分数/检查数/问题数；现改为错误返回 500、删除编造分支。
- `get_quality_report`（`master_data_quality_rules.rs`）：原 Err 返回 `success(空列表)`；现返回 500，坏行解析失败改为 warn 后跳过。

契约：同步 8 个 op 的 `responses`（6 条质量 AI 加 501、trend/report 加 500），paths/ops 仍 4254/5780，逐 leaf 比对 15 处差异全部在目标 op 内。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十三批」。
## v250（erp 主数据匹配/自动分类诚实化，582/578 不变，#1158）

`master_data_matching.rs`（842 行，0 sqlx，4 条）与 `master_data_classification.rs`（895 行，0 sqlx，6 条）共用 `build_entity_profiles()` 的硬编码 6 域样本（客户电话统一 13800138000、地址统一「北京市朝阳区」、物料价格统一 99.50、供应商等级统一 A）；分类树与规则也是 `build_preset_categories()` / `build_preset_rules()` 写死，`learn-rule` 只 push 内存 Vec，匹配/重复组结果存 `LazyLock`。

| 模块 | 端点 | 现状 |
|---|---|---|
| 匹配 | `find-matches/{id}`、`duplicates`、`duplicate-groups`、`suggest-merge` | 写死样本相似度 → 诚实 501 |
| 分类 | `classify-entity`、`batch-classify`、`suggest-tags/{id}`、`categories`、`learn-rule`、`stats` | 写死分类树/规则 → 诚实 501 |

删除 `EntityProfile`、`build_entity_profiles()`、六个相似度函数、`weighted_match`、两套 store 与初始化器、预设分类树/规则、`tfidf_score`/`apply_rules`/`classify_entity_internal`/`build_category_path`/`suggest_tags_internal`；文件从 842→312、895→194 行。types 与请求 DTO 保留。

契约：同步 10 个 op 的 `responses`（200 改写 + 新增 501/500），paths/ops 仍 4254/5780，24 处 leaf 差异全在目标 op 内。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十四批」。
## v251（erp MDM 全生命周期 mdm-v49 整家族诚实化，582/578 不变，#1160）

`svc/erp/src/modules/mdm_v49*.rs` 五文件约 2950 行，`sqlx` 0 次，共用 `LazyLock<LifecycleStore>`（entities/retirement_plans/archive_policies/archive_records/events 五容器），启动时 `ensure_initialized()` 现编种子（财务凭证 3 年→Glacier、客户主数据 5 年→Cold、停用物料 1 年→Warm、阿里巴巴集团/C0001/zhangsan/lisi 等）；库里无生命周期/退役/归档表。

| 组 | 端点 | 现状 |
|---|---|---|
| 生命周期 | entities 的 list/create/get、`transition`、`tasks`、`events` | 内存 map → 诚实 501 |
| 退役 | plans 的 create/list/get、assess/notify/confirm/execute、cancel/rollback（含 `_verb` 别名） | 内存 Vec → 诚实 501 |
| 归档 | policies CRUD（含 `_verb`）、run、records list/get/restore | 内存 Vec → 诚实 501 |
| 统计 | `stats/{lifecycle,archive,retirement}`、`dashboard`、`sla/check` | 内存计数 → 诚实 501 |

删除 `LifecycleStore`、`get_lifecycle_store`、`ensure_initialized`（含全部种子）、`default_tasks_for`、`record_event`、`json_first_*`/`payload_first_str`；types 保留。文件规模 types 715→414、archive 876→282、retirement 588→221、stats 448→117、lifecycle 327→110。

`retirement_audit_ratchet.rs` 随实现下线改写守护目标：从「executed_by/rolled_back_by 写进内存计划」改为「每条 handler 必须 501、不得再出现 `ApiResponse::success`、`let _ = req;`、`plans.first_mut()`」，待退役表落地后重新收紧为 SQL 落库断言。

契约：同步 38 个 op 的 `responses`（200 改写 + 新增 501/500），paths/ops 仍 4254/5780，105 处 leaf 差异全在目标 op 内。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十五批」。
## v252（erp 主数据同步 / 同步 V2 / 合规审计诚实化，582/578 不变，#1161）

三份文件 `sqlx` 均 0 次：

- `master_data_sync.rs`（1101→561，11 条）：`SyncStore` 内存 Vec，私有 `simulate_sync_step` 直接 `let _ = (target_system, operation); true`——任何目标系统、任何操作恒成功；死信重放只改内存状态。
- `master_data_sync_v2.rs`（706→380，6 条）：`lazy_static` 的 `SYNC_ENGINE_V2_STORE`，`new()` 启动时生成 `tenant-a/b/c × 3` 条假任务，状态按 `i%4` 编、失败原因「同步失败: 网络超时 #i」。
- `master_data_compliance_audit.rs`（1033→429，9 条）：`LazyLock<ComplianceAuditStore>` + `ensure_compliance_audit_initialized()` 预置写死的合规规则与审计发现，框架/评级/报告/评分卡全部内存计算。

| 模块 | 端点 | 现状 |
|---|---|---|
| 同步 | jobs 的 create/get/list、retry/cancel、`compensate`、`stats`、dead-letters 的 list/replay/batch-replay/delete | 内存模拟、恒成功 → 诚实 501 |
| 同步 V2 | jobs 的 create/list/get、dead-letters retry/batch-retry、`stats` | 内存种子任务 → 诚实 501 |
| 合规审计 | audit 的 rules list/create、`check`、`findings`、resolve、`report`（get/post）、`scorecard`、`stats` | 内存规则/发现种子 → 诚实 501 |

删除 `SyncStore`/`get_sync_store`/`execute_sync_job`/`simulate_sync_step`/`simulate_compensation`、`SYNC_ENGINE_V2_STORE` 及种子、`ComplianceAuditStore` 与全部私有业务函数；types 与请求 DTO 保留。

| 组 | 200 | 204 | 501 | 500 |
|---|---|---|---|---|
| sync（11） | 保留 10 条带 content 的 200 | delete 204→200 | 11 | 11 |
| sync_v2（6） | 保留 6 条带 content 的 200 | — | 6 | 6 |
| compliance（9） | 保留 9 条纯 description 的 200 | — | 9 | 9 |

契约：同步 26 个 op 的 `responses`，paths/ops 仍 4254/5780，54 处 leaf 差异全在目标 op 内。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十六批」。

## v253（erp 知识图谱 / 元数据 / 血缘影响 / 数据目录整家族诚实化，582/578 不变，#1163）

四份文件 `sqlx` 均 0 次，共 42 条端点：

| 文件 | 规模 | 端点 | 内存形态 | 现状 |
|---|---|---|---|---|
| `master_data_graph.rs` | 2055→619 | 14 | `KnowledgeGraphStore` 六个 `RwLock<Vec<_>>`，6 域硬编码节点（C001 华信科技有限公司 / C002 盛达贸易集团 / C003 恒泰制造股份） | 诚实 501 |
| `master_data_metadata.rs` | 899→378 | 11 | `MetadataStore` 三个 Mutex，预置 `schema-customer-v1`「客户元数据」 | 诚实 501 |
| `master_data_lineage_impact.rs` | 1299→341 | 10 | `LineageTraceStore`，8 域与 CUST001/002/003 现编血缘图 | 诚实 501 |
| `master_data_catalog.rs` | 694→247 | 7 | `DataCatalogStore`，预置 `catalog-001`「客户主数据」（销售部/张三） | 诚实 501 |

删除四个 store 与初始化器（含种子）、图算法与推荐引擎、血缘/影响/目录私有实现；清掉 `LazyLock`/`RwLock`/`HashSet`/`VecDeque`/`TopemsError` 导入；types 与请求 DTO 保留。

契约：同步 42 个 op 的 `responses`（保留 200，新增 501/500 纯描述），paths/ops 仍 4254/5780，84 处 leaf 差异全在目标 op 内。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十七批」。

## v254（erp 服务注册诚实化 + HR 代理假成功修复，582/578 不变，#1164）

| 对象 | 规模 | 端点 | 现状 |
|---|---|---|---|
| `master_data_service_registry.rs` | 439 行，0 sqlx | 6 | 预置 svc-erp/svc-crm/svc-finance/svc-hr 四条硬编码服务（endpoint `http://erp:8080`，状态一律 healthy），注册/心跳只改内存 → 诚实 501 |
| `hr_proxy.rs` | 真代理 | 15 | 下游 404 被改写成 200+success:true+data:null、下游故障 body 写 502 但 HTTP 200 → 透传 404 / 真实 502，注解补 404/502 |

排除项（不是假数据）：`health.rs`（真 DB 健康检查）、`procurement_e2e.rs`（纯计算校验器，输入由调用方传入）。
遗留项：`master_data_gateway` 4 条、`master_data_maturity` 4 条前端已接线（`mdmGateway.ts`/`MdmGatewayPage.tsx`/`mdmRefs.ts`），需真实现或前后端一起下线，单改 501 会断页面。

契约：同步 21 个 op 的 `responses`（6 个 501/500、15 个 404/502），paths/ops 仍 4254/5780，42 处 leaf 差异全在目标 op 内。

明细见 `docs/design/fe-api-unused-methods-triage.md` 的「第二十八批」。

## v255（MDM 网关改真转发 + aggregate 501，582/578 不变，#1165）

`master_data_gateway` 4 条（`mdm_gateway_route` / `mdm_gateway_batch` / `mdm_gateway_aggregate` /
`mdm_gateway_stats`）前端已完整接线，本批不再 501 化，而是把 route/batch 改成真实 HTTP 转发到
`MONOLITH_SERVICE_URL`（回落 `${ERP_PORT:-8010}`）、aggregate 明确 501、stats 改真实计数器与真实
前缀路由清单。池不变（582/578）：4 条均为前端绑定项，本就不在候选内。

## v256（成熟度评估合成数据清理，582/578 不变，#1169）

`master_data_maturity` 4 条（assess / history / compare / improvement-plan）改 501，删除
`build_synthetic_assessment` 与预置两次「历史评估」的合成实现（文件 549→201 行），保留契约类型。
前端仅 `mdmRefs.ts` 的 `compareMaturity` 导出、无页面消费，501 不断 UI。池不变：582 候选 / 578 下线候选。

## v257（MDM GraphQL 假实现清理，582/578 不变，#1173）

`master_data_graphql` 的 `graphql_endpoint` 由「14 个 contains 分支 + 30 条示例实体」改为 501，
删除 `MdmGraphqlStore` 与 13 个 `handle_*`（1028→372 行），保留类型与 13 个序列化单测。
前端三端零引用，不影响页面。池不变：582 候选 / 578 下线候选。

## v258（finance CQRS 内存态清理，582/578 不变，#1174）

`finance/cqrs_routes.rs` 8 条走进程内 `CqrsContext`（内存事件存储 + 内存视图）的端点改 501，
其中 `rebuild_views` 先保留 finance:admin 强制检查；同文件 `list_events_paginated` / `replay_view`
已走 `PgCqrsContext`，保持不动。前端三端与其它服务均不调用该前缀。池不变：582 候选 / 578 下线候选。

## v259（finance 事件管道/Saga 内存模拟清理，582/578 不变，#1177）

`finance/event_routes.rs` 8 条（handlers / process / sagas 列表与详情 / start / compensate /
saga stats / pipeline stats）由进程内模拟改为 501：事件只进内存发布器、副作用无执行者、
Saga step 不发真实调用且不落库。域层 `EventPipeline`/`SagaCoordinator` 保留供单测。
前端三端与其它服务零引用。池不变：582 候选 / 578 下线候选。

## v260（BI 诚实 501 的 HTTP 状态修复，585/581，#1180）

`bi/visualization.rs`、`bi/predictive_analysis.rs`、`bi/row_level_permission.rs`、
`report/report.rs` 共 14 个未实现端点，由「HTTP 200 + body code 501」改为真实 501（返回类型改
`ApiResponse`，`IntoResponse` 按 code 生成状态），契约 responses 同步收敛。池 582→585
（585 候选 / 581 下线候选，3 条契约兜底桩不再命中）。

## v261（BI 领域 KPI 降级端点真实 501，585/581 不变）

`bi/analytics.rs` 36 个领域 KPI 端点（含 7 个 legacy alias）的 `degraded_analytics` 改
`ApiResponse<Value>`，HTTP 状态由 200+body 501 变为真实 501；`get_module_analytics` 未知模块
返回真实 400；契约 36 个 op responses 同步收敛；单测与集成测试断言改读 `resp.code`。
池不变：585 候选 / 581 下线候选。

## v262（IAM auth 错误分支真实 HTTP 状态，585/581 不变，#1186）

`unified-core/iam/auth.rs` 的 `register` / `forgot_password` / `reset_password` 改用 `err_json`
helper 返回真实状态（400/403/409/500/503），不再「200 + body 错误码」；三段 utoipa responses 与
3 个 op 的契约同步。同文件 `list_sessions` / `delete_session` / `revoke_all_sessions` 仍为
`Json(json!{{"code":400}})` 返回 200，未处理。池不变：585 候选 / 581 下线候选。

## v263（IAM 会话管理与 login/logout 残留，585/581 不变，#1193）

`unified-core/iam/auth.rs` 的 `list_sessions` / `delete_session` / `revoke_all_sessions` 13 处
`Json(json!{"code":N})` 改 `err_json`（真实 400/404/401/500），`login` 与 `logout` 两处只加了
`.into_response()` 却没配 `StatusCode` 的 500 分支一并修正。三个 sessions op 的契约 responses 同步。
至此该文件内已无「200 + body 错误码」。池不变：585 候选 / 581 下线候选。

## v264（IAM 岗位端点真实 HTTP 状态，585/581 不变，#1197）

`unified-core/iam/position.rs` 5 个 handler 的 21 处 `Json(error_value(...))` 改 `err_json`，
get/update/delete 的 404 由 body 错误码变为真实 404；契约 3 个 op responses 同步。
池不变：585 候选 / 581 下线候选。

## v265（IAM 角色与角色权限端点真实 HTTP 状态，585/581 不变，#1200）

`unified-core/iam/role.rs` 的 `json_error` helper 由 `Json<Value>` 改 `Response` 后，73 处错误返回
（含 18 处裸 `Json(error_value)`）全部变为真实 400/403/404/409/500；8 个 handler 签名与成功分支
同步，契约 8 个 op responses 补齐。池不变：585 候选 / 581 下线候选。

## v266（IAM 用户权限与用户岗位端点真实 HTTP 状态，585/581 不变，#1202）

`unified-core/iam/user_permission.rs`（33 处中的 17 处错误返回）与 `user_position.rs`（16 处）
改为 `err_json` 真实状态；`user_positions_response` 辅助函数返回 `Response`；契约 3 个 op 同步。
池不变：585 候选 / 581 下线候选。

## v267（IAM 权限校验与权限管理端点真实 HTTP 状态，585/581 不变，#1205）

`unified-core/iam/permission_verify.rs`（12 处）与 `permission.rs`（9 处）改 `err_json`；
`create/update/delete_permission` 由「200 + body 501」变真实 501；契约 7 个 op 同步。
池不变：585 候选 / 581 下线候选。

## v268（IAM 用户资料与偏好端点真实 HTTP 状态，585/581 不变，PR #1207）

`unified-core/iam/user/profile.rs`（10 处）与 `profile_ext.rs::get_my_permissions`（4 处）改
`err_json`；契约 4 个 op 同步。`PUT /iam/users/me` 的 409/400 契约失真留作后续。
池不变：585 候选 / 581 下线候选。

## v269（文件上传与文件管理端点真实 HTTP 状态，585/581 不变，PR #1208）

`file/upload.rs`（8 处）与 `file/manage.rs`（12 个 handler、85 处）错误分支改真实状态；
spec 13 个 op responses 同步（`files/stats` 原本已声明 500，无变化）。池不变：585 候选 / 581 下线候选。

## v270（IAM 资源级 ACL 端点真实 HTTP 状态，585/581 不变，PR #1209）

`iam/resource_permission.rs` 的 `json_error` 改为返回 `Response`，连带 `parse_batch`/`parse_effect`/
`parse_acl_list_query` 的 `Err` 类型；7 个 handler 改真实状态，spec 7 个 op 补 500。
至此 unified-core 的裸 `Json(error_value)` 已清零。池不变：585 候选 / 581 下线候选。

## v271（BI 可视化端点真实 HTTP 状态，585/581 不变，PR #1210）

`analytics/bi/visualization.rs` 10 个 handler、55 处错误返回改真实状态（新增 err_body/err_json，
签名统一 Response），spec 11 个 op 同步。已是 ApiResponse 501 的 5 个 handler 未动。
池不变：585 候选 / 581 下线候选。

## v272（BI 对比分析与下钻路径端点真实 HTTP 状态，585/581 不变，PR #1212）

`bi/comparison_analysis.rs`（45 处）与 `bi/data_drilldown.rs`（44 处）错误返回改真实状态；
spec 15 个 op 同步。池不变：585 候选 / 581 下线候选。

## v273（BI 数据集与多维分析端点真实 HTTP 状态，585/581 不变，PR #1214）

`bi/dataset.rs`（43 处）与 `bi/multidimensional_analysis.rs`（43 处）错误返回改真实状态；
spec 11 个 op 新增错误码。池不变：585 候选 / 581 下线候选。

## v274（BI 自助报表与数据源端点真实 HTTP 状态，585/581 不变，PR #1215）

`bi/self_service_report.rs`（39 处）与 `bi/datasource.rs`（39 处）错误返回改真实状态；
spec 8 个 op 新增错误码。池不变：585 候选 / 581 下线候选。

## v275（BI 同步记录与行级权限端点真实 HTTP 状态，585/581 不变，PR #1216）

`bi/sync_records.rs`（37 处）与 `bi/row_level_permission.rs`（34 处）错误返回改真实状态；
新增 `response_json` 读取 Response body 供 3 处 handler 间组合调用复用；spec 7 个 op 同步。
池不变：585 候选 / 581 下线候选。

## v276（BI 仪表盘 CRUD 与模板端点真实 HTTP 状态，585/581 不变，PR #1217）

`bi/dashboard/crud.rs`（29 处）与 `bi/dashboard/templates.rs`（29 处）错误返回改真实状态；
spec 9 个 op 新增错误码。池不变：585 候选 / 581 下线候选。

## v277（BI 图表组件与仪表盘分享端点真实 HTTP 状态，585/581 不变，PR #1218）

`bi/widget.rs`（26 处）与 `bi/dashboard/share.rs`（22 处）错误返回改真实状态；
spec 8 个 op 新增错误码。池不变：585 候选 / 581 下线候选。

## v278（BI 报表与调度端点真实 HTTP 状态，585/581 不变，PR #1219）

`report/report.rs`（24 处）与 `report/schedule.rs`（26 处）错误返回改真实状态；
spec 16 个 op 新增错误码。池不变：585 候选 / 581 下线候选。

## v279（BI 订阅/实时刷新/报表模板/仪表盘导出端点真实 HTTP 状态，585/581 不变，analytics 域清零，PR #1220）

`report/subscription.rs`（21）、`bi/dashboard/realtime.rs`（14）、`report/template.rs`（13）、
`bi/dashboard/export.rs`（4）错误返回改真实状态；spec 16 个 op 新增错误码。
池不变：585 候选 / 581 下线候选。至此 analytics 域失真返回全量为 0。

## v280（邮件端点真实 HTTP 状态，585/581 不变，PR #1221）

`communication/mail.rs`（42 处）错误返回改真实状态；spec 6 个 op 新增错误码。
池不变：585 候选 / 581 下线候选。

## v281（通知中心端点真实 HTTP 状态，585/581 不变，communication 域清零，PR #1222）

`communication/notification.rs`（186 处、75 个 handler）错误返回改真实状态；
同步修 `resolve_user_id` 返回类型与 `list_channels` 计数静默回退；spec 37 个 op 新增错误码。
池不变：585 候选 / 581 下线候选。至此 communication 域失真返回全量为 0。

## v282（文件下载/预览/缩略图端点真实 HTTP 状态，585/581 不变，全仓清零，PR #1223）

`unified-core/file/download.rs` 三处 `Err((StatusCode::OK, json!{"code":404}))` 改真实 404；
spec 4 个 op 补 404。池不变：585 候选 / 581 下线候选。至此全仓失真返回实测为 0。

## v283（前端 5xx 错误可读化，585/581 不变，PR #1224）

`apps/web/src/api/client.ts` 响应拦截器补 5xx 分支：500/502/504 统一可读兜底、501 透出后端文案；
原始 message 留 `originalMessage`。池不变：585 候选 / 581 下线候选。

## v284（DB 静默归默认值治理第一刀，585/581 不变，PR #1226）

新增 `scripts/ci/report-silent-db-default.py` 与 `docs/quality/silent-db-default-inventory.md`
（存量 133 处 / 77 文件）；`mobile/stats.rs` 16 条统计语句、`flow/monitor.rs` 6 处
改 DB 错误即 500。池不变：585 候选 / 581 下线候选。

## v285（Core 租户域 CoreResponse 恒 200 失真治理，585/580，PR #1229）

`svc/unified-core/src/modules/tenant/handlers.rs` 82 个 `Json<CoreResponse<T>>` handler 改返回 `Response`，
172 处 `CoreResponse::error(..)` 按语义落 400/403/404/500，13 处 DB 静默回退改 500，
`tenant_billing_default` 改 `Result<Value, Response>`；spec 补 28 个错误响应项。
池：585 候选 / 580 下线候选（`/api/core/tenant/{id}/get` 补 404 后判定变化 1 条）。

## v286（插件注册中心 CoreResponse 恒 200 失真治理，585/580，PR #1230）

插件注册中心 6 个 handler 文件 + `unified-core/migration/handlers.rs` 共 49 个 handler 改返回 `Response`，
134 处 `CoreResponse::error(..)` 按语义落 400/404/500，spec 补 33 个错误响应项；
DB 静默存量清单 133/77 → 119/76。池：585 候选 / 580 下线候选，P0 0 / P1 2。

## v287（AI 域 Json(ApiResponse) 恒 200 失真治理，585/580，PR #1232）

AI 域 18 个文件 141 个 handler 由 `Json<ApiResponse<T>>` 改回 `ApiResponse<T>`，419 处
`Json(ApiResponse::..)` / `Json(api_success(..))` 去壳，状态按 `code` 生效；`dsh_ai_enhanced_handlers.rs`
自定义 `ApiResponse` 补 `IntoResponse`；spec 补 37 个错误响应项；11 处测试断言改 `resp.`。
池：585 候选 / 580 下线候选，P0 0 / P1 2。

## v288（非 AI 域 Json(ApiResponse) 收尾，585/580，PR #1235）

34 个 handler（finance 9、unified-core routes 13、rd 3、gis 2、其余服务各 1）改返回 `ApiResponse`，
62 处 `Json(ApiResponse::..)` 去壳；finance 两文件的本地 `ApiResponse` 补 `IntoResponse`；
`shared-bootstrap` 两个健康检查 helper 同步改返回类型。spec 补 2 个响应项。池：585 候选 / 580 下线候选。

## v289（DB 静默第二刀，585/580，PR #1241）

TMS 分析 7 处、通告中心 4 处、CRM 商机统计 7 处（另 3 处 warn 降级一并升级）改真实 500；
通告中心 `fail()`/`ok()` helper 由 `Json<Value>` 改 `Response`，19 个 handler 随之改返回类型，
19 个 op 补 4xx/5xx。DB 静默清单 119/76 → 104/73。

## v290（DB 静默第三刀，585/580，PR #1245）

finance 列表 4 处、mobile 审批 4 处、wms 分析 4 处、finance 对账存在性 3 处改真实 500；
spec 补 6 个 500 响应项。DB 静默清单 104/73 → 89/69。

## v291（DB 静默第四刀 + 通告摘要 helper，585/580，PR #1257）

BI 列表 1 处、EHS 4 处改真实 500；PDM 事件计数 3 处、shared-event 重试队列 3 处、BI 白名单 1 处补
`tracing::warn!` 后保留降级；`notification_digest.rs` 18 handler / 15 op 去掉 `Json<Value>` 恒 200 错误封装。
DB 静默清单 89/69 → 75/63。

## v292（DB 静默第五刀，585/580，PR #1272）

erp 客户统计与最近客户、销售订单统计两个分组、finance 模板使用统计与生成规则、模板分录列表与单条
查询、hrm 工资明细与分页 total、员工编号唯一性校验，共 12 处改真实 500；其中 `exists` 失败返回
`false` 会放行重复工号创建，风险最高。spec 补 5 个 500。DB 静默清单 75/63 → 63/57。

## v293（分页 total 静默，585/580，PR #1278）

communication 两个列表、crm 客户、hrm 通讯录、scm MRP 计划、srm 招标与询价、wms 批次 / 序列号 /
调拨单，共 10 处分页 total 由「失败归 0」改真实 500；顺带把 crm 客户列表主体查询的 `vec![]`
静默降级一并改 500。spec 补 9 个 500。DB 静默清单 63/57 → 53/47。

## v294（存在性校验与写入金额静默，585/580，PR #1285）

6 处「存在性/归属校验失败被当成不存在」改真实 500：integration 取消同步、master-data 血缘按 id 刷新、
lims 集成任务、wms 上架策略、qms 添加检验项、scm 新增订单行；3 处写入计算静默回退改 500：
scm 调价变更单号、申请转订单总额、占位明细重算总额。spec 补 3 个 500。DB 静默清单 53/47 → 44/39。

## v295（平台级 flow/审计/IAM 计数，585/580，PR #1289）

flow 表单定义与实例分页 total、实例历史任务查询、流程统计总数、系统审计分页与统计 total、
IAM 角色权限集合、用户真实角色集合，共 8 处改真实 500。spec 补 3 个 500。
DB 静默清单 44/39 → 36/32。

## v296（MES/WMS/PDM/插件市场/PM/RD 分页与归属校验，585/580，PR #1294）

MES 优化报告订单总数、材料计划分页 total、检验记录与巡检归属 COUNT、WIP 调拨流水 total；
WMS 同步记录与同步明细分页 total、波次拣货 total、删除仓库前主数据快照；
PDM 仪表盘 BOM 总数与文档搜索 total；插件市场总数；PM 项目创建趋势；RD 部署列表 total。
共 15 处改真实 500。spec 补 5 个 500。DB 静默清单 36/32 → 21/19。

## v297（DB 查询静默清零，585/580，PR #1300）

EHRS/HRM/LIMS/master-data/SCM/SRM 共 19 处 DB 查询失败改真实 500：危害因素引用计数、合同续签与培训课程、
仪器协议分布、条码租户上下文、恢复点与生命周期策略详情、合同覆盖、补明细金额与行数、
报价提交前明细数、终止前行数、完整性报告总数、撤回前明细、挂料计数、同步记录与明细 total、
SRM 供应商存在判断。另 3 处（类别字典、版本配置重载、超管目录回显）改为 `match` + `warn!` 显式降级。
spec 补 6 个 500。DB 静默清单 21/19 → **0/0**。

## v298（communication IM 错误信封，585/580，PR #1303）

IM 子模块（im.rs 27、im_friends 5、im_groups 6，共 38 个 handler）由 `Json<Value>` 改 `Response`，
`ok()/fail()` 按业务码出真实 HTTP 状态。body 信封与 URL/入参不变。spec 补 3 个 500。
剩余 `-> Json<Value>` 96 处。

## v299（通知中心错误信封，585/580，PR #1307）

webhook 12、push_config 8、provider 6、template_extra 5、batch 3，共 34 个 handler 由 `Json<Value>`
改 `Response`，`fail()` 按 code 出真实状态。spec 补 35 个 500（均在 communication/notification 前缀）。
`-> Json<Value>` 96 → 79。

## v300（flow 定义扩展与运行时，585/580，PR #1312）

compare_versions / copy_workflow / export_workflow / flow_health / flow_performance /
flow_performance_reset / test_rule 共 7 个 handler 由 `Json<Value>` 改 `Response`，
fail 按 code 出真实状态。spec 补 7 个 500。`-> Json<Value>` 79 → 68。
flow 的 history/record 6 个 handler 为桩实现（不查库、恒返回空成功），登记为待接功能，不纳入。

## v301（flow 表单定义与表单实例，585/580，PR #1319）

form.rs 18 个 + form_instance.rs 14 个 handler 由 `Json<Value>` 改 `Response`，
`fail` 的 400/404/409/500 直接透出真实状态。spec 补 30 个 500。`-> Json<Value>` 68 → 35。

## v302（flow 实例与任务扩展动作，585/580，PR #1323）

instance_extra 12 个 + task_extra 9 个 handler 由 `Json<Value>` 改 `Response`，
spec 补 20 个 500。flow 模块 `-> Json<Value>` 清零；全仓剩 6 处（dashboard_module 3、
ai settings 1、integration 测试桩 2）。

## v303（AI 配置与 dashboard，585/580，PR #1331）

get_settings / financial_summary / account_balance 改 `Response`，缺租户 400、DB 与事务失败 500、
provider 未注册 503；顺手清掉 `let _ = commit` 与 `.unwrap_or(0.0)` 两处静默。
spec 补 ai settings 的 400/500 与 dashboard 两 op 的 503。全仓 `-> Json<Value>` 仅剩集成测试桩 2 处。

## v304（Web Push 错误信封，585/580，PR #1335）

web_push 5 个 handler 改 `Response`；退订 `.unwrap_or(0)`、投递后记账 `let _ =` 三处静默清理；
test_push 全失败 → 502、无订阅 → 409。spec 补 409/502。

## v305（OpenAPI 端点兜底 + 已知局限登记，585/580，PR #1338）

openapi_json 序列化失败改 500（原返回空 `{}`）。新增「已知局限与豁免清单」：flow history/record
6 个桩实现、iam 密码策略与安全设置 2 处硬编码、feature_flag/server_modules/all_tools_health
3 处无错误路径、集成测试桩 2 处。

## v306（写操作静默巡检，585/580，PR #1342）

新增 `report-silent-write.py` + `docs/quality/silent-write-inventory.md`：写操作静默 271 处 /
105 文件（丢弃 SQL 结果 123、写事务提交丢弃 148）。只度量，分批处置。

## v307（租户写事务 commit 检查，585/580，PR #1346）

`tenant/handlers.rs` 11 处写事务提交失败改 500（租户增删改、模块开通、成员增删改角色、用量采集落库），
`collect_tenant_usage` 两处「失败回 200」清除。写操作静默 271/105 → 259/104，本文件归零。

## v308（租户只读端点空数据假成功，585/580，PR #1347）

九个只读端点读作用域失败回 200 空数据 → 500；`get_tenant_quota` 当期用量查询失败 → 500。
同文件剩 26 处查询降级留待下一批（多分支结构，逐处改）。

## v309（租户统计端点查询降级，585/580，PR #1348）

17 处「查询失败回全 0/空列表」改 500（stats 4、usage_metrics 3、analytics 3、api_usage 2、
real_time 2、usage/user_stats/governance 各 1）。`get_tenant_users` 9 处留待下一批逐分支改。

## v310（OA 事务提交结果处理，585/580，PR #1349）

`mobile/oa.rs` 29 处 `let _ = commit` 改：写 16 处失败 500，读 13 处失败 warn。写静默存量 259/104 → 243/104。

## v311（知识库服务静默收口，585/580，PR #1350）

`ai/ai_knowledge/service.rs` 10 处 `let _ =`：6 处传播、4 处 warn。写静默存量 233/103。

## v312（审批增强静默收口，585/580，PR #1351）

`mobile/approval_enhanced.rs` 10 处：7 处 500、3 处 warn。写静默存量 225/102。

## v313（设备/任务模块静默收口，585/580，PR #1352）

`mobile/device.rs`+`task.rs` 24 处：14 处 500、10 处 warn。写静默存量 211/100。

## v314（租户插件处理器静默收口，585/580，PR #1353）

`tenant_plugins.rs` 10 处：7 处 500、3 处 warn。写静默存量 204/99。

## v315（通知分组写语句收口，585/580，PR #1354）

`notification_group.rs` 6 处写 SQL 丢弃改 500。写静默存量 198/98。

## v316（写静默口径收紧到生产代码，585/580，PR #1355）

巡检跳过 `#[cfg(test)]` 模块，剔除 10 处测试内丢弃。存量 188/96。

## v317（业务副驾静默收口，585/580，PR #1356）

`business_copilot_handlers.rs` 10 处：6 处 500、4 处 warn。写静默存量 181/95。

## v318（提示词模板静默收口，585/580，PR #1359）

`prompt_handlers.rs` 5 处 commit 丢弃改 500。写静默存量 176/94。

## v342（communication 地理围栏 GIS 回写收口，585/580，PR #1400）

- `svc/communication/src/im_location.rs::create_geofence` 回写 gis_fence_id 改真实 500。
- 登记：create_geofence 无 utoipa 注解、spec 缺 POST geofences（既有覆盖缺口）。
- 写静默总量 99/71 → 98/70（A 62 / B 36）。

## v341（communication webhook 测试投递台账收口，585/580，PR #1397）

- `svc/communication/src/notification_webhook.rs::test_webhook` 3 处（事件/投递台账 INSERT + 最近状态 UPDATE）改真实 500；注解补 500。
- 写静默总量 101/72 → 99/71（A 63 / B 36）。

## v340（communication 模板批量通知收口，585/580，PR #1396）

- `svc/communication/src/notification_batch.rs` 2 处批任务建档/状态回写改真实 500；注解补 500。
- 写静默总量 103/73 → 101/72（A 65 / B 36）。

## v339（communication 通知渠道默认位与邮件通道收口，585/580，PR #1394）

- `svc/communication/src/notification.rs` 2 处默认位清理改真实 500，邮件发送改显式 warn。
- 登记：通知渠道创建/更新两个 handler 无 utoipa 注解、未进 spec（既有覆盖缺口）。
- 写静默总量 105/74 → 103/73（A 67 / B 36）。

## v338（审计登录日志收口，585/580，PR #1392）

- `svc/unified-core/src/modules/audit/login_log_handlers.rs` 3 处写路径改真实 500（其中删除/批量删除的 commit 置于 rows 判定之前，失败后原判断失效）。
- 写静默总量 108/75 → 105/74（A 69 / B 36）。

## v337（ticket 反馈兼容端点收口，585/580，PR #1391）

- `svc/ticket/src/feedback_compat.rs` 3 处写路径改真实 500、2 处读路径改 warn。
- 写静默总量 111/76 → 108/75（A 69 / B 39）。

## v336（scm 供应商评分考核链路收口，585/580，PR #1389）

- `svc/scm/src/modules/po_health_supplier_scorecard.rs` 3 处写路径改真实 500、2 处读路径改 warn。
- 写静默总量 114/77 → 111/76（A 69 / B 42）。

## v335（scm 采购健康度定向提醒收口，585/580，PR #1388）

- `svc/scm/src/modules/po_health_owner_ping.rs` 2 处写路径改真实 500、1 处读路径改 warn。
- 写静默总量 117/78 → 114/77（A 69 / B 45）。

## v334（scm 采购健康度升级台账收口，585/580，PR #1387）

- `svc/scm/src/modules/po_health_followup_escalation.rs` 2 处写路径改真实 500、1 处读路径改 warn。
- 写静默总量 120/79 → 117/78（A 69 / B 48）。

## v333（mobile 用户资料/设置收口，585/580，PR #1385）

- `svc/mobile/src/modules/user.rs` 3 处写路径改真实 500、6 处读路径改 warn；spec 补 PUT /api/mobile/user/profile、PUT /api/mobile/user/settings 500。
- 发现 `update_user_status` 为占位实现（只判存在即回「用户状态已更新」），登记待 IAM 状态字段接入。
- 写静默总量 123/80 → 120/79（A 69 / B 51）。

## v332（mobile 巡逻记录收口，585/580，PR #1384）

- `svc/mobile/src/modules/patrol.rs` 3 处写路径改真实 500、2 处读路径改 warn；spec 补 PUT/DELETE /api/mobile/patrol-records/{id} 500。
- 写静默总量 126/81 → 123/80（A 69 / B 54）。

## v331（mobile 离线记录同步链路收口，585/580，PR #1383）

- `svc/mobile/src/modules/offline_records.rs` 3 处写路径 commit 改真实 500，1 处读路径改 warn；补 3 个写 op 的 500 契约。
- 写静默总量 129/82 → 126/81（A 69 / B 57）。

## v330（mobile 文档模块事务提交收口，585/580，PR #1382）

- `svc/mobile/src/modules/document.rs` 3 处写路径 commit 改真实 500，3 处读路径改 warn；补 3 个写 op 的 500 契约。
- 写静默总量 132/83 → 129/82（A 69 / B 60）。

## v329（lims 能力验证状态更新收口，585/580，PR #1381）

- `svc/lims/src/modules/proficiency_testing.rs` 3 处写路径状态回写改真实 500；6 处读路径 `commit` 改 warn。
- 写静默总量 135/84 → 132/83（A 69 / B 63）。

## v328（erp 主数据冲突写结果收口，585/580，PR #1380）

- `svc/erp/src/modules/master_data_conflict.rs` 6 处写失败改真实 500（冲突持久化 2 处、`last_synced_at`、`apply_resolved_value` 3 处）。
- spec：detect / resolve / auto-merge 三个 op 补 500，规模 4257/5784 不变。
- 写静默总量 138/85 → 135/84（A 72 / B 63）。

## v327（communication 摘要/定时通知写结果收口，585/580，PR #1379）

- `svc/communication/src/notification_digest.rs` 3 处丢弃 SQL 改真实 500（发送历史、last_sent_at、scheduled 置 sent），逐收件人插入改 match + 日志。
- 写静默总量 141/86 → 138/85（A 75 / B 63）。

## v326（scm 供应商挂料保存点语句收口，585/580，PR #1378）

- `svc/scm/src/modules/supplier_material_seed.rs` 4 处 SAVEPOINT 的 RELEASE / ROLLBACK TO 结果丢弃改真实 500。
- 写静默总量 145/87 → 141/86（A 78 / B 63）。

## v325（scm 供应商回执升级台账提交结果收口，585/580，PR #1377）

- `svc/scm/src/modules/po_health_receipt_escalation.rs` 6 处成功路径 `commit` 丢弃改真实 500。
- 写静默总量 149/88 → 145/87（A 82 / B 63）。

## v324（scm 采购健康会议待办提交结果收口，585/580，PR #1375）

- `svc/scm/src/modules/po_health_followup.rs` 6 处 `commit` 结果丢弃：成功路径 4 处改真实 500，提前退出 2 处补日志保留 400。
- 写静默总量 153/89 → 149/88（A 82 / B 67）。

## v323（plugin-registry 简单 API 提交结果收口，585/580，PR #1374）

- `svc/plugin-registry/src/modules/plugin/handlers/simple_api.rs` 4 处写路径 `commit` 丢弃改真实 500（安装/卸载/启用/停用）。
- 写静默总量 157/90 → 153/89（A 82 / B 71）。

## v322（mes 班组与成员写结果收口，585/580，PR #1373）

- `svc/mes/src/modules/team.rs` 4 处丢弃 SQL 改真实 500（成员批量插入、三处 `member_count` 回填）。
- 写静默总量 161/91 → 157/90（A 82 / B 75）。

## v321（flow 任务扩展动作写结果收口，585/580，PR #1363）

- `svc/unified-core/src/modules/flow/task_extra.rs` 5 处丢弃 SQL 改真实 500（加签/会签备注、退回/跳转状态、任务表单历史）。
- 写静默总量 166/92 → 161/91（A 86 / B 75）。

## v320（搜索模块后台写入与清空最近搜索收口，585/580，PR #1362）

- `svc/search/src/handlers.rs` 5 处写静默收口：后台 fire-and-forget 3 处 warn 化，`clear_recent` 4 处假成功改真实 500。
- 写静默总量 171/93 → 166/92（A 91 / B 75）。

## v319（邮件模块写结果收口，585/580，PR #1361）

`mail.rs` 5 处：4 处 error 日志（含 continue 跳过）、1 处计入 failed。写静默存量 171/93。

## v343（analytics BI 对比分析/钻取历史写结果收口，585/580，PR #1403）

- `bi/comparison_analysis.rs` 完成状态回写改真实 500，失败分支状态补偿改 warn；`bi/data_drilldown.rs` drill_down/roll_up 的历史 INSERT 两处改真实 500。
- `bi/dataset.rs` 两处 `sqlx::query("ROLLBACK")` 判为 A 类误报（只读事务连接复位），改显式 warn 并停止计入。
- 顺带修复本文件 v319–v342 节标题被挤成一行的结构损坏，按正文块重建独立标题。
- 写静默总量 98/70 → 92/67（A 56 / B 36）。

## v344（crm RFM 缓存与退款金额重算收口，585/580，PR #1404）

- `modules/rfm.rs` 清旧缓存 DELETE + 逐条 INSERT 两处改真实 500（「RFM 结果缓存失败」）。
- `modules/aftersales.rs` 明细入库后重算 refund_amount 被吞改真实 500；`recalculate_refund_amount` 内 `let _ = …await?` 属误报口径，去掉 `let _ =`。
- 写静默总量 92/67 → 89/65（A 53 / B 36）。

## v345（finance 凭证生成回滚清理收口，585/580，PR #1407）

- `services/finance/voucher_generation.rs` 两处失败回删凭证的 DELETE 改 warn + 写入批次 errors，避免「报已回滚、实际留孤儿凭证」。
- 写静默总量 89/65 → 87/64（A 51 / B 36）。

## v346（GIS 空间分析记录写入收口，585/580，PR #1408）

- `modules/spatial.rs` intersect / union 两处写 `gis.spatial_analysis` 审计记录改真实 500；注解与 spec 各补 500。
- 写静默总量 87/64 → 85/63（A 49 / B 36）。

## v347（HRM 员工创建/更新薪资写入收口，585/580，PR #1409）

- `services/employee_service.rs` 创建/更新员工后单独写 monthly_salary 的两处 UPDATE 改真实 500（此前接口说工资已存、库里没有）。
- 登记：同文件 4 处 `decrypt_fields` 解密失败静默，敏感字段可能以空值返回，待单独评估。
- 写静默总量 85/63 → 83/62（A 47 / B 36）。

## v348（integration ERP 同步日志与连接时间戳收口，585/580，PR #1410）

- `external_erp.rs` 同步任务日志状态 UPDATE 改 warn 显形（此前同步日志永远停在 running）；连接 last_sync_at 回写改 warn。
- 登记：`handlers/conversion_rules.rs::execute_conversion_rule_api` 为假实现（无字段映射/转换，直接返回 success），两处静默未改。
- 写静默总量 83/62 → 81/61（A 45 / B 36）。

## v349（LIMS 样品状态回写与方法验证/版本留痕收口，585/580，PR #1412）

- `modules/sample.rs` 生命周期记录与阶段转换后回写样品状态的两处 UPDATE 改真实 500。
- `modules/sample_barcode.rs` 扫码 receive/destroy 后回写样品状态的两处改真实 500。
- `modules/test_method.rs` 验证通过回写 validated、新版本历史 INSERT 两处改真实 500。
- 写静默总量 81/61 → 75/58（A 39 / B 36）。

## v350（SCM MRP 转单与整改订阅提交收口，585/580，PR #1413）

- `mrp_suggestion_order.rs::to_orders`：明细失败回删采购单改 warn（孤儿单留痕）；建议置 completed 失败改真实 500（否则重复转单）；注解与 spec 补 500。
- `po_health_alerts.rs` 订阅保存 / 标记已读两处 `let _ = t.commit()` 改真实 500。
- 写静默总量 75/58 → 71/56（A 37 / B 34）。

## v351（SCM 采购健康度三条链路的提交收口，585/580，PR #1414）

- `po_health_due_request.rs` 改期申请提交改真实 500（早退分支无写入处改 warn）；`po_health_escalation_notice.rs` raise/ack 两处改真实 500；`po_health_supplier_receipt.rs` 发起/确认两处改真实 500。
- 写静默总量 71/56 → 65/53（A 37 / B 28）。

## v352（SCM 采购健康度 6 处提交静默收口，585/580，PR #1415）

- `contract_quota_guard.rs`、`po_health_closure_audit.rs`、`po_health_reminder_receipt.rs`、`po_health_reminders.rs`、`po_health_trend.rs`：`let _ = t.commit().await` → `error!` + 500。
- `po_health_actions.rs`：commit 从 `outcome` 判定之前移到之后，并检查提交结果 → `error!` + 500；写失败时不再对已 aborted 的事务 commit。
- 写静默清单 65 处 / 53 文件 → 59 处 / 47 文件（A 37 / B 22）；池 585 候选 / 580 下线候选 / P0 0 / P1 2。

## v353（ERP 主数据三处配套写入失败收口，585/580，PR #1418）

- `master_data_lifecycle.rs::record_lifecycle_audit` → `Result<(), TopemsError>`，5 个调用点 `error!` + 500。
- `master_data_quality_rules.rs::run_quality_check` 报告 INSERT → 500。
- `master_data_version.rs::rollback_to_version` 版本快照 INSERT 与 `MAX(version_number)` 统计 → 500。
- 写静默清单 59 处 / 47 文件 → 56 处 / 44 文件（A 34 / B 22）；池 585 / 580 / P0 0 / P1 2。

## v354（LIMS 三处关联回写失败收口，585/580，PR #1421）

- `instrument.rs`（仪器校准时间回写）、`instrument_data/collection_tasks.rs`（采集任务计数回写）、`report.rs`（样品状态回写）：`let _ = sqlx::query(...)` → `error!` + 500。
- 写静默清单 56 处 / 44 文件 → 53 处 / 41 文件（A 31 / B 22）；池 585 / 580 / P0 0 / P1 2。

## v355（移动端 10 处写接口静默收口，585/580，PR #1424）

- `app_settings.rs`、`barcode_scanner.rs`、`media.rs`(×2)、`missing_endpoints.rs`(×2)、`offline.rs`、`offline_sync.rs`、`photo_upload.rs`、`shortcut.rs`：`let _ = scope.commit().await` → `error!` + 500。
- `oa.rs::mark_announcement_read`：`oa_announcement_reads` INSERT → `error!` + 500。
- 写静默清单 53 处 / 41 文件 → 42 处 / 32 文件（A 30 / B 12）；池 585 / 580 / P0 0 / P1 2。

## v356（MES 物料 BOM/退库/领用明细行写入收口，585/580，PR #1428）

- `material_bom/bom_handlers.rs`（清空+重建 BOM 明细）、`return_handlers.rs`（退库明细新建/清空）、`issue_handlers.rs`（领用明细新建）：`let _ = sqlx::query!(...)` → `error!` + 500。
- 写静默清单 42 处 / 32 文件 → 37 处 / 29 文件（A 25 / B 12）；池 585 / 580 / P0 0 / P1 2。

## v357（帮助中心两处计数自增显式降级，585/580，PR #1430）

- `help/faq.rs`（FAQ views +1）、`help/guide.rs`（guides.lessons_count +1）：`let _ = sqlx::query!(…)` → `if let Err { warn! }` 显式降级（主数据已成功，计数偏差不回 500）。
- 写静默清单 37 处 / 29 文件 → 35 处 / 27 文件（A 23 / B 12）；池 585 / 580 / P0 0 / P1 2。

## v358（SCM 报价/询价明细清理与入库单数量对齐收口，585/580，PR #1434）

- `price_comparison.rs`（报价明细清空，更新与删除两处）、`purchase_inquiry.rs`（询价明细清空）、`delivery_receipt.rs`（复用入库单数量对齐）：`let _ = sqlx::query(…)` → `error!` + 500。
- 写静默清单 35 处 / 27 文件 → 31 处 / 24 文件（A 19 / B 12）；池 585 / 580 / P0 0 / P1 2。

## v359（AI 会话建删提交与用户画像写入收口，585/580，PR #1437）

- `chat_conversations.rs`（创建/删除会话）：commit 从 `match result` 之前移入 `Ok` 分支，失败 `error!` + 500。
- `services/recommendation.rs`（`ai.user_profiles` UPSERT）：去 `let _ =` 前缀（链尾已有 `?`，属口径误报）。
- 写静默清单 31 处 / 24 文件 → 28 处 / 22 文件（A 18 / B 10）；池 585 / 580 / P0 0 / P1 2。

## v360（插件注册中心五处提交静默收口，585/580，PR #1442）

- `handlers/runtime.rs`（状态更新、注销）、`handlers/marketplace.rs`（评价创建）、`handlers/upgrade_workflow.rs`（升级提交）、`handlers/versioning.rs`（版本回退提交）：`let _ = scope.commit().await` → 失败响应；注销处的 `.ok()` 一并改为检查。
- 写静默清单 24 处 / 19 文件 → 19 处 / 15 文件（A 14 / B 5）；池 585 / 580 / P0 0 / P1 2。

## v361（unified-core 九处写入按语义分流收口，585/580，PR #1444）

- 500：`iam/auth.rs` 级联吊销 refresh token、`iam/role.rs` 角色权限逐条插入、`iam/user/access_log.rs` 日志提交。
- warn：`iam/auth.rs` is_current 探测的 set_config、`automation/mod.rs` run_count、`iam/user/models.rs` 审计提交、`file/upload.rs` 两处 savepoint 回滚、`audit/audit_query.rs` savepoint 释放。
- 写静默清单 19 处 / 15 文件 → 10 处 / 8 文件（A 7 / B 3）；池 585 / 580 / P0 0 / P1 2。

## v362（search 投影墓碑清理按 warn 降级收口，585/580，PR #1447）

- `search/src/projection.rs`：过期投影墓碑 `DELETE` 与 `commit` 两处 `let _ =` → `tracing::warn!`（后台对账任务，失败留待下一轮重试）。
- 写静默清单 10 处 / 8 文件 → 8 处 / 7 文件（A 6 / B 2）；search 模块清零。池 585 / 580 / P0 0 / P1 2。

## v363（srm 供应商同步死信写入按 warn 收口，585/580，PR #1449）

- `srm/src/modules/supplier.rs`：srm→mdm 同步失败后写 `mdm_sync_dead_letter` 的 `let _ =` → 检查 + `tracing::warn!`（死信自身失败要可见）。
- 写静默清单 8 处 / 7 文件 → 7 处 / 6 文件（A 5 / B 2）；srm 清零。池 585 / 580 / P0 0 / P1 2。

## v364（finance 期初余额旧行软删按 500 收口，585/580，PR #1451）

- `finance/src/modules/mod.rs::set_opening_balance`：覆盖写前软删旧期初余额的 `let _ =` → 失败即 500 中止，避免旧行残留与新行重复计入。
- 写静默清单 7 处 / 6 文件 → 6 处 / 5 文件（A 4 / B 2）。池 585 / 580 / P0 0 / P1 2。

## v365（pm 文档版本主表回写按 500 收口并补契约，585/580，PR #1455）

- `pm/src/modules/document.rs::create_document_version`：版本行插入后回写主表 version/file_path 的 `let _ =` → 失败即 500（RLS 事务随之回滚）。
- 同时补该 op 的 500 响应注释并写回 `docs/api/openapi.json`。
- 写静默清单 6 处 / 5 文件 → 5 处 / 4 文件（A 3 / B 2）；pm 清零。池 585 / 580 / P0 0 / P1 2。

## v366（hrm 合同续签执行状态回写按 500 收口，585/580，PR #1456）

- `hrm/src/modules/contract.rs::execute_renewal`：续签记录置为 executed 的 `let _ =` → 失败即 500（RLS 事务回滚，避免续签单可重复执行）。
- 写静默清单 5 处 / 4 文件 → 4 处 / 3 文件（A 2 / B 2）；hrm 清零。池 585 / 580 / P0 0 / P1 2。

## v367（ai 模型配置更新先判结果再提交，585/580，PR #1460）

- `ai/src/handlers/model_admin_handlers.rs::update_model_config`：commit 移入 `Ok` 分支并检查，提交失败 500；补该 op 的 500 注释并写回 spec。
- 写静默清单 4 处 / 3 文件 → 3 处 / 2 文件（A 2 / B 1）；ai 清零。池 585 / 580 / P0 0 / P1 2。

## v368（analytics 报表订阅开关提交按 500 收口，585/580，PR #1463）

- `analytics/src/modules/report/subscription.rs::toggle_subscription`：`let _ = tx.commit()` → 检查，失败 500；开关状态不再「假翻转」。
- 写静默清单 3 处 / 2 文件 → **2 处 / 1 文件（A 2 / B 0）**；仅剩 integration 假实现 2 处（登记豁免）。
- 池 585 / 580 / P0 0 / P1 2。

## v369（租户成员列表读取失败改 500，585/580，PR #1465）

- `unified-core/src/modules/tenant/handlers.rs::get_tenant_users`：8 个筛选分支 + 总数共 9 处 `unwrap_or_else(empty/0)` → 失败 500；`let _ = scope.commit()` 同步改显式检查。
- 写静默清单保持 2 处 / 1 文件（该形态不在脚本口径，仅 integration 假实现豁免）；DB 静默 0 处 / 0 文件。池 585 / 580 / P0 0 / P1 2。

## v370（hrm 员工敏感字段解密失败按语义分流，585/580，PR #1475）

- `hrm/src/services/employee_service.rs`：4 处 decrypt 静默 → `get_employee` 500、其余三处 `warn!`；补 `get_employee` 的 500 注释并写回 spec。
- 池 585 / 580 / P0 0 / P1 2；写静默清单保持 2 处 / 1 文件（integration 假实现豁免）。

## v371（finance 报表导出棘轮口径收口，585/580，PR #1490）

- `svc/finance/src/financial_reports_fake_data_ratchet.rs`：单报表导出已真实实现 CSV，「尚未实现」断言过时 → 改为正向断言（必须引用 `build_statutory_report_csv`、未实现必须 501）。
- 池 585 / 580 / P0 0 / P1 2；写静默清单保持 2 处 / 1 文件（integration 假实现豁免）。

## v372（finance 9 个未实现端点补 501 契约，585/580，PR #1490）

- `svc/finance/src/modules/financial_reports.rs` 7 处 + `report_center.rs` 2 处 utoipa responses 补 501；`docs/api/openapi.json` 同步写回（paths/ops 4259/5786 不变）。
- 池 585 / 580 / P0 0 / P1 2；写静默清单保持 2 处 / 1 文件（integration 假实现豁免）。

## v373（ehs / erp 9 个未实现端点补 501 契约，585/580，PR #1498）

- `svc/ehs/src/modules/data_sync.rs` 6 处 + `svc/erp/src/modules/erp_plugin.rs` 2 处 + `erp/consolidation/reports.rs::export_report` 1 处补 501；`docs/api/openapi.json` 同步写回（paths/ops 4259/5786 不变）。
- 池 585 / 580 / P0 0 / P1 2；写静默清单 **0 处 / 0 文件**（rebase 后复核已归零：integration 两处静默已改显式 500，假实现本体仍登记不改造）。

## v374（analytics / master-data 未实现端点补 501 契约，585/580，PR #1531）

- `svc/analytics/src/routes.rs` + `main.rs` 的 `reports_center_export`（两份定义）与 `svc/master-data/src/modules/semantic_v57.rs::compute_embeddings` 各补 501；`docs/api/openapi.json` 同步写回 2 个 op（paths/ops 4259/5786 不变）。
- 池 585 / 580 / P0 0 / P1 2；写静默清单 0 处 / 0 文件（已在 v373 归零并复核）。

## v375（ehs 别名 handler 补 501 + 「501 契约 ⇄ 实现」门禁固化，585/580，PR #1558）

- `svc/ehs/src/modules/data_sync.rs` 的 `sync_accident_to_lims_alias`（`/api/ehs/sync/to-lims`）与 `sync_hazard_to_qms_alias`（`/api/ehs/sync/to-qms`）补 501；`docs/api/openapi.json` 同步写回 2 个 op（paths/ops 4260/5787 不变，rebase 后 main 口径）。
- 新增 `scripts/ci/check-501-contract-coverage.py`（双向判据 + `--selftest`，同文件闭包），挂 ci.yml 静态检查组合与 `run-gate-selftests.sh`；覆盖率基线 70/70。
- 池 585 / 580 / P0 0 / P1 2；写静默清单 0 处 / 0 文件；DB 静默 0 处 / 0 文件。

## v376（plugin-registry 自动化升级 7 个 handler 改真实 501，585/580，PR #1575）

- `svc/plugin-registry/src/modules/plugin/handlers/automated_upgrade.rs` 的升级计划查询/配置、升级队列/入队/取消、批量升级、升级历史 7 个 handler 此前返回编造对象（`Uuid::new_v4()` 计划、`erp`/`hrm` 假队列项、无条件 `success: true`、两条假 completed 历史），现统一改 501 + `CoreResponse::error` 并补 `utoipa` 501；`docs/api/openapi.json` 同步 7 个 op（paths/ops 4260/5787 不变）。
- 无前端调用方、无 `plugin_upgrade_*` 表，故不实现执行器；复用 `check-501-contract-coverage.py`，双向 0 漂移（5809 handler）。
- 池 585 / 580 / P0 0 / P1 2；写静默清单 0 处 / 0 文件；DB 静默 0 处 / 0 文件。

## v377（unified-core flow 历史/审批记录 6 个 handler 改真实 501，585/580，PR #1576）

- `svc/unified-core/src/modules/flow/history.rs`（4）与 `record.rs`（2）此前返回 `success:true` + 空数组/null，且 6 条路径已在 `routes/flow.rs:296-311` 挂载；现统一 `ApiResponse::not_implemented` 真 501 + `utoipa` 501，`docs/api/openapi.json` 同步 6 个 op（4260/5787 不变）。
- 未接真实查询的理由：`history` 数据源口径未定（终态实例 vs `flow.audit_logs`）、`records` 与 `flow/approval.rs` 的 `/approvals*` 重复；两者都需 `TenantScope` + `RlsTxnCell` 通道，独立批次做。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0；DB 静默 0 / 0；501 门禁双向 0。

## v378（integration 转换规则执行接真实字段映射，585/580，PR #1582）

- `svc/integration/src/handlers/conversion_rules.rs::execute_conversion_rule_api` 此前不解析 `field_mappings`，直接回 `success:true` + `target_record_id=Uuid::new_v4()` + `target_data=请求原文` 并写 completed；现改为 `ConversionEngine::can_execute` + `execute`（`FieldMapper::parse_field_mappings`/`apply_mappings`），单次 INSERT 最终状态，`target_record_id` 保持 NULL，message 明示「目标系统写入尚未接入」。
- `cargo test -p topems-integration --lib rule_engine` 14 passed；`cargo check` 0 warning；501 门禁双向 0；spec 未变（4260/5787）。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0；DB 静默 0 / 0。

## v379（analytics BI 错误分支真实状态码，585/580，PR #1587）

- `svc/analytics/src/modules/bi/dataset.rs` 三个 handler（`get_dataset_preview` / `query_dataset` / `test_sql_query`）失败与超时原为 HTTP 200 + `success:false`；现改用 `TopemsError::classify()` 的状态码（SQL 失败为 400），超时改 504，注解补 400/504，spec 同步 3 op（4261/5789 不变）。
- `cargo check -p topems-analytics` 0 warning；`check-openapi-coverage` / `check-route-annotation-paths` / `spec-operation-id-check`（5787 唯一）/ `spec-doc-placeholder-check` 全 PASS；501 门禁双向 0。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0；DB 静默 0 / 0。

## v380（finance V57 报表生成接真实账务聚合，585/580，PR #1588）

- `svc/finance/src/modules/reports_v57.rs::generate_report` 此前 `build_report_data` 固定 `"data": []` 且写 `status=completed`；现按 report_type 调 `FinanceService::get_balance_sheet` / `get_income_statement`（`core_finance_accounts` LEFT JOIN `core_finance_ledger`，租户+期间），其余类型前置 501，失败按 TopemsError 上抛。
- `cargo check -p topems-finance` 0 warning；`--lib reports_v57` 53 passed（占位 DSN，纯函数用例不触库）；期间反向前置 400；spec 同步 1 op（4261/5789 不变）。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0；DB 静默 0 / 0。

## v381（communication 归档配置 501 + 自动归档错误上抛，585/580，PR #1595）

- `svc/communication/src/notification.rs`：archive/config 的 GET（固定默认值）与 PUT（原样回显）改 501（`notification.archive_config` 已在死表清理删除）；`run_auto_archive` 两处 `unwrap_or_else(|e| {warn; 0})` 改 500 上抛，不再报「完成 0 条」。
- `cargo check -p topems-communication` 0 warning；`--lib` **201 passed**（占位 DSN）；501 门禁双向 0（5811 handler）；config 2 op 注解/spec 只留 501（PUT 提取器改 Bytes，避免 422 旁路）；spec 4261/5789 不变。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0；DB 静默 0 / 0。


## v382（BI 下钻/上卷空 data 假成功 → 501，585/580，PR #1607）

- `svc/analytics/src/modules/bi/data_drilldown.rs`：`drill_down` / `roll_up` 原返回 `success:true` + `"data": []` 并写 `analytics_drilldown_history`；现 404/层级校验后直接 501（`not_implemented`），不再写幽灵历史；注解/spec 去 200 补 501。
- `cargo check -p topems-analytics` 0 warning；`--lib data_drilldown` 1 passed；501 门禁双向 0（5811 handler）；spec 4261/5789 不变。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0；DB 静默 0 / 0。

## v383（邮件列表失败回 200 → 500，585/580，PR #1611）

- `svc/communication/src/mail.rs::list_emails` 错误分支原 HTTP 200 + `data:[]` + DB 错误原文；现 `err_json(500)`，错误只进日志。
- `cargo check -p topems-communication` 0 warning；501 门禁双向 0；spec 4261/5789 不变。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0；DB 静默 0 / 0。

## v384（GraphQL 管理写端点缺字段回 200 → 400，585/580，PR #1612）

- `svc/portal/src/modules/graphql_admin_ops.rs` 三处缺字段分支原 200 + `success:false` + `error` 字段；现 `bad_request` 400 + `message/code`，注解/spec 补 400。
- `cargo check -p topems-portal` 0 warning；`check-route-annotation-paths.py` 一致；spec 4261/5789 不变。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0。

## v385（HRM 角色 5 端点假成功 → 501，585/580，PR #1618）

- `svc/hrm/src/modules/roles.rs`：列表空分页、详情 200+内层 404、增改删「已记录」全部改 501（`ApiResponse::not_implemented`），注解/spec 只留 501，路由与 operationId 不变。
- `cargo check -p topems-hrm` 0 warning；501 门禁双向 0；spec 4261/5789 不变。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0。

## v386（多模态 7 端点硬编码样例 → 501，585/580，PR #1620）

- `svc/ai/src/modules/multimodal.rs` 7 个 handler 原返回硬编码标题/检测框/OCR/描述/视频摘要（`success:true`），现统一 501；注解/spec 只留 501，路径与 operationId 不变。
- `cargo check -p topems-ai` 0 warning；501 门禁双向 0；spec 4261/5789 不变。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0。

## v387（WMS 影响分析常量冒充结果 → 501，585/580，PR #1626）

- `svc/wms/src/modules/slotting.rs::get_impact_analysis` 原用 1000 米/60 分常量 + 恒 0 的 `expected_improvement` 编出「优化后距离/分数」，现改 501；其余 slotting 端点仍真实落库。
- `cargo check -p topems-wms` 0 warning；501 门禁双向 0；spec 4261/5789 不变。
- 池 585 / 580 / P0 0 / P1 2；写静默 0 / 0。

## v388（第 162 批 · WMS 库位优化运行 DB 错误上抛 500，PR #1629）

WMS `slotting/optimize` 两处静默吞错改为 500：查规则失败不再被当成「未启用规则」，写建议失败不再被当成「生成 0 条」。池口径不变：候选 585 / 下线候选 580 / P0 0 / P1 2 / P2 3 / 占位别名 37 / 契约兜底桩 1 / 非前端绑定 55 / 等价形态 19；写静默 0 / 0。

## v389（第 163 批 · SCM 换供体检/方案 DB 错误上抛 500，PR #1674）

换供体检与换供方案的「候选锁定状态」「供应商配额」查询失败不再降级成 `false`/空集，改 500。池口径不变：候选 585 / 下线候选 580 / P0 0 / P1 2 / P2 3 / 占位别名 37 / 契约兜底桩 1 / 非前端绑定 55 / 等价形态 19；写静默 0 / 0。

## v390（第 164 批 · SCM 换供候选推荐冻结/拦截查询失败上抛 500，PR #1774）

换供候选打分不再把「冻结状态/拦截记录查询失败」当空表，改 500。池口径：候选 585 / 下线候选 580 / P0 0 / P1 2 / P2 3 / 占位别名 37 / 契约兜底桩 1 / 非前端绑定 56 / 等价形态 19；写静默 0 / 0。

## v391（第 165 批 · 分页列表总数统计失败上抛 500，PR #2320）

finance 预收/付款/收款/对账会话与 ticket 反馈列表的计数失败不再按 0 条上报，改 500。池口径：候选 587 / 下线候选 581 / P0 0；占位别名 37 / 契约兜底桩 1 / 非前端绑定 56 / 等价形态 19。
