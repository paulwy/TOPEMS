# iam 遗留角色三表归档下线（2026-12-11）

## 结论

`iam.roles` / `iam.core_roles` / `iam.core_role_permissions` 三张遗留表**立即归档并下线**，不挂 M3 批次。

- 迁移：`database/migrations/20261211224628_iam_legacy_roles_archive.sql`
- 回滚：`database/rollback/20261211224628_iam_legacy_roles_archive.rollback.sql`
- 批次：`legacy-iam-20261211`；安全闸 `app.archive_legacy_copies_gate=legacy-iam-20261211`
- 保留期：归档日 + 180 天（生产实际 `retention_until=2027-06-10 10:46:45+08`）
- 生产状态：**2026-12-12 10:46:45 已应用**（账本 `success=t`，SQLx 裸 sha384 与磁盘文件一致），三表已归档下线

## 为什么现在做

M3 的排期约束是「等数据迁移窗口」。这三张表没有数据要迁：`iam.core_roles` 0 行、`iam.core_role_permissions` 0 行、`iam.roles` 4 行纯遗留。把它们挂到 M3 只会让空壳继续存在，保留「按角色名 join 到 `33333333-…` 家族」的误读空间。

## 生产复核（2026-12-11，只读）

| 项 | 实测 |
|---|---|
| `public.core_roles` | 29 行 |
| `public.core_role_permissions` | 4682 行 / 27 个 distinct `role_id`，27/27 命中 `core_roles` |
| `public.core_user_roles` | 10 个 distinct `role_id`，10/10 命中 `core_roles` |
| 引用 `33333333-…` 的行 | 两张权限/绑定表各 0 条 |
| `iam.core_roles` | 0 行 |
| `iam.core_role_permissions` | 0 行（FK → `iam.core_roles`） |
| `iam.roles` | 4 行（见下表） |
| Rust 引用 | `svc/` `lib/` 零引用；仅历史迁移文本提及 |

即 12-06-06 记录的「两组 id 完全不交集」在数据侧已消失，剩下的是纯遗留表。

## `iam.roles` 快照（归档前）

| id | name |
|---|---|
| `33333333-3333-3333-3333-333333333001` | 超级管理员 |
| `33333333-3333-3333-3333-333333333002` | 部门经理 |
| `33333333-3333-3333-3333-333333333003` | 普通员工 |
| `33333333-3333-3333-3333-333333333004` | 租户管理员 |

权限与绑定已全部迁到 `public.core_*` 体系，这四行不再被任何代码或数据引用。

## 执行要点

1. 顺序：`iam.core_role_permissions`（FK 子表）→ `iam.core_roles` → `iam.roles`。
2. 归档表：`archive.drop_20261211_li__iam__<table>`，`LIKE ... INCLUDING ALL EXCLUDING DEFAULTS` + 全量数据。
3. 快照：RLS 策略、入向外键、依赖视图、列默认值、序列，逐表写入 `archive._*_snapshot`。
4. 台账：`archive._drop_manifest`，`batch=legacy-iam-20261211`，`row_count` 与 `retention_until`。
5. 校验：源表 / 归档表 / 插入行数三方相等，不等即 `RAISE EXCEPTION`，DROP 不执行。
6. 依赖封闭：生产只有 `core_role_permissions → core_roles` 一条入向外键，且在本批内。克隆库/测试库/演练基线还留着两张生产早已下线的 legacy 表（`iam.users`、`iam.position_roles`）对 `iam.roles` 的外键，迁移对这两条显式解除（先把 `condef` 记进 `archive._fk_snapshot` 再 `DROP CONSTRAINT`），其余任何外部引用一律 `RAISE EXCEPTION` 中止。依赖视图存在即中止。
7. DROP 不带 `CASCADE`：外部依赖必须显式处理，漏判就让 DROP 直接报错，而不是连带删掉别人的对象。
8. 幂等：三张表都不存在时整条迁移为 no-op；归档表已存在则拒绝重跑。

## 本机验证（dev `topems`）

- dry-run（`BEGIN` → `SET gate` → 迁移 → `ROLLBACK`）：三表各 0 行归档、两条 legacy 外键解绑、`pre-check: 3 of 3 tables present`，通过。
- 完整往返：应用后三表消失、台账 3 行、`iam.users` 外键数 0 → 跑回滚脚本后三表还原（`iam.core_roles` 0 行）、台账清零。
- 门禁：`validate.sh --check`（checksum/duplicate/schema drift 全 0）、`gen-manifest.sh --check`（无漂移）、`check-destructive-sql.mjs` PASS、`regen-derived.sh` PASS。

## 生产应用结果（2026-12-12，只读复核）

