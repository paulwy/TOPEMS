# dev 迁移对齐扫描与 000007 borrowed 修正（2026-12-02）

## 结论

dev 库此前整体停在 `20261202000006`，磁盘上 73 条 14 位迁移从未执行（不是少数几条，而是整个 20261202 批次）。本轮已补应用 58 条，15 条按 dev 数据口径 defer；随后修掉 000007 的 borrowed 语义错误，并回填 qms 两个缺失权限码。

- 账本：952 行 → **1013 行**，max `20261202000006` → **`20261202000910`**
- 表：1373 → **1369**（新增与归档相互抵消，实际新增 monitor/doc/flow/communication/erp/scm 等约 40 张）
- 权限码：1170 → **1247**（含 monitor:threshold:read/admin、qms:defect:write、qms:quality_task:read）
- 菜单：195 → **226**（含 5 个 scm 流程菜单、scm-purchase-anomalies、scm-supplier-quality-alerts）
- 菜单权限闸门：**PASS 169**
- manifest 校验：**无漂移**（registered=406、disk=982、anchor=20261202000800）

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

## 000007 的 borrowed 语义错误与修正（20261202000900）

生成器对「表为空」的列借用同 schema 同列名邻居值集，对两类表不成立：

1. **审计/同步类表**：`wms/scm/mes/srm.audit_logs` 被套业务状态集，实际写 `success/error/not_found`；
2. **空表后定义自己状态机的业务表**：
   - `ehs.safety_hazards` 原约束（active/archived/completed/draft/failed/inactive/ongoing/pending/suspected）与代码 `SafetyHazardStatus::DB_VALUES`（reported/pending_approval/rectifying/pending_verification/verified/closed/rejected/resolved）**完全不相交**，创建默认 `reported` 会被 CHECK 拒绝；
   - `mes.production_orders` 缺 `closed/planned`，且含代码不存在的 `running/scheduled/transferred`；
   - `crm.crm_master_data_refs` 缺 `deleted`。

修正分两层：

- **生成器** `scripts/gen-status-check-constraints.py`：新增 `RESULT_SEMANTIC_SUFFIXES` / `RESULT_VOCAB` / `is_result_semantic()`，结果语义表固定使用 `success/failed/error/pending/unknown/not_found`，不再参与 borrowed。
- **迁移** `20261202000900`：先对 7 个目标 `DROP CONSTRAINT IF EXISTS`，再归一 `ehs.safety_hazards` 的 `active → reported`，最后按代码权威词表 `ADD CONSTRAINT`。顺序不可颠倒——生产首跑正是 `UPDATE` 早于 `DROP` 被旧约束拒绝。

> 该迁移首版已合并，修正属「未应用迁移修正输入字节」，按 `database/migration-exemptions.json` 的 `B20261202-000900-constraint-order` 登记，理由与证据见登记项。

## qms 两个缺失权限码（20261202000910）

`svc/qms/src/modules/quality_task.rs` 的 `/defect-records` 两个端点在 utoipa security 里分别声明 `qms:defect:write`（POST 上报）与 `qms:quality_task:read`（GET 列表），`core_permissions` 两码均不存在。影响：网关按声明校验时非超管写入被挡、角色管理无从授予、OpenAPI 与字典不一致。

迁移插入两码（level=1，resource/action 对齐同域细码），授予 `admin/superadmin/qms_manager`。`core_permissions` 是 `ENABLE + FORCE RLS`，迁移内自带 `set_config('app.rls_system','on',true)`，不依赖执行器 `PGOPTIONS`。

## 与生产的表集合差异

排除 archive schema 后：

- 生产有、dev 无：50 张，其中 46 张是 `*_deprecated_*_20261130` 归档表和 `archive.drop_*`，dev 未做 20261130 归档批次。
- dev 有、生产无：320 张，dev 保留了生产已归档的旧表。

代码实际引用的表均已存在或无需存在：插件用 `iam.core_tenant_plugins`（dev 有），会计科目用 `finance.accounting_subjects`（dev 有），生产多出的 `public.core_tenant_plugins`、`plugin_finance.accounting_subjects` 均为遗留副本。

## 遗留风险

