# legacy 路径补注解工作清单（**已清零**）

> **2026-12-03 收口**：下列 182 条 legacy 已全部消化，`docs/api/spec-legacy-paths.json` 现为 `[]`。
> 纯注解集 4248 == spec 4248，operation diff 0。本文保留为历史工作记录（每条的处理方式：frames 生成影子函数）。
> 后续若再出现「spec 有、注解集没有」的路径，`scripts/ci/spec-legacy-check.mjs` 会直接报红。


> 2026-12-03 生成。数据来源：`docs/api/spec-legacy-paths.json` × `tools/route-graph` AST 输出（6189 条 live 路由）。

## 结论

| 项 | 结果 |
| --- | --- |
| legacy 路径 | 181（/api/plugins/my 已用影子函数消化） |
| 线上 OPTIONS 实测 404 | **0**（全部真实挂载，无幻影） |
| AST 可定位 file:line + handler | 178 条 / 216 operations |
| AST 未抽到但线上非 404 | 4 条（router 变量流经函数返回，抽取器边界） |

## 两种形态（决定补法）

| 形态 | operations | 补法 |
| --- | --- | --- |
| alias | 101 | handler 已有注解且已覆盖主路径，缺的是**别名/兼容路径** → 影子函数（只声明 `#[utoipa::path]`，不挂路由） |
| no_ann | 115 | handler 完全没有注解 → 补完整 `#[utoipa::path]` + 注册 `paths()` |

> **不要**把注解里的相对 path 手改成全路径。`openapi-gen` 的 `normalize_path()` 已按 crate 域自动补
> `/api/<domain>` 前缀（相对 `/summary` → `/api/bi/summary`）。手改成全路径会把主路径注解挪走，
> 而目标往往恰恰是兼容路径 —— 2026-12-03 试过一版 7 处全部改错，已回滚。

## 按模块分布

| 模块 | legacy 路径 | operations |
| --- | --- | --- |
| scm | 73 | 76 |
| core | 32 | 32 |
| master-data | 23 | 33 |
| bi | 12 | 17 |
| erp | 12 | 12 |
| ehs | 9 | 16 |
| finance | 5 | 7 |
| communication | 4 | 7 |
| mobile | 4 | 4 |
| wms | 4 | 4 |
| integration | 2 | 5 |
| plugins | 0 | 0 |
| search | 1 | 2 |

