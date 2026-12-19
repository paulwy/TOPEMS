# 迁移链挂账登记（Migration Debt Register）

> 状态：**登记文档，不改 SQL、不跑迁移、不连库**。
> 快照日期：2026-11-05；快照基线：`bash scripts/migration/validate.sh` 退出码 0。
> 用途：把「已知但暂不整改」的迁移链问题逐条登记，供 review/排期时当 checklist 用。
> 红线：本文件不授权执行 `sqlx migrate run/revert`，不授权修改 `database/migrations/*.sql`、
> 文件名版本号或 `database/checksums.txt` 既有记录。

## 0. 当前基线（2026-11-05 实测，先看这里再看明细）

| 指标 | 实测值 | 口径 |
| --- | --- | --- |
| 活动链迁移文件 | **592**（短版本 14 + 时间戳 578） | `ls database/migrations/*.sql` |
| Checksum errors | **0** | validate.sh 三方核对通过 |
| 版本顺序告警 | **39** | 见第 1 节（本次点名 2 条） |
| Idempotency warnings | **102** | 无 `IF NOT EXISTS`/`IF EXISTS`/`OR REPLACE` 守卫的语句 |
| Multi-responsibility warnings | **125** | 单文件跨多对象/多 schema |
| Missing down migrations | **592** | 全链无 down 段，项目既有约定 |
| validate 退出码 | **0** | 告警不阻断 |

**为什么和 577 / 102 / 122 对不上**：577/102/122 是上一快照（约 577 个迁移）的数字。
本快照新增 15 个迁移文件后，Missing down 随文件数同步 +15 → 592，Multi-responsibility +3 → 125，
Idempotency 不变 → 102。**这是文件增长带来的自然放大，不是退化**；后续对比请以
「同一文件数快照」为准，或直接看增量。

## 1. 版本号违序（登记的 2 条典型 + 39 条总量说明）

均属「文件在后续提交中补录，版本号早于已提交的更大版本」——`validate.sh` 按 **git 添加顺序** 比较，
而 `sqlx` 按 **版本号数值升序** 执行，两者不同。故这类告警影响的是审计信号，不是重放顺序。

| ID | 对象 | 实际作用 | 是否已应用（不连库推断） | 结论 | 下一步 | 责任/排期 |
| --- | --- | --- | --- | --- | --- | --- |
| V-01 | `20260725000002_hrm_employee_add_fields.sql`（git 添加 2026-08-14，晚于 `20260810000003`） | 给 `hrm.employees` 补 10 个列（`regular_date`/`probation_period`/`joblevel`/`work_location`/`report_to_name`/`emergency_relation`/`hukou_location`/`remark`/`employee_type`/`user_id`），全部 `ADD COLUMN IF NOT EXISTS`，幂等 | **已应用**：`database/checksums.txt:435` 有条目；不在 TODO 记录的 prod 未登记清单（17 条，均为 5433/test 定向）；`apps/web/src/api/hrm/types.ts`、`svc/hrm/src/schema_defense.rs` 均引用这些列，缺列则现网 HRM 页面/接口不可用 | **已应用，序号仅影响审计排序，不影响重放**。sqlx 重放时 20260725 排在 20260810 之前，语义顺序正确（列在依赖它的迁移前就绪） | 无需动作；禁止改文件名/版本号 | 待定 |
| V-02 | `000_create_schemas.sql`（git 添加 2026-08-24，晚于 `20260821200000`） | 48 条 `CREATE SCHEMA IF NOT EXISTS`（iam/doc/flow/unified_core/erp/finance/hrm/crm/ai/pm/rs/lims/pdm/mes 等），幂等 | **已应用**：`checksums.txt:575` 有条目；`docs/audit/2026-11/prod-governance-baseline-2026-11-04.md` 明确 14 个短版本（000–013）与生产账本一致 | **已应用，序号仅影响审计排序，不影响重放**。版本 000 数值最小，重放必排最前，正确 | 无需动作；新增短版本号前需评估排序语义 | 待定 |

