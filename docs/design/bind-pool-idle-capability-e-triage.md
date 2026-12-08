# E 类（业务功能未接）55 条核实报告

生成时间：2026-12-08　　数据源：绑定池 v96 + `svc/*` 源码 + `apps/web/src` 调用扫描

## 结论

**55 条全部是真实后端实现** —— 每条 handler 都有完整函数体与 SQL/事务，没有一条是 `stub`/`contract_fallback` 空壳（对比 D 类：那批是前端整块没建，这批是后端真的在等前端入口）。

所以 E 类不是「清理死代码」，是「产品排期」：按前端现状分三组。

- **A 等价形态（5 条）**：前端用等价端点覆盖了同一能力（如按 id 打印 vs 批量打印、任务级审批 vs 实例级审批）。建议登记为「等价」，不接线、不下线。
- **B 页面在、缺动作（27 条）**：前端已有该资源的列表/详情页，只缺某个写动作（审批、锁定、发布、编辑、删除等）。这是**真正值得排期的接线债**。
- **C 无同资源 UI（23 条）**：前端连该资源都没调过，属于页面/模块未建。和 D 类一样需要产品先决定「建页面」还是「下线后端」。

## 逐条明细

| 域 | 方法 | 路径 | handler | 实现(行/SQL) | 组 | 核实结论 |
|---|---|---|---|---|---|---|
| ai | DELETE | `/dsh/copilot/admin/faqs/{id}` | `delete_admin_faq` | 97/2 | B 缺动作 | 列表 `/dsh/copilot/admin/faqs` 已接，缺删除动作 |
| analytics | POST | `/drilldown/drill-down` | `drill_down` | 129/3 | C 未建 | 前端无 drilldown 任何调用（仅 `/drilldown/history` 无） |
| communication | POST | `/im/locations/message` | `send_location_message` | 81/2 | C 未建 | IM 位置消息无 UI 入口 |
| communication | POST | `/notification/notifications/{id}/unarchive` | `unarchive_notification` | 122/2 | C 未建 | 通知列表已接，无归档/还原入口 |
| crm | DELETE | `/customers/{id}/profile/tags` | `remove_profile_tags` | 60/1 | B 缺动作 | 客户详情/画像页已接，缺去标签 |
| crm | POST | `/customers/{id}/profile/tags` | `add_profile_tags` | 71/2 | B 缺动作 | 同上，缺打标签 |
| erp | DELETE | `/erp/system/company-settings/{key}` | `delete_company_setting` | 87/2 | C 未建 | 同上 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/confirm` | `confirm_internal_transaction` | 90/2 | B 缺动作 | 合并报表页已接 consolidation 系列，缺确认动作 |
| erp | POST | `/erp/consolidation/internal-transactions/{transactionId}/dispute` | `dispute_internal_transaction` | 132/2 | B 缺动作 | 同上，缺异议动作 |
| erp | PUT | `/erp/system/company-settings` | `batch_update_company_settings` | 140/2 | C 未建 | 前端全仓无 `company-settings` 调用，系统设置页未建该分组 |
| erp | PUT | `/erp/system/company-settings/{key}` | `update_company_setting` | 122/3 | C 未建 | 同上 |
| finance | POST | `/reports/approve` | `approve_report` | 61/1 | B 缺动作 | 报表页只接读端点，审批流（提交/审批/驳回/锁定/解锁/生成现金流）6 个动作全缺 |
| finance | POST | `/reports/cash-flow/generate` | `generate_cash_flow` | 59/0 | B 缺动作 | 同上（现金流生成） |
| finance | POST | `/reports/lock` | `lock_report` | 59/1 | B 缺动作 | 同上 |
| finance | POST | `/reports/reject` | `reject_report` | 60/1 | B 缺动作 | 同上 |
| finance | POST | `/reports/submit-approval` | `submit_report_for_approval` | 59/1 | B 缺动作 | 同上 |
| finance | POST | `/reports/unlock` | `unlock_report` | 67/1 | B 缺动作 | 同上 |
| gis | DELETE | `/maps/{id}` | `delete_map` | 57/1 | B 缺动作 | 同上，缺删除 |
| gis | POST | `/locations/create` | `create_location` | 61/2 | C 未建 | 仅 `/warehouse-locations/map/{map_id}`，无地点创建入口 |
| gis | POST | `/maps/create` | `create_map` | 59/2 | B 缺动作 | 地图列表 `/maps` 已接，缺新建 |
| gis | PUT | `/maps/{id}` | `update_map` | 65/1 | B 缺动作 | 同上，缺编辑 |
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
| lims | POST | `/lims/calibration-records` | `create_calibration_record` | 128/4 | C 未建 | 仪器校准页无录入入口（只有查询/逾期） |
| lims | POST | `/rfid-tags/{tag_id}/assign/{sample_id}` | `assign_rfid_tag` | 97/2 | A 等价 | 等价：前端用 `/rfid-tags/assign`（body 传 tag/sample） |
| master-data | POST | `/api/master-data/metadata` | `create_metadata` | 68/2 | C 未建 | 元数据管理页无创建入口 |
| mes | PUT | `/api/mes/orders/{id}/resume` | `resume_production_order` | 113/1 | B 缺动作 | 工单列表/详情已接，缺「恢复生产」动作 |
| mobile | DELETE | `/api/mobile/mobile-tasks/{id}` | `delete_task` | 110/0 | C 未建 | 移动任务无删除入口 |
| mobile | DELETE | `/approvals/delegations/{id}` | `delete_approval_delegation` | 56/1 | B 缺动作 | 审批列表已接，缺「取消委托」 |
| mobile | POST | `/offline/sync` | `sync_offline_data` | 110/3 | A 等价 | 等价：前端走 `/offline/records/*` 逐条同步 + `/offline/records/pending` |
| qms | POST | `/audit-plans/{id}/schedule` | `schedule_audit_plan` | 84/2 | C 未建 | 审核计划页不存在（`/quality-tasks` 是另一套） |
| qms | POST | `/audit-plans/{plan_id}/tasks` | `create_audit_task` | 83/3 | C 未建 | 同上 |
| qms | POST | `/audit-tasks/{task_id}/findings` | `create_audit_finding` | 98/4 | C 未建 | 同上（审核发现项） |
| rd | DELETE | `/patents/{id}` | `delete_patent` | 33/1 | B 缺动作 | 同上，缺删除 |
| rd | DELETE | `/research-costs/{id}` | `delete_cost` | 46/1 | B 缺动作 | 同上，缺删除 |
| rd | PUT | `/patents/{id}` | `update_patent` | 90/2 | B 缺动作 | 专利列表已接，缺编辑 |
| rd | PUT | `/research-costs/{id}` | `update_cost` | 105/2 | B 缺动作 | 研发费用列表已接，缺编辑 |
| scm | DELETE | `/mrp/suggestions/{id}` | `delete_suggestion` | 59/1 | B 缺动作 | 同上，缺 delete |
| scm | POST | `/dashboard/replenishment-snapshots` | `generate_replenishment_snapshots` | 122/3 | C 未建 | 补货快照无手动生成入口（看板只读） |
| scm | PUT | `/mrp/suggestions/{id}` | `update_suggestion` | 90/1 | B 缺动作 | mrpSuggestion 已接 list/get/confirm/reject/to-requisition，缺 update |
| unified-core | POST | `/api/core/flow/instances/{id}/approve` | `approve_instance` | 52/1 | A 等价 | 等价：审批走任务级 `/approval-tasks/{id}/approve`，instance 级供外部/监控用 |
| unified-core | POST | `/api/core/flow/instances/{id}/reject` | `reject_instance` | 52/1 | A 等价 | 等价：审批走任务级 `/approval-tasks/{id}/reject` |
| unified-core | POST | `/api/core/flow/monitor/instances/{id}/complete` | `force_complete` | 85/1 | B 缺动作 | 任务级只有 approve/reject/delegate，缺「强制完成」（监控页动作） |
| unified-core | POST | `/api/core/flow/workflows/{id}/publish` | `publish_workflow` | 52/1 | B 缺动作 | 流程定义管理页缺「发布」按钮（发布后实例才可发起的语义待产品确认） |
| unified-core | POST | `/api/core/flow/workflows/{id}/unpublish` | `unpublish_workflow` | 52/1 | B 缺动作 | 同上，缺「撤回发布」 |
| unified-core | PUT | `/iam/users/{user_id}/company-scopes` | `update_user_company_scopes` | 122/4 | B 缺动作 | 多租户用户管理已接，缺公司范围配置 |
| wms | POST | `/api/wms/stock-takes/{id}/cancel` | `cancel_stock_take` | 92/1 | B 缺动作 | 盘点单页已接 adjust/approve，缺取消 |

## 建议的推进顺序

1. **A 组**：不写代码。在 `fe-bind-pool-non-frontend-exempt.json` 之外单列一张「等价形态登记表」（避免污染「有消费方但不在前端」的口径），池脚本按表识别后不计优先级。
2. **B 组按收益排**：先 `finance /reports/*` 6 条 —— 报表只能看不能走审批/锁定，是财务月结的硬缺口；再 `gis /maps` 3 条 + `rd` 4 条（纯 CRUD 补按钮，改动小）；`scm /mrp/suggestions` 2 条 + `wms stock-takes cancel` 1 条；`unified-core workflow publish/unpublish` 2 条需要产品定「谁有权发布」。
3. **C 组**：与 D 类同一套判法 —— `integration external-erp`（8 条）和 `qms audit-plans`（3 条）最像「模块未建」，建议直接问产品：建页面还是下线；`employee payroll-details` / `lims calibration-records` / `master-data metadata` 这类是单点录入缺失，接线成本低于建模块。

## 未做的部分

本报告只做核实与分组，**没有改任何前端 UI、也没有删任何端点**。B 组的接线需要先定 UI 入口（哪个页面的哪个位置放按钮、谁有权限），那是产品决策，不是代码判断。
