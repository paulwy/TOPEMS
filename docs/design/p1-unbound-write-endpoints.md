# P1 未绑定写端点清单（pm 28 条、BI 8 条、ticket 6 条、qms 6 条、monitor 3 条、gis 2 条、ai 2 条、unified-core 1 条、rd 1 条、finance 1 条已全部落地；剩 erp 1 条因上游生成能力 501 暂不接线）

数据源：`artifacts/audit/orphan-review/v182-rebuild-master.csv`（`priority=P1`）。

## 当前状态（2026-12-09）

pm 的 28 条已全部建页承接，pm 的 P1 归零（结算 #940/#943/#945、验收 #946、缺陷 #954、
质检 #955、风险+预算 #966、合同 #967、文档+通知 #970、报告模板 #975）。
ticket 的 6 条也已建页承接（自动化规则页 + 知识库文章页，#989），ticket 的 P1 归零
（池 v204：ticket 的 6 条写端点与其 4 条列表/详情读端点一并转已绑定，ticket 不再出现在候选中）。
qms 的 6 条也已建页承接（质检任务页 + 质量告警页，#990），qms 的 P1 归零
（池 v206：6 条写端点连同 5 条读端点转已绑定）。期间修掉三个真实后端缺口：
告警确认写 `status='acknowledged'` 违反库 CHECK（只允许 active/inactive/archived，确认必然失败）、
告警规则列表「无筛选」分支漏 `deleted_at IS NULL`（软删规则会复活）、
告警消息列表四个分支漏软删过滤。
monitor 的 3 条也已建页承接（告警抑制页，#996），monitor 的 P1 归零
（池 v208：3 条写端点连同 GET 列表/详情两条读端点转已绑定）。
gis 的 2 条也已建页承接（离线数据同步页，#998），gis 的 P1 归零
（池 v210：两条批量上报端点转已绑定，候选 607 → 605）。
ai 的 2 条已接进已有 Copilot 页的会话上下文面板（#1000），ai 的 P1 归零
（池 v212：records/context 两条写端点转已绑定）。同时补掉一个真实读缺口：
`GET /dsh/copilot/sessions/{id}` 原来只返回 module/user_id/消息数/时间，写进去的
`selected_records` 与 `context_data` 读不回来，现在两列 jsonb 一并回传。
unified-core 的 1 条已接进流程实例列表的行操作（#1004），unified-core 的 P1 归零
（池 v214：`instances/{id}/start` 转已绑定）。同批修掉启动端点的状态缺口：
原来无条件 `SET status='running', started_at=NOW()`，已取消/已完成实例也能被"重启"、
首次启动时间被覆盖，现限定只允许 pending/suspended/error 启动、`started_at` 用 COALESCE 补记。
rd 的 1 条已建页承接（AI 分析页，#1005），rd 的 P1 归零（池 v216：`POST /ai/analyses`
连同 `GET /ai/analyses` 列表转已绑定）。同批把 `created_by` 由必填改成可选：
留空取当前登录用户、显式传入先校验 UUID（原来非法字符串直接被 `$8::uuid` 抛成 500）。
finance 的 1 条已建页承接（报表订阅页，#1008），finance 的 P1 归零（池 v218：`POST /reports/subscriptions`
与同域 `GET` 列表转已绑定；`PUT` / `DELETE` 两条在池里原本未计候选，本批同页接线，
所以总数 722 → 720、候选 600 → 598）。
剩余 1 条：erp 1（合并报表提交，上游生成能力 501，本轮不接线，见下文 erp 段），下文各段仍以 v182 数据为准。

## 结论先行

**这 63 条不是死代码，是「后端已实现、前端页面未建」的产品功能缺口。不删、本层也不做接线。**

判定依据（逐条一致）：

1. `frontend=none`：`apps/` 全量（web + mobile）无任何调用；
2. `internal_ref=-`：svc 内无其他模块调用，端点只由自己的路由挂载（`handler_mounted=yes`）；
3. 抽查实现质量：`qms update_quality_task_status` 是完整事务实现（租户校验 + RLS scope + SQL 更新），不是空壳；`check-empty-handlers --gate` baseline 0；
4. 页面侧无对应落点：`components/pm` 下没有结算/验收页面，`components/qms` 下没有告警页面。

所以「删」会砍掉真实写能力，「接线」没有页面可接。唯一正确处理是**列入产品待建页面清单**，代码层保持不动。

## 按模块分布