**39 条总量说明**：除上述 2 条外，其余 37 条同属跨提交补录/改名造成的「版本数值序 ≠ git 添加序」，
本次不逐条整改；若未来把该检查升为阻断，需先做一次性基线重建（另开任务，不在本登记范围）。

## 2. 孤儿迁移 `20261103000005`

| ID | 对象 | 结论 | 依据 | 下一步 | 责任/排期 |
| --- | --- | --- | --- | --- | --- |
| O-01 | 版本号 `20261103000005` | **仓库侧已闭环：无文件、无对象、无重放影响；生产账本行已于 2026-11-05 删除** | ① `database/migrations/` 无该版本文件，`git log --all -- database/migrations/20261103000005*` 无任何提交记录；② 无 DDL/对象可查，`rg '20261103000005'` 在源码/迁移/init 中 0 命中；③ `database/init/` 无等价 DDL（init 无该版本对应脚本）；④ `docs/audit/2026-11/prod-governance-baseline-2026-11-04.md:75` 记录「installed_on 2026-11-03 10:02，无对应文件，待确认不 DELETE」；⑤ `deploy-notes.md:210` 记录 2026-11-05 部署时已删除该账本行，原行留档 `/tmp/ledger_orphan_20261103000005.txt`（临时目录，易失） | 若需长期审计留痕，把 `/tmp` 留档转存到 `docs/quality/`；同时更新 `TODO.md:97` 的过期口径（仍写「保留待确认」） | 待定 |

**为什么不是「未应用且会导致新环境重放失败」**：它从来没有对应的 `.sql` 文件，空库重放时 sqlx
的待执行集合里根本不含这个版本；它只是生产账本里一行手工补录（db governance check backfill）。
删除该行不改变任何对象状态；保留它也不会让新环境重放失败，只会让「账本 ↔ 磁盘」核对长期漂移。

## 3. `database/migrations-wip/` 六个隔离文件

隔离背景见 [migrations-wip/README.md](migrations-wip/README.md)：2026-10-07 审计时按「只登记、不动活动链」
原则把 32 个 WIP 中无法安全入链的保留在此，其余已并入。活动链版本冲突是它们不能直接搬回的主因。

| ID | 文件 | 想解决什么 | 为何被隔离 | 替代方案 / 现状 | 结论 |
| --- | --- | --- | --- | --- | --- |
| W-01 | `20261004000001_b5_gis_rls_enable.sql` | 为 gis 相关表启用 RLS | 与活动链 `20261006000001_b5_gis_rls_enable.sql` **完全重复**（去注释后 diff 为空） | 已有活动链同内容副本，且已登记应用 | **永久废弃**（保留文件作审计，不入链） |
| W-02 | `20261005000001_rd_status_default_active.sql` | 修正 `rd.*` 表 `status` 默认值 | 版本号与活动链 `20261005000001_align_public_shadow_tables.sql` 冲突 | **已以新版本并入**：`20261005000003_rd_status_default_active.sql`（去注释后内容一致），checksums 已登记 | **永久废弃**（已并入，禁止再动） |
| W-03 | `20261005000002_lims_qa_lab_fk_repoint.sql` | 把 lims 采样单 FK 指向 `qa_lab` | 版本号与 `20261005000002_align_public_core_dict_name_en.sql` 冲突 | **已以新版本并入**：`20261005000004_lims_qa_lab_fk_repoint.sql`（改写为循环幂等实现，checksums 已登记） | **永久废弃**（已并入） |
| W-04 | `20261006000001_scm_sync_records_status_relax.sql` | 放宽 `scm.sync_records` 的 `ck_sync_records_status_standard` 窄约束（P3-2 误加，导致 `status='pending/running/completed'` 写入 500） | 版本号与 `20261006000001_b5_gis_rls_enable.sql` 冲突；修复已现网手工生效 | 重放路径**不会产生**该窄约束：`20260809000002` 的动态加约束执行时 `scm.sync_records` 尚未创建（该表由更晚的 `20261007000009` 创建且无 CHECK）；`20261103000002` 全局清理同类误用 CHECK 的清单也不含该表 | **永久废弃**（新环境无此约束可放宽；若未来改用生产 schema dump 重建，需重新评估） |
| W-05 | `20261006000003_pm_rls_guard_fix.sql` | DROP `pm` schema 中无 `NULLIF` 防护的 14+ 条冗余 RLS 策略（空串 `::uuid` 会报错） | 版本号与活动链 `20261006000003_u3_fake_sync_records_cleanup.sql` 冲突；效果已现网生效 | 活动链与 `database/init/` 均无这些策略名的创建语句（`rg` 0 命中），空库重放不会重建它们 | **待排期**（若要求「任意重建路径（含 schema dump）等价」则以新版本并入，否则可改判永久废弃） |
| W-06 | `20261006000004_erp_rls_guard_fix.sql` | 同 W-05，针对 `erp` schema 冗余 RLS 策略 | 版本号与活动链 `20261006000004_b5b_gis_rls_allowall_policy.sql` 冲突；效果已现网生效 | 活动链无这些策略名创建语句（`20261006000024` 仅覆盖 `master_data`，不等于 erp）；`database/init/` 无对应 DDL | **待排期**（同 W-05 判定条件） |

