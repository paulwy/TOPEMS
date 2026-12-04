# 迁移账本有记录、磁盘无文件（自动生成）

生成时间：2026-12-04T18:38:57.789Z
账本：`_sqlx_migrations` 1056 条；磁盘 `database/migrations` 1027 个 .sql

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
| 20261204240000 | ehs scope write permissions | t | 2026-12-04 16:03:03.246019+08 |
| 20261204250000 | mes scope write permissions | t | 2026-12-04 16:10:34.132741+08 |
| 20261204260000 | erp scope write permissions | t | 2026-12-04 16:36:59.107379+08 |
| 20261204270000 | ticket scope write permissions | t | 2026-12-04 16:53:03.878608+08 |
| 20261204280000 | finance scope write permissions | t | 2026-12-04 17:03:36.651413+08 |
| 20261204290000 | master data scope write permissions | t | 2026-12-04 17:12:18.141891+08 |
| 20261204300000 | integration scope write permissions | t | 2026-12-04 17:19:42.113024+08 |
| 20261204310000 | monitor scope write permissions | t | 2026-12-04 17:41:33.394006+08 |
| 20261204320000 | gis scope write permissions | t | 2026-12-04 17:47:46.830122+08 |
| 20261204330000 | ai qa history user scope | t | 2026-12-04 18:10:34.908098+08 |
| 20261204350000 | unified_core_business_tools_permissions | t | 2026-12-04 22:32:30.491077+08 |
| 20261204351000 | scm po health reminders | t | 2026-12-05 01:54:13.090978+08 |
| 20261204360000 | b2 1b role grant backfill | t | 2026-12-04 22:57:06.081649+08 |
| 20261204380000 | menu seed finance prepayment | t | 2026-12-05 01:54:04.269584+08 |
| 20261204390000 | finance prepayment applications | t | 2026-12-05 01:54:04.321192+08 |
| 20261204400000 | role grant business confirm | t | 2026-12-05 01:54:04.378722+08 |
| 20261204410000 | menu path align and prepayment seed | t | 2026-12-05 01:54:11.231892+08 |
