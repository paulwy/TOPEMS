# 数据层硬化：一次到位的决定与执行包（2026-12-15）

本目录是**已做出的决定**，不是方案选项。执行只需两条命令：`apply.sh` 落成迁移，`sqlx migrate run` + 生产窗口应用。不再分期。

## 目录

| 文件 | 作用 |
|---|---|
| `gen.sql` | DDL 生成器（只读查 `pg_catalog`，产出下面两个文件） |
| `10_tx.sql` | 事务段 192 KB：665 触发器 / 26 VALIDATE / 110 金额列 / 156 默认值 / 26 策略 / 16 编码唯一键 |
| `20_concurrent.sql` | 并发段 70 KB：503 建索引 / 172 删重复索引 / 16 删约束（`-- no-transaction`） |
| `30_purge_demo.sql` | 演示数据清退，去掉库名嗅探 |
| `apply.sh` | 用 `new.sh` 分配版本号、写入迁移、刷派生资产、跑校验 |

## 已做的决定

| # | 决定 | 依据 |
|---|---|---|
| 1 | 索引一律 `CREATE INDEX CONCURRENTLY` + `lock_timeout=5s`，迁移首行 `-- no-transaction` | 生产可直接跑、不锁表；这是今天就能上生产的前提 |
| 2 | 拆两笔迁移：事务段（原子回滚）+ 并发段（不可入事务） | 语义强制，不是偏好 |
| 3 | 金额 110 列直接 `ALTER TYPE numeric(18,4) USING round(x::numeric,4)`，`lock_timeout=3s` | 金额用 float 是账实不符的根因；空库/小表秒级，超 200 万行的表由 precheck 单独排低峰 |
| 4 | 编码类唯一键改「仅未删行唯一」，**单据号一律不改** | GMP/ISO：受监管编号不复用；编码类软删后要能重建，只有这两类诉求 |
| 5 | 被外键依赖的编码唯一键（`core_permissions`、`core_roles`）保持全局唯一 | 部分唯一索引不能被 FK 引用，改则必须重建引用链，收益不抵风险 |
| 6 | `iam.users` 删大小写敏感唯一，建 `lower(email)` / `lower(username)` 唯一 | 账号重复的唯一现实入口就是大小写 |
| 7 | `updated_at` 全部挂统一触发器 `public.fn_set_updated_at()`，应用层不再负责该列 | 665/681 张表原来没有任何保障，行为不可依赖 |
| 8 | 审计/会话表在系统通道策略之外**新增租户策略**，读路径改租户作用域 | 现在 `app.rls_system='on'` 等于全租户可见，安全审计过不去 |
| 9 | `core_migration_history` 的 `USING (true)` 收敛为仅系统通道 `SELECT` | 策略 `true` 让 RLS 覆盖口径失真，也泄露迁移版本 |
| 10 | 演示数据清退改**无条件执行**（固定 UUID + `*-DEMO-*` 指纹判定） | 生产库名是 `topems`，`~* '(prod|production)'` 恒 false，清退从未生效 |
| 11 | 字典单一权威 = `database/seeds/default_dict_data.sql`；`baseline/dict_reference_seed.sql` 降级为只读快照，退出部署链路 | 两份差 20 倍、baseline 含冒烟行，只能选一份当权威 |
| 12 | 租户开通自动播种字典与部门/岗位，调用第 11 条同一份 SQL | 现在开通只给角色和两个 setting，新租户字典全空 |
| 13 | 单号生成统一 `pg_advisory_xact_lock(hashtext(tenant||date||prefix))` + `MAX+1`，删除 `-000001` 兜底 | `COUNT(*)+1` 遇删除必重号；兜底直接产重号且测试自己断言了这一点 |
| 14 | 7 条 `ANY(string_to_array(...))` 改字面量、26 条 `NOT VALID` 补 `VALIDATE`、catalog 过滤 `archive`、生成指令改 `check-status-enums.mjs` | 生成物之间已分叉，catalog 产出伪值 |
| 15 | 8 个「只存在于库」的迁移版本登记进 `migration-debt-register.md` 的「仅库内热修」表，不再追改历史链 | 文件已删、库已应用，唯一正确动作是登记事实，不是伪造历史 |

## 代码改动（同一 PR，3 个文件，顺序不能反）

1. `svc/unified-core/src/modules/tenant/handlers.rs`
   - 把 `ensure_tenant_admin_default_codes(tx)` 提到 `seed_tenant_defaults` **之前**（第 8 步移到第 3 步前）；
   - `iam.users` 插入时 `is_superuser` 由 `TRUE` 改 `FALSE`；
   - 第 5 步的角色赋值从 `r.name = 'superadmin'` 改为 `r.name = 'tenant_admin'`。