> 注意：W-05/W-06 的「待排期」不是指线上有问题，而是指**是否要求重建等价性**尚未定案。
> 在定案前维持隔离，禁止把文件直接搬回 `database/migrations/`（会撞版本号并破坏 sort 假设）。

## 4. 维护约定

1. 新增挂账：在上表追加一行，保留 ID 段位（V-/O-/W-），不要改已有条目结论。
2. 整改完成：把「结论」改为「已闭环」并注明日期与对应提交/新迁移版本号，不删除历史记录。
3. 基线刷新：任何新增迁移都会让 Missing down、Multi-responsibility 数字自然增长；
   刷新本文件第 0 节时写清「文件数 + 日期」，避免把增长误读为退化。
4. 严禁把本文件内容写入 `database/checksums.txt`，也不要为「让数字好看」而修改既有迁移或 checksums。

## 5. E- 空库重放实测（2026-11-27）

> 本节记录 **2026-11-27 在本机做的一次真实空库全量重放实测**，只登记不整改。
> 环境：`CREATE DATABASE topems_verify_20261127 OWNER topems_owner`（超级用户 `air` 经 unix socket 建库），
> 以 `topems_owner` 执行 `sqlx migrate run --source database/migrations`（活动链 909 个文件）。

| ID | 现象 | 证据 | 结论 | 建议 |
| --- | --- | --- | --- | --- |
| E-01 | 首跑在 `20260831190850` 处失败：`type "public.vector" does not exist` | `000_create_schemas.sql:70-76` 的 `CREATE EXTENSION vector` 包在 `EXCEPTION WHEN OTHERS` 里，迁移账号非超管时被静默跳过（只 RAISE NOTICE） | **非文件缺陷，是建库前置**：`vector`/`pg_trgm`/`pgcrypto`/`btree_gin`/`uuid-ossp` 需由超级用户预装，`scripts/migrate-verify-empty.sh:104-111` 已有同口径提示 | 新环境建库流程里加一步「超管预装扩展」，再跑链 |
| E-02 | 预装扩展后推进到 `20260911000004`：`unrecognized configuration parameter "app.tenant_id"` | 现网 `topems` 库在 `pg_db_role_setting` 里有 `app.tenant_id=00000000-...0000`（库级 GUC）；新库没有 | **非文件缺陷，是建库前置**：RLS 策略与部分迁移直接读该 GUC | 建库流程里加 `ALTER DATABASE <db> SET app.tenant_id = '00000000-0000-0000-0000-000000000000'`（`scripts/mes_guard.sh:165` 有同类写法） |
| E-03 | 补上 GUC 后推进到 `20261005000004`：`relation "public.qa_lab_tasks" does not exist`（累计已应用 300/909，最后成功版本 `20261005000003`） | ① `20260921000100_lims_samples_cleanup.sql` **只补建 `public.qa_lab_samples`**，全文无 `qa_lab_tasks`；② `20261003000002_u3b_qa_lab_skeleton_cleanup.sql` 把 `qms.qa_lab_tasks`、`lims.qa_lab_tasks` 两张骨架表 `DROP TABLE IF EXISTS`；③ `20261005000004_lims_qa_lab_fk_repoint.sql` 要把 5 个 lims FK 指向「唯一事实标准表 public.qa_lab_tasks」——但活动链里**没有任何迁移创建它**；现网库里它有，是历史遗留对象（`to_regclass('public.qa_lab_tasks')` 在 `topems` 库有值） | **真实链缺陷（属 U3b 收尾遗留）**：链假定「生产已有对象」，空库重放必断。与第 3 节 W-03 的「已以新版本并入 20261005000004」相关但没解决表的创建方。**2026-11-27 已闭环**：新增 `20261004000001_u3c_public_qa_lab_tasks_skeleton.sql`（只在新库缺表时补建，列结构取自现网 `public.qa_lab_tasks` 实际定义，含 UNIQUE(task_no)、FK sample_id→public.qa_lab_samples），空库重放已越过该版本 | **已完成**：`20261004000001`（见 ARTIFACT）；回滚文件 `database/rollback/20261004000001_u3c_public_qa_lab_tasks_skeleton.rollback.sql` 只在「表存在、0 行、无外键指向」时删除 |

