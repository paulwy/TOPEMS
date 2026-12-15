# PostgreSQL WAL 归档与 PITR 恢复 Runbook

> 状态：**草案，尚未在生产执行**。需在低峰维护窗口操作（开启 `archive_mode` 需重启 PostgreSQL）。
> 适用：xingzhai Mac mini 生产库 `topems_prod`（PostgreSQL 18.4，Homebrew，本地 socket peer 超管 `xingzhai`）。
> 关联：架构闭环方案 P1-2；小时级逻辑备份 `backup-hourly.sh` 是 WAL/PITR 上线前的过渡 RPO 方案。

## 1. 现状基线（2026-12-15 实测）

| 项 | 值 | 说明 |
|---|---|---|
| 版本 | PostgreSQL 18.4 (Homebrew) | `psql -h /tmp -U xingzhai -d postgres` |
| 数据目录 | `/opt/homebrew/var/postgresql@18` | `show data_directory` |
| `wal_level` | `replica` | **已满足归档前提，无需修改** |
| `archive_mode` | `off` | 开启需重启（postmaster 级参数） |
| `archive_command` | `(disabled)` | 本方案新增 |
| `max_wal_senders` | 10 | 足够 |
| `pg_wal` 体积 | 约 208 MB | 近期 WAL 生成量不大 |
| 系统盘可用 | 约 68 GiB / 228 GiB（67%） | 本地 WAL 仅作短暂存，保留 3 天 |
| QNAP 异地 | `/Users/xingzhai/mnt/qnap`（share/home），可用约 5.1 TiB | 主异地目标 |
| TC / ACASIS | `/Volumes/TC`、`/Users/xingzhai/mnt/acasis-root` | 备用异地（SMB） |
| 现有备份 | 每日 03:00 `pg_dump` custom（留 7）；每小时 `backup-hourly.sh`（留 24） | 均为**逻辑备份**，不能做时间点恢复 |
| 应用连接 | `topems_app` 经 `127.0.0.1:5432`（TCP 口令）；各模块本地 socket 空闲连接 | 未实际运行 pgbouncer（模板中的 6432 未启用） |

逻辑备份能防“误删/误更新/逻辑损坏”，但 RPO 取决于备份频率（小时级仍可能丢最多 1 小时），且无法恢复到“某个精确时间点”。WAL 归档 + 物理基础备份提供 PITR，二者互补，不互相替代。

## 2. 目标与数据流

- **RPO**：WAL 持续归档，理论可恢复到归档覆盖范围内的任意时间点（实际取决于最近一次基础备份）。
- **RTO**：恢复为“还原基础备份 + 重放 WAL”，耗时取决于数据量与异地带宽；需在隔离实例演练后给出实测值。
- **数据流**：

```
PG 产生 WAL
  └─ archive_command → 本地暂存 /Users/xingzhai/topems/pg-wal-archive（原子落盘）
        └─ 每 15 分钟 rsync → QNAP /Users/xingzhai/mnt/qnap/topems-pg-wal（异地，只增不删）
每周日 04:30 pg_basebackup → /Users/xingzhai/topems/basebackups（pg_verifybackup 校验）
```

- 本地暂存仅保留 3 天（同步成功后清理）；异地 WAL 暂不自动删除（v1 保守策略，待观测增长后再定保留期）。
- 基础备份保留 8 份（约 8 周）。**WAL 异地保留期必须 ≥ 最老基础备份所需 WAL 跨度**；在未实现“按最老基础备份 LSN 清理 WAL”前，异地 WAL 不自动删除，避免误删导致老备份不可恢复。

## 3. 前置条件与窗口

1. 低峰窗口（建议业务低峰，PG 重启通常秒级，应用连接池会自动重连；重启前确认无长事务/迁移在跑）。
2. QNAP 挂载稳定且可写（历史上 QNAP 账号/URL 编码有过问题）。若 QNAP 不可用，用 `TOPEMS_WAL_OFFSITE_DIR=/Volumes/TC/topems-pg-wal` 切到 TC。
3. 已备份当前配置：
   ```bash
   cp /opt/homebrew/etc/postgresql@18/postgresql.conf \
      /Users/xingzhai/topems/pg-wal-archive/postgresql.conf.bak-$(date +%Y%m%d-%H%M%S)
   ```