## scm

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| POST | `/api/scm/freeze-dispositions/{id}/resolve` | svc/scm/src/modules/freeze_disposition.rs:46 | `resolve_disposition` | no_ann |
| GET | `/api/scm/incoming-returns/settlement-board` | svc/scm/src/modules/incoming_return_settlement.rs:38 | `settlement_board` | no_ann |
| POST | `/api/scm/incoming-returns/{id}/settle` | svc/scm/src/modules/incoming_return_settlement.rs:39 | `settle` | no_ann |
| GET | `/api/scm/mrp-suggestions` | svc/scm/src/modules/mrp.rs:169 | `list_suggestions` | alias |
| GET | `/api/scm/mrp-suggestions/order-board` | svc/scm/src/modules/mrp_suggestion_order.rs:40 | `order_board` | no_ann |
| POST | `/api/scm/mrp-suggestions/to-orders` | svc/scm/src/modules/mrp_suggestion_order.rs:41 | `to_orders` | no_ann |
| GET | `/api/scm/mrp-suggestions/{id}` | svc/scm/src/modules/mrp.rs:170 | `get_suggestion` | alias |
| GET | `/api/scm/price-anomalies` | svc/scm/src/modules/price_anomaly.rs:44 | `price_anomalies` | no_ann |
| GET | `/api/scm/price-anomalies/tasks` | svc/scm/src/modules/price_anomaly.rs:45 | `list_tasks` | no_ann |
| POST | `/api/scm/price-anomalies/tasks` | svc/scm/src/modules/price_anomaly.rs:45 | `list_tasks` | no_ann |
| POST | `/api/scm/price-anomalies/tasks/{id}/resolve` | svc/scm/src/modules/price_anomaly.rs:46 | `resolve_task` | no_ann |
| POST | `/api/scm/price-anomalies/tasks/{id}/waive` | svc/scm/src/modules/price_anomaly.rs:47 | `waive_task` | no_ann |
| GET | `/api/scm/purchase-items/catalog` | svc/scm/src/modules/purchase_item_catalog.rs:34 | `catalog` | no_ann |
| GET | `/api/scm/purchase-items/catalog/{code}/suppliers` | svc/scm/src/modules/purchase_item_catalog.rs:35 | `material_suppliers` | no_ann |
| POST | `/api/scm/purchase-items/quick-order` | svc/scm/src/modules/material_order.rs:28 | `quick_order` | no_ann |
| POST | `/api/scm/purchase-orders/attach-contract` | svc/scm/src/modules/contract_coverage.rs:39 | `attach_contract` | no_ann |
| GET | `/api/scm/purchase-orders/contract-coverage` | svc/scm/src/modules/contract_coverage.rs:38 | `coverage` | no_ann |
| GET | `/api/scm/purchase-orders/delay-watch` | svc/scm/src/modules/order_delay.rs:58 | `delay_ledger` | no_ann |
| GET | `/api/scm/purchase-orders/draft-readiness` | svc/scm/src/modules/draft_readiness.rs:26 | `draft_readiness` | no_ann |
| POST | `/api/scm/purchase-orders/submit-batch` | svc/scm/src/modules/draft_submit.rs:29 | `submit_batch` | no_ann |
| POST | `/api/scm/purchase-orders/{id}/add-line` | svc/scm/src/modules/draft_line_fill.rs:29 | `add_line` | no_ann |
| GET | `/api/scm/purchase-orders/{id}/delay/followups` | svc/scm/src/modules/order_delay.rs:61 | `followups` | no_ann |
| POST | `/api/scm/purchase-orders/{id}/delay/promise` | svc/scm/src/modules/order_delay.rs:60 | `promise` | no_ann |
| POST | `/api/scm/purchase-orders/{id}/delay/urge` | svc/scm/src/modules/order_delay.rs:59 | `urge` | no_ann |
| POST | `/api/scm/purchase-orders/{id}/extend-expected` | svc/scm/src/modules/draft_line_fill.rs:30 | `extend_expected` | no_ann |
| POST | `/api/scm/purchase-orders/{id}/fix-draft` | svc/scm/src/modules/draft_fix.rs:30 | `fix_draft` | no_ann |
| POST | `/api/scm/purchase-orders/{id}/submit` | svc/scm/src/modules/draft_submit.rs:28 | `submit_order` | no_ann |
| GET | `/api/scm/purchase-orders/{id}/supplier-options` | svc/scm/src/modules/draft_supplier_swap.rs:28 | `supplier_options` | no_ann |
| POST | `/api/scm/purchase-orders/{id}/swap-supplier` | svc/scm/src/modules/draft_supplier_swap.rs:32 | `swap_supplier` | no_ann |
| GET | `/api/scm/return-followups/closure-overview` | svc/scm/src/modules/return_followup_closure.rs:110 | `overview` | alias |
| GET | `/api/scm/suppliers/blacklist-board` | svc/scm/src/modules/supplier_blacklist.rs:35 | `board` | alias |
| GET | `/api/scm/suppliers/block-events` | svc/scm/src/modules/supplier_block_audit.rs:28 | `board` | alias |
| GET | `/api/scm/suppliers/cert-escalations` | svc/scm/src/modules/supplier_cert_escalation.rs:35 | `board` | alias |
| GET | `/api/scm/suppliers/certificate-board` | svc/scm/src/modules/supplier_certificate.rs:31 | `board` | alias |
| GET | `/api/scm/suppliers/certificate-requests` | svc/scm/src/modules/supplier_certificate_request.rs:34 | `board` | alias |
| POST | `/api/scm/suppliers/certificate-requests/{id}/close` | svc/scm/src/modules/supplier_certificate_request.rs:36 | `close_request` | no_ann |
| POST | `/api/scm/suppliers/certificate-requests/{id}/escalate` | svc/scm/src/modules/supplier_cert_escalation.rs:37 | `escalate` | no_ann |
| POST | `/api/scm/suppliers/certificate-requests/{id}/remind` | svc/scm/src/modules/supplier_cert_escalation.rs:36 | `remind` | no_ann |
| GET | `/api/scm/suppliers/consistency` | svc/scm/src/modules/supplier_consistency.rs:30 | `consistency` | no_ann |
| GET | `/api/scm/suppliers/delivery-performance` | svc/scm/src/modules/supplier_delivery.rs:49 | `delivery_performance` | no_ann |
| POST | `/api/scm/suppliers/delivery-performance/writeback-batch` | svc/scm/src/modules/supplier_delivery.rs:54 | `writeback_batch` | no_ann |
| GET | `/api/scm/suppliers/freeze-board` | svc/scm/src/modules/supplier_freeze.rs:40 | `freeze_board` | no_ann |
| GET | `/api/scm/suppliers/freeze-cost` | svc/scm/src/modules/supplier_freeze_cost.rs:35 | `freeze_cost` | no_ann |
| GET | `/api/scm/suppliers/mdm-gap` | svc/scm/src/modules/supplier_mdm_sync.rs:36 | `mdm_gap` | no_ann |
| POST | `/api/scm/suppliers/mdm-push-batch` | svc/scm/src/modules/supplier_mdm_sync.rs:38 | `push_batch` | no_ann |
| POST | `/api/scm/suppliers/mdm-status-align-batch` | svc/scm/src/modules/supplier_mdm_status_sync.rs:38 | `align_batch` | no_ann |
| GET | `/api/scm/suppliers/mdm-status-drift` | svc/scm/src/modules/supplier_mdm_status_sync.rs:36 | `status_drift` | no_ann |
| GET | `/api/scm/suppliers/readiness-board` | svc/scm/src/modules/supplier_readiness.rs:33 | `readiness_board` | no_ann |
| POST | `/api/scm/suppliers/{idOrNo}/align-mdm-status` | svc/scm/src/modules/supplier_mdm_status_sync.rs:37 | `align_one` | no_ann |
| POST | `/api/scm/suppliers/{idOrNo}/push-to-mdm` | svc/scm/src/modules/supplier_mdm_sync.rs:37 | `push_one` | no_ann |
| GET | `/api/scm/suppliers/{idOrNo}/readiness` | svc/scm/src/modules/supplier_readiness.rs:34 | `readiness_one` | no_ann |
| POST | `/api/scm/suppliers/{id}/blacklist` | svc/scm/src/modules/supplier_blacklist.rs:37 | `create_entry` | no_ann |
| GET | `/api/scm/suppliers/{id}/blacklist-precheck` | svc/scm/src/modules/supplier_blacklist.rs:36 | `precheck` | no_ann |
| POST | `/api/scm/suppliers/{id}/blacklist/{record_id}/release` | svc/scm/src/modules/supplier_blacklist.rs:38 | `release_entry` | no_ann |
| POST | `/api/scm/suppliers/{id}/certificate-requests` | svc/scm/src/modules/supplier_certificate_request.rs:35 | `create_request` | no_ann |
| POST | `/api/scm/suppliers/{id}/delivery-performance/writeback` | svc/scm/src/modules/supplier_delivery.rs:50 | `writeback` | no_ann |
| POST | `/api/scm/suppliers/{id}/exit` | svc/scm/src/modules/supplier_exit.rs:32 | `execute_exit` | no_ann |
| GET | `/api/scm/suppliers/{id}/exit-review` | svc/scm/src/modules/supplier_exit.rs:31 | `review` | no_ann |
| POST | `/api/scm/suppliers/{id}/freeze` | svc/scm/src/modules/supplier_freeze.rs:41 | `freeze` | no_ann |
| GET | `/api/scm/suppliers/{id}/freeze-dispositions` | svc/scm/src/modules/freeze_disposition.rs:38 | `list_dispositions` | no_ann |
| POST | `/api/scm/suppliers/{id}/freeze-dispositions/plan` | svc/scm/src/modules/freeze_disposition.rs:42 | `plan_dispositions` | no_ann |
| GET | `/api/scm/suppliers/{id}/freeze-history` | svc/scm/src/modules/supplier_freeze.rs:44 | `freeze_history` | no_ann |
| GET | `/api/scm/suppliers/{id}/freeze-review` | svc/scm/src/modules/freeze_review.rs:36 | `review` | no_ann |
| POST | `/api/scm/suppliers/{id}/freeze-review/conclude` | svc/scm/src/modules/freeze_review.rs:37 | `conclude` | no_ann |
| GET | `/api/scm/suppliers/{id}/material-seed` | svc/scm/src/modules/supplier_material_seed.rs:36 | `seed_board` | no_ann |
| POST | `/api/scm/suppliers/{id}/material-seed` | svc/scm/src/modules/supplier_material_seed.rs:36 | `seed_board` | no_ann |
| GET | `/api/scm/suppliers/{id}/profile-360` | svc/scm/src/modules/supplier_profile.rs:29 | `profile` | alias |
| GET | `/api/scm/suppliers/{id}/switch-candidates` | svc/scm/src/modules/switch_supplier.rs:34 | `candidates` | no_ann |
| POST | `/api/scm/suppliers/{id}/switch-candidates/{target}/shortlist` | svc/scm/src/modules/switch_supplier.rs:35 | `shortlist` | no_ann |
| GET | `/api/scm/suppliers/{id}/switch-check/{target}` | svc/scm/src/modules/switch_execute.rs:32 | `check` | no_ann |
| GET | `/api/scm/suppliers/{id}/switch-executions` | svc/scm/src/modules/switch_execute.rs:33 | `list` | no_ann |
| POST | `/api/scm/suppliers/{id}/switch-executions` | svc/scm/src/modules/switch_execute.rs:33 | `list` | no_ann |
| GET | `/api/scm/suppliers/{id}/switch-plan/{target}` | svc/scm/src/modules/switch_execute.rs:31 | `plan` | no_ann |
| POST | `/api/scm/suppliers/{id}/unfreeze` | svc/scm/src/modules/supplier_freeze.rs:42 | `unfreeze` | no_ann |
| GET | `/api/scm/suppliers/{id}/unfreeze-check` | svc/scm/src/modules/supplier_freeze.rs:43 | `unfreeze_check` | no_ann |
| GET | `/api/scm/suppliers/{id}/workspace` | svc/scm/src/modules/supplier_workspace.rs:30 | `workspace` | no_ann |