| E-04 | 越过 E-03 后继续推进到 `20261102220000`：`relation "lims.qa_lab_samples" does not exist`（累计已应用 **542/909**，最后成功版本 `20261102210000`） | `20261102220000` 是 RLS 第二子步 batch1（29 张表补启 RLS 的 DO 块，依据 `docs/security/rls-gap-inventory-20261102.md`），其守卫只查 `pg_policies`，不查表是否存在；清单里的 `lims.qa_lab_samples` 已被 `20261003000002` 主动 DROP | **真实链缺陷（同类：清单按现网快照编写，未过滤已删表）**：空库重放必断。归类与 E-03 同源——迁移按「生产已有对象」写 | **2026-11-27 拍板不修（改由基线重建路径覆盖）**：该迁移现网已应用，改文件会破 checksum；而「空库 909 笔全链重放」本身不是产品能力，是审计工具，逐笔补可空库守卫等于重写历史。重建一律走 `scripts/migration/rebuild-from-baseline.sh`（基线快照 + 账本锚点 + 前向应用，锚点 `20261117235500` 在 E-04 之后，天然绕开）。已实测全绿，见 E-05 |　**2026-12-03 跟进**：CI 的 `E2E` / `Web UI E2E` 已从 `sqlx migrate run` 空库重放改走本路径——`rebuild-from-baseline.sh` 直接作为起库步骤（`--db topems_e2e_baseline`），并把 `post-anchor-frozen.json` 里锚点以下的冻结迁移自动转成 `--defer`（否则插队守卫 exit 2）；同时过滤 PG18 dump 的 `\restrict`/`\unrestrict` 与 `SET transaction_timeout`，保证 psql 16 客户端可导入。本机演练：tables=1345 / ledger=730 / 参考数据行数一致 / 前向 **283 条全通过** / 终态断言 OK，RC=0。

