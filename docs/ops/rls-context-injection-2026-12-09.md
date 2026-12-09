# RLS 系统通道：迁移重放必须注入 `app.rls_system`（2026-12-09）

## 一句话

`core_roles` 是 FORCE RLS 表。任何重放路径只要没在**该会话**里打开 `app.rls_system`，
「从 core_roles 取角色、再插 core_role_permissions」的历史迁移就会静默得 `INSERT 0 行`：
账本 `success=t`、权限码齐全、角色一条授权没有、不报错。生产不受影响（`apply-forward.sh`
在会话开头统一注入），受影响的是一切绕过它的重放：裸 `sqlx migrate run`、`psql` 直放、克隆库验收。

## 量化（2026-12-09 空库 A/B，本机 PG 18.4，全量 1134 个迁移）

| 变量 | `core_permissions` | `core_role_permissions` |
|------|-------------------|-------------------------|
| A 只设 `app.tenant_id` | 1632 | **3201** |
| B 另设 `app.rls_system='on'` | 1632 | **3639** |

差 **438 条授权**，覆盖 438 个码、归属 40 个迁移文件；最大单点
`20261204360000_b2_1b_role_grant_backfill.sql` 一个文件 368 条。码计数两边一致，
说明丢的只是授权，不是字典。

两次重放各有约 340 个 ERROR（多为前置表缺失的级联），因此 3639 是**下界**；
438 是同一口径下的对照差值，不受该偏差影响。

> 上表是 2026-12-09 早间的实测，只作为「为什么必须注入」的证据保留。同日该差值指标
> 已被废弃，原因见下一节；当前门禁不再读这两个数。

## 判据变更（2026-12-09 晚）：A/B 差值已废弃

链条里的授权文件都在**自己文件的 `set_config(..., true)` 事务**里取角色，外部注不注入
结果一样。追加文件后复测：A（只设 `tenant_id`）=4656、B（含 `app.rls_system`）=4656、
A′（连 `tenant_id` 也不设）=4656，`tenant_admin` 三组均为 1569 —— 差值恒 0，
指标已无区分力，留着只会让门禁显示「绿」却什么都没验。因此
`check-rls-grant-replay.sh` 改为**单次重放 + 绝对断言**，不再维护差值基线，
也不再读 `EXPECT_DELTA`。

## 三条路径的正确做法

| 路径 | 做法 | 状态 |
|------|------|------|
| 生产 / 前向应用 | `apply-forward.sh` 在会话开头 `SET app.rls_system = 'on'` | 已有，保持不动 |
| sqlx-cli（`scripts/migrate-verify-empty.sh` 等） | 连接串加 `?options=-c%20app.rls_system%3Don` | 已接入并断言授权非 0 |
| psql 直连重放 | `bash scripts/migration/migrate-local.sh --db <库>`（每文件执行前注入） | 新增入口 |

sqlx 注入方式实测（sqlx-cli 0.9.0，探针迁移读 `current_setting('app.rls_system')`）：

- 裸连接串 → `<unset>`
- `?options=-c app.rls_system=on` → `on` ✅
- `PGOPTIONS='-c app.rls_system=on'` → `on` ✅

`PGOPTIONS` 只在 `PgConnectOptions::from_env` 建连时被读取（sqlx-postgres 0.9 源码
`options/mod.rs:99`），进程内用 URL 建连时无效；连接串 `options` 参数对 `from_url`
同样成立，因此**以连接串为准**。仓库当前没有 Rust 侧内嵌迁移（`sqlx::migrate!` 0 处），
将来若加，必须走带 `options` 的连接串。

## 严禁

```sql
ALTER DATABASE topems_prod SET app.rls_system = 'on';   -- ❌
```

那是**库级默认**，所有应用连接都会命中策略第一支 `rls_system='on'`，直接绕过租户隔离，
与收紧 RLS 的目标相反。注入只能落在跑迁移的那个会话里。

## 两道检查

| 检查 | 位置 | 判据 | 成本 |
|------|------|------|------|
| 静态 | `scripts/ci/check-rls-grant-context.cjs`（pre-commit 已接） | 插入 `core_role_permissions` + 读 `core_roles` + 无 `set_config('app.rls_system')` → 红；豁免清单 63 条历史项，只挡新增 | 秒级 |
| 动态 | `scripts/ci/check-rls-grant-replay.sh`（`npm run check:rls-grant-replay`，夜间 `run-nightly-gates.sh` 已接） | 空库重放一遍（不注入任何外部上下文），断言：默认码集一致、平台码残留 0、无重复、每角色有授权、硬依赖 GUC 不新增文件、两条授权迁移单独重放幂等 | 分钟级 |

静态检查证明「文件里写了」，动态检查证明「重放时真的落库」——两者不能互相替代。
2026-12-09 收紧判据后，只插固定 id、不读 `core_roles` 的 5 个文件
（`20261202000004/000008/000010/000011`、`20261202001000`）已移出豁免清单：它们不受 RLS 影响。

## 动态判据怎么加严（没有可调的基线）

旧版「差值基线」（438 → 442）已经没有区分力（见上一节），所以现在**没有可上调的数字**，
判据是绝对断言，任何一条不成立就是红：

| 断言 | 想抓的失效形态 |
|------|----------------|
| `tenant_admin` 非平台码授权数 == `count(fn_tenant_admin_default_codes())` | 默认码集被别处硬编码、回填漏行、或平台码漏切 |
| `tenant_admin` 平台码残留 == 0 | 减法清单被后续批次加回 |
| `(role_id, permission_id)` 无重复 | 补码脚本用 INSERT 而非 WHERE NOT EXISTS |
| 零授权角色数 == 0 | 链断了但每条计数都「成立」 |
| 无上下文重放报错的文件 ⊆ `scripts/ci/rls-tenant-guc-baseline.txt` | 新迁移硬依赖外部 `app.tenant_id`（基线只收存量，不给新文件开口子） |
| 两条授权迁移各自单独重放后计数不变 | 补码/回收语句写成非幂等（重复补跑会翻倍或再删一遍） |

判据本身也要自证：`--negative-control` 会把迁移副本里所有 `set_config(..., true)` 去掉再重放，
此时断言**必须**变红；仍全绿就说明判据没有区分力，脚本自己退 1。

新增写授权的迁移，正确做法是自己在文件事务内声明上下文（
`SELECT set_config('app.rls_system', 'on', true);`），而不是来这里改白名单。

## 复现

```bash
bash scripts/ci/check-rls-grant-replay.sh --keep     # 保留重放库 topems_rls_replay_tmp_landing
psql -d topems_rls_replay_tmp_landing -Atc "select count(*) from core_role_permissions"
bash scripts/ci/check-rls-grant-replay.sh --negative-control   # 判据自证：应「按预期变红」退 0
```

注意：空库重建链与生产并不等价（2026-12-09 实测生产 `core_role_permissions` 4633 行，
链条重放只到 3639 量级，差近千行，来源疑似 baseline 种子与历史窗口）。那是另一条债，
与本文件无关：本文件只讨论「重放时授权是否自给自足地落库」。

