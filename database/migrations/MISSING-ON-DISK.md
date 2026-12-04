# 迁移账本有记录、磁盘无文件（自动生成）

生成时间：2026-12-04T07:57:51.187Z
账本：`_sqlx_migrations` 1037 条；磁盘 `database/migrations` 1025 个 .sql

> 这些版本已在库中执行，但仓库没有对应 SQL。空库重建会缺这一段。
> 补档方式：从生产/备份库导出该版本实际执行的 DDL，或由当次发布人补交原文；**不要**凭空重写。

| version | description | success | installed_on |
|---|---|---|---|
| 20261103170000 | db04 unify remaining naive timestamps 5433 | t | 2026-11-05 10:15:11.703768+08 |
| 20261103173000 | db04 prod unify remaining naive timestamps 174cols | t | 2026-11-05 01:39:12.603741+08 |
| 20261103180000 | db05 tenant permissions tenant id varchar to uuid | t | 2026-11-05 10:15:11.784887+08 |
| 20261103190000 | db06 jsonb text align test | t | 2026-11-05 10:15:11.787094+08 |
| 20261103200000 | db07 test timestamp uuid align prod | t | 2026-11-05 10:18:20.326519+08 |
| 20261104080000 | db19 index batch2 4cols | t | 2026-11-05 02:55:45.272341+08 |
| 20261105190000 | db25 restore cascaded fks | t | 2026-11-05 10:14:57.783715+08 |
| 20261105235000 | test baseline 20 reverse tables | t | 2026-11-05 13:49:24.833496+08 |
| 20261204193000 | hrm scope write permissions | t | 2026-12-04 14:39:18.889184+08 |
| 20261204210000 | hrm scope write permissions | t | 2026-12-04 15:45:27.790267+08 |
| 20261204220000 | b2 3 finance menu ownership | t | 2026-12-04 15:45:27.792977+08 |
| 20261204230000 | lims scope write permissions | t | 2026-12-04 15:45:27.802133+08 |