## master-data

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| PATCH | `/api/master-data/mdm-v66/assets/bulk` | svc/master-data/src/modules/mod.rs:671 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/assets/bulk-delete` | svc/master-data/src/modules/mod.rs:672 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/assets/export` | svc/master-data/src/modules/mod.rs:674 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/assets/import` | svc/master-data/src/modules/mod.rs:673 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/assets/{id}/columns` | svc/master-data/src/modules/mod.rs:666 | `array` | no_ann |
| PUT | `/api/master-data/mdm-v66/assets/{id}/columns` | svc/master-data/src/modules/mod.rs:666 | `array` | no_ann |
| DELETE | `/api/master-data/mdm-v66/assets/{id}/tags` | svc/master-data/src/modules/mod.rs:691 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/assets/{id}/tags` | svc/master-data/src/modules/mod.rs:691 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/categories` | svc/master-data/src/modules/mod.rs:696 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/categories` | svc/master-data/src/modules/mod.rs:696 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/categories/tree` | svc/master-data/src/modules/mod.rs:700 | `array` | no_ann |
| DELETE | `/api/master-data/mdm-v66/categories/{id}` | svc/master-data/src/modules/mod.rs:701 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/categories/{id}` | svc/master-data/src/modules/mod.rs:701 | `ok` | no_ann |
| PUT | `/api/master-data/mdm-v66/categories/{id}` | svc/master-data/src/modules/mod.rs:701 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/dashboard/orphans` | svc/master-data/src/modules/mod.rs:723 | `array` | no_ann |
| GET | `/api/master-data/mdm-v66/dashboard/recent` | svc/master-data/src/modules/mod.rs:721 | `array` | no_ann |
| GET | `/api/master-data/mdm-v66/dashboard/recent/{id}` | svc/master-data/src/modules/mod.rs:722 | `array` | no_ann |
| GET | `/api/master-data/mdm-v66/lineage` | svc/master-data/src/modules/mod.rs:676 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/lineage/column` | svc/master-data/src/modules/mod.rs:677 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/lineage/refresh` | svc/master-data/src/modules/mod.rs:678 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/lineage/refresh/{id}` | svc/master-data/src/modules/mod.rs:679 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/maps` | svc/master-data/src/modules/mod.rs:708 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/maps` | svc/master-data/src/modules/mod.rs:708 | `ok` | no_ann |
| DELETE | `/api/master-data/mdm-v66/maps/{id}` | svc/master-data/src/modules/mod.rs:712 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/maps/{id}` | svc/master-data/src/modules/mod.rs:712 | `ok` | no_ann |
| PUT | `/api/master-data/mdm-v66/maps/{id}` | svc/master-data/src/modules/mod.rs:712 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/maps/{id}/export` | svc/master-data/src/modules/mod.rs:718 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/search/suggestions` | svc/master-data/src/modules/mod.rs:720 | `array` | no_ann |
| GET | `/api/master-data/mdm-v66/tags` | svc/master-data/src/modules/mod.rs:681 | `ok` | no_ann |
| POST | `/api/master-data/mdm-v66/tags` | svc/master-data/src/modules/mod.rs:681 | `ok` | no_ann |
| DELETE | `/api/master-data/mdm-v66/tags/{id}` | svc/master-data/src/modules/mod.rs:685 | `ok` | no_ann |
| GET | `/api/master-data/mdm-v66/tags/{id}` | svc/master-data/src/modules/mod.rs:685 | `ok` | no_ann |
| PUT | `/api/master-data/mdm-v66/tags/{id}` | svc/master-data/src/modules/mod.rs:685 | `ok` | no_ann |

