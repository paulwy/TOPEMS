# database/migrations/retired —— 已退役 / 已被覆盖的迁移

2026-11-30 从 `database/migrations/` 移出。迁移链只扫 `database/migrations/*.sql`，
所以这里的文件**不会被任何环境执行**。

**不写 `_sqlx_migrations` 的 `success=false` 记录**：sqlx 会把失败记录当作待重试，每次
`migrate.sh run` 都会再试一遍，反而制造噪音。退休 = 文件移出扫描目录 + 本文件记明原因。

## 一、退役（state no longer exists）—— 12 条 family + 3 条

这些迁移描述的历史状态在本库已不存在，再执行只会因断言失败而中断。

| 文件 | 为什么退役 | 证据 |
|---|---|---|
| `20261115140000_family_assets_to_erp_assets.sql` | `public.assets` 已不存在（早已搬到 `erp.assets`） | 影子库报 `relation "public.assets" does not exist` |
| `20261115140100_family_employees_to_hrm_employees.sql` | `public.employees` 已不存在 | 同上 |
| `20261115140200_family_mail_emails_to_core_emails.sql` | `mail.emails` 已不存在 | 同上 |
| `20261115140300_family_erp_connections_to_integration.sql` | `public.erp_connections` 已不存在 | 同上 |
| `20261115140400_family_erp_mappings_to_integration.sql` | `public.erp_mappings` 已不存在 | 同上 |
| `20261115140500_family_external_erp_sync_logs_to_integration.sql` | `public.external_erp_sync_logs` 已不存在 | 同上 |
| `20261115140600_family_storage_files_to_core_files.sql` | `storage.files` 已不存在 | 同上 |
| `20261115140700_family_doc_service_files_to_core_files.sql` | `public.migration_quarantine_rows` 已不存在 | 同上 |
| `20261115140800_family_tenant_plugins_to_iam.sql` | 目标列 `tenant_id` 已不存在 | 同上 |
| `20261115140900_family_tenant_users_to_public.sql` | `flow.core_tenant_users` 已不存在 | 同上 |
| `20261115141000_family_core_workflows_to_public.sql` | `flow.core_workflows` 已不存在 | 同上 |
| `20261115141100_family_flow_workflows_to_public.sql` | `public.migration_quarantine_rows` 已不存在 | 同上 |
| `20261107000002_tenant_modules_tier_column.sql` | `tier` 列已存在；`iam.core_tenant_modules` 副本不存在 | 影子库报 `iam.core_tenant_modules does not exist` |
| `20261112105000_w7_b4_wms_rls_fail_closed.sql` | wms 37 张表**全部**已有 `rls_tenant_isolation`；该迁移断言「应有 39 张」已过期 | `wms` 无策略表数 = 0 |
| `20261117180000_unified_core_rls_strict.sql` | 目标 `public.alerts` / `public.alert_rules` 已不存在（同名表在 `wms`，且已有隔离策略） | `information_schema` 实测 |

## 二、已被覆盖（superseded）—— 3 条

| 文件 | 说明 |
|---|---|
| `20261107000025_seed_menus_batch29.sql` | 会插 **267 条** `core_menus` 行，`tenant_id` 全是 `...0001`。这 267 个 code **全部**已以 `tenant_id IS NULL` 的全局行存在——零新增、纯冗余，且违反 W7/B1「全局行必须 NULL」不变量。影子库实测：应用后菜单从 458 变 725 行、`legacy_tenant` 从 0 变 267。 |
| `20261109110100_p3_report_line_map.sql` | 两段 INSERT 都漏了 `section` 列（NOT NULL），必失败；且它写的是 `tenant_id IS NULL` 全局行，而该表已被 `20261118110000_platform_corpus_rls_strict` 定为**平台哨兵 `…0000` + rls_platform_read**，NULL 行在现行策略下对任何租户都不可见。表本身与 48 行模板已由 `20261109110160_*_forward` + `20261109120000_*_section` 建好并生效。 |
| `20261107000031_supplier_category_dict_and_backfill.sql` | 按「全局 NULL 行 + 宽松租户策略（accept `tenant_id IS NULL`/`…0000`/空 GUC）」设计；2026-11-27 的 `20261127240000_rls_business_tables_tenant_backfill` 已把该表固化为租户私有（`tenant_id NOT NULL`、NULL 清零、严格 `rls_tenant_isolation`）。若照原样应用：插入 NULL 行直接违反 NOT NULL，且会**新增一条宽松策略**绕过租户隔离。按现行口径重写为 `20261202000003_mdm_supplier_categories_tenant_seed.sql`。 |

菜单权威已由 `public.core_menus` 的全局行承担，此迁移的意图已被完全覆盖，永不再执行。

## 三、原「待改造」3 条的最终处置（2026-11-30 已闭环）

| 文件 | 处置 |
|---|---|
| `20261109110100_p3_report_line_map.sql` | → 本目录（superseded，见上表） |
| `20261107000031_supplier_category_dict_and_backfill.sql` | → 本目录（superseded），功能由 `20261202000003_mdm_supplier_categories_tenant_seed.sql` 按现行口径承接 |
| `20261114100000_w7_b4_status_check_widen_business_states.sql` | **留在迁移链并已应用**：逻辑由「现状必须 ⊆ 目标，否则 ABORT」改为「新值域 = 现状 ∪ 目标」，只宽不窄。原实现会挡住 finance_v60_alerts 线上在用的 `draft/pending`，那是在保护数据（判断正确），但正确做法是并集而不是中止。 |

终态：`pending = 0`、`checksum 漂移 = 0`、`版本号重复 = 0`。
