# RLS 覆盖分层（2026-11-30）

> 生成：`python3 scripts/audit-rls-coverage.py --dsn "dbname=topems_prod"`。
> 回答遗留清单 §8 的「191 张无策略表」到底是什么。

## 结论

- **L1 有 tenant 列却无策略（真裸奔）**：0 张
- L2 弃用 / 归档表（`_deprecated_*`、`_archive_*`，不必补）：55 张
- L3 无租户列（字典 / 全局配置 / 日志，RLS 不适用）：155 张

口径说明：`topems_app` 不是表 owner、不是 superuser、不走 BYPASSRLS，而这些表对它有完整 DML 权限——所以 L1 的每一张都是**真实的跨租户可读写面**，不是「策略写了但没生效」这种伪问题。

## L1：有 tenant 列却无策略

无。全库所有带租户列的业务表均已挂策略。

## L2：弃用 / 归档表

| 表 |
| --- |
| `flow._deprecated_core_doc_document_versions` |
| `flow._deprecated_core_doc_documents` |
| `flow._deprecated_core_doc_folders` |
| `flow._deprecated_core_doc_templates` |
| `flow._deprecated_core_flow_categories` |
| `flow._deprecated_core_master_data_change_log` |
| `flow._deprecated_core_mdm_approvals` |
| `flow._deprecated_core_menu_groups` |
| `flow._deprecated_core_menus` |
| `flow._deprecated_core_operation_logs` |
| `lims._deprecated_ai_analyses_20261130` |
| `lims._deprecated_audit_logs_20261130` |
| `lims._deprecated_document_relations_20261130` |
| `lims._deprecated_lab_ledger_20261130` |
| `lims._deprecated_reagent_usages_20261130` |
| `lims._deprecated_reagents_20261130` |
| `portal._deprecated_federation_compensation_logs_20261130` |
| `portal._deprecated_federation_execution_logs_20261130` |
| `portal._deprecated_federation_subgraphs_20261130` |
| `portal._deprecated_federation_transaction_steps_20261130` |
| `portal._deprecated_federation_transactions_20261130` |
| `portal._deprecated_graphql_streams_20261130` |
| `portal._deprecated_intelligent_gw_conflicts_20261130` |
| `portal._deprecated_intelligent_gw_stitch_logs_20261130` |
| `portal._deprecated_intelligent_gw_stitch_plans_20261130` |
| `portal._deprecated_portal_api_versions_20261130` |
| `portal._deprecated_portal_canary_configs_20261130` |
| `portal._deprecated_portal_consistency_checks_20261130` |
| `portal._deprecated_portal_dead_letter_queue_20261130` |
| `portal._deprecated_portal_deployment_steps_20261130` |
| `portal._deprecated_portal_deployments_20261130` |
| `portal._deprecated_portal_distributed_queries_20261130` |
| `portal._deprecated_portal_edge_deployments_20261130` |
| `portal._deprecated_portal_edge_entries_20261130` |
| `portal._deprecated_portal_edge_replication_20261130` |
| `portal._deprecated_portal_execution_steps_20261130` |
| `portal._deprecated_portal_healing_actions_20261130` |
| `portal._deprecated_portal_orchestration_plans_20261130` |
| `portal._deprecated_portal_persisted_queries_20261130` |
| `portal._deprecated_portal_persisted_query_versions_20261130` |
| `portal._deprecated_portal_recovery_plans_20261130` |
| `portal._deprecated_portal_replay_requests_20261130` |
| `portal._deprecated_portal_replay_results_20261130` |
| `portal._deprecated_portal_rollback_actions_20261130` |
| `portal._deprecated_portal_service_descriptors_20261130` |
| `portal._deprecated_portal_service_heartbeats_20261130` |
| `portal._deprecated_portal_streams_20261130` |
| `portal._deprecated_portal_sub_queries_20261130` |
| `portal._deprecated_portal_subscribers_20261130` |
| `portal._deprecated_portal_subscription_records_20261130` |
| `public._archive_core_doc_documents` |
| `public._archive_core_doc_folders` |
| `public._archive_core_doc_templates` |
| `public._archive_ctu_20261125_163913` |
| `public._deprecated_qa_ehs_hazards_20261130` |

## L3：无租户列（按 schema 汇总）

| schema | 表数 |
| --- | --- |
| portal | 78 |
| erp | 10 |
| public | 10 |
| core | 6 |
| rs | 6 |
| master_data | 5 |
| finance | 4 |
| iam | 4 |
| rd | 4 |
| ai | 3 |
| bi | 3 |
| qms | 3 |
| communication | 2 |
| integration | 2 |
| mes | 2 |
| mobile | 2 |
| crm | 1 |
| ehs | 1 |
| flow | 1 |
| gis | 1 |
| hrm | 1 |
| pdm | 1 |
| pm | 1 |
| srm | 1 |
| ticket | 1 |
| tms | 1 |
| unified_core | 1 |


## 全局可读策略（`qual = true`）登记

这些策略对 `topems_app` 无条件放行。逐条判定为「本就该全局」后登记在
`scripts/ci/rls-global-tables-allow.json`；未登记即门禁 FAIL。

| 表 | 策略 | 状态 |
| --- | --- | --- |
| `erp.core_erp_materials` | `erp_allow_all_core_erp_materials` | 已登记 |
| `gis.track_positions` | `gis_allow_all_track_positions` | 已登记 |
| `iam.roles` | `rls_global_read` | 已登记 |
| `public.core_migration_history` | `rls_platform_read` | 已登记 |
| `public.core_permissions` | `rls_platform_read` | 已登记 |
| `public.core_role_permissions` | `rls_platform_read` | 已登记 |

## 策略模板一致性：current_setting 缺 missing_ok

用 `current_setting('app.tenant_id')` 而不带 `true` 时，会话没设该 GUC 会直接报错（unrecognized configuration parameter），无上下文查询 500；带 `true` 则返回 NULL、策略判假。

无。全库策略统一使用 `current_setting(..., true)`。


## 无租户上下文时放行的策略（P7 的实质）

标准模板在会话没设 `app.tenant_id` 时判假（0 行）；这类策略显式判空后放行，等于**任何后台任务、运维直连都能看到全表**。只允许出现在必须脱离请求上下文的系统路径。

| 表 | 策略 | 命令 | 状态 |
| --- | --- | --- | --- |
| `iam.tenant_permissions` | `tenant_isolation_tenant_permissions` | ALL | 已登记 |
| `master_data.mdm_suppliers` | `tenant_isolation_mdm_suppliers` | ALL | 已登记 |
| `master_data.mdm_sync_dead_letter` | `tenant_isolation_mdm_sync_dead_letter` | ALL | 已登记 |

L3 不代表「漏建」：这些表没有租户维度列，按设计就是全局表。若其中有应当隔离却漏了 tenant_id 列的，属于建模问题，不在 RLS 这一层解决。