4. 脚本已在仓库：`scripts/ops/pg-wal-archive-command.sh`、`scripts/ops/pg-wal-offsite-sync.sh`、`scripts/ops/pg-basebackup.sh`。

## 4. 实施步骤（按顺序）

### 4.1 开启 WAL 归档（需重启 PG）

```bash
# 1) 脚本可执行
chmod +x /Users/xingzhai/TOPEMS/scripts/ops/pg-wal-archive-command.sh

# 2) 在 postgresql.conf 末尾追加（路径按实际）
cat >> /opt/homebrew/etc/postgresql@18/postgresql.conf <<'EOF'

# --- TOPEMS PITR WAL archiving (2026-12-15) ---
archive_mode = on
archive_command = '/Users/xingzhai/TOPEMS/scripts/ops/pg-wal-archive-command.sh %p %f'
archive_timeout = 300
EOF

# 3) 重启 PG（Homebrew）
brew services restart postgresql@18
# 若 brew 不可用：launchctl kickstart -k gui/$(id -u)/homebrew.mxcl.postgresql@18

# 4) 验证参数与归档状态
psql -h /tmp -U xingzhai -d postgres -Atc "show archive_mode; show archive_command;"
psql -h /tmp -U xingzhai -d postgres -c \
  "select archived_count, failed_count, last_archived_wal, last_failed_wal from pg_stat_archiver;"

# 5) 手动切换 WAL 段，触发一次归档
psql -h /tmp -U xingzhai -d postgres -c "select pg_switch_wal();"
sleep 3
ls -1 /Users/xingzhai/topems/pg-wal-archive | tail -5
```

`pg_stat_archiver.failed_count` 应保持 0；若 `last_failed_wal` 有值，先查 `last_failed_error` 与 PG 日志，**不要**在归档失败时让 WAL 无限堆积（见第 7 节）。

### 4.2 首次物理基础备份（归档开启后再做）

> 必须在 `archive_mode=on` 之后做第一次基础备份，否则该备份没有配套 WAL，无法用于 PITR。

```bash
# 先做环境/磁盘/可写检查（不实际备份）
/Users/xingzhai/TOPEMS/scripts/ops/pg-basebackup.sh --check

# 首次备份（不清理旧份）
/Users/xingzhai/TOPEMS/scripts/ops/pg-basebackup.sh

# 确认产物与校验日志
ls -1dt /Users/xingzhai/topems/basebackups/topems_prod-base-* | head -1
tail -20 /Users/xingzhai/topems/basebackups/basebackup.log
```

脚本内部使用本地 socket peer 超管 `xingzhai`，`pg_basebackup -Fp -Xs` 流式拉取 WAL，完成后自动 `pg_verifybackup`。校验失败会保留现场目录并以非零退出。

### 4.3 异地 WAL 同步与定时任务

```bash
# 预检 QNAP 挂载/可写
/Users/xingzhai/TOPEMS/scripts/ops/pg-wal-offsite-sync.sh --check

# 手动同步一次
/Users/xingzhai/TOPEMS/scripts/ops/pg-wal-offsite-sync.sh

# 安装 launchd（每 15 分钟）
cp /Users/xingzhai/TOPEMS/ops/launchd/com.topems.pg-wal-offsite.plist ~/Library/LaunchAgents/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.pg-wal-offsite.plist
launchctl print gui/$(id -u)/com.topems.pg-wal-offsite | grep -E 'state|pid'
```

每周基础备份（周日 04:30，`--prune` 保留 8 份）：

```bash
cp /Users/xingzhai/TOPEMS/ops/launchd/com.topems.pg-basebackup.plist ~/Library/LaunchAgents/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.pg-basebackup.plist
```

> 若 QNAP 挂载点不是开机自动挂载，需先配置稳定的自动挂载（或改用 TC/ACASIS），否则 launchd 任务会在未挂载时跳过并记录，不会删数据。

### 4.4 保留策略

