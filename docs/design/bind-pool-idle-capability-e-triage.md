# E 类（业务功能未接）55 条核实报告

生成时间：2026-12-08　　数据源：绑定池 v96 + `svc/*` 源码 + `apps/web/src` 调用扫描

## 结论

**55 条全部是真实后端实现** —— 每条 handler 都有完整函数体与 SQL/事务，没有一条是 `stub`/`contract_fallback` 空壳（对比 D 类：那批是前端整块没建，这批是后端真的在等前端入口）。

所以 E 类不是「清理死代码」，是「产品排期」：按前端现状分三组。

- **A 等价形态（7 条）**：前端用等价端点覆盖了同一能力（如按 id 打印 vs 批量打印、任务级审批 vs 实例级审批、`/customers/{id}/tags` vs `/customers/{id}/profile/tags`）。已登记 `docs/design/fe-bind-pool-equivalent-paths.json`，池脚本按显式条目判定为「等价形态」，不接线、不下线。
- **B 页面在、缺动作（5 条）**：前端已有该资源的列表/详情页，只缺某个写动作。这是真正值得排期的接线债；其中 finance `/reports/*` 6 条已于 2026-12-08 接线（#644）。
- **C 无同资源 UI（43 条）**：前端连该资源都没调过，属于页面/模块未建。和 D 类一样需要产品先决定「建页面」还是「下线后端」。

## 二轮复核（2026-12-08，接线前逐条验页面）

第一版把 27 条都记成「页面在、缺动作」，动手接线时逐条验页面真实性，有 13 条判错了，原因是「同名能力落在两个实体上」：

- **gis `/maps` 3 条**：后端是 `gis.maps`（底图定义：projection/bounds/center/zoom_level），前端接的是 `/factory-maps`（另一张表、另一 scope、另一套 CRUD）。`/maps` 整组零调用 → C。
- **mes `/api/mes/orders/{id}/resume`**：后端 `/orders` 是 `production_order`，前端接的是 `work_order` 的 `/work-orders/{id}/resume`（同一动作、另一实体，已存在）。生产订单整组零调用 → C。
- **rd `/patents` `/research-costs` 4 条**：只有 `readOps2.ts` 里两条「待确认-疑似接入」的占位 list，没有专利/研发费用页面，也没有创建/编辑/删除 → C。
- **ai `DELETE /dsh/copilot/admin/faqs/{id}`**：`FaqPage` 是帮助中心的用户端 FAQ 浏览页，不是管理端维护页；只有 `GET /dsh/copilot/admin/faqs` 占位调用 → C。
- **mobile `DELETE /approvals/delegations/{id}`**：api 层只有 list/create，全仓 tsx 无任何 delegation 使用（没有委托设置页）→ C。
- **unified-core `PUT /iam/users/{user_id}/company-scopes`**：只有 reactQuery 的 key 常量，无页面无方法 → C。
- **crm `POST|DELETE /customers/{id}/profile/tags` 2 条**：前端打/去标签用的是 `/customers/{id}/tags` 与 `/customers/{id}/tags/{tagId}`，同能力不同形态 → 等价形态（登记表新增 `segments` 支持：显式声明要折叠的固定段，如 `profile`，仍不做通用放宽）。

复核后的真 B 是 8 条；接线时又剔除两条判错的：

- **erp consolidation confirm/dispute 2 条** → C：`getInternalTransactions`/`getInternalTransaction` 只在 `api/consolidation/index.ts` 定义并导出，全仓 tsx 零使用，内部交易根本没有页面。
- **flow monitor complete 1 条** → C：`monitorApi`（`api/workflow/monitor.ts`）只经 `workflowApi.monitor*` 暴露，全仓无调用；名字相近的 `MonitorAlertsPage` 用的是 `@/api/monitor` 告警，不是流程监控。

真 B 最终 5 条：scm mrp-suggestions PUT/DELETE 2、wms stock-takes cancel 1、workflow publish/unpublish 2 —— **5 条全部接线完毕（B 组清零）**。

## gis 组 14 条核实（v103 口径，2026-12-08）

v103 池里 gis 有 **14 条 P1**（本报告原始 55 条清单只覆盖其中 4 条，其余 10 条是池口径归真后新进 P1 的）。逐条验过，**没有一条是「页面在、缺按钮」**：成因是 gis 服务里存在三对双实体，前端统统接在「新实体」上，旧实体整组零调用。

