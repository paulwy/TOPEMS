# dev 迁移对齐扫描（2026-12-02）

## 结论

dev 库此前整体停在 `20261202000006`，磁盘上 73 条 14 位迁移从未执行（不是少数几条，而是整个 20261202 批次）。本轮已补应用 58 条，15 条按 dev 数据口径 defer。

- 账本：952 行 → **1011 行**，max `202612020006` → **`20261202000800`**
- 表：1373 → **1369**（新增与归档相互抵消，实际新增 monitor/doc/flow/communication/erp/scm 等约 40 张）
- 权限码：1170 → **1242**
- 菜单：195 → **226**（含 5 个 scm 流程菜单、scm-purchase-anomalies、scm-supplier-quality-alerts）
- 菜单权限闸门：**PASS 169**
- manifest 校验：**无漂移**（registered=403、disk=979、anchor=20261202000800）

## 补应用过程中修掉的前置结构缺口

这些表在账本里标记为已应用，但对应列/表实际没落地（历史 rebaseline 遗留）：

| 对象 | 缺口 | 处置 |
|---|---|---|
| `finance.finance_v55_payment_requests` 等 7 张表 | 缺 `status` 列 | 按生产定义补列（text，默认值各异） |
| `public.core_tickets` / `_comments` / `_activities` | 缺 `tenant_id` | 按生产定义补 uuid 可空列 |
| `wms/scm/mes/srm.audit_logs` | 会被套上业务状态集（active/approved/…） | 先按审计结果集建同名约束，使 000007 自然跳过 |

## defer 的 15 条

**status CHECK 约束 12 条**：`000007`、`000009`、`000015`–`000022`、`000024`、`000026`

这批由生成器按**生产实测值集**产出（空表则借用同 schema 邻居）。dev 有 81 张表的实际取值越界（如 `wms.inbound_orders`=created/received、`master_data.mdm_quality_checks`=failed/passed/warning、`public.core_tenants`=suspended/trial），VALIDATE 必然失败。属 dev 数据语义与生产口径不一致，不是迁移缺陷。

**归档 3 条**：`000014`、`000023`、`000025`

前置断言要求目标表为空（如 `lims.inspection_processes` 期望 0 行），dev 有 28 行真实数据，迁移主动拒绝执行——符合设计。

## 与生产的表集合差异

排除 archive schema 后：

- 生产有、dev 无：50 张，其中 46 张是 `*_deprecated_*_20261130` 归档表和 `archive.drop_*`，dev 未做 20261130 归档批次。
- dev 有、生产无：320 张，dev 保留了生产已归档的旧表。

代码实际引用的表均已存在或无需存在：插件用 `iam.core_tenant_plugins`（dev 有），会计科目用 `finance.accounting_subjects`（dev 有），生产多出的 `public.core_tenant_plugins`、`plugin_finance.accounting_subjects` 均为遗留副本。

## 遗留风险

1. **000007 的 borrowed 策略对 audit_logs 类表语义不成立**：给 `wms/scm/mes/srm.audit_logs` 套了业务状态集，而审计日志写 `success/error/not_found`。生产这 4 张表当前全空且未加该约束，暂无实际影响；若将来在别的库对它们加约束，必须用审计结果集（`success/failed/error/pending/unknown/not_found`），不能套业务状态机。
2. **15 条 defer 未登记账本**：dev 再次执行 `apply-forward.sh --anchor 20261202000800` 会重新扫到它们并失败。需要在 dev 侧固定使用 `--only`/`--defer` 窗口，或在 dev 明确以“数据口径不一致，不应用”留档。
3. **dev 账本与生产不可直接比对**：dev 保留旧 3 位版本与 rebaseline 水位，行数与版本区间都不一致，只能按对象指纹与表集合比对。

## 复现命令

```bash
# 账本水位
psql -d topems -Atc "SELECT count(*), max(version) FROM _sqlx_migrations"

# 补应用（dev）
PGOPTIONS="-c app.rls_system=on" bash scripts/migration/apply-forward.sh \
  --dsn "$DEV_DSN" --anchor <账本max> --only <csv> --defer <csv>

# 表集合对比
psql -d topems -Atc "SELECT table_schema||'.'||table_name FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog','information_schema') AND table_type='BASE TABLE' ORDER BY 1"
```

备份：`/tmp/dev_before_73.dump`（pg_dump -Fc，263 MB，2026-12-02 20:49）。