| E-05 | `scripts/migration/rebuild-from-baseline.sh` 第一步「表数断言」稳定失败：`FAIL: 表数 1346 != 1345`（基线 `20261117235500`，`table_count=1345`） | 差异表定位为 `public.spatial_ref_sys`——`pg_dump` 对扩展成员表只输出 `CREATE EXTENSION`（不输出 `CREATE TABLE`），恢复时由 postgis 扩展自身创建；而断言用 `pg_class` 直数，把扩展表也算进去 | **工具缺陷（非链缺陷）**：基线重建在任何环境都必挂在第一步，等于该恢复路径长期不可用 | **2026-11-27 已修**：`rebuild-from-baseline.sh` 与 `gen-baseline.sh` 的表数口径统一加 `NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.classid='pg_class'::regclass AND d.objid=c.oid AND d.deptype='e')`，排除 extension-owned 表。修复后实测：`tables=1345 ledger=704 anchor=20261117235500` 断言通过，前向应用 146 条、账本终态 **850**，`OK: erp_dictionaries 不存在` 终态断言通过，`完成：基线恢复成功，前向迁移全部通过`（RC=0）。注：该基线必须**带参考数据**跑（`--no-data` 会在 `20261118110000` 的破坏性预演上失败，因为预演要核对 `finance.core_finance_currencies` 的 NULL 租户行数=8）；另在 `20261127140000`（并行会话未提交的未追踪迁移）会撞 `未被 git 追踪` 保护闸，演练库可用 `ALLOW_UNTRACKED_MIGRATION=1` 越过 | **已完成**：脚本已修（`scripts/migration/{rebuild-from-baseline,gen-baseline}.sh`）；本条同时确认重建路径**唯一可用**，空库全链重放路线作废 |

| E-06 | `scripts/migration/validate.sh` 在「校验」名义下**重写** `database/checksums.txt`：同一工作区连跑两次，第一次 `Checksum errors: 4 / Errors: 1`，第二次 `0 / 0` | 脚本末尾无条件 `> "$CHECKSUM_PATH"`，把「当前磁盘内容」写成新 checksum。于是任何未提交的迁移改动/新增文件，只要有人跑一次 validate，就被静默洗成合法 checksum。实测在脏工作区跑一次，替并行会话 9 个未提交迁移写了背书（已 `git checkout` 撤回） | **门禁失效（不是校验，是自举）**：CI 与 pre-commit 都调它，任何人跑一次都能「修好」漂移；且**未登记的新迁移不会报错**（无 prev_hash 直接跳过），新迁移可绕过门禁 | **2026-11-29 已修**：`validate.sh` 新增 `--check` 只读模式（不写文件；未登记的新迁移计为错误并列出，退出码 1），`lefthook.yml` 的 Gate MIG 改用 `--check`（默认写模式仍保留给「确认后登记」）。另对账 HEAD 发现的 3 笔已提交但未登记的迁移（`20261127170000`/`190000`/`200000`）已补登记。**当前仍红的是并行会话在飞的 9 条**（`20261126110000` 已改、`27140000/27150000/27180000/27220000/27230000` 未登记、`26160001/26170000/26180000` 已删），归他们提交时收口 |

**这条线的现实影响与结论**：本机 `topems` 库账本 736 行、磁盘 909 文件，账本有磁盘无 4 笔、磁盘有账本无 177 笔，且这 177 笔的 checksum 与账本任何一行都不相同（不是单纯改名）。因此「用空库重放取代本机半迁移库」这条路径**不可行也不必要**——`20261102` 之后的 RLS 批次普遍按「生产已有对象」编写（E-04 即典型），逐笔补守卫等于重写历史。**2026-11-27 拍板：重建路径统一走 `rebuild-from-baseline.sh`（基线快照 + 账本锚点 + 前向应用），已实测 RC=0 全绿**（见 E-05）。本机继续按「手工执行 SQL + 明确记账」的方式跑，不执行 `sqlx migrate run`，不动本机账本。

## 6. 2026-12-15 账本实测（第 0 节为 2026-11-05 历史快照，以此节为准）

> 环境：本机 dev 库 `127.0.0.1:5432/topems`（PostgreSQL 18.4，`topems_app` 只读探测）。
> 实测：账本 **1160** 行、`max(version)=20261212123018`、磁盘 **1155** 个 `.sql`。
> 结论只登记、不整改；8 条仅库内热修**不回填文件**（回填会改 checksums 并让存量库重放撞车）。

### 6.1 仅在库、磁盘已无的版本（8 条）