## core

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/core/automation/dashboard/stats` | svc/unified-core/src/routes/automation.rs:14 | `get_dashboard_stats` | alias |
| GET | `/api/core/automation/designer/resources` | svc/unified-core/src/routes/automation.rs:27 | `get_designer_resources` | alias |
| GET | `/api/core/file/files/stats` | svc/unified-core/src/routes/file.rs:69 | `get_file_stats` | alias |
| POST | `/api/core/flow/approval-tasks/{id}/approve` | svc/unified-core/src/routes/flow.rs:547 | `approve_task` | alias |
| POST | `/api/core/flow/approval-tasks/{id}/reject` | svc/unified-core/src/routes/flow.rs:551 | `reject_task` | alias |
| GET | `/api/core/flow/monitor/analysis/departments` | svc/unified-core/src/routes/flow.rs:363 | `get_department_stats` | alias |
| GET | `/api/core/flow/monitor/analysis/trend` | svc/unified-core/src/routes/flow.rs:355 | `get_trend_data` | alias |
| GET | `/api/core/flow/monitor/analysis/users` | svc/unified-core/src/routes/flow.rs:359 | `get_user_stats` | alias |
| GET | `/api/core/flow/monitor/instances/{id}` | svc/unified-core/src/routes/flow.rs:335 | `get_instance` | alias |
| POST | `/api/core/flow/monitor/instances/{id}/force-complete` | svc/unified-core/src/routes/flow.rs:655 | `force_complete` | alias |
| POST | `/api/core/flow/monitor/instances/{id}/force-terminate` | svc/unified-core/src/routes/flow.rs:659 | `force_terminate` | alias |
| GET | `/api/core/flow/monitor/sla-compliance` | svc/unified-core/src/routes/flow.rs:367 | `get_sla_compliance` | alias |
| GET | `/api/core/flow/tasks/my/cc` | svc/unified-core/src/routes/flow.rs:51 | `my_tasks` | alias |
| GET | `/api/core/flow/tasks/my/count` | svc/unified-core/src/routes/flow.rs:49 | `get_task_count` | alias |
| GET | `/api/core/flow/tasks/my/created` | svc/unified-core/src/routes/flow.rs:48 | `my_tasks` | alias |
| GET | `/api/core/flow/tasks/my/involved` | svc/unified-core/src/routes/flow.rs:47 | `my_tasks` | alias |
| POST | `/api/core/iam/auth/forgot-password` | svc/unified-core/src/routes/mod.rs:151 | `forgot_password` | no_ann |
| POST | `/api/core/iam/auth/logout` | svc/unified-core/src/routes/mod.rs:150 | `logout` | no_ann |
| POST | `/api/core/iam/auth/refresh` | svc/unified-core/src/routes/mod.rs:149 | `refresh_token` | no_ann |
| POST | `/api/core/iam/auth/reset-password` | svc/unified-core/src/routes/mod.rs:155 | `reset_password` | no_ann |
| GET | `/api/core/iam/v1/audit/logs` | svc/unified-core/src/modules/audit/mod.rs:59 | `query_audit_logs` | no_ann |
| GET | `/api/core/iam/v1/audit/logs/export` | svc/unified-core/src/modules/audit/mod.rs:64 | `export_audit_logs` | alias |
| GET | `/api/core/iam/v1/audit/logs/stats` | svc/unified-core/src/modules/audit/mod.rs:60 | `get_audit_log_stats` | no_ann |
| GET | `/api/core/iam/v1/audit/sources` | svc/unified-core/src/modules/audit/mod.rs:68 | `list_audit_sources` | no_ann |
| GET | `/api/core/tenant/tenants` | svc/unified-core/src/routes/master.rs:10 | `list_tenants` | alias |
| POST | `/api/core/tenant/tenants` | svc/unified-core/src/routes/master.rs:172 | `create_tenant` | alias |
| GET | `/api/core/tenant/tenants/{id}` | svc/unified-core/src/routes/master.rs:14 | `get_tenant` | alias |
| PUT | `/api/core/tenant/tenants/{id}` | svc/unified-core/src/routes/master.rs:176 | `update_tenant` | alias |
| POST | `/api/core/tenant/tenants/{id}/activate` | svc/unified-core/src/routes/master.rs:180 | `activate_tenant` | alias |
| POST | `/api/core/tenant/tenants/{id}/suspend` | svc/unified-core/src/routes/master.rs:184 | `suspend_tenant` | alias |
| GET | `/api/core/tenant/{id}/billing/invoices` | svc/unified-core/src/routes/master.rs:100 | `get_invoices` | alias |
| GET | `/api/core/tenant/{id}/metrics` | svc/unified-core/src/routes/master.rs:44 | `get_usage_metrics` | alias |

## bi

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/bi/analytics/development` | svc/analytics/src/routes.rs:630 | `get_development_analytics` | alias |
| GET | `/api/bi/analytics/laboratory` | svc/analytics/src/routes.rs:642 | `get_laboratory_analytics` | alias |
| GET | `/api/bi/analytics/overview` | svc/analytics/src/routes.rs:646 | `get_analytics_overview` | alias |
| GET | `/api/bi/analytics/production` | svc/analytics/src/routes.rs:638 | `get_production_analytics` | alias |
| GET | `/api/bi/analytics/quality` | svc/analytics/src/routes.rs:634 | `get_quality_analytics` | alias |
| GET | `/api/bi/analytics/summary` | svc/analytics/src/routes.rs:626 | `get_summary_analytics` | alias |
| GET | `/api/bi/analytics/{module_id}` | svc/analytics/src/routes.rs:650 | `get_module_analytics` | alias |
| GET | `/api/bi/permission/rule` | svc/analytics/src/routes.rs:516 | `list_permission_rules` | alias |
| POST | `/api/bi/permission/rule` | svc/analytics/src/routes.rs:563 | `create_permission_rule` | no_ann |
| DELETE | `/api/bi/permission/rule/{id}` | svc/analytics/src/routes.rs:567 | `update_permission_rule` | no_ann |
| GET | `/api/bi/permission/rule/{id}` | svc/analytics/src/routes.rs:520 | `get_permission_rule` | alias |
| PUT | `/api/bi/permission/rule/{id}` | svc/analytics/src/routes.rs:567 | `update_permission_rule` | no_ann |
| POST | `/api/bi/permission/validate` | svc/analytics/src/routes.rs:524 | `validate_permission` | alias |
| GET | `/api/bi/permissions/data` | svc/analytics/src/routes.rs:549 | `list_permission_rules` | alias |
| POST | `/api/bi/permissions/data` | svc/analytics/src/routes.rs:581 | `create_permission_rule` | no_ann |
| DELETE | `/api/bi/permissions/data/{id}` | svc/analytics/src/routes.rs:585 | `update_permission_rule` | no_ann |
| PUT | `/api/bi/permissions/data/{id}` | svc/analytics/src/routes.rs:585 | `update_permission_rule` | no_ann |