- 本地 WAL 暂存：同步成功后清理 3 天前的段（脚本自动）。
- 异地 WAL：v1 只增不删；观测 2–4 周 WAL 增长后，再实现“按最老保留基础备份的起始 LSN 清理”。
- 基础备份：保留 8 份（`TOPEMS_BASEBACKUP_KEEP` 可调），仅 `--prune` 时删除。
- 逻辑备份（每日/每小时）：PITR 验证通过后，可评估停用小时级任务（`launchctl bootout ... com.topems.backup-hourly`），但**每日逻辑备份建议保留**，作为快速误删恢复与跨版本迁移的兜底。

## 5. 恢复演练（必须先在隔离实例验证）

**严禁直接覆盖在线数据目录。** 每次演练使用独立端口（5433）与临时目录。

```bash
TS=$(ls -1dt /Users/xingzhai/topems/basebackups/topems_prod-base-* | head -1)
TEST=/Users/xingzhai/topems/pitr-restore-test
rm -rf "$TEST"; mkdir -p "$TEST"
cp -R "$TS/"* "$TEST/"

# 配置恢复：优先本地 WAL，缺失时从 QNAP 拉取
cat > "$TEST/postgresql.auto.conf" <<'EOF'
restore_command = 'test -f /Users/xingzhai/topems/pg-wal-archive/%f && cp /Users/xingzhai/topems/pg-wal-archive/%f %p || rsync -a /Users/xingzhai/mnt/qnap/topems-pg-wal/%f %p'
recovery_target_time = '2026-12-15 18:00:00+08'
recovery_target_action = 'promote'
port = 5433
unix_socket_directories = '/tmp'
EOF
touch "$TEST/recovery.signal"

# 启动隔离实例（不影响 5432 生产）
pg_ctl -D "$TEST" -l /tmp/pitr-test.log start
# 验证数据后停止并清理
pg_ctl -D "$TEST" stop
rm -rf "$TEST"
```

演练通过标准：能在 5433 上查到目标时间点的数据；`pg_verifybackup` 与恢复日志无错；恢复耗时记录在案。建议每月或每次大版本升级前演练一次。

## 6. 验收清单

- [ ] `archive_mode=on`，`pg_stat_archiver.failed_count=0`，`last_archived_wal` 持续推进。
- [ ] 首次基础备份 `pg_verifybackup` 通过，产物在 `basebackups/`。
- [ ] QNAP 异地目录出现 WAL 段，`offsite-sync.log` 为 OK。
- [ ] 两个 launchd 任务已加载且下次触发时间正确。
- [ ] 隔离实例 PITR 演练成功并记录 RTO。
- [ ] 每日逻辑备份与小时备份仍正常（过渡期不急于停用）。
- [ ] 监控告警覆盖：归档失败、WAL 堆积、磁盘水位、基础备份失败（见 Q-9 告警渠道）。

## 7. 风险与回滚

- **归档失败导致 WAL 堆积**：`archive_command` 失败时 PG 会保留 WAL 并在 `pg_wal` 累积，可能写满磁盘。监控 `pg_stat_archiver.failed_count` 与磁盘；紧急时可临时把 `archive_command` 改为 `/bin/true`（仅停止归档、不删 WAL），修复后恢复。
- **回滚到无归档状态**：
  ```bash
  # 注释/删除 postgresql.conf 中 archive_mode、archive_command、archive_timeout
  brew services restart postgresql@18
  # 已归档的 WAL 与基础备份文件保留，不影响在线库
  ```
- **基础备份占用空间**：脚本有最小可用空间检查（默认 20 GiB）；空间不足时跳过本轮并记录，不删除旧备份。
- **QNAP 凭据/挂载**：历史上 QNAP 账号密码与 URL 编码有问题；上线前必须用 `--check` 验证可写，失败则切 TC。

## 8. 待决策（不阻塞脚本准备）

- 异地 WAL 保留期与“按最老基础备份 LSN 清理”的自动策略（需观测 WAL 增速）。
- 是否把 PITR 恢复演练纳入月度巡检与 CI/运维看板。
- 告警渠道（Q-9）确定后，把归档失败/备份失败接入通知。
