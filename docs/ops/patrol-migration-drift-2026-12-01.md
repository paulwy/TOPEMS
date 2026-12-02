# 插队巡检（migration drift patrol）

> 2026-12-01 建立。起因：同一天内出现 8 批「账本 max 之前的插队迁移」，其中 7 批是同一个缺陷——
> 新建表只有 `ENABLE ROW LEVEL SECURITY` + policy，缺 `FORCE` 与 `topems_app` 授权。
> 看板绿灯有时效：它复跑的是那一刻的工作区，同事一 push，绿就变红，靠人手扫必然漏。

## 一个脚本，三件事

`scripts/ci/patrol-migration-drift.sh`（只读 + `git fetch`，无副作用）：

| 判据 | 命令 | 红代表什么 |
|---|---|---|
| 本地版本顺序 | `check-migration-order.py` | 磁盘上有 `< 账本 max` 且未应用的版本，`apply-forward` 永远扫不到 |
| 状态词表 | `audit-status-vocabulary.mjs --gate` | 代码里出现未登记的状态字面量（先在代码里找来源，确认后再 `--write-report`） |
| 远端未合并插队 | `git ls-tree origin/main -- database/migrations` 对比账本 | 已进远端仓库、账本没有、且序号 `< max`——**本地还没 pull 也能发现** |

输出契约：首行 `PATROL_RESULT=GREEN|RED|ERROR`。

| 首行 | 退出码 | 含义 | 包装脚本行为 |
|---|---|---|---|
| `GREEN` | 0 | 三项全过 | 只追加 `ops/patrol/patrol.log` |
| `RED` | 1 | 真有插队/状态词表命中，每条一行 `REASON: ...` + `HINT` | 写 `patrol-last-red.log`（只含本次输出）+ 系统通知 |
| `ERROR` | 3 | 库连不上 / 正在启动 / 账本读不到，`REASON: DB-UNREACHABLE ...` | 写 `patrol-last-error.log` + 另一条通知，**不写 last-red** |

> `ERROR` 是 2026-12-02 22:49 误报的产物：Postgres 恰好在重启，巡检撞上 `FATAL: the database system is starting up`，被记成 MIG-ORDER RED。现在账本查询先做预检（`PGCONNECT_TIMEOUT=5`，退避 3/6/9 秒重试 4 次），只在真拿到 ledger_max 后才跑三项判据；中途连接失效也归到 `DB-UNREACHABLE`，不会伪造成插队。


```bash
# 手动跑
cd /Users/xingzhai/TOPEMS && TOPEMS_AUDIT_DSN="dbname=topems_prod" bash scripts/ci/patrol-migration-drift.sh

# 只看结论
bash scripts/ci/patrol-migration-drift.sh | head -1

# 跳过 git fetch（离线场景）
bash scripts/ci/patrol-migration-drift.sh --no-fetch
```

## 两级调度

| 层 | 频率 | 位置 | 作用 |
|---|---|---|---|
| launchd | **每 30 分钟** | `~/Library/LaunchAgents/com.topems.patrol-migration-drift.plist`（仓库副本 `ops/launchd/`）+ `scripts/ci/patrol-launchd-wrapper.sh` | 真跑巡检；RED 写 `ops/patrol/patrol-last-red.log` 并弹 macOS 通知，ERROR 写 `patrol-last-error.log` 不动 last-red |
| 定时任务（AI） | 每小时 07 分 | 豆包定时任务「插队巡检」 | 读最新状态并推到对话；若 GREEN 但 `patrol-last-red.log` 在 60 分钟内，会读它汇报 |

> 为什么不是 30 分钟一个 AI 任务：平台限制 `minExecInterval=3600` 秒，`*/30` 会被拒（`custom frequency parse failed`）。所以 30 分钟用 launchd 落地，AI 侧按平台允许的最小间隔 1 小时做推送。

## 运维

```bash
# 状态
launchctl list | grep topems.patrol

# 卸载 / 重装
launchctl bootout "gui/$(id -u)/com.topems.patrol-migration-drift"
launchctl bootstrap "gui/$(id -u)" ~/Library/LaunchAgents/com.topems.patrol-migration-drift.plist

# 日志（已被 .gitignore 的 *.log 覆盖，不入库；超 1MB 自动截断到尾部 200KB）
tail -20 ops/patrol/patrol.log
cat ops/patrol/patrol-last-red.log
```

## 红了的固定处置（与报告 §7.72–7.74 同工序）

1. `git mv` 改号到 `> 账本 max`；
2. 新建表补 `ALTER TABLE ... FORCE ROW LEVEL SECURITY;` + `GRANT SELECT, INSERT, UPDATE, DELETE ON ... TO topems_app;`
3. `bash scripts/migration/apply-forward.sh --dsn "dbname=topems_prod" --prod --only "<csv>"`；
4. 验证 `relrowsecurity` / `relforcerowsecurity` / policy 数 / `role_table_grants`；
5. 手工登记 `database/migration_manifest.yaml`（anchor 同步）→ `bash scripts/migration/validate.sh` → `check-migration-order.py` → 看板；
6. status-vocab 的未登记值：`grep` 到真实使用点或迁移 `COMMENT ON TABLE`，确认是状态机后 `node scripts/audit-status-vocabulary.mjs --write-report`。

## 自证记录

- 绿态：`PATROL_RESULT=GREEN | ledger_max=20261202000065 remote=ok`，rc=0。
- 红态（探针）：临时放 `20261201555555_zz_probe_dummy3.sql` → `REASON: MIG-ORDER - R2 版本插队：20261201555555 ... < 账本 max 20261202000065`，rc=1；删除后即回绿。
- launchd 首跑（RunAtLoad）日志同上，退出码 0。