## ehs

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/ehs/accidents` | svc/ehs/src/modules/accident.rs:28 | `list_accidents` | alias |
| DELETE | `/api/ehs/drills/{id}` | svc/ehs/src/modules/emergency_drill.rs:44 | `get_drill_record` | alias |
| GET | `/api/ehs/drills/{id}` | svc/ehs/src/modules/emergency_drill.rs:44 | `get_drill_record` | alias |
| PUT | `/api/ehs/drills/{id}` | svc/ehs/src/modules/emergency_drill.rs:44 | `get_drill_record` | alias |
| GET | `/api/ehs/emergency-plans` | svc/ehs/src/modules/emergency_plan.rs:23 | `list_plans` | alias |
| POST | `/api/ehs/emergency-plans` | svc/ehs/src/modules/emergency_plan.rs:23 | `list_plans` | alias |
| GET | `/api/ehs/environment/records/{id}` | svc/ehs/src/modules/environment.rs:36 | `get_record` | alias |
| DELETE | `/api/ehs/environmental-compliance/assessments/{id}` | svc/ehs/src/modules/environmental_compliance.rs:91 | `get_evaluation` | alias |
| GET | `/api/ehs/environmental-compliance/assessments/{id}` | svc/ehs/src/modules/environmental_compliance.rs:91 | `get_evaluation` | alias |
| PUT | `/api/ehs/environmental-compliance/assessments/{id}` | svc/ehs/src/modules/environmental_compliance.rs:91 | `get_evaluation` | alias |
| DELETE | `/api/ehs/hazardous-materials/inventory/{id}` | svc/ehs/src/modules/hazardous_material.rs:69 | `get_material` | alias |
| GET | `/api/ehs/hazardous-materials/inventory/{id}` | svc/ehs/src/modules/hazardous_material.rs:69 | `get_material` | alias |
| PUT | `/api/ehs/hazardous-materials/inventory/{id}` | svc/ehs/src/modules/hazardous_material.rs:69 | `get_material` | alias |
| GET | `/api/ehs/sync` | svc/ehs/src/modules/data_sync.rs:35 | `list_sync_records` | alias |
| POST | `/api/ehs/sync/to-lims` | svc/ehs/src/modules/data_sync.rs:42 | `sync_accident_to_lims` | alias |
| POST | `/api/ehs/sync/to-qms` | svc/ehs/src/modules/data_sync.rs:43 | `sync_hazard_to_qms` | alias |

## erp

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/erp/db/tables/{name}` | svc/erp/src/modules/db_structure.rs:75 | `get_table_detail` | alias |
| GET | `/api/erp/master-data/entities/{entity_type}/owner` | svc/erp/src/modules/master_data_refs.rs:357 | `get_entity_owner` | alias |
| GET | `/api/erp/master-data/graph/nodes/{node_id}` | svc/erp/src/modules/master_data_refs.rs:363 | `get_graph_node` | alias |
| GET | `/api/erp/master-data/graph/nodes/{node_id}/multi-hop` | svc/erp/src/modules/master_data_refs.rs:369 | `multi_hop_traversal` | alias |
| GET | `/api/erp/master-data/graph/nodes/{node_id}/neighbors` | svc/erp/src/modules/master_data_refs.rs:364 | `get_node_neighbors` | alias |
| GET | `/api/erp/master-data/knowledge/concepts/{concept_id}` | svc/erp/src/modules/master_data_refs.rs:376 | `get_concept` | alias |
| GET | `/api/erp/master-data/ownership-matrix/{entity_type}` | svc/erp/src/modules/master_data_refs.rs:353 | `get_ownership_matrix` | alias |
| PUT | `/api/erp/master-data/ownership-matrix/{entity_type}` | svc/erp/src/modules/master_data_refs.rs:353 | `get_ownership_matrix` | alias |
| POST | `/api/erp/master-data/quality/repair-workflows/{id}/steps/{step_index}/execute` | svc/erp/src/modules/master_data_refs.rs:340 | `execute_repair_step` | alias |
| GET | `/api/erp/master-data/services/{service_id}/health` | svc/erp/src/modules/master_data_refs.rs:427 | `mdm_service_health` | alias |
| POST | `/api/erp/master-data/services/{service_id}/heartbeat` | svc/erp/src/modules/master_data_refs.rs:422 | `mdm_service_heartbeat` | alias |
| GET | `/api/erp/production-order/list-production-orders` | svc/erp/src/modules/production_order.rs:93 | `list_production_orders` | alias |