| 旧实体（池里这批端点） | 在役实体（前端实际在用） | 事实 |
|---|---|---|
| `gis.maps` + `gis.map_layers`（`modules/map.rs`，字段 projection/bounds/center/zoom_level/status） | `gis.factory_maps`（`modules/factory_map.rs` + `services/tenant_service.rs:38`，字段 file_url/bounds，即厂区图片地图） | 两套表两套 CRUD；`api/gis/map.ts` 全部走 `/factory-maps`。但 `gis.pipelines.map_id` 是 NOT NULL 且前端真实读取 `listPipelines`，pipelines 的归属底图仍是 `gis.maps` —— 所以 `gis.maps` **数据侧可能在役、管理侧无入口** |
| `gis.locations`（`modules/location.rs:96` INSERT，字段 name/code/location_type/position） | `gis.business_locations`（`modules/business.rs:148` INSERT，字段 business_type/business_name/capacity/external_id） | 旧实体零消费；前端 `api/gis/business.ts` 有完整 list/get/create/update/delete |
| `gis.map_markers`（`modules/marker.rs`，手工标注，前端 `/map-markers` 在用） | `gis.gis_map_markers`（`event_handlers/mod.rs:55` 事件驱动写入，无 CRUD 端点） | 这条不是缺口：自动打点由事件写入，本来就不该有前端入口 |

按处置方向分三组：

| 组 | 条目 | 数量 | 结论与处置建议 |
|---|---|---|---|
| 双实体·底图 | `POST /maps/create`、`PUT /maps/{id}`、`DELETE /maps/{id}`、`POST /maps/{id}/layers`、`DELETE /maps/{id}/layers/{layer_id}` | 5 | 缺的是「底图 + 图层管理」整套 UI，不是单点录入。**建议单独一批做**：要么建管理页（顺带让 pipelines 能选底图），要么随旧实体一起退役；两种都要产品拍板，本批不硬接 |
| 双实体·点位 | `POST /locations/create` | 1 | 旧实体 `gis.locations` 零消费，与 integration external-erp 同型。建议退役旧实体（保表不保端点） |
| 无 UI 能力 | `POST /spatial/buffer`、`/spatial/intersect`、`/spatial/union`、`PUT /geodata/{id}`、`DELETE /geodata/{id}` | 5 | 空间分析与地理数据集管理，前端、移动端、内部服务**三方都零调用**（`apps/web` 内 `geodata`/`spatial` 检索为空）。建议直接进「下线候选」评审，不排前端 |
| 设备/移动端通道 | `POST /devices/{id}/location`、`POST /sync/positions/batch`、`POST /sync/evidence/batch` | 3 | 是设备 GPS 与离线批上报的服务端接收口，Web 前端只读轨迹（`DeviceTrackPanel`）。**不能登记豁免**：`apps/mobile/src/services/syncService.ts` 只有泛化的模块同步流程，未显式调用这两条路径，证据不足以证明有在役外部消费方；另 `svc/gis/src/modules/sync.rs` 两条 handler 还残留 `#[allow(dead_code)]` 属性，属待清理项。建议先与移动端确认接入计划，再决定"接受为通道"还是"下线" |

**结论**：gis 14 条不含可直接接线的条目，本批对 gis 不做代码改动；三条处置路径（建底图管理页 / 退役旧实体 / 等移动端接入）已写入 inventory 专项，等产品定方向后整组推进。

## 逐条明细