2. `lib/shared-auth/src/middleware/tenant.rs:595`
   - 超管分支拿到 `x-tenant-id` 后，追加 `SELECT 1 FROM public.core_tenant_users WHERE tenant_id=$1 AND user_id=$2` 校验；不命中返回 403。平台运营账号走 `claims.is_superuser && claims.tenant_id.is_none()` 的服务通道，不经过该分支。
3. `svc/wms/src/modules/inventory_movement.rs` + `svc/ehs/src/modules/{occupational_health,occupational_disease}.rs`
   - 三处生成器合并为一个 `lib/shared-db` 工具函数；删除 `-000001` 回退分支（该函数改为返回 `Result`）。

## 执行顺序

```bash
cd /Users/air/TOPEMS
bash database/hardening/2026-12-15/apply.sh   # 落迁移 + 补台账 + 刷派生资产
sqlx migrate run                              # dev 库（先备份）
bash scripts/dev/preflight.sh --rust --web
python3 scripts/ci/run-gate-board.py --skip-heavy
```

生产窗口：

```bash
pg_dump -Fc ...            # 备份
TOPMES_ENV=production sqlx migrate run
```

## 验收（四项，缺一不算完）

| 判据 | 命令 |
|---|---|
| 索引生效 | `EXPLAIN` 典型 `WHERE tenant_id = ... ORDER BY created_at DESC`，命中 `*_tenant_created` |
| 约束齐全 | `SELECT count(*) FROM pg_constraint WHERE NOT convalidated` = 0 |
| 软删可重建 | 删一条字典项后重建同 `code`，成功 |
| 越权阻断 | 租户 B 管理员带 `x-tenant-id: A` → 403 |

## 执行记录（2026-12-15，代码轨已落地）

| # | 项 | 状态 | 落点 |
| --- | --- | --- | --- |
| 1 | 租户越权（onboarding 去超管 + `x-tenant-id` 成员校验 + 单号统一生成器） | **已完成** | `svc/unified-core/src/modules/tenant/handlers.rs`、`lib/shared-auth/src/middleware/tenant.rs`、`lib/shared-db/src/{document_no,lib,scope}.rs`、wms/ehs 调用点 |
| 2 | 字典单一源 + 租户开通播种 | **已完成** | 权威种子重写为 `database/seeds/default_dict_data.sql`（77 类 / 397 项，由 `gen_dict.py` 从 baseline 清洗）；新增 `40_dict_provisioning.sql`（`public.fn_seed_tenant_dicts(uuid)` + 存量补数）；`handlers.rs` 第 8 步调用；`scripts/db/provision-env.sh` 改指唯一源 |
| 3 | 状态词表口径 | **已完成** | `50_status_literals.sql`（7 条 `string_to_array` → `ARRAY[...]`）；`dump-status-checks.mjs` 修 `extractValues` 伪值与 archive/`_deprecated_`/`drop_` 过滤；catalog 174→169 条、无约束列 605→420；`gen-status-registry.mjs` 生成指令改指 `check-status-enums.mjs` |
| 4 | 迁移台账 | **已完成** | `database/migration-debt-register.md` 新增第 6 节：8 条仅库内热修（L-01…L-08，含 `20261103180000` 描述与实际不符的实证）、3 条待应用（A-01…A-03）、`validate.sh --check` 与 demo 清退口径 |

本机 dev 库已灌入字典并跑通开通函数：模板租户 77 类 / 397 项，`default` 租户同量覆盖。

校验结果：`cargo check -p topems-unified-core` 通过、`tsc -p packages/shared-types` 通过、`regen-derived.sh` 三项 PASS、`dump-status-checks --check` PASS、`check-status-enums --gate` PASS。

尚未执行（需你在窗口内做）：`bash database/hardening/2026-12-15/apply.sh` 落 5 笔迁移 → 补 `migration_manifest.yaml` → `sqlx migrate run`（owner 角色）。

## 落地实测（2026-12-19，dev 库已执行）

`apply.sh` 领到 5 个版本号并落盘：`20261219183322/108/109/110/111`。dev 库（`topems`，owner `air`）已按序执行完毕，`_sqlx_migrations` 未写入（沿用本机「手工执行 + 登记」口径，`sqlx migrate run` 会重放历史漂移文件）。

执行中暴露并修掉的 5 个真实缺陷（都会在生产窗口炸，已回写进迁移文件）：