## communication

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/communication/notification/notification/channels` | svc/server/src/modules/communication_real_module.rs:460 | `list_channels` | alias |
| POST | `/api/communication/notification/notification/channels` | svc/server/src/modules/communication_real_module.rs:464 | `create_channel` | alias |
| DELETE | `/api/communication/notification/notification/channels/{id}` | svc/server/src/modules/communication_real_module.rs:476 | `delete_channel` | alias |
| GET | `/api/communication/notification/notification/channels/{id}` | svc/server/src/modules/communication_real_module.rs:468 | `get_channel` | alias |
| PUT | `/api/communication/notification/notification/channels/{id}` | svc/server/src/modules/communication_real_module.rs:472 | `update_channel` | alias |
| POST | `/api/communication/notification/notifications/bulk-delete-all` | svc/server/src/modules/communication_real_module.rs:300 | `delete_all_notifications` | alias |
| POST | `/api/communication/notification/notify/{id}/read` | svc/server/src/modules/communication_real_module.rs:431 | `mark_as_read` | alias |

## finance

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/finance/collections` | svc/finance/src/modules/mod.rs:10081 | `list_collections_handler` | alias |
| POST | `/api/finance/collections` | svc/finance/src/modules/mod.rs:10114 | `create_collection_handler` | alias |
| POST | `/api/finance/compliance-v51/reports/generate` | svc/finance/src/modules/compliance_v51.rs:1581 | `generate_compliance_report_handler` | alias |
| POST | `/api/finance/finance-v56/tax/comparison` | svc/finance/src/modules/tax_v56.rs:2343 | `compare_scenarios_handler` | alias |
| POST | `/api/finance/forecasting/alerts/rules` | svc/finance/src/modules/forecasting.rs:1272 | `create_alert_rule_handler` | alias |
| GET | `/api/finance/payment-records` | svc/finance/src/modules/mod.rs:9842 | `list_payment_records_handler` | alias |
| POST | `/api/finance/payment-records` | svc/finance/src/modules/mod.rs:9860 | `create_payment_record_handler` | alias |