| 模块 | 条数 | 涉及能力 |
|---|---|---|
| pm | 28 | 结算/验收/缺陷/报告模板/合同/质量检查/预算项 |
| analytics | 7 | 图表导出/看板导入/联动配置/定时调度/注释 |
| qms | 6 ✅ | 质检任务状态、告警规则与消息（#990 已建页） |
| ticket | 6 ✅ | 自动化规则、知识库文章（#989 已建页） |
| monitor | 3 ✅ | 抑制规则（#996 已建页） |
| ai | 2 ✅ | copilot 会话上下文与记录（#1000 已接线） |
| gis | 2 ✅ | 位置与证据批量同步（#998 已建页） |
| erp | 1 | 合并报表提交 |
| finance | 1 ✅ | 报表订阅（#1008 已建页） |
| rd | 1 ✅ | AI 分析（#1005 已建页） |
| unified-core | 1 ✅ | 流程实例启动（#1004 已接线） |
| **合计** | **63** | |

## pm（28 条）——已全部落地

| 方法 | 路径 | handler |
|---|---|---|
| PUT | `/acceptance-items/{id}` | `update_plan_item` |
| POST | `/acceptance-plans/{plan_id}/records` | `create_record` |
| DELETE | `/api/pm/acceptance-items/{id}` | `delete_plan_item` |
| PUT | `/api/pm/acceptance-plans/{id}` | `update_plan` |
| POST | `/api/pm/acceptance-plans/{plan_id}/items` | `create_plan_item` |
| PUT | `/api/pm/acceptance-records/{id}` | `update_record` |
| POST | `/api/pm/budgets/{id}/items` | `create_budget_item` |
| DELETE | `/api/pm/defects/{id}` | `delete_defect` |
| PUT | `/api/pm/defects/{id}` | `update_defect` |
| POST | `/api/pm/projects/{project_id}/acceptance-plans` | `create_plan` |
| POST | `/api/pm/projects/{project_id}/contracts` | `create_project_contract` |
| POST | `/api/pm/projects/{project_id}/defects` | `create_defect` |
| POST | `/api/pm/projects/{project_id}/folders` | `create_folder` |
| POST | `/api/pm/projects/{project_id}/notification-settings` | `create_setting` |
| POST | `/api/pm/projects/{project_id}/quality-checks` | `create_quality_check` |
| POST | `/api/pm/projects/{project_id}/settlements` | `create_settlement` |
| PUT | `/api/pm/quality-checks/{id}` | `update_quality_check` |
| POST | `/api/pm/report-templates` | `create_template` |
| DELETE | `/api/pm/report-templates/{id}` | `delete_template` |
| PUT | `/api/pm/report-templates/{id}` | `update_template` |
| POST | `/api/pm/risks/{id}/events` | `create_risk_event` |
| DELETE | `/api/pm/settlement-items/{id}` | `delete_settlement_item` |
| PUT | `/api/pm/settlements/{id}` | `update_settlement` |
| POST | `/api/pm/settlements/{settlement_id}/adjustments` | `create_settlement_adjustment` |
| POST | `/api/pm/settlements/{settlement_id}/items` | `create_settlement_item` |
| PUT | `/notification-settings/{id}` | `update_setting` |
| PUT | `/settlement-items/{id}` | `update_settlement_item` |
| POST | `/settlements/{id}/approve` | `approve_settlement` |

## analytics（12 条 → 已接 8 条、归桩 4 条、剩 0 条，已清零）

已接页面 8 条：`DELETE /dashboard/share/{share_id}`、`POST /dashboard/{id}/refresh`、
`POST /dashboard/{id}/share`、`DELETE /drilldown/path/{id}`、`PUT /drilldown/path/{id}`（#980），
`POST /schedules/{id}/toggle`、`POST /dashboard/import`（#985），
`POST /visualization/gauge`（可视化设计器 gauge 组件的服务端生成，#988）。

归「契约兜底桩」4 条（`svc/analytics/src/modules/bi/visualization.rs` 空壳，只回 message 不落库，
接前端即造假能力）：`DELETE /api/bi/annotations/{annotation_id}`、`PUT /api/bi/dashboards/{dashboard_id}/links`、
`POST /api/bi/widgets/{widget_id}/export`、`PUT /widgets/{widget_id}/drilldown`。

剩 0 条。

## qms（6 条，✅ 已完成：#990）

