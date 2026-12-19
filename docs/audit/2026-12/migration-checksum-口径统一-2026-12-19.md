# 迁移账本 checksum 口径统一台账（2026-12-19）

> 对象：本地 dev 库 `topems` 的 `public._sqlx_migrations`（**不是**生产账本）。
> 门禁：`migration-state-db`（`scripts/audit_migration_state.py --gate`）与 `migration-immutability`（`scripts/ci/check-migration-immutability.py`）。

## 1. 结论先行

| 项 | 处置前 | 处置后 |
|---|---|---|
| `migration-state-db` checksum 漂移 | **79** | **0** |
| `migration-state-db` 已登记豁免的受控修改 | 32 | 6 |
| `migration-immutability` I1 硬红 | **106** | **0** |
| `migration-immutability` I3 已登记（WARN） | 5 | 6 |
| 账本改写的行数 | — | **105** |

两条门禁在本地 dev 库均已 `rc=0`。**这不是"改绿"，是口径归因后的一次性对齐**，证据与可回滚见下。

## 2. 根因：换行符口径，不是内容被改写

105 条文件的账本 checksum 全部满足：

```
sha384( 当前 LF 文件 )                       != 账本 checksum
sha384( 当前 LF 文件 逐行转 CRLF )            == 账本 checksum   ← 105/105 精确命中
```

即：这 105 条迁移在 2026-10 ~ 2026-12 应用时，工作区文件是 **CRLF** 字节（Windows 侧检出/当时未固定 eol），
账本记的是 CRLF 版 sha384；仓库随后统一为 LF：

- `.gitattributes`：`database/migrations/**` 命中 `* text=auto eol=lf`（`git check-attr` 实测 `text: set` / `eol: lf`）
- `core.autocrlf=false`，工作区实测 0 个迁移文件含 `CR`

**内容零差异**：把当前文件按行转回 CRLF 后，sha384 与当时记账字节逐字节相同。因此不存在"某次提交把已应用迁移改坏"的情况。

## 3. 处置：回填账本 + 原值留档

| 步骤 | 内容 |
|---|---|
| 留档表 | `public._sqlx_checksums_pre_20261219`（`version / description / checksum / archived_at`），105 行 |
| 写入 | 单事务；每条 `insert ... where encode(checksum,'hex')=<旧值>` 后 `update` 为 LF 版 sha384，**带旧值守卫**（并发/重跑不会错改） |
| 预演 | 先以 `commit;`→`rollback;` 只读事务试跑：105 条 `UPDATE 1` / `UPDATE 0`=0 / `INSERT 0 1`=105，试跑后库值 105/105 未变 |
| 复核 | 回填后逐条比对 `encode(checksum,'hex') == sha384(文件)`：105/105 一致 |
| 回滚 | `migration-checksum-口径统一-2026-12-19-rollback.sql`（105 条按 version 写回旧值） |

**没有**新增 `database/migration-exemptions.json` 条目，**没有**删改任何豁免台账。

## 4. 明细（105 条）

按版本年月分布：

| 年月 | 条数 |
|---|---|
| 2026-11 | 52 |
| 2026-12 | 53 |

全量清单（checksum 取前 12 位，完整值见留档表）：

