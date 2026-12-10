# 授权迁移路径矩阵（2026-12-09）

判据：四条路径中只要有一条「有产出却掉到 0」即红。

合计 63 个豁免文件：红 30 / 绿 31 / 灰 2。

## 列的含义

- 前三列都是**注入**路径：`apply-forward`、`migrate-local` 正式入口（`SET ROLE` + `app.tenant_id`
  + `app.rls_system=on`）、`sqlx-cli + PGOPTIONS`。三者等价，红行在这三列都有读数。
- 最后一列是**不注入**路径：进程内 `from_url` 建连、只靠文件内 `set_config(..., true)`。
- 因此红行（本列读 0）的定性是：**只在进程内 from_url 路径上失败**，不是「正式入口也坏」。

## 定性

仓库当前 `sqlx::migrate!` 为 **0 处**（见 `docs/database/tenant-admin-default-codes-rule-2026-12-09.md` §6），
所以这些红行**不是今天的债**，而是「将来引入进程内迁移前必须先自注入」的约束：
新迁移若读 `core_roles`，须自带 `set_config(..., true)`（静态 lint `check-rls-grant-context.cjs` 已在管这件事），
或在文档里显式声明依赖外部注入。真要引入 `sqlx::migrate!` 那天，这份矩阵就是改造清单。

