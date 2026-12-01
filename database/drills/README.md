# database/drills —— 不对生产生效的演练迁移

这里的 SQL 是**在 5433 演练库上做的列类型收敛/结构试验**，不是生产迁移。2026-11-30 从
`database/migrations/` 移出，原因是它们混在迁移链里会让 pending 永不清零，且任何一次
`migrate.sh run` 都会把它们一起灌进生产。

**这些文件永不在任何环境执行。**

判断依据（2026-11-30 影子库实测）：拿生产的克隆库逐条跑这 15 个文件，8 条直接失败
（引用了本库不存在的 `flow.approval_records`、`iam.position_permissions`、`bi.audit_logs`、
`flow.core_workflow_versions` 等），另 7 条能跑通并会真的改列类型——说明它们描述的是
**另一个库**的状态。

## 清单（15）

```
20261103210000_db08_test_varchar_to_text_190cols.sql
20261103220000_db09_test_iam_position_id_bigint_to_uuid.sql
20261103230000_db10_5433_varchar_text_to_uuid_19cols.sql
20261104000000_db11_5433_varchar_to_text_24cols.sql
20261104010000_db12_5433_date_timestamptz_21cols.sql
20261104020000_db13_5433_numeric_double_20cols.sql
20261104030000_db14_test_varchar_to_uuid_7cols_with_data.sql
20261104040000_db15_5433_integer_bigint_16cols.sql
20261104050000_db16_5433_tenant_id_rls_decouple_14cols.sql
20261104060000_db17_5433_misc_12cols.sql
20261104070000_db18_5433_special_types_8cols.sql
20261105110000_db20_test_timestamptz_align_prod_169cols.sql
20261105120000_db21_test_varchar_numeric_widen_16cols.sql
20261105150000_db23_test_type_align_4cols.sql
20261105180000_db24_test_rfm_numeric_2cols.sql
```

## 两点注意

1. **不要用文件名判断 drill。** `20261017000007_ehs_drill_records_cols.sql` 里的 `drill`
   是「安全演练记录」业务表，属正规迁移；`20260902000003_auth_fk_5433.sql` 的 `5433`
   是搬迁来源库，同样正规且已应用。白名单以本文件为准。
2. **其中 7 条在生产的克隆库上能跑通，说明生产里确实还留着旧类型**（`date`、`numeric`、
   `varchar`）。如果要做类型收敛，应另写一条面向生产的迁移（幂等 + 前置断言 + 明确覆盖清单），
   而不是把这些 drill 复活。

## 补充：2026-12-01 补迁的 8 条

同日还有 8 条 drill/测试迁移留在 `database/migrations/`，本次一并迁入本目录，现清单为 23 条：

```
20261103170000_db04_unify_remaining_naive_timestamps_5433.sql
20261103173000_db04_prod_unify_remaining_naive_timestamps_174cols.sql
20261103180000_db05_tenant_permissions_tenant_id_varchar_to_uuid.sql
20261103190000_db06_jsonb_text_align_test.sql
20261103200000_db07_test_timestamp_uuid_align_prod.sql
20261104080000_db19_index_batch2_4cols.sql
20261105190000_db25_restore_cascaded_fks.sql
20261105235000_test_baseline_20_reverse_tables.sql
```

判定依据同上（不属于生产迁移链、不应对生产执行）。迁出后 `database/migrations/` 内已无
`_dbNN_` / `_test_` 文件。

这 8 条在生产库 `_sqlx_migrations` 里都有成功记账（上段那 15 条则一条都没有应用过）。文件路径变化
不改变 `_sqlx_migrations.checksum`（按内容 SHA-384 计算），但文件不在扫描目录内时
`sqlx migrate run` 会报 `previously applied but missing in the resolved migrations` 并中止整批。
`scripts/migrate.sh` 已在其 sqlx 调用中加 `--ignore-missing` 处理；直接手敲 sqlx 时需自行加上。

`scripts/migrate.sh run` 另有 drill 预检守卫：生产库（库名含 prod）命中未应用的
`_dbNN_` / `_test_` 迁移时列出清单并 exit 3，需显式 `--allow-drills` 才放行。
守卫正则**不含 `_drill`**——那是 EHS「安全演练」业务表，仍在 `database/migrations/`。
