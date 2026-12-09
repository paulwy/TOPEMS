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
| 动态 | `scripts/ci/check-rls-grant-replay.sh`（`npm run check:rls-grant-replay`，夜间 `run-nightly-gates.sh` 已接） | 空库 A/B 重放，差值不得超过存量基线 438；修完存量后人工下调为 0 | 分钟级 |

静态检查证明「文件里写了」，动态检查证明「重放时真的落库」——两者不能互相替代。
2026-12-09 收紧判据后，只插固定 id、不读 `core_roles` 的 5 个文件
（`20261202000004/000008/000010/000011`、`20261202001000`）已移出豁免清单：它们不受 RLS 影响。

## 复现

```bash
bash scripts/ci/check-rls-grant-replay.sh --keep     # 保留两个对照库
psql -d topems_rls_replay_tmp_ctx  -Atc "select count(*) from core_role_permissions"
psql -d topems_rls_replay_tmp_none -Atc "select count(*) from core_role_permissions"
```

注意：空库重建链与生产并不等价（2026-12-09 实测生产 `core_role_permissions` 4633 行，
链条带上下文只到 3639 行，差 994 行，来源疑似 baseline 种子与历史窗口）。那是另一条债，
不与本文件混算：本文件只讨论「同一链条下，注入与否的 438 条差」。
