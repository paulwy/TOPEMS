# 写操作静默存量清单

由 `python3 scripts/ci/report-silent-write.py --write` 生成，勿手改。

## 口径

- A 类（丢弃 SQL 结果）：`let _ = sqlx::query...` —— 语句失败时调用方完全不知情；
- B 类（写事务提交丢弃）：`let _ = <expr>.commit()`，且同一函数体内有写语句（`INSERT INTO` / `UPDATE ... SET` / `DELETE FROM` / `MERGE INTO` 或 `.execute(`）；
- 只读函数里丢弃 commit 不计（回滚与提交对只读事务等价）；
- 不区分主数据与附属记账，逐条处置时按 handler 语义判断。

## 现状：271 处 / 105 个文件（A 类 123，B 类 148）

处置口径：写操作失败必须让调用方看到（返回真实 5xx，或明确的降级标记 + `tracing::warn`）；绝不能「写失败照样回 200 成功」。

## 按文件分布（Top 40）

| 处数 | 文件 |
|---:|---|
| 17 | `svc/mobile/src/modules/oa.rs` |
| 12 | `svc/unified-core/src/modules/tenant/handlers.rs` |
| 10 | `svc/ai/src/modules/ai_knowledge/service.rs` |
| 8 | `svc/mobile/src/modules/approval_enhanced.rs` |
| 7 | `svc/ai/src/handlers/business_copilot_handlers.rs` |
| 7 | `svc/mobile/src/modules/device.rs` |
| 7 | `svc/mobile/src/modules/task.rs` |
| 7 | `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs` |
| 6 | `svc/communication/src/notification_group.rs` |
| 6 | `svc/finance/src/event_handlers/mod.rs` |
| 5 | `svc/ai/src/handlers/prompt_handlers.rs` |
| 5 | `svc/communication/src/mail.rs` |
| 5 | `svc/search/src/handlers.rs` |
| 5 | `svc/unified-core/src/modules/flow/task_extra.rs` |
| 4 | `svc/mes/src/modules/team.rs` |
| 4 | `svc/plugin-registry/src/modules/plugin/handlers/simple_api.rs` |
| 4 | `svc/scm/src/modules/po_health_followup.rs` |
| 4 | `svc/scm/src/modules/po_health_receipt_escalation.rs` |
| 4 | `svc/scm/src/modules/supplier_material_seed.rs` |
| 4 | `lib/shared-bootstrap/src/lib.rs` |
| 3 | `svc/communication/src/notification_digest.rs` |
| 3 | `svc/erp/src/modules/master_data_conflict.rs` |
| 3 | `svc/lims/src/modules/proficiency_testing.rs` |
| 3 | `svc/mobile/src/modules/document.rs` |
| 3 | `svc/mobile/src/modules/offline_records.rs` |
| 3 | `svc/mobile/src/modules/patrol.rs` |
| 3 | `svc/mobile/src/modules/user.rs` |
| 3 | `svc/scm/src/modules/po_health_followup_escalation.rs` |
| 3 | `svc/scm/src/modules/po_health_owner_ping.rs` |
| 3 | `svc/scm/src/modules/po_health_supplier_scorecard.rs` |
| 3 | `svc/ticket/src/feedback_compat.rs` |
| 3 | `svc/unified-core/src/modules/audit/login_log_handlers.rs` |
| 2 | `svc/ai/src/modules/chat_conversations.rs` |
| 2 | `svc/analytics/src/modules/bi/comparison_analysis.rs` |
| 2 | `svc/analytics/src/modules/bi/data_drilldown.rs` |
| 2 | `svc/analytics/src/modules/bi/dataset.rs` |
| 2 | `svc/communication/src/notification.rs` |
| 2 | `svc/communication/src/notification_batch.rs` |
| 2 | `svc/communication/src/notification_webhook.rs` |
| 2 | `svc/crm/src/modules/rfm.rs` |

## 明细（A 类）