落点两页：`/qms/quality-tasks`（质检单台账列表 + 搜索/状态筛选/翻页 + 行内「更新状态」，
状态按 pending/in_progress/completed/cancelled 约定，后端不校验枚举、冲突回 409）、
`/qms/alerts`（预警规则 CRUD + 告警消息登记/确认，两个 Tab）。
新建 `api/qms/qualityTasks.ts`、`api/qms/alert.ts`。

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/alert-messages` | `create_alert_message` |
| POST | `/alert-messages/{id}/acknowledge` | `acknowledge_alert` |
| POST | `/alert-rules` | `create_alert_rule` |
| DELETE | `/alert-rules/{id}` | `delete_alert_rule` |
| PUT | `/alert-rules/{id}` | `update_alert_rule` |
| PUT | `/api/qms/quality-tasks/{id}/status` | `update_quality_task_status` |

## ticket（6 条，✅ 已完成：#989）

后端 DTO：`CreateAutomationRuleRequest` / `UpdateAutomationRuleRequest`（PUT 走 COALESCE，字段全可选）、
`CreateKnowledgeArticleRequest` / `UpdateKnowledgeArticleRequest`（同 COALESCE）；删除都是物理删除。
前端新建 `api/ticket/automation.ts`、`api/ticket/knowledge.ts`，落点两页：
`/ticket/automation-rules`（规则列表 + 新建/编辑/删除，条件/动作字段自由输入——后端只存字符串不校验枚举）、
`/ticket/knowledge-articles`（文章列表 + 预览/新建/编辑/删除，关键词逗号分隔）。

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/automation-rules` | `create_automation_rule_handler` |
| DELETE | `/automation-rules/{id}` | `delete_automation_rule_handler` |
| PUT | `/automation-rules/{id}` | `update_automation_rule_handler` |
| POST | `/knowledge-articles` | `create_knowledge_article_handler` |
| DELETE | `/knowledge-articles/{id}` | `delete_knowledge_article_handler` |
| PUT | `/knowledge-articles/{id}` | `update_knowledge_article_handler` |

## monitor（3 条，✅ 已完成：#996）

落点 `/monitor/suppression`：抑制规则列表 + 新建/编辑/删除。后端 PUT 是**全量覆盖**
（name/description/conditions/duration_minutes/enabled 全要传），创建校验 name 非空、
duration_minutes > 0；conditions 结构 `[{field,operator,value}]`，页面用 JSON 文本编辑并
前端校验形态，不臆造固定枚举。新建 `api/monitor/suppression.ts`，挂到 `monitorApi.suppression`。

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/api/monitor/suppression` | `create_suppression_rule` |
| DELETE | `/api/monitor/suppression/{id}` | `delete_suppression_rule` |
| PUT | `/api/monitor/suppression/{id}` | `update_suppression_rule` |

## ai（2 条，✅ 已完成：#1000）

| 方法 | 路径 | handler |
|---|---|---|
| PUT | `/api/ai/dsh/copilot/sessions/{session_id}/context` | `set_context_data` |
| PUT | `/api/ai/dsh/copilot/sessions/{session_id}/records` | `update_selected_records` |

两条都是会话态的写入口：`records` 整表覆盖 `core.ai_conversations.selected_records`（jsonb，
传 `[]` 即清空），`context` 用 `context_data || jsonb_build_object(key, value)` 按 key 合并、
不覆盖其它 key。接线落在已有 `/ai/business-copilot`（`BusinessCopilotPage`）的会话信息卡：
上下文字段以 Chip 展示 + 「字段名 / 值(JSON)」写入、选中记录可展开编辑后整表提交，
并非新建独立页 —— 会话是短生命周期对象，独立页只能手填 UUID，会变成摆设。
顺带修掉读缺口：`GET /dsh/copilot/sessions/{id}` 增加 `selected_records`、`context_data`
两列返回，页面「从服务端刷新」才能把已落库的上下文读回来（原来写进去就看不见）。

## gis（2 条，✅ 已完成：#998）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/sync/evidence/batch` | `batch_upload_evidence` |
| POST | `/sync/positions/batch` | `batch_upload_positions` |

两条都是离线客户端回放通道：`BatchPositionUpload{device_id, positions[]}` 整批同一设备、
逐点写 `gis.device_location_records.position`（jsonb 原样落库），返回写入条数；
`BatchEvidenceUpload{evidence_list[]}` 逐条插 `gis.evidence_records`，按 `local_id` 回传
成功/失败且单项失败不阻断其余项，`recorded_by` 由每项数据自带（不取当前登录用户）。
落点 `/gis/sync`「离线数据同步」：位置批量上报（设备 UUID + 点位 JSON）与取证批量上传
（取证 JSON + 逐条结果表 / errors 提示），前端只校验结构与必填字段，不替采集端臆造字段映射。

## erp（1 条，⛔ 上游阻塞：本轮不接线）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/erp/consolidation/reports/{reportId}/submit` | `submit_report` |