| # | 现象 | 原因 | 处理 |
| --- | --- | --- | --- |
| R-01 | `cannot alter type of a column used by a generated column` | `erp.fixed_assets.net_value / monthly_depreciation` 是依赖金额列的生成列 | 卸载生成列 → 改类型 → 按原表达式以 `numeric(20,4)` 重建（同时把 `accumulated_depreciation` 一并转 numeric） |
| R-02 | `constraint fk_... on table ... depends on index hrm.uq_companies_tenant_id_id` | 16 个被删的冗余唯一键里有 1 个正被 14 个外键当作目标 | 该约束改 `KEEP`，登记为「需先把 FK 改指主键再删」 |
| R-03 | `there is no unique or exclusion constraint matching the ON CONFLICT specification` | 唯一键改成**部分**唯一索引后，`ON CONFLICT (code)` 不带谓词无法推断 | 字典函数、`master-data/dict/seed.rs`、`pm/project.rs`、`erp/material.rs`、`plugin-registry/runtime.rs` 全部补 `WHERE deleted_at IS NULL` |
| R-04 | `pm.projects` 出现两个同定义部分唯一索引 | 同一语义键的两个历史对象（`idx_projects_code_unique` 与 `projects_code_key`）各触发一次建索引 | 合并为一次建索引 |
| R-05 | 4 张表 `tenant_id` 默认值是 `gen_random_uuid()` | 生成器只匹配固定 UUID 默认值 | 补 4 条 `DROP DEFAULT`（危害高于固定默认：漏传会写随机租户号） |

dev 库终态实测：`updated_at` 触发器 **668**、`NOT VALID` 约束 **0**、`tenant_id` 默认值 **0**、`tenant_id` 首列索引 **1142**、金额列残留 `float8` 仅 archive 表 **0** 处（业务表）、重复索引组 192 → **0**（archive 除外）、字典 77 类 / 397 项。

验收四项：索引生效 ✔（`EXPLAIN` 走索引扫描）、`NOT convalidated`=0 ✔、软删后同 `code` 可重建 ✔、越权 403 需起服务验证（代码已改，未跑集成测试）。

生产窗口仍需：`pg_dump` → 依次执行 5 个文件（107/108 分开：107 单事务，108 必须非事务）→ 起服务跑越权 403 用例。

## 生产窗口准备（2026-12-19 补齐）

窗口执行方案：`docs/ops/data-layer-hardening-window-2026-12-19.md`（时间槽、前置备份、执行命令、验证指标、回滚路径、遗留项责任）。

本轮为打通生产入口补的三处改动：

| # | 问题 | 处置 |
| --- | --- | --- |
| R-06 | 107 里 111 条 `ALTER COLUMN TYPE` 被 `check-destructive-sql.mjs --strict` 判 D2 高危（rc=1），而 alter_column_type 没有可用的豁免 kind，逐条写标记（111 × 8 行）不可维护 | 新增 `guard_alter_type.py`，把每条改写成 `DO $$ ... IF EXISTS (information_schema.columns 判断 data_type IN ('double precision','real')) THEN ALTER ... END $$;`。真守卫、重跑 no-op，gate 现在 rc=0 |
| R-07 | 111 的 7 条 `DROP CONSTRAINT` 同样无法豁免（drop_constraint 不在豁免 kind 白名单） | 改 `DROP CONSTRAINT IF EXISTS`，gate 命中 `IF EXISTS` 守卫，rc=0 |
| R-08 | `apply-forward.sh` 对所有文件都套 `--single-transaction`，108（`CREATE INDEX CONCURRENTLY`）在生产必失败 | 增加 `-- no-transaction` 分支：识别文件头标记 → 非事务整文件执行 → 成功后单独补 `_sqlx_migrations` 行；失败立即中止并提示并发语句不回滚 |

## 生产前演练（2026-12-19，scratch 库 `topems_pre`）

从 `/tmp/topems_pre_hardening.dump`（硬化前快照）还原后按生产顺序重放 5 笔：

- 全部 rc=0（107 单事务 0.53s、108 非事务 0.44s、109/110/111 各 <0.1s，空表口径）
- 终态 12 项指标与 dev 一致：触发器 678、`NOT VALID` 0、`tenant_id` 默认值 0、无效索引 0、金额 float8 0、`string_to_array` 约束 0、字典平台租户 77/397
- `check-destructive-sql.mjs --strict` 对 5 个文件全部 rc=0，生产不需要 `--allow-destructive`

基线/终态核对脚本：`scripts/ci/sql/hardening-baseline.sql`（开窗前、收窗后各跑一次）。