| 域 | 方法 | 路径 | handler | 实现(行/SQL) | 组 | 核实结论 |
|---|---|---|---|---|---|---|
| ai | DELETE | `/dsh/copilot/admin/faqs/{id}` | `delete_admin_faq` | 97/2 | C 未建 | 管理端 FAQ 维护页不存在：`FaqPage` 是帮助中心的用户端 FAQ 浏览页，只有 `GET /dsh/copilot/admin/faqs` 的 readOps2 占位调用，无增删改 UI |
| analytics | POST | `/drilldown/drill-down` | `drill_down` | 129/3 | C 未建 | 前端无 drilldown 任何调用（仅 `/drilldown/history` 无） |
| communication | POST | `/im/locations/message` | `send_location_message` | 81/2 | C 未建 | IM 位置消息无 UI 入口 |
| communication | POST | `/notification/notifications/{id}/unarchive` | `unarchive_notification` | 122/2 | C 未建 | 通知列表已接，无归档/还原入口 |
| crm | DELETE | `/customers/{id}/profile/tags` | `remove_profile_tags` | 60/1 | A 等价 | 前端用 `DELETE /customers/{id}/tags/{tagId}`（tag 走路径），后端把 tag 放 body 且路径多一段 profile，已登记等价表 |
| crm | POST | `/customers/{id}/profile/tags` | `add_profile_tags` | 71/2 | A 等价 | 前端用 `POST /customers/{id}/tags`（tag 走 body）打标签，与 profile/tags 是同能力不同形态，已登记等价表（segments=["profile"]） |
| erp | DELETE | `/erp/system/company-settings/{key}` | `delete_company_setting` | 87/2 | C 未建 | 同上 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/confirm` | `confirm_internal_transaction` | 90/2 | C 未建 | `getInternalTransactions`/`getInternalTransaction` 只在 api/consolidation 里定义并导出，全仓 tsx 零使用——内部交易没有页面，不是「缺动作」 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/dispute` | `dispute_internal_transaction` | 132/2 | C 未建 | 同上，内部交易无 UI |
| erp | PUT | `/erp/system/company-settings` | `batch_update_company_settings` | 140/2 | C 未建 | 前端全仓无 `company-settings` 调用，系统设置页未建该分组 |
| erp | PUT | `/erp/system/company-settings/{key}` | `update_company_setting` | 122/3 | C 未建 | 同上 |
| finance | POST | `/reports/approve` | `approve_report` | 61/1 | B 已接线 | 2026-12-08 已接线（#644）：ReportLifecycleBar + api 六方法，接到法定资产负债表/利润表页 |
| finance | POST | `/reports/cash-flow/generate` | `generate_cash_flow` | 59/0 | B 已接线 | 2026-12-08 已接线（#644）：ReportLifecycleBar + api 六方法，接到法定资产负债表/利润表页 |
| finance | POST | `/reports/lock` | `lock_report` | 59/1 | B 已接线 | 2026-12-08 已接线（#644）：ReportLifecycleBar + api 六方法，接到法定资产负债表/利润表页 |
| finance | POST | `/reports/reject` | `reject_report` | 60/1 | B 已接线 | 2026-12-08 已接线（#644）：ReportLifecycleBar + api 六方法，接到法定资产负债表/利润表页 |
| finance | POST | `/reports/submit-approval` | `submit_report_for_approval` | 59/1 | B 已接线 | 2026-12-08 已接线（#644）：ReportLifecycleBar + api 六方法，接到法定资产负债表/利润表页 |
| finance | POST | `/reports/unlock` | `unlock_report` | 67/1 | B 已接线 | 2026-12-08 已接线（#644）：ReportLifecycleBar + api 六方法，接到法定资产负债表/利润表页 |
| gis | DELETE | `/maps/{id}` | `delete_map` | 57/1 | C 未建 | `/maps` 是 `gis.maps`（底图定义：projection/bounds/center/zoom），前端只接 `/factory-maps`（另一张表、另一 scope），`/maps` 整组零调用 |
| gis | POST | `/locations/create` | `create_location` | 61/2 | C 未建 | 仅 `/warehouse-locations/map/{map_id}`，无地点创建入口 |
| gis | POST | `/maps/create` | `create_map` | 59/2 | C 未建 | 同上：`gis.maps` 底图管理页未建 |
| gis | PUT | `/maps/{id}` | `update_map` | 65/1 | C 未建 | 同上：`/maps` 与 `/factory-maps` 是两个实体，前端只建了后者 |
| hrm | POST | `/payroll-details` | `create_payroll_detail` | 63/2 | C 未建 | 薪酬明细无创建入口（薪酬页只读） |
| integration | DELETE | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | `delete_company_mapping` | 43/1 | C 未建 | 同上 |
| integration | DELETE | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | `delete_entity_mapping` | 43/1 | C 未建 | 同上 |
| integration | POST | `/api/integration/external-erp/connections/{id}/company-mappings` | `create_company_mapping` | 78/2 | C 未建 | 同上 |
| integration | POST | `/api/integration/external-erp/connections/{id}/mappings/{entity}/batch` | `batch_entity_mappings` | 97/2 | C 未建 | 同上 |
| integration | POST | `/api/integration/external-erp/sync/{entity}` | `sync_entity` | 279/3 | C 未建 | 外部 ERP 连接管理页不存在 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` | `update_company_mapping` | 58/1 | C 未建 | 同上 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}` | `update_entity_mapping` | 59/1 | C 未建 | 同上 |
| integration | PUT | `/api/integration/external-erp/connections/{id}/toggle` | `toggle_connection` | 53/1 | C 未建 | 同上 |
| lims | POST | `/barcodes/{id}/print` | `print_barcode` | 92/1 | A 等价 | 等价：前端用 `/barcodes/print` 批量打印（body 传 id），单条打印是冗余形态 |
| lims | POST | `/lims/calibration-records` | `create_calibration_record` | 128/4 | B 已接线 | 仪器详情页有校准记录列表但无录入入口；已加对话框（同时修前端类型字段错位：`calibration_type/result/performed_by` → `calibrated_by/calibration_result`） |
| lims | POST | `/rfid-tags/{tag_id}/assign/{sample_id}` | `assign_rfid_tag` | 97/2 | A 等价 | 等价：前端用 `/rfid-tags/assign`（body 传 tag/sample） |
| master-data | POST | `/api/master-data/metadata` | `create_metadata` | 68/2 | C 未建 | 元数据管理页无创建入口 |
| mes | PUT | `/api/mes/orders/{id}/resume` | `resume_production_order` | 113/1 | C 未建 | `/orders` 是 production_order（生产订单），前端接的是 work_order `/work-orders/{id}/resume`（另一实体、动作已存在）；生产订单整组零调用 |
| mobile | DELETE | `/api/mobile/mobile-tasks/{id}` | `delete_task` | 110/0 | B 已接线 | 2026-12-08 已接线：右滑"删除"原是空函数，现接 `deleteMobileTask` + 确认弹窗 + Snackbar；后端是软删且限定 `assignee = 当前用户 OR assignee IS NULL`，失败文案如实写明 |
| mobile | DELETE | `/approvals/delegations/{id}` | `delete_approval_delegation` | 56/1 | C 未建 | api 层只有 list/create 委托，全仓 tsx 无 delegation 使用（无委托设置页） |
| mobile | POST | `/offline/sync` | `sync_offline_data` | 110/3 | A 等价 | 等价：前端走 `/offline/records/*` 逐条同步 + `/offline/records/pending` |
| qms | POST | `/audit-plans/{id}/schedule` | `schedule_audit_plan` | 84/2 | B 已接线 | 计划详情页 FSM「排期」接通（draft→scheduled）；后端无 body，只做状态迁移，不改 scheduled_start/end |
| qms | POST | `/audit-plans/{plan_id}/tasks` | `create_audit_task` | 83/3 | B 已接线 | 详情页任务 tab 加「新增审核任务」对话框（title/description/auditor）；此前 api 层用 GET 假写，等于没创建 |
| qms | POST | `/audit-tasks/{task_id}/findings` | `create_audit_finding` | 98/4 | B 已接线 | 发现项 tab 加「新增发现项」对话框（先选任务，再填 severity/category/recommendation/responsible/target_date）；此前同样是 GET 假写 |
| rd | DELETE | `/patents/{id}` | `delete_patent` | 33/1 | C 未建 | 同上，无删除入口 |
| rd | DELETE | `/research-costs/{id}` | `delete_cost` | 46/1 | C 未建 | 同上 |
| rd | PUT | `/patents/{id}` | `update_patent` | 90/2 | C 未建 | 只有 `readOps2.ts` 里 `/patents` 的占位 list，无专利页面、无创建/编辑 |
| rd | PUT | `/research-costs/{id}` | `update_cost` | 105/2 | C 未建 | 只有 `/research-costs` 列表占位调用，无研发费用页面与增删改 |
| scm | DELETE | `/mrp/suggestions/{id}` | `delete_suggestion` | 59/1 | B 已接线 | 2026-12-08 已接线：api 补 update/remove，MRP 建议页加「调整/删除」行动作（仅 pending/draft） |
| scm | POST | `/dashboard/replenishment-snapshots` | `generate_replenishment_snapshots` | 122/3 | C 未建 | 补货快照无手动生成入口（看板只读） |
| scm | PUT | `/mrp/suggestions/{id}` | `update_suggestion` | 90/1 | B 已接线 | 2026-12-08 已接线：api 补 update/remove，MRP 建议页加「调整/删除」行动作（仅 pending/draft） |
| unified-core | POST | `/api/core/flow/instances/{id}/approve` | `approve_instance` | 52/1 | A 等价 | 等价：审批走任务级 `/approval-tasks/{id}/approve`，instance 级供外部/监控用 |
| unified-core | POST | `/api/core/flow/instances/{id}/reject` | `reject_instance` | 52/1 | A 等价 | 等价：审批走任务级 `/approval-tasks/{id}/reject` |
| unified-core | POST | `/api/core/flow/monitor/instances/{id}/complete` | `force_complete` | 85/1 | C 未建 | `monitorApi`（workflow/monitor）只经 workflowApi.monitor* 导出，全仓 tsx 无调用；命中的 MonitorAlertsPage 走的是 @/api/monitor 告警，不是流程监控 |
| unified-core | POST | `/api/core/flow/workflows/{id}/publish` | `publish_workflow` | 52/1 | B 已接线 | 流程定义页「发布流程」行操作，仅 draft 可见；后端为裸 UPDATE（status→published、published_at=NOW），不校验原状态，故约束放在 UI 侧 |
| unified-core | POST | `/api/core/flow/workflows/{id}/unpublish` | `unpublish_workflow` | 52/1 | B 已接线 | 「取消发布」行操作，仅 published 可见并二次确认（status→draft、published_at=NULL）；经核实发起流程处并不校验 published 状态，故确认文案只陈述「回到草稿、已运行实例不受影响」 |
| unified-core | PUT | `/iam/users/{user_id}/company-scopes` | `update_user_company_scopes` | 122/4 | C 未建 | 前端只有 reactQuery 的 `COMPANY_SCOPES` key 常量，无页面/方法 |
| wms | POST | `/api/wms/stock-takes/{id}/cancel` | `cancel_stock_take` | 92/1 | B 已接线 | 2026-12-08 修真 bug：详情页原用 PUT update(status=cancelled)，后端该接口明确 400 拒绝改状态，已改调 POST /stock-takes/{id}/cancel |