| 文件:行 | 语句 |
|---|---|
| `svc/ai/src/modules/ai_knowledge/service.rs:475` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/ai/src/modules/ai_knowledge/service.rs:490` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/ai/src/modules/ai_knowledge/service.rs:504` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/ai/src/modules/ai_knowledge/service.rs:564` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/ai/src/modules/ai_knowledge/service.rs:733` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/ai/src/modules/ai_knowledge/service.rs:818` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/ai/src/modules/ai_knowledge/service.rs:841` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/ai/src/services/recommendation.rs:488` | `let _ = sqlx::query(` |
| `svc/analytics/src/modules/bi/comparison_analysis.rs:802` | `let _ = sqlx::query!(` |
| `svc/analytics/src/modules/bi/comparison_analysis.rs:819` | `let _ = sqlx::query!(` |
| `svc/analytics/src/modules/bi/data_drilldown.rs:609` | `let _ = sqlx::query!(` |
| `svc/analytics/src/modules/bi/data_drilldown.rs:727` | `let _ = sqlx::query!(` |
| `svc/analytics/src/modules/bi/dataset.rs:1070` | `let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;` |
| `svc/analytics/src/modules/bi/dataset.rs:1102` | `let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;` |
| `svc/communication/src/im_location.rs:444` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/mail.rs:433` | `let _ = sqlx::query(` |
| `svc/communication/src/mail.rs:1325` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/mail.rs:1343` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/mail.rs:1359` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/mail.rs:1762` | `let _ = sqlx::query(only_own_schema_query!("public","UPDATE public.core_emails SET sent_at = NOW() W` |
| `svc/communication/src/notification.rs:3735` | `let _ = sqlx::query(` |
| `svc/communication/src/notification.rs:3854` | `let _ = sqlx::query(` |
| `svc/communication/src/notification_batch.rs:153` | `let _ = sqlx::query(` |
| `svc/communication/src/notification_batch.rs:194` | `let _ = sqlx::query(` |
| `svc/communication/src/notification_digest.rs:641` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_digest.rs:650` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_digest.rs:1065` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_group.rs:307` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_group.rs:632` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_group.rs:707` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_group.rs:1252` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_group.rs:1297` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_group.rs:1305` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_webhook.rs:747` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/communication/src/notification_webhook.rs:756` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/crm/src/modules/aftersales.rs:147` | `let _ = sqlx::query(` |
| `svc/crm/src/modules/rfm.rs:403` | `let _ = sqlx::query("DELETE FROM crm.rfm_results WHERE tenant_id = $1")` |
| `svc/crm/src/modules/rfm.rs:409` | `let _ = sqlx::query(` |
| `svc/erp/src/modules/master_data_conflict.rs:286` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/erp/src/modules/master_data_conflict.rs:325` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/erp/src/modules/master_data_conflict.rs:351` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/erp/src/modules/master_data_lifecycle.rs:81` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/erp/src/modules/master_data_quality_rules.rs:717` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/erp/src/modules/master_data_version.rs:346` | `let _ = sqlx::query(` |
| `svc/finance/src/event_handlers/mod.rs:1815` | `let _ = sqlx::query("DELETE FROM finance.core_finance_ledger WHERE tenant_id = $1")` |
| `svc/finance/src/event_handlers/mod.rs:1824` | `let _ = sqlx::query("DELETE FROM finance.core_finance_vouchers WHERE tenant_id = $1")` |
| `svc/finance/src/event_handlers/mod.rs:1828` | `let _ = sqlx::query("DELETE FROM finance.core_finance_accounts WHERE tenant_id = $1")` |
| `svc/finance/src/event_handlers/mod.rs:1832` | `let _ = sqlx::query("DELETE FROM finance.core_finance_periods WHERE tenant_id = $1")` |
| `svc/finance/src/event_handlers/mod.rs:1836` | `let _ = sqlx::query("DELETE FROM hrm.companies WHERE tenant_id = $1")` |
| `svc/finance/src/event_handlers/mod.rs:1840` | `let _ = sqlx::query("DELETE FROM public.core_tenants WHERE id = $1")` |
| `svc/finance/src/modules/mod.rs:8917` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/finance/src/services/finance/voucher_generation.rs:545` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/finance/src/services/finance/voucher_generation.rs:563` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/gis/src/modules/spatial.rs:232` | `let _ = sqlx::query_as::<_, SpatialAnalysis>(` |
| `svc/gis/src/modules/spatial.rs:345` | `let _ = sqlx::query_as::<_, SpatialAnalysis>(` |
| `svc/hrm/src/modules/contract.rs:1252` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/hrm/src/services/employee_service.rs:371` | `let _ = sqlx::query(` |
| `svc/hrm/src/services/employee_service.rs:600` | `let _ = sqlx::query(` |
| `svc/integration/src/external_erp.rs:1202` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/integration/src/external_erp.rs:1555` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/integration/src/handlers/conversion_rules.rs:399` | `let _ = sqlx::query(` |
| `svc/integration/src/handlers/conversion_rules.rs:423` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/instrument.rs:878` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/instrument_data/collection_tasks.rs:140` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/proficiency_testing.rs:939` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/proficiency_testing.rs:1189` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/proficiency_testing.rs:1440` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/report.rs:339` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/sample.rs:1213` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/sample.rs:1372` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/sample_barcode.rs:934` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/sample_barcode.rs:943` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/test_method.rs:1274` | `let _ = sqlx::query(` |
| `svc/lims/src/modules/test_method.rs:1466` | `let _ = sqlx::query(` |
| `svc/mes/src/modules/material_bom/bom_handlers.rs:647` | `let _ = sqlx::query!("DELETE FROM mes.bom_items WHERE bom_id = $1", id)` |
| `svc/mes/src/modules/material_bom/bom_handlers.rs:668` | `let _ = sqlx::query!(` |
| `svc/mes/src/modules/material_bom/issue_handlers.rs:134` | `let _ = sqlx::query!(` |
| `svc/mes/src/modules/material_bom/return_handlers.rs:132` | `let _ = sqlx::query!(` |
| `svc/mes/src/modules/material_bom/return_handlers.rs:589` | `let _ = sqlx::query!(` |
| `svc/mes/src/modules/team.rs:527` | `let _ = sqlx::query(` |
| `svc/mes/src/modules/team.rs:545` | `let _ = sqlx::query(` |
| `svc/mes/src/modules/team.rs:972` | `let _ = sqlx::query(` |
| `svc/mes/src/modules/team.rs:1079` | `let _ = sqlx::query(` |
| `svc/mobile/src/modules/approval_enhanced.rs:794` | `let _ = sqlx::query(` |
| `svc/mobile/src/modules/oa.rs:1865` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/pm/src/modules/document.rs:427` | `let _ = sqlx::query(only_own_schema_query!("pm", "UPDATE pm.project_documents SET version = $1, file` |
| `svc/portal/src/modules/help/faq.rs:207` | `let _ = sqlx::query!(` |
| `svc/portal/src/modules/help/guide.rs:420` | `let _ = sqlx::query!(` |
| `svc/scm/src/modules/delivery_receipt.rs:998` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/scm/src/modules/mrp_suggestion_order.rs:544` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/scm/src/modules/mrp_suggestion_order.rs:559` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/scm/src/modules/price_comparison.rs:1045` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/scm/src/modules/price_comparison.rs:1285` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/scm/src/modules/purchase_inquiry.rs:1026` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/scm/src/modules/supplier_material_seed.rs:479` | `let _ = sqlx::query("RELEASE SAVEPOINT sp_seed_item")` |
| `svc/scm/src/modules/supplier_material_seed.rs:486` | `let _ = sqlx::query("ROLLBACK TO SAVEPOINT sp_seed_item")` |
| `svc/scm/src/modules/supplier_material_seed.rs:526` | `let _ = sqlx::query("RELEASE SAVEPOINT sp_seed_item")` |
| `svc/scm/src/modules/supplier_material_seed.rs:533` | `let _ = sqlx::query("ROLLBACK TO SAVEPOINT sp_seed_item")` |
| `svc/search/src/handlers.rs:671` | `let _ = sqlx::query(` |
| `svc/search/src/handlers.rs:682` | `let _ = sqlx::query(` |
| `svc/search/src/handlers.rs:876` | `let _ = sqlx::query("DELETE FROM public.search_recent WHERE user_id = $1")` |
| `svc/search/src/projection.rs:832` | `let _ = sqlx::query(` |
| `svc/srm/src/modules/supplier.rs:294` | `let _ = sqlx::query(only_own_schema_query!(` |
| `svc/unified-core/src/modules/audit/audit_query.rs:183` | `let _ = sqlx::query(sqlx::AssertSqlSafe(format!("RELEASE SAVEPOINT {name}")))` |
| `svc/unified-core/src/modules/automation/mod.rs:810` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/file/upload.rs:235` | `let _ = sqlx::query("ROLLBACK TO SAVEPOINT file_upload")` |
| `svc/unified-core/src/modules/file/upload.rs:444` | `let _ = sqlx::query("ROLLBACK TO SAVEPOINT file_upload")` |
| `svc/unified-core/src/modules/flow/form.rs:611` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/form.rs:916` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/form_instance.rs:121` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/task_extra.rs:235` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/task_extra.rs:308` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/task_extra.rs:567` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/task_extra.rs:637` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/task_extra.rs:772` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/flow/variable.rs:141` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/iam/auth.rs:1945` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/iam/auth.rs:2073` | `let _ = sqlx::query(` |
| `svc/unified-core/src/modules/iam/role.rs:326` | `let _ = sqlx::query(` |
| `lib/shared-bootstrap/src/lib.rs:2917` | `let _ = sqlx::query(sqlx::AssertSqlSafe(format!(` |
| `lib/shared-bootstrap/src/lib.rs:2957` | `let _ = sqlx::query(sqlx::AssertSqlSafe(format!(` |
| `lib/shared-bootstrap/src/lib.rs:3027` | `let _ = sqlx::query(sqlx::AssertSqlSafe(format!(` |
| `lib/shared-bootstrap/src/lib.rs:3056` | `let _ = sqlx::query(sqlx::AssertSqlSafe(format!(` |

## 明细（B 类）

| 文件:行 | 语句 |
|---|---|
| `svc/ai/src/handlers/business_copilot_handlers.rs:295` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/business_copilot_handlers.rs:477` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/business_copilot_handlers.rs:603` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/business_copilot_handlers.rs:675` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/business_copilot_handlers.rs:1297` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/business_copilot_handlers.rs:1413` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/business_copilot_handlers.rs:1582` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/model_admin_handlers.rs:618` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/prompt_handlers.rs:472` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/prompt_handlers.rs:531` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/prompt_handlers.rs:577` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/prompt_handlers.rs:629` | `let _ = scope.commit().await;` |
| `svc/ai/src/handlers/prompt_handlers.rs:826` | `let _ = scope.commit().await;` |
| `svc/ai/src/modules/ai_knowledge/service.rs:684` | `let _ = scope.commit().await;` |
| `svc/ai/src/modules/ai_knowledge/service.rs:831` | `let _ = scope.commit().await;` |
| `svc/ai/src/modules/ai_knowledge/service.rs:855` | `let _ = scope.commit().await;` |
| `svc/ai/src/modules/chat_conversations.rs:205` | `let _ = scope.commit().await;` |
| `svc/ai/src/modules/chat_conversations.rs:261` | `let _ = scope.commit().await;` |
| `svc/analytics/src/modules/report/subscription.rs:506` | `let _ = tx.commit().await;` |
| `svc/mobile/src/modules/app_settings.rs:283` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/approval_enhanced.rs:419` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/approval_enhanced.rs:614` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/approval_enhanced.rs:670` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/approval_enhanced.rs:848` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/approval_enhanced.rs:1022` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/approval_enhanced.rs:1170` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/approval_enhanced.rs:1234` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/barcode_scanner.rs:658` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/device.rs:224` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/device.rs:255` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/device.rs:345` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/device.rs:598` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/device.rs:675` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/device.rs:752` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/device.rs:829` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/document.rs:478` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/document.rs:565` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/document.rs:657` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/media.rs:430` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/media.rs:513` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/missing_endpoints.rs:343` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/missing_endpoints.rs:448` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:347` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:420` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:473` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:528` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:583` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1024` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1077` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1129` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1200` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1269` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1322` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1518` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1591` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1644` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1699` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/oa.rs:1876` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/offline.rs:191` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/offline_records.rs:138` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/offline_records.rs:269` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/offline_records.rs:318` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/offline_sync.rs:794` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/patrol.rs:366` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/patrol.rs:475` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/patrol.rs:543` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/photo_upload.rs:776` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/shortcut.rs:275` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/task.rs:421` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/task.rs:541` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/task.rs:680` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/task.rs:759` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/task.rs:1090` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/task.rs:1170` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/task.rs:1379` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/user.rs:305` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/user.rs:474` | `let _ = scope.commit().await;` |
| `svc/mobile/src/modules/user.rs:1429` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/marketplace.rs:540` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/runtime.rs:300` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/runtime.rs:436` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/simple_api.rs:274` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/simple_api.rs:541` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/simple_api.rs:713` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/simple_api.rs:807` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs:796` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs:928` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs:1063` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs:1346` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs:1641` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs:1792` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/tenant_plugins.rs:1922` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/upgrade_workflow.rs:276` | `let _ = scope.commit().await;` |
| `svc/plugin-registry/src/modules/plugin/handlers/versioning.rs:382` | `let _ = scope.commit().await;` |
| `svc/scm/src/modules/contract_quota_guard.rs:592` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_actions.rs:535` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_alerts.rs:408` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_alerts.rs:483` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_closure_audit.rs:524` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_due_request.rs:358` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_due_request.rs:532` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_escalation_notice.rs:550` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_escalation_notice.rs:772` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_followup.rs:427` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_followup.rs:533` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_followup.rs:557` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_followup.rs:832` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_followup_escalation.rs:420` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_followup_escalation.rs:492` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_followup_escalation.rs:516` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_owner_ping.rs:387` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_owner_ping.rs:471` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_owner_ping.rs:494` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_receipt_escalation.rs:506` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_receipt_escalation.rs:602` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_receipt_escalation.rs:689` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_receipt_escalation.rs:806` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_reminder_receipt.rs:419` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_reminders.rs:593` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_supplier_receipt.rs:463` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_supplier_receipt.rs:550` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_supplier_scorecard.rs:736` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_supplier_scorecard.rs:866` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_supplier_scorecard.rs:1008` | `let _ = t.commit().await;` |
| `svc/scm/src/modules/po_health_trend.rs:286` | `let _ = t.commit().await;` |
| `svc/search/src/handlers.rs:693` | `let _ = scope.commit().await;` |
| `svc/search/src/handlers.rs:880` | `let _ = scope.commit().await;` |
| `svc/search/src/projection.rs:838` | `let _ = scope.commit().await;` |
| `svc/ticket/src/feedback_compat.rs:195` | `let _ = scope.commit().await;` |
| `svc/ticket/src/feedback_compat.rs:437` | `let _ = scope.commit().await;` |
| `svc/ticket/src/feedback_compat.rs:510` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/audit/login_log_handlers.rs:89` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/audit/login_log_handlers.rs:312` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/audit/login_log_handlers.rs:383` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/iam/user/access_log.rs:518` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/iam/user/models.rs:87` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:385` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:971` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1055` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1122` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1377` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1453` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1513` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1798` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1862` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:1938` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:5771` | `let _ = scope.commit().await;` |
| `svc/unified-core/src/modules/tenant/handlers.rs:5801` | `let _ = scope.commit().await;` |

## 分批建议

1. 先修 B 类里写主数据的（新建/更新/删除/状态流转）：提交失败必须 5xx；
2. 再修 A 类里的写语句（`INSERT` / `UPDATE` / `DELETE`）：失败必须 5xx；
3. A 类里的一次性清理/审计写入可保留丢弃，但必须补 `tracing::warn`；
4. 只读 SQL 的结果丢弃（如 `SELECT` 预热）应补充注释说明为何不关心结果。