| 文件 | 依赖 GUC | set_config | apply-forward（注入） | migrate-local 正式入口（注入） | sqlx+PGOPTIONS（注入） | 进程内 from_url（不注入） | 结论 |
|---|---|---|---|---|---|---|---|
| 20260724000004_seed_module_permissions.sql | 无 | 无 | 642 | 642 | 642 | 642 | 绿 |
| 20260908000014_sync_frontend_permission_codes.sql | 无 | 无 | 0 | 0 | 0 | 0 | 灰（不产授权） |
| 20261023000002_iam_seed_manager_role_permissions.sql | 无 | 无 | 5 | 5 | 5 | 5 | 绿 |
| 20261023000004_master_data_mdm_permissions.sql | 无 | 无 | 4 | 4 | 4 | 4 | 绿 |
| 20261024000014_portal_admin_role_seed.sql | 无 | 无 | 1 | 1 | 1 | 1 | 绿 |
| 20261024000016_copilot_faq_admin_permission.sql | 无 | 无 | 1 | 1 | 1 | 1 | 绿 |
| 20261024000017_portal_admin_permission_public.sql | 无 | 无 | 0 | 0 | 0 | 0 | 灰（不产授权） |
| 20261107000005_resource_write_codes.sql | 无 | 无 | 180 | 180 | 180 | 180 | 绿 |
| 20261107000006_api_resource_semantic_mapping_codes.sql | 无 | 无 | 54 | 54 | 54 | 54 | 绿 |
| 20261107000007_module_resource_level_codes.sql | 无 | 无 | 30 | 30 | 30 | 30 | 绿 |
| 20261107000009_tenant_member_resource_codes.sql | 无 | 无 | 2 | 2 | 2 | 2 | 绿 |
| 20261107000010_erp_manager_finance_voucher_read.sql | 无 | 无 | 1 | 1 | 1 | 1 | 绿 |
| 20261107000011_resource_crud_codes_batch24.sql | 无 | 无 | 29 | 29 | 29 | 29 | 绿 |
| 20261107000021_route_permission_gaps_batch27.sql | 无 | 无 | 6 | 6 | 6 | 6 | 绿 |
| 20261107000022_domain_manager_roles_batch28.sql | 无 | 无 | 208 | 208 | 208 | 208 | 绿 |
| 20261107000023_domain_admin_code_grants_batch28.sql | 无 | 无 | 8 | 8 | 8 | 8 | 绿 |
| 20261107000024_finance_admin_seed.sql | 无 | 无 | 2 | 2 | 2 | 2 | 绿 |
| 20261107000040_finance_budget_perm_batch40.sql | 无 | 无 | 2 | 2 | 2 | 2 | 绿 |
| 20261107000041_finance_submodule_perms_batch40.sql | 无 | 无 | 14 | 14 | 14 | 14 | 绿 |
| 20261107000042_ai_comm_perm_grants_batch40.sql | 无 | 无 | 2 | 2 | 2 | 2 | 绿 |
| 20261107000043_finance_smallfiles_perms_batch41.sql | 无 | 无 | 12 | 12 | 12 | 12 | 绿 |
| 20261108090000_admin_role_grant_all_permissions.sql | 无 | 无 | 817 | 817 | 817 | 817 | 绿 |
| 20261108110000_tenant_admin_scoped_iam_permissions.sql | 无 | 无 | 12 | 12 | 12 | 12 | 绿 |
| 20261108115000_erp_consolidation_action_permissions.sql | 无 | 无 | 6 | 6 | 6 | 6 | 绿 |
| 20261108141500_finance_admin_umbrella_grant.sql | 无 | 无 | 1 | 1 | 1 | 1 | 绿 |
| 20261109100700_p3_drift_rbac_submodule_codes.sql | 无 | 无 | 20 | 20 | 20 | 20 | 绿 |
| 20261109100900_p3_drift_tenant_admin_module_read.sql | 无 | 无 | 2 | 2 | 2 | 2 | 绿 |
| 20261109101000_p3_drift_tenant_admin_rd_formula_write.sql | 无 | 无 | 1 | 1 | 1 | 1 | 绿 |
| 20261109101100_p3_drift_tenant_admin_module_reads_align.sql | 无 | 无 | 22 | 22 | 22 | 22 | 绿 |
| 20261109101200_p3_bi_finegrained_permissions.sql | 无 | 无 | 61 | 61 | 61 | 61 | 绿 |
| 20261109101400_p3_bi_missing_compare_visual_write.sql | 无 | 无 | 6 | 6 | 6 | 6 | 绿 |
| 20261109140200_p4_consolidation_ledger_permissions.sql | 无 | 无 | 8 | 8 | 8 | 8 | 绿 |
| 20261109150000_p4_tenant_admin_ledger_permissions.sql | 无 | 无 | 4 | 4 | 4 | 4 | 绿 |
| 20261118125000_seed_module_umbrella_permissions.sql | 无 | 无 | 119 | 119 | 119 | 0 | 红（无上下文路径为 0） |
| 20261119010000_iam_resource_permissions_role_grants.sql | 无 | 无 | 4 | 4 | 4 | 0 | 红（无上下文路径为 0） |
| 20261119220000_iam_resource_acl_read_permission.sql | 无 | 无 | 2 | 2 | 2 | 0 | 红（无上下文路径为 0） |
| 20261129260000_finance_audit_risk_write_permissions.sql | 无 | 无 | 4 | 4 | 4 | 0 | 红（无上下文路径为 0） |
| 20261201010000_mobile_write_permission_split.sql | 无 | 无 | 6 | 6 | 6 | 0 | 红（无上下文路径为 0） |
| 20261202000072_scm_declared_permission_codes.sql | 无 | 无 | 102 | 102 | 102 | 0 | 红（无上下文路径为 0） |
| 20261202000700_monitor_threshold_permissions.sql | 无 | 无 | 4 | 4 | 4 | 0 | 红（无上下文路径为 0） |
| 20261204120000_qms_scope_write_permissions.sql | 无 | 无 | 15 | 15 | 15 | 0 | 红（无上下文路径为 0） |
| 20261204130000_qms_sync_read_permission.sql | 无 | 无 | 3 | 3 | 3 | 0 | 红（无上下文路径为 0） |
| 20261204140000_crm_scope_write_permissions.sql | 无 | 无 | 21 | 21 | 21 | 0 | 红（无上下文路径为 0） |
| 20261204150000_scm_scope_write_permissions.sql | 无 | 无 | 33 | 33 | 33 | 0 | 红（无上下文路径为 0） |
| 20261204160000_srm_scope_write_permissions.sql | 无 | 无 | 6 | 6 | 6 | 0 | 红（无上下文路径为 0） |
| 20261204170000_wms_scope_write_permissions.sql | 无 | 无 | 48 | 48 | 48 | 0 | 红（无上下文路径为 0） |
| 20261204180000_pm_scope_write_permissions.sql | 无 | 无 | 129 | 129 | 129 | 0 | 红（无上下文路径为 0） |
| 20261204181000_pm_scope_read_permissions.sql | 无 | 无 | 42 | 42 | 42 | 0 | 红（无上下文路径为 0） |
| 20261204190000_tms_scope_write_permissions.sql | 无 | 无 | 21 | 21 | 21 | 0 | 红（无上下文路径为 0） |
| 20261204191000_pdm_scope_write_permissions.sql | 无 | 无 | 51 | 51 | 51 | 0 | 红（无上下文路径为 0） |
| 20261204192000_rd_scope_write_permissions.sql | 无 | 无 | 69 | 69 | 69 | 0 | 红（无上下文路径为 0） |
| 20261204210000_hrm_scope_write_permissions.sql | 无 | 无 | 45 | 45 | 45 | 0 | 红（无上下文路径为 0） |
| 20261204230000_lims_scope_write_permissions.sql | 无 | 无 | 54 | 54 | 54 | 0 | 红（无上下文路径为 0） |
| 20261204240000_ehs_scope_write_permissions.sql | 无 | 无 | 12 | 12 | 12 | 0 | 红（无上下文路径为 0） |
| 20261204250000_mes_scope_write_permissions.sql | 无 | 无 | 108 | 108 | 108 | 0 | 红（无上下文路径为 0） |
| 20261204260000_erp_scope_write_permissions.sql | 无 | 无 | 114 | 114 | 114 | 0 | 红（无上下文路径为 0） |
| 20261204270000_ticket_scope_write_permissions.sql | 无 | 无 | 72 | 72 | 72 | 0 | 红（无上下文路径为 0） |
| 20261204280000_finance_scope_write_permissions.sql | 无 | 无 | 63 | 63 | 63 | 0 | 红（无上下文路径为 0） |
| 20261204290000_master_data_scope_write_permissions.sql | 无 | 无 | 26 | 26 | 26 | 0 | 红（无上下文路径为 0） |
| 20261204300000_integration_scope_write_permissions.sql | 无 | 无 | 24 | 24 | 24 | 0 | 红（无上下文路径为 0） |
| 20261204310000_monitor_scope_write_permissions.sql | 无 | 无 | 36 | 36 | 36 | 0 | 红（无上下文路径为 0） |
| 20261204320000_gis_scope_write_permissions.sql | 无 | 无 | 38 | 38 | 38 | 0 | 红（无上下文路径为 0） |
| 20261205100000_finance_refund_scope_permissions.sql | 无 | 无 | 12 | 12 | 12 | 0 | 红（无上下文路径为 0） |