## v106 口径归真带来的新增条目（2026-12-08）

池脚本的 `_bound()` 原先只看路径不看方法，导致两类假"已绑"：一条写调用会把同路径的读端点一起判掉，而"前端只有 GET 列表"的写端点会被当成已接。改成 verb 一致后新暴露 6 条，性质都是 **C 未建**（列表/占位调用在，创建或写入不在）：

| 域 | 方法 | 路径 | handler | 结论 |
|---|---|---|---|---|
| qms | POST | `/defect-records` | `report_defect` | 缺陷记录只有列表调用，无创建入口 —— **2026-12-08 已接线**：检验单详情页结果 tab 加「上报缺陷」按钮 + 对话框（项目名称必填、标准值/实测值/备注），提交后重拉结果列表；不推动检验单状态（与 `/checks/{id}/submit` 的"一次性提交全部结果并转 pending_audit"语义区分开） |
| rd | POST | `/patents` | `create_patent` | 专利只有 `readOps2` 占位 list，建/改/删全缺 → 建页面 |
| rd | POST | `/material-tests` | `create_material_test` | 材料试验无页面 |
| rd | POST | `/change-requests` | `create_change_request` | 变更申请无页面 |
| rd | POST | `/research-costs` | `create_research_cost` | 研发费用只有列表占位 → 建页面 |
| ehs | POST | `/health-monitor` | `create_record` | **已修真 bug**：`createHealthRecord` 原写成 `GET /health-monitor` + `params`（注释自述"写语义恢复前保持 GET 兼容"），后端 `.post(create_record)` 一直在 → 页面"新增体检记录"点了不落库。已改回 POST 并同步测试 |