| ID | 版本 | 账本描述 | 库内实证 | 处置 |
| --- | --- | --- | --- | --- |
| L-01 | 20261103170000 | db04 unify remaining naive timestamps 5433 | 2026-11-05 应用 | 登记为「仅库内热修」，不回填 |
| L-02 | 20261103173000 | db04 prod unify remaining naive timestamps 174cols | 同上 | 同上 |
| L-03 | 20261103180000 | db05 tenant permissions tenant id varchar to uuid | **未生效**：`iam.tenant_permissions.tenant_id` 现仍为 `character varying` | 描述与实际不符；转型由硬化包按 uuid 口径另行评估（见 `database/hardening/2026-12-15/README.md` 决定 8） |
| L-04 | 20261103190000 | db06 jsonb text align test | 带 `test` 字样 | 登记为「仅库内热修」 |
| L-05 | 20261103200000 | db07 test timestamp uuid align prod | 带 `test` 字样 | 同上 |
| L-06 | 20261104080000 | db19 index batch2 4cols | 2026-11-05 应用 | 同上 |
| L-07 | 20261105190000 | db25 restore cascaded fks | 同上 | 同上 |
| L-08 | 20261105235000 | test baseline 20 reverse tables | 带 `test` 字样 | 同上 |

### 6.2 磁盘有、账本无（3 条，待应用）

| ID | 版本 | 文件 | 说明 |
| --- | --- | --- | --- |
| A-01 | 20261004000001 | `20261004000001_u3c_public_qa_lab_tasks_skeleton.sql` | 第 5 节 E-03 的修复件；版本号回填到 10-04，**属违序补录**，重放语义正确（只补建缺表），但审计告警会点名。登记为「违序例外」，不改号 |
| A-02 | 20261213041458 | `20261213041458_finance_opening_balances_canonical.sql` | dev 未应用，随下一次 `migrate run` 生效 |
| A-03 | 20261213114426 | `20261213114426_finance_voucher_templates_drop_legacy_cols.sql` | 含 DROP COLUMN，应用前按破坏性迁移流程预演 |

### 6.3 需要跟进的口径问题

- **dev 库无法用 `sqlx migrate run`**：`topems_app` 无 `mes` schema 的 DDL 权限，`sqlx migrate info` 也会走执行路径并报 `permission denied for schema mes`。迁移必须用 owner 角色跑，探测只能用 `psql` 直查 `_sqlx_migrations`。
- **`validate.sh` 必须带 `--check`**：默认模式会重写 `checksums.txt`（第 5 节 E-06 已修，但调用方仍可能漏传）。
- **演示数据清退**：`20261202000100_scm_purge_demo_seed_data.sql` 用 `current_database() ~* '(prod|production)'` 判环境，而生产库名是 `topems`，判据恒为 false——清退脚本在生产**从不执行**。已改为无条件清退，见 `database/hardening/2026-12-15/30_purge_demo.sql`。

### 6.4 硬化解锁出的新挂账（2026-12-19）

| ID | 现象 | 结论 | 下一步 |
| --- | --- | --- | --- |
| H-01 | `hrm.companies.uq_companies_tenant_id_id` 被 14 个外键当作目标，删不掉 | 冗余唯一键与其说是冗余，不如说是历史 FK 的落点。删它必须先改 FK 指向 `(tenant_id, id)` 主键 | 下一轮：逐表 `ALTER TABLE ... DROP CONSTRAINT fk_x; ADD CONSTRAINT fk_x FOREIGN KEY (tenant_id, company_id) REFERENCES hrm.companies(tenant_id, id)`，再删该唯一键 |
| H-02 | 4 张表（`ai.analysis_results`、`ai.document_chunks`、`ai.qa_history`、`mobile.push_config`）`tenant_id` 默认值是 `gen_random_uuid()` | 比固定默认更危险：漏传租户会写随机租户号，等于数据凭空归属到不存在的租户 | 已在 20261219183322 清零；写入路径需补「tenant_id 必传」断言（`ScopedTxn` 层） |
| H-03 | 部分唯一索引替换全量唯一后，所有 `ON CONFLICT (code)` 必须带 `WHERE deleted_at IS NULL` | 已修 5 处；今后新增 upsert 必须带谓词，否则运行时报 `no unique or exclusion constraint matching` | 在 code review checklist 加一条；`check-dead-table-references` 类脚本可加静态规则 |
