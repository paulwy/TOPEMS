# P1 未绑定写端点清单（pm 28 条已全部落地，BI 5 条已接页面，剩 30 条在其它模块）

数据源：`artifacts/audit/orphan-review/v182-rebuild-master.csv`（`priority=P1`）。

## 当前状态（2026-12-09）

pm 的 28 条已全部建页承接，pm 的 P1 归零（结算 #940/#943/#945、验收 #946、缺陷 #954、
质检 #955、风险+预算 #966、合同 #967、文档+通知 #970、报告模板 #975）。
剩余 30 条：analytics 7、ticket 6、qms 6、monitor 3、gis 2、ai 2、unified-core 1、
rd 1、finance 1、erp 1，下文各段仍以 v182 数据为准。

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
| qms | 6 | 质检任务状态、告警规则与消息 |
| ticket | 6 | 自动化规则、知识库文章 |
| monitor | 3 | 抑制规则 |
| ai | 2 | copilot 会话上下文与记录 |
| gis | 2 | 位置与证据批量同步 |
| erp | 1 | 合并报表提交 |
| finance | 1 | 报表订阅 |
| rd | 1 | AI 分析 |
| unified-core | 1 | 流程实例启动 |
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

## analytics（12 条 → 已落地 5 条，剩 7 条）

| 方法 | 路径 | handler |
|---|---|---|
| DELETE | `/api/bi/annotations/{annotation_id}` | `delete_chart_annotation` |
| PUT | `/api/bi/dashboards/{dashboard_id}/links` | `update_chart_link_config` |
| POST | `/api/bi/schedules/{id}/toggle` | `toggle_schedule` |
| POST | `/api/bi/widgets/{widget_id}/export` | `export_chart` |
| POST | `/dashboard/import` | `import_dashboard` |
| DELETE | `/dashboard/share/{share_id}` | `delete_share_link` |
| POST | `/dashboard/{id}/refresh` | `refresh_dashboard_data` |
| POST | `/dashboard/{id}/share` | `create_share_link` |
| DELETE | `/drilldown/path/{id}` | `delete_drilldown_path` |
| PUT | `/drilldown/path/{id}` | `update_drilldown_path` |
| POST | `/visualization/gauge` | `generate_gauge_chart` |
| PUT | `/widgets/{widget_id}/drilldown` | `update_drilldown_config` |

## qms（6 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/alert-messages` | `create_alert_message` |
| POST | `/alert-messages/{id}/acknowledge` | `acknowledge_alert` |
| POST | `/alert-rules` | `create_alert_rule` |
| DELETE | `/alert-rules/{id}` | `delete_alert_rule` |
| PUT | `/alert-rules/{id}` | `update_alert_rule` |
| PUT | `/api/qms/quality-tasks/{id}/status` | `update_quality_task_status` |

## ticket（6 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/automation-rules` | `create_automation_rule_handler` |
| DELETE | `/automation-rules/{id}` | `delete_automation_rule_handler` |
| PUT | `/automation-rules/{id}` | `update_automation_rule_handler` |
| POST | `/knowledge-articles` | `create_knowledge_article_handler` |
| DELETE | `/knowledge-articles/{id}` | `delete_knowledge_article_handler` |
| PUT | `/knowledge-articles/{id}` | `update_knowledge_article_handler` |

## monitor（3 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/api/monitor/suppression` | `create_suppression_rule` |
| DELETE | `/api/monitor/suppression/{id}` | `delete_suppression_rule` |
| PUT | `/api/monitor/suppression/{id}` | `update_suppression_rule` |

## ai（2 条）

| 方法 | 路径 | handler |
|---|---|---|
| PUT | `/api/ai/dsh/copilot/sessions/{session_id}/context` | `set_context_data` |
| PUT | `/api/ai/dsh/copilot/sessions/{session_id}/records` | `update_selected_records` |

## gis（2 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/sync/evidence/batch` | `batch_upload_evidence` |
| POST | `/sync/positions/batch` | `batch_upload_positions` |

## erp（1 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/erp/consolidation/reports/{reportId}/submit` | `submit_report` |

## finance（1 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/reports/subscriptions` | `create_report_subscription` |

## rd（1 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/ai/analyses` | `create_analysis` |

## unified-core（1 条）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `/api/core/flow/instances/{id}/start` | `start_instance` |

## 处置建议

- **不删**：这些是 write 能力，删了产品做页面时要重写实现与权限（`qms:quality_task:write` 这类 scope 已配好）；
- **不接线**：无页面可接，硬接就是摆设 UI（已明确否决）；
- **按模块排期建页**：优先 `pm`（28 条集中在结算/验收/缺陷，是一个完整业务闭环）、其次 `qms` 告警、`analytics` 导出与分享；
- 建页时按 to_bind 主线走：页面 → 调用 → 池里该端点自动从候选转已绑定。