- 迁移只推仓库，**应用生产需单独指令**（生产 DROP 属高危写）。
- 应用时需要窗口票据，并带 `--allow-destructive=20261211224628`（`destructive-gate: allow` 已写在 SQL 里）。
- 应用后只读复核：`iam` 下三表 `to_regclass` 为 NULL；`archive` 三张 `drop_20261211_li__iam__*` 行数与台账一致（`iam.roles` 4 行）。
- 回滚只还原表与数据，不重建 RLS 策略与迁移期间解绑的 legacy 外键，定义分别在 `archive._rls_policy_snapshot` / `archive._fk_snapshot`（`20261211224628`）。

## 生产执行记录（2026-12-12 10:46 +08）

票据 `IAM-LEGACY-ROLES-20261211`，执行器 `scripts/migration/apply-forward.sh`（prod 唯一入口）。

```bash
PGHOST=/tmp PGUSER=xingzhai \
PROD_CHANGE_TICKET=IAM-LEGACY-ROLES-20261211 \
PGOPTIONS="-c app.archive_legacy_copies_gate=legacy-iam-20261211" \
bash scripts/migration/apply-forward.sh --db topems_prod --prod \
  --anchor 20261210170000 --only 20261211224628 --defer 20261203000000 \
  --allow-destructive=20261211224628
```

- `--defer 20261203000000` 与 12-09 各窗口同口径：该文件是 frozen 历史迁移，永久 pending，属已知项。
- 预演：`archived iam.core_role_permissions (0 rows)` / `iam.core_roles (0 rows)` / `iam.roles (4 rows)`，
  `pre-check: 3 of 3 tables present`，`DROP TABLE → 0 行（上限 0）`。
- 应用：`== OK：应用 1 条，无失败`。

执行前备份：`pg_dump -t iam.roles -t iam.core_roles -t iam.core_role_permissions`（32 KB，含数据）。

只读复核（全部通过）：

| 项 | 结果 |
|---|---|
| `iam.roles` / `iam.core_roles` / `iam.core_role_permissions` | `to_regclass` 均为 NULL |
| `archive.drop_20261211_li__iam__roles` | 4 行 |
| `archive.drop_20261211_li__iam__core_roles` | 0 行 |
| `archive.drop_20261211_li__iam__core_role_permissions` | 0 行 |
| `archive._drop_manifest`（batch=`legacy-iam-20261211`） | 3 行，`retention_until=2027-06-10` |
| `_sqlx_migrations` 20261211224628 | `success=t`，sha384 `a0ae086c…8c40`（与本文件字节一致） |
| 服务 | `/api/server/health` 200，31 个模块，`degraded_count=0` |

回滚入口：`database/rollback/20261211224628_iam_legacy_roles_archive.rollback.sql`
（只还原表与数据；RLS 与解绑的 legacy 外键定义见 `archive._rls_policy_snapshot` / `archive._fk_snapshot`）。

## 下游资产同步（随本 PR 收口）

| 资产 | 改动 |
|---|---|
| `scripts/ci/check-rls-permissions.cjs` | 关键表 `iam.roles` → `public.core_roles`（表被 DROP 后 `has_table_privilege` 直接报 relation 不存在，会恒红） |
| `scripts/ci/rls-global-tables-allow.json` | 摘除 `iam.roles` 条目 |
| `docs/database/status-check-catalog.json` | 摘除 `iam.roles.status` 约束 |
| `scripts/ci/status-set-classification.json` | LIFECYCLE 值集表清单摘除 `iam.roles.status` |
| `packages/shared-types/src/status-registry.generated.ts` | 重生成，摘除 `iam.roles.status` |

## 已知限制（迁移已应用，按不可变原则不回改文件）

1. **部分存在即失败**：克隆库/演练库若只有 1–2 张遗留表，会先归档再被「expected 3 archive tables」收尾断言整体回滚，账本推不动。当前无此类库；若出现，按「先删多余空壳或补齐再跑」处理。
2. **legacy 入向外键按表名放行**：`iam.users` / `iam.position_roles → iam.roles` 的解除只看表名白名单，没有数据侧断言；生产无这两条约束，克隆库如真实在用需先确认再执行。
3. **`archive` 区默认权限偏宽**：库级默认权限给 `topems_app` 授予了新表的 `arwd`，归档表（含 `_drop_manifest` 台账）对应用角色可读写。属全库既有口径（2026-08-31 建 `archive` 起即如此），不在本迁移引入，建议单独立项收口为「归档区仅 DBA 可写、应用不可见」。
## 应用口径（已完成）

生产应用经单独指令与窗口票据执行（DROP 属高危写），带 `--allow-destructive=20261211224628`（`destructive-gate: allow` 已写在 SQL 里）。应用后迁移文件内容与账本 checksum 绑定，任何改动（哪怕只加注释）都会让 sqlx 报 `previously applied but has been modified`，因此本 PR 不再回改 SQL，只在 manifest 证据、回滚脚本、下游资产与本文档上收口。
>>>>>>> 3a374c0f8c (fix(db): iam 遗留角色归档收口（manifest 证据/回滚默认值/门禁与状态资产同步）)