| # | version | file | 账本(旧,CRLF) | 回填(新,LF) |
|---|---|---|---|---|
| 1 | 20261118110000 | `20261118110000_platform_corpus_rls_strict.sql` | `baadd922ee28` | `e3b5d30d9f2c` |
| 2 | 20261118111000 | `20261118111000_system_only_sessions_rls_finalize.sql` | `40c3b95e7174` | `f7cbcb78ca55` |
| 3 | 20261118160000 | `20261118160000_flow_shadow_copies_rename_deprecated.sql` | `9b6a02933bc1` | `79ba17025f48` |
| 4 | 20261119000001 | `20261119000001_iam_permission_identity_guard.sql` | `742bb040fe5e` | `a13a7a22cdbb` |
| 5 | 20261119110000 | `20261119110000_drop_dead_tables_batch2.sql` | `6409219de5cf` | `b27e11e150d9` |
| 6 | 20261119130000 | `20261119130000_rls_normalize_batch1_drop_duplicate_legacy.sql` | `0713d243ca15` | `7eb571261690` |
| 7 | 20261119131000 | `20261119131000_rls_normalize_batch2_rename_legacy.sql` | `293c2efa8dde` | `47deff3979f1` |
| 8 | 20261119141000 | `20261119141000_rls_intentional_policies_guard.sql` | `956853164c98` | `5c3b616c31db` |
| 9 | 20261119170000 | `20261119170000_seed_core_plugin_categories.sql` | `fe3d0912e72f` | `ead6f1f78de5` |
| 10 | 20261119210000 | `20261119210000_rls_normalize_erp_consolidation_policy_rename.sql` | `56227726b825` | `2cd4137119d6` |
| 11 | 20261119220000 | `20261119220000_iam_resource_acl_read_permission.sql` | `ef23260a1fa0` | `d7cf5ae7e6c8` |
| 12 | 20261119230000 | `20261119230000_rls_dedupe_finance_u8_import_records_policy.sql` | `f14ecb404330` | `431d96cf61da` |
| 13 | 20261119233000 | `20261119233000_iam_legacy_permission_convergence.sql` | `d483893c5fe2` | `13d613136fb1` |
| 14 | 20261120090000 | `20261120090000_mes_column_typmod_align.sql` | `260e6896d696` | `96a050eaa2af` |
| 15 | 20261120100000 | `20261120100000_menu_crm_permission_alias_fix.sql` | `faa756bf2a92` | `91807a4c674e` |
| 16 | 20261120120000 | `20261120120000_ai_drop_duplicate_chunk_document_idx.sql` | `cbb6c6b22cc5` | `797906452477` |
| 17 | 20261120180000 | `20261120180000_portal_schema_canonical.sql` | `0e75415c4a34` | `6bd3baae7b0c` |
| 18 | 20261120200000 | `20261120200000_lims_schema_canonical.sql` | `318f76bc4531` | `17027da53034` |
| 19 | 20261120220000 | `20261120220000_wms_drop_resurrected_dead_tables.sql` | `1cf7b9c572dd` | `f344b7d4eee0` |
| 20 | 20261120235930 | `20261120235930_hrm_drop_resurrected_dead_tables.sql` | `184e0e015a46` | `1f336226ae4e` |
| 21 | 20261121100000 | `20261121100000_erp_schema_canonical.sql` | `5de16318bee1` | `6a4235ddc296` |
| 22 | 20261121220000 | `20261121220000_finance_opening_balances_move.sql` | `762dea411945` | `5eee2b6e8dc7` |
| 23 | 20261122100000 | `20261122100000_mes_production_orders_quantity_finalize_bigint.sql` | `70a6a906d063` | `ff56bccc2b5d` |
| 24 | 20261123110000 | `20261123110000_monitor_settings_company_scope.sql` | `5693244aa1c5` | `6ee4ab21f394` |
| 25 | 20261123120000 | `20261123120000_system_settings_company_scope.sql` | `18fd6b5e410d` | `8d83832d15c2` |
| 26 | 20261123140000 | `20261123140000_erp_sales_orders_company_id.sql` | `8624006b8061` | `7fad93e1a4a8` |
| 27 | 20261123141000 | `20261123141000_erp_purchase_orders_company_id.sql` | `d5cc37ba4b77` | `1380ec7a23df` |
| 28 | 20261124110000 | `20261124110000_finance_expenses_status_default.sql` | `d4aad8efb17c` | `efe2acf90386` |
| 29 | 20261124190000 | `20261124190000_public_mdm_reconciliation_timestamptz.sql` | `7d43c714e6d6` | `bb6c9e768b45` |
| 30 | 20261125003000 | `20261125003000_mobile_oa_tenant_id_uuid.sql` | `bb43eebc6a3a` | `c99f72cb7e90` |
| 31 | 20261125011000 | `20261125011000_mes_material_requirement_status_standard.sql` | `c4a1aaf4598c` | `1816129afd2e` |
| 32 | 20261126110000 | `20261126110000_drop_legacy_core_users.sql` | `eace9692b7b6` | `ddce2479b524` |
| 33 | 20261126130000 | `20261126130000_search_projection_public_rows.sql` | `a318599a6011` | `277b43eb1ca7` |
| 34 | 20261126160000 | `20261126160000_erp_public_rows_read_visibility.sql` | `685986e96002` | `313edc1f8453` |
| 35 | 20261126160001 | `20261126160001_iam_tenant_permissions_rls_fail_closed.sql` | `efdee3ba3063` | `c724b445baeb` |
| 36 | 20261126170000 | `20261126170000_drop_iam_users_legacy_columns.sql` | `18fa2da5e8f4` | `594f0da0e3f6` |
| 37 | 20261126180000 | `20261126180000_dedupe_core_role_permissions.sql` | `87d15dd16d10` | `5985bb4d5a91` |
| 38 | 20261126190000 | `20261126190000_mes_basics_tenant_not_null.sql` | `68fa1ba32eb7` | `c020e800bd1a` |
| 39 | 20261127120000 | `20261127120000_mes_basics_code_unique_tenant_scope.sql` | `05faa70c2ed8` | `a15197bc80f4` |
| 40 | 20261127190000 | `20261127190000_mes_tenant_id_not_null.sql` | `a2f7cd37aae3` | `d6308e92f99f` |
| 41 | 20261127200000 | `20261127200000_drop_dead_public_storage_cluster.sql` | `93dc5a2da0c8` | `9a1402530271` |
| 42 | 20261127220000 | `20261127220000_flow_doc_service_shadow_cleanup.sql` | `a99ca0054bc5` | `bb65fc121a92` |
| 43 | 20261127252000 | `20261127252000_supplier_credit_rating_backfill.sql` | `46abb3bede05` | `fe58cf86b693` |
| 44 | 20261128130000 | `20261128130000_mobile_app_settings.sql` | `394ada7882d5` | `50d98c297f56` |
| 45 | 20261128140000 | `20261128140000_wms_picking_policy.sql` | `7cfe9d3926ce` | `7b6e153d8809` |
| 46 | 20261129120000 | `20261129120000_mobile_status_constraint_drift.sql` | `39c390fd5893` | `d3ed50aa4086` |
| 47 | 20261129140000 | `20261129140000_scm_comparison_inquiry_optional.sql` | `b1f9dd43de85` | `a20be56e378a` |
| 48 | 20261129190000 | `20261129190000_menu_seed_ehs_dict.sql` | `881a854cc73c` | `3e062bb0f746` |
| 49 | 20261129200000 | `20261129200000_scm_inquiry_award.sql` | `469356cf0fd1` | `6536e7dd5f40` |
| 50 | 20261129240000 | `20261129240000_scm_purchase_contract_supplier_name.sql` | `606c28708c07` | `280e23c57b4c` |
| 51 | 20261129260000 | `20261129260000_finance_audit_risk_write_permissions.sql` | `c24028356e26` | `bc891a4f1b7e` |
| 52 | 20261130000001 | `20261130000001_seed_scm_supplier_products_menu.sql` | `1fe82d98e628` | `47c740e4cb54` |
| 53 | 20261201000000 | `20261201000000_rls_catalog_write_guard_and_null_backfill.sql` | `5ced5dbf3dd0` | `effa45045de2` |
| 54 | 20261201003000 | `20261201003000_master_data_uoms_seed.sql` | `fbff619c8eeb` | `6c6792a3db48` |
| 55 | 20261201010000 | `20261201010000_mobile_write_permission_split.sql` | `97747eb136d6` | `03799e1af937` |
| 56 | 20261201030000 | `20261201030000_rs_audit_logs_ip_address_text.sql` | `f35c8f162194` | `f48508bf98a9` |
| 57 | 20261201040000 | `20261201040000_scm_contract_execution_demo.sql` | `8153b84ddc12` | `14aa82cd6444` |
| 58 | 20261201050000 | `20261201050000_scm_po_inbound_demo.sql` | `fb5bb0562d60` | `de320fed2791` |
| 59 | 20261201060000 | `20261201060000_scm_inbound_receipt_demo.sql` | `cea8282b59cf` | `b11d7e6eeea1` |
| 60 | 20261202000000 | `20261202000000_menu_seed_frontend_gap_fix.sql` | `630dfd761c97` | `ccc683822012` |
| 61 | 20261202000004 | `20261202000004_finance_accounting_subject_read_permission.sql` | `f5737a24099e` | `a21949a344e1` |
| 62 | 20261202000005 | `20261202000005_normalize_master_plugin_codes.sql` | `4aead942f780` | `cebbf7deecd5` |
| 63 | 20261202000006 | `20261202000006_dispose_shadow_copies.sql` | `60e5a4974dab` | `f2c00d0faa65` |
| 64 | 20261202000007 | `20261202000007_status_check_batch1.sql` | `e2d9ddd30ee7` | `7e0904f98dd9` |
| 65 | 20261202000009 | `20261202000009_revert_borrowed_status_checks.sql` | `c5a0f6174517` | `449f9e7c80e0` |
| 66 | 20261202000012 | `20261202000012_rls_tenant_isolation_uncovered.sql` | `3a1e8abdc745` | `001309b62188` |
| 67 | 20261202000013 | `20261202000013_drop_duplicate_policy_core_migration_history.sql` | `caaace67a37f` | `66f73b8e3f89` |
| 68 | 20261202000014 | `20261202000014_archive_lims_audit_logs_shell.sql` | `046b39f9b420` | `149a40ded352` |
| 69 | 20261202000023 | `20261202000023_archive_lims_legacy_and_empty_plugin_schemas.sql` | `bad645ea7520` | `c5ad68ef5309` |
| 70 | 20261202000025 | `20261202000025_archive_unimplemented_portal_tables.sql` | `f3de0cb20796` | `67be86acfb26` |
| 71 | 20261202000027 | `20261202000027_insert_im_chat_menu.sql` | `4f7e8a100463` | `30a2be6f8c94` |
| 72 | 20261202000031 | `20261202000031_scm_inventory_ledger_menu.sql` | `f48f7046121b` | `b586602f6dd4` |
| 73 | 20261202000032 | `20261202000032_scm_delivery_receipt_demo.sql` | `ac6110183852` | `1bfa98cde68a` |
| 74 | 20261202000035 | `20261202000035_scm_supplier_quota_demo.sql` | `da28040952cd` | `576f17f477bb` |
| 75 | 20261202000043 | `20261202000043_scm_process_menu_entries.sql` | `6ddea49250dd` | `bf483dea3a10` |
| 76 | 20261202000044 | `20261202000044_scm_supplier_quality_alert_menu.sql` | `1d838cabd9c3` | `5d4a9cb33874` |
| 77 | 20261202000049 | `20261202000049_scm_inventory_demo_seed.sql` | `da28814efb85` | `941894ecd69d` |
| 78 | 20261202000053 | `20261202000053_fix_scm_menu_global.sql` | `e75f2abc09de` | `237251b4713e` |
| 79 | 20261202000072 | `20261202000072_scm_declared_permission_codes.sql` | `149e92193478` | `648867ca830c` |
| 80 | 20261202000100 | `20261202000100_scm_purge_demo_seed_data.sql` | `23564b4f4fcc` | `4bcf929f1d7e` |
| 81 | 20261202000101 | `20261202000101_scm_purchase_anomalies_menu.sql` | `eeba310d85e2` | `36b6828392d0` |
| 82 | 20261202000200 | `20261202000200_core_doc_shares_checkouts.sql` | `cb3fece63bb1` | `3174ef25528d` |
| 83 | 20261202000700 | `20261202000700_monitor_threshold_permissions.sql` | `212bb30c3f57` | `8dfc4b4b61a4` |
| 84 | 20261202000800 | `20261202000800_crm_menu_permission_alias_reenforce.sql` | `c4754913d657` | `1e4ea3a753d8` |
| 85 | 20261202000900 | `20261202000900_status_check_value_set_corrections.sql` | `c757a194da45` | `42aa47af2d61` |
| 86 | 20261202000910 | `20261202000910_qms_defect_codes_seed.sql` | `c5731aa77c8b` | `2dfce2a394d2` |
| 87 | 20261202001000 | `20261202001000_scm_fine_codes_backfill_grants.sql` | `8b82be562008` | `044b0fb882bc` |
| 88 | 20261202001100 | `20261202001100_qms_defect_read_code.sql` | `e650ec502722` | `c6206784ce71` |
| 89 | 20261202120000 | `20261202120000_supplier_category_normalize_direct_material.sql` | `a726473c529d` | `9acffdb902b6` |
| 90 | 20261203130000 | `20261203130000_iam_users_read_dead_code_cleanup.sql` | `c7e945ff56d0` | `015b5e238c74` |
| 91 | 20261203132000 | `20261203132000_monitor_thresholds_menu.sql` | `020d18e2b4b8` | `f321993b5b7f` |
| 92 | 20261203140000 | `20261203140000_naive_timestamp_to_timestamptz.sql` | `a7335056654a` | `5df63c7b938f` |
| 93 | 20261203160000 | `20261203160000_wms_inbound_orders_order_date_not_null.sql` | `dde368d73c9f` | `3cc40ce1932c` |
| 94 | 20261203170000 | `20261203170000_doc_checkouts_relocate_collaborator_owner.sql` | `b72cf6cde404` | `78ad2b87d2c1` |
| 95 | 20261204100000 | `20261204100000_bi_report_status_enum_drop.sql` | `13647bcc651e` | `20057332177d` |
| 96 | 20261204120000 | `20261204120000_qms_scope_write_permissions.sql` | `55cfa825854f` | `60cad4506d4b` |
| 97 | 20261204130000 | `20261204130000_qms_sync_read_permission.sql` | `27e4d3068050` | `e7a65e0186b6` |
| 98 | 20261204140000 | `20261204140000_crm_scope_write_permissions.sql` | `c7dac59880f4` | `6dfbc789cab8` |
| 99 | 20261204150000 | `20261204150000_scm_scope_write_permissions.sql` | `8212864eb953` | `0e137a6a692e` |
| 100 | 20261204160000 | `20261204160000_srm_scope_write_permissions.sql` | `d5b1787b2993` | `75298f9b9dba` |
| 101 | 20261204170000 | `20261204170000_wms_scope_write_permissions.sql` | `420dc6a22c1d` | `5fd534a7be99` |
| 102 | 20261204180000 | `20261204180000_pm_scope_write_permissions.sql` | `f2659cde8e12` | `a0715e80bc1d` |
| 103 | 20261204181000 | `20261204181000_pm_scope_read_permissions.sql` | `58ad0e31e3ba` | `bcb050b28fcf` |
| 104 | 20261204190000 | `20261204190000_tms_scope_write_permissions.sql` | `7989a19ebb54` | `5c707af8bca2` |
| 105 | 20261204191000 | `20261204191000_pdm_scope_write_permissions.sql` | `733c4ff7b450` | `34d500fb5c5e` |

