# database/drills — 类型对齐演练迁移（不参与生产迁移链）

## 这里是什么

从 `database/migrations/` 迁出的 23 条 drill/测试迁移（2026-11 批量类型对齐演练）：

- 文件名含 `_dbNN_`（如 `20261103210000_db08_test_varchar_to_text_190cols.sql`）
- 文件名含 `_test_`（如 `20261105110000_db20_test_timestamptz_align_prod_169cols.sql`）

它们只用于在演练库上验证「类型对齐脚本能不能跑通」，单条最多改动 **174 列**。

## 为什么迁出

`migrate.sh run` 只扫 `database/migrations/` 与 `svc/*/migrations/`。这些文件混在 `database/migrations/` 里时，
只要有人在清空前置 pending 后直接 `migrate.sh run`，就会把测试载荷灌进生产库
（2026-11-30 菜单迁移上线时即遇到此情形，当时生产库有 15 条 drill 处于 pending）。

迁出后它们不在任何被扫描的目录里，`run` 不会执行。

## 注意

1. **不要在 `database/migrations/` 里重建这些文件**，也不要把它们 `cp` 回去跑一次性迁移——要跑请显式指定目录：
   ```bash
   sqlx migrate run --source database/drills --database-url "$DSN"   # 仅演练库
   ```
2. 这些版本在部分库（如生产库）已经应用过。文件路径变了但**内容未变**，`_sqlx_migrations` 记录的 checksum 是
   文件内容的 SHA-384，因此不受路径影响。
3. 若某库曾应用这些版本，现在文件不在扫描目录内，`sqlx migrate run` 会报
   `previously applied but missing in the resolved migrations`。`scripts/migrate.sh` 已在调用 sqlx 时加
   `--ignore-missing` 处理这一情形；直接手敲 `sqlx migrate run` 时需自行加上该参数。
4. EHS 的「安全演练」业务表（`20261017000007_ehs_drill_records_cols.sql`、
   `20261018000001_ehs_drill_evaluations_tenant_id.sql`）**不在本目录**，仍在 `database/migrations/`，
   勿按 `_drill` 关键词误判。