## integration

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/integration/conversion-rules` | svc/integration/src/routes.rs:183 | `list_conversion_rules_api` | alias |
| POST | `/api/integration/conversion-rules` | svc/integration/src/routes.rs:187 | `create_conversion_rule_api` | alias |
| DELETE | `/api/integration/conversion-rules/{id}` | svc/integration/src/routes.rs:199 | `delete_conversion_rule_api` | alias |
| GET | `/api/integration/conversion-rules/{id}` | svc/integration/src/routes.rs:191 | `get_conversion_rule_api` | alias |
| PUT | `/api/integration/conversion-rules/{id}` | svc/integration/src/routes.rs:195 | `update_conversion_rule_api` | alias |

## mobile

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| POST | `/api/mobile/attendance/clock-in` | svc/mobile/src/shared/mod.rs:543 | `check_in` | alias |
| POST | `/api/mobile/attendance/clock-out` | svc/mobile/src/shared/mod.rs:544 | `check_out` | alias |
| GET | `/api/mobile/attendance/overview` | svc/mobile/src/shared/mod.rs:528 | `get_attendance_overview` | alias |
| GET | `/api/mobile/dashboard/stats` | svc/mobile/src/shared/mod.rs:571 | `get_dashboard_stats` | alias |

## wms

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/wms/alerts` | svc/wms/src/modules/inventory_alert.rs:93 | `list_alerts` | alias |
| GET | `/api/wms/alerts/statistics` | svc/wms/src/modules/inventory_alert.rs:96 | `get_alert_statistics` | alias |
| GET | `/api/wms/alerts/{id}` | svc/wms/src/modules/inventory_alert.rs:94 | `get_alert` | alias |
| POST | `/api/wms/alerts/{id}/acknowledge` | svc/wms/src/modules/inventory_alert.rs:95 | `acknowledge_alert` | alias |

## search

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/search/suggestions` | svc/search/src/main.rs:74 | `suggestions_handler` | no_ann |
| GET | `/api/search/suggestions` | svc/server/src/modules/search_real_module.rs:128 | `suggestions_handler` | no_ann |

## plugins

| method | path | 挂载处 | handler | 形态 |
| --- | --- | --- | --- | --- |
| GET | `/api/plugins/my` | svc/plugin-registry/src/modules/plugin/mod.rs:114 | `list_my_plugins` | alias |

## AST 未抽到的 4 条（线上实测非 404）

| path | OPTIONS | GET | 说明 |
| --- | --- | --- | --- |
| `/api/core/flow/monitor/analysis/bottleneck` | 200 | 400 | 路由存在（已注册进 unified-core `paths()`），挂载方式 AST 未追踪到 |
| `/api/core/flow/monitor/analysis/nodes` | 200 | 400 | 同上 |
| `/api/erp/master-data/services/{serviceId}/deregister` | 400 | 400 | 同上 |
| `/api/master-data/mdm-v59/governance/entity/{entity_type}/{entity_id}` | 400 | 400 | 代码真实路径是单段 `{id}`（`ai_governance_v59.rs:1024`），两段版本是前端调用别名 |