## 5. 剩下的 6 条：不是换行，是真实受控改写

回填后 `migration-immutability` 仍报 1 条真漂移，已按脚本规定的第 3 条通道登记 I3（带到期日）：

| version | file | 性质 | 处置 |
|---|---|---|---|
| 20261007000012 | `20261007000012_align_rebuild_selfheal.sql` | 真内容改写：两处 `DROP TABLE IF EXISTS iam.*` → `CREATE TABLE IF NOT EXISTS`，否则空库重建在 `20261102220000` 断链 | 登记 `scripts/ci/migration-checksum-drift-allow.json`，ticket=`B20261119-20261007000012-iam-tables-reauthority`，expires=2026-12-31；账本旧值 `79d1bb1d…` 对应 git `a8be0d01f` 原始字节（原版未丢，只是不可回退） |
| 20261208080000 / 090000 / 100000 / 110000 / 130000 | `notification_*` 5 条 | 已有 I3 登记（#903） | 不动 |

另外：`migration-state-db` 仍显示 6 条"已登记豁免的受控修改"，就是上表这 6 条（32 → 6 是因为 26 条 CRLF 假漂移回填后自然失效）。

## 6. 必须写清的风险：本地绿不等于生产绿

- 本次只回填了**本地 dev 库**。生产账本仍记 CRLF 口径值。
- 因此在生产执行 `sqlx migrate run` 仍会在首个漂移版本报 `previously applied but has been modified` 而中止；生产发布继续走 `scripts/db/apply-pending.sh`（按 version 跳过、不校验 checksum）不受影响。
- `migration-checksum-drift-allow.json` 里 `20261207160000` / `20261208490000` / `20261208500000` / `20261208510000` / `20261208520000` / `20261208530000` 这 6 条已被本地回填覆盖，门禁提示"建议核销"——**不得据此核销**：这些条目描述的是生产账本漂移，核销口径必须是生产账本，不是 dev。
- 生产侧同类对齐需单独排期，且同样要先留档再回填；在此之前"生产 sqlx 全量校验"不可用。

## 7. 复现命令

```bash
cd /mnt/d/tywork/topems-pr1725
python3 scripts/audit_migration_state.py --gate                          # rc=0, 漂移 0
python3 scripts/ci/check-migration-immutability.py                      # rc=0, 漂移 0
psql "$DSN" -c "select count(*) from public._sqlx_checksums_pre_20261219"  # 105
```

---

生成时间：2026-12-19 02:56（UTC+8）