1. **15 条 defer 仍未登记账本**：dev 再次执行 `apply-forward.sh --anchor <实时 max>` 会重新扫到它们并失败。固定处置是带 `--only`/`--defer` 的窗口（本轮 00900、00910 两次都这么做，defer 清单含他人新提交的 `20261202001000`）。这是有意保留的缺口，不是遗漏。
2. **dev 账本与生产不可直接比对**：dev 保留旧 3 位版本与 rebaseline 水位，行数与版本区间都不一致，只能按对象指纹与表集合比对。
3. **本地门禁与干净库的差异**：`perm-3way-db`、`resource-read-gaps`、`rls-coverage`、`shadow-copies`、`migration-order`、`cargo-check/fmt` 在 dev/生产副本基线下会红（数据口径与历史副本），需在 CI 干净库上复核。

## 复现命令

```bash
# 账本水位
psql -d topems -Atc "SELECT count(*), max(version) FROM _sqlx_migrations"

# 补应用（dev，必须带 defer 窗口）
PGOPTIONS="-c app.rls_system=on" bash scripts/migration/apply-forward.sh \
  --dsn "$DEV_DSN" --anchor <账本max> --only <csv> --defer <csv>

# 表集合对比
psql -d topems -Atc "SELECT table_schema||'.'||table_name FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog','information_schema') AND table_type='BASE TABLE' ORDER BY 1"
```

备份：`/tmp/dev_before_73.dump`（pg_dump -Fc，263 MB，2026-12-02 20:49）。

## 六、干净库复核结论（2026-12-02）

用 `scripts/db/provision-env.sh --env test --db topems_ci_verify --skip-prod-fingerprint` 起全新库（基线 anchor `20261117235500`，表 1345 / 账本 730 / 参考数据 10 表 4740 行），再以 `apply-forward.sh --drill-gate-guc-auto` 前向回放到链尾（应用 255 条，无失败，账本 1004 行 / max `20261202001000`），最后应用 `20261202001100`（账本 1005 行）。

本地红、干净库绿的五项门禁：

| 门禁 | 结果 | 口径 |
|---|---|---|
| `audit_permission_consistency --verify-db --gate` | PASS | 权限码三端一致，口径 DB |
| `audit-resource-read-gaps --gate` | PASS | 三段码资源 426 个，write-only 0 |
| `audit-rls-coverage --gate` | PASS | L1 裸奔 0，allow_all 6 张已登记 |
| `check-shadow-copies --gate` | PASS | 无影子副本复活 |
| `check-migration-order.py` | PASS | 磁盘 997 / 账本 1005，待应用 0 条且全部 > max |

`cargo fmt --all --check` 与 `cargo check -p topems-qms` 均通过。

### 复核中修掉的两个真实缺陷

1. **`qms:defect` 有写无读**：`POST /defect-records` 声明 `qms:defect:write`，`GET /defect-records` 却声明 `qms:quality_task:read`，读通路挂在另一个资源名下。统一到 `qms:defect` 资源：新增 `20261202001100_qms_defect_read_code.sql` 补 `qms:defect:read`（授予 `admin/superadmin/qms_manager`），并把 GET 的 security 改为 `qms:defect:read`。`qms:quality_task:read` 保留给 `/quality-tasks` 端点，仍在字典中。
2. **`00910` 缺系统 RLS 通道**：`core_permissions` 为 ENABLE+FORCE RLS，迁移未带 `set_config('app.rls_system','on',true)` 会在 dev 首投失败。已按 `00900` 惯例补齐并登记豁免 `B20261202-000910-rls-system-channel`。

### 踩坑记录

- **版本号必须单调**：初版补码迁移编号 `20261202000920`，小于既有 `20261202001000`，`apply-forward` 直接判「白名单版本未被扫描到」且不产生任何 DDL。改为 `20261202001100` 后一次通过。新增迁移编号一律取「当前链尾 +1」，不要按当天自增段顺手编号。
- **`provision-env.sh` 终态表数断言未排除扩展表**：断言「恢复后表数 1346 ≠ 基线 1345」，多出的是 PostGIS 的 `public.spatial_ref_sys`（bootstrap 建扩展带入）。属脚本缺陷，当前用手工前向迁移绕过，待修。
- **隔离库需 `--drill-gate-guc-auto`**：`drop_dead_tables_batch1` 等破坏性迁移要求闸门 GUC，`PGOPTIONS` 注入对 `apply-forward` 不生效，须用该开关（prod / ssh 模式禁用）。