## 建议的推进顺序

1. **A 组（7 条，已完成）**：不写代码。单独一张 `fe-bind-pool-equivalent-paths.json`，与 `fe-bind-pool-non-frontend-exempt.json`（有消费方但不在前端）分开，避免口径混用。池脚本只在该表显式条目上折叠参数与 `segments` 声明的段。
2. **B 组（8 条，按收益排）**：`finance /reports/*` 6 条已完成（#644）；接着 `erp consolidation confirm/dispute` 2 条 + `scm /mrp/suggestions` PUT/DELETE 2 条 + `wms stock-takes cancel` 1 条 —— 页面都已在，纯补动作；`unified-core flow monitor complete` 1 条 + `workflow publish/unpublish` 2 条要先定「谁有权强制完成/发布」。
3. **C 组（40 条）**：与 D 类同一套判法。`integration external-erp`（8 条）和 `qms audit-plans/audit-tasks`（3 条）最像模块未建，建议直接问产品建页面还是下线；`hrm payroll-details` / `lims calibration-records` / `master-data metadata` 是单点录入缺失，接线成本低于建模块；`gis /maps`、`mes /orders`、`rd /patents`+`/research-costs` 是「同名能力落在第二套实体上」，要建的是另一套模块，不要和已建的那套混为一谈。

## 未做的部分

本报告第一版只做核实与分组（没改 UI、没删端点）。二轮复核后已接线 `finance /reports/*` 6 条（#644）、lims 校准记录、workflow 发布/取消发布、qms 审核三条、mobile 任务删除，并修 ehs 体检记录假写；gis 14 条定性为「双实体 / 无消费方」，未动端点；integration external-erp 8 条定性为「第二套实现」，未动端点。C 组剩余条目仍走"建页面 or 下线"的产品决策，不在本报告内硬改。