`submit_report` 本身是真实现（查报表 → 校验 `approval_status.can_submit_from()` →
调 Finance Core 审批 → 改 `approval_status='pending'` → 落审计日志），但它的上游全部是 501：
`POST /consolidation/reports/generate`（「尚无法人主体账簿归集与内部交易匹配能力，功能暂不开放」）、
`publish`、`export` 三个端点都按 P0 止血返回 `not_implemented` —— 报表无法生成，
库里残留的历史数据又正是止血要挡住的那批。前端 `ConsolidationReportsPage` 因此用
`CONSOLIDATION_MODULE_AVAILABLE = false` 整体关闭操作入口。
在这种前提下把「提交审批」接进页面只有两种结果：开关保持关闭则按钮永远不渲染（等于纯摆设、
池里却是"已绑定"），开关打开则把一个假数据报表推进审批流 —— 两者都不接受，故本批不动代码。
待合并报表生成链路落地（`generate` 由 501 改为真实归集 + 内部交易抵消）后，本端点与页面
「提交 / 审批 / 发布」一并接线，池里自动转已绑定。这是 P1 63 条里唯一一条因**上游能力缺口**而非
「缺页面」留下的：其余 62 条已全部落地。

## finance（1 条，✅ 已完成：#1008）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/reports/subscriptions` | `create_report_subscription` |
| GET | `/reports/subscriptions` | `list_report_subscriptions`（列表，随本批绑定） |
| PUT | `/reports/subscriptions/{id}` | `update_report_subscription`（同页接线；池中原本未计候选） |
| DELETE | `/reports/subscriptions/{id}` | `delete_report_subscription`（同页接线；池中原本未计候选） |

后端读写真实表 `finance.finance_report_subscriptions`（`tenant_id` + `deleted_at` 软删 + FORCE RLS），
三项枚举是真白名单：`report_type` ∈ balance_sheet/income_statement/cash_flow、
`frequency` ∈ daily/weekly/monthly/quarterly/yearly、`format` ∈ pdf/xlsx/csv；
`org_ids` / `periods` / `recipients` 必须是 JSON 字符串数组（后端逐项校验，非数组返回 400）。
权限分开：GET 是 `finance:report:read`，POST/PUT/DELETE 都是 `finance:admin`。
落点 `/finance/report-subscriptions`「报表订阅」：分页列表（类型 + 启用状态筛选）、
新建 / 编辑弹窗（三项枚举走下拉，三个数组字段每行一个值）、启停开关、删除（软删，带确认）。
路由与侧栏项都要求 `finance:admin`，非管理员不进页面 —— 写入口不对无权限用户展示空壳。
`send-now` 与 `history` 两条后端已按 `.not_implemented` 诚实下线（501），页面不提供这两个按钮。

## rd（1 条，✅ 已完成：#1005）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/ai/analyses` | `create_analysis` |
| GET | `/ai/analyses` | `list_analyses`（列表，随本批绑定） |

`create_analysis` 是真调用：读 `AI_SERVICE_URL`（缺省 `http://localhost:8013`）拿生成结果，
写 `rs.ai_analyses`（entity_type / entity_id / analysis_type / prompt / response）。落点
`/rd/ai-analyses`「AI 分析」：分页列表 + 发起弹窗（实体类型 / 实体 UUID / 分析类型 /
提示词）+ 结果详情。实体类型与分析类型后端只存字符串、不校验枚举，界面用自由输入并明示。
同批把 `created_by` 从必填改可选：留空取当前登录用户（`claims.user_id()`），
显式传入先校验 UUID，非法值返回 400 而不是把 DB 的 `$8::uuid` 错误抛成 500。

## unified-core（1 条，✅ 已完成：#1004）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/api/core/flow/instances/{id}/start` | `start_instance` |

实例创建时库默认落 `running`（`WorkflowInstanceStatus::DEFAULT = Running`），所以「启动」的真实
语义是把 `pending` / `suspended` / `error` 的实例拉回运行中。原实现无条件 `SET status='running',
started_at=NOW()`：已完成 / 已取消的实例会被"重启"，且首次启动时间被覆盖 —— 已限定可启动状态、
`started_at` 用 `COALESCE(started_at, NOW())`；状态不允许时返回校验错误并带上当前状态。
落点是已有 `/workflow/instances` 列表行操作「启动」（`show` 条件同上三个状态）。

## 处置建议

- **不删**：这些是 write 能力，删了产品做页面时要重写实现与权限（`qms:quality_task:write` 这类 scope 已配好）；
- **不接线**：无页面可接，硬接就是摆设 UI（已明确否决）；
- **按模块排期建页**：优先 `pm`（28 条集中在结算/验收/缺陷，是一个完整业务闭环）、其次 `qms` 告警、`analytics` 导出与分享；
- 建页时按 to_bind 主线走：页面 → 调用 → 池里该端点自动从候选转已绑定。
