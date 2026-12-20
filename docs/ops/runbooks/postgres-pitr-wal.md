# PostgreSQL WAL 归档与 PITR 恢复 Runbook

> 状态：**草案，尚未在生产执行**。需在低峰维护窗口操作（开启 `archive_mode` 需重启 PostgreSQL）。
> 适用：xingzhai Mac mini 生产库 `topems_prod`（PostgreSQL 18.4，Homebrew，本地 socket peer 超管 `xingzhai`）。
> 关联：架构闭环方案 P1-2；小时级逻辑备份 `backup-hourly.sh` 是 WAL/PITR 上线前的过渡 RPO 方案。

## 1. 现状基线（2026-12-15 实测）

| 项 | 值 | 说明 |
|---|---|---|
| 版本 | PostgreSQL 18.4 (Homebrew) | `psql -h /tmp -U xingzhai -d postgres` |
| 数据目录 | `/opt/homebrew/var/postgresql@18` | `show data_directory`（以 `SHOW config_file` 为准，见 §4.1） |
| `wal_level` | `replica` | **已满足归档前提，无需修改** |
| `archive_mode` | `off` | 开启需重启（postmaster 级参数） |
| `archive_command` | `(disabled)` | 本方案新增 |
| `max_wal_senders` | 10 | 足够 |
| `pg_wal` 体积 | 约 208 MB | 近期 WAL 生成量不大 |
| 系统盘可用 | 约 68 GiB / 228 GiB（67%） | 本地 WAL 仅作短暂存，保留 3 天 |
| QNAP 异机 | `/Users/xingzhai/mnt/qnap`（share/home），可用约 5.1 TiB | 主异机副本；与生产机同 `192.168.110.0/24`、同一场地，**不是异地容灾** |
| TC / ACASIS | TC：`/Users/xingzhai/mnt/TC`（SMB `//xingzhai@192.168.110.200/TC`，930Gi、2026-12-16 实测可用约 426Gi；`tc-mount.sh` 自愈，`/Volumes/TC` 为 Finder 挂载点）；ACASIS：`/Users/xingzhai/mnt/acasis-root` | 备用异机副本（同样在同一场地）；**基础备份默认落 TC** |
| 真正异地 | **暂无** | air 侧 restic 仓已于 2026-12-15 删除；对象存储/异地机待建（见 §8） |
| 现有备份 | 每日 03:00 `pg_dump` custom（留 7）；每小时 `backup-hourly.sh`（留 24） | 均为**逻辑备份**，不能做时间点恢复 |
| 应用连接 | `topems_app` 经 `127.0.0.1:5432`（TCP 口令）；各模块本地 socket 空闲连接 | 未实际运行 pgbouncer（模板中的 6432 未启用） |

逻辑备份能防“误删/误更新/逻辑损坏”，但 RPO 取决于备份频率（小时级仍可能丢最多 1 小时），且无法恢复到“某个精确时间点”。WAL 归档 + 物理基础备份提供 PITR，二者互补，不互相替代。

> 术语：本方案中的 QNAP/TC 是**异机副本**（不同物理磁盘/设备，但同机房同网段），能防单机磁盘/整机故障；**异地**指不同场地/机房，能防机房级灾难。当前没有异地副本，验收清单不得把“QNAP 上出现 WAL”解读为灾难恢复已就绪。

## 2. 目标与数据流

- **RPO**：WAL 持续归档，理论可恢复到归档覆盖范围内的任意时间点（实际取决于最近一次基础备份）。
- **RTO**：恢复为“还原基础备份 + 重放 WAL”，耗时取决于数据量与异机带宽；需在隔离实例演练后给出实测值。
- **数据流**：

```
PG 产生 WAL
  └─ archive_command → 本地暂存 /Users/xingzhai/topems/pg-wal-archive（原子落盘）
        └─ 每 15 分钟 rsync → QNAP /Users/xingzhai/mnt/qnap/topems-pg-wal（异机，只增不删）
每周日 04:30 pg_basebackup → /Users/xingzhai/mnt/TC/topems-basebackups（TC SMB；pg_verifybackup 校验 + .verified 标记）
```

- 本地暂存仅保留 3 天（**仅在异机同步成功后**清理）；异机 WAL 暂不自动删除（v1 保守策略，待观测增长后再定保留期）。
- 基础备份**目标**保留 8 份（约 8 周），但实际份数由磁盘容量动态收敛（有效 KEEP，见 §4.4），且只轮转已通过校验（带 `.verified`）的备份；`--prune` 会在新备份**之前**先回收最老的已验证份腾空间，至少保留最新一份旧备份。**异机 WAL 保留期必须 ≥ 最老基础备份所需 WAL 跨度**；在未实现“按最老基础备份 LSN 清理 WAL”前，异机 WAL 不自动删除，避免误删导致老备份不可恢复。

## 3. 前置条件与窗口

1. 低峰窗口（建议业务低峰，PG 重启通常秒级，应用连接池会自动重连；重启前确认无长事务/迁移在跑）。
2. QNAP 挂载稳定且可写（历史上 QNAP 账号/URL 编码有过问题，挂载走钥匙串，见 `scripts/ops/qnap-mount.sh`）。若 QNAP 不可用，用 `TOPEMS_WAL_OFFSITE_DIR=/Users/xingzhai/mnt/TC/topems-pg-wal` 切到 TC；脚本会在目标未真正挂载时拒绝同步（见 §4.3）。
3. 已备份当前配置（路径以 `SHOW config_file` 实测为准，不要猜 `/opt/homebrew/etc`）：
   ```bash
   CFG="$(psql -h /tmp -U xingzhai -d postgres -Atc 'SHOW config_file;')"
   echo "config_file=$CFG"
   cp "$CFG" "/Users/xingzhai/topems/pg-wal-archive/postgresql.conf.bak-$(date +%Y%m%d-%H%M%S)"
   ```
4. 脚本已在仓库：`scripts/ops/pg-wal-archive-command.sh`、`scripts/ops/pg-wal-offsite-sync.sh`、`scripts/ops/pg-basebackup.sh`。

## 4. 实施步骤（按顺序）

### 4.1 开启 WAL 归档（需重启 PG）

```bash
# 1) 脚本可执行
chmod +x /Users/xingzhai/TOPEMS/scripts/ops/pg-wal-archive-command.sh

# 2) 用 ALTER SYSTEM 写入 postgresql.auto.conf（自动落在数据目录，不猜配置文件路径）
psql -h /tmp -U xingzhai -d postgres -v ON_ERROR_STOP=1 <<'SQL'
ALTER SYSTEM SET archive_mode = on;
ALTER SYSTEM SET archive_command = '/Users/xingzhai/TOPEMS/scripts/ops/pg-wal-archive-command.sh %p %f';
ALTER SYSTEM SET archive_timeout = 300;
SQL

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

> 回滚配置用 `ALTER SYSTEM RESET archive_mode;`（其余两项同理）后重启；不要直接手改可能不存在的 `postgresql.conf`。

### 4.2 首次物理基础备份（归档开启后再做）

> 必须在 `archive_mode=on` 之后做第一次基础备份，否则该备份没有配套 WAL，无法用于 PITR。

```bash
# 先做环境/磁盘/PG 可达/容量/可写检查（不实际备份）。
# 任一条件不满足时 exit 非 0，可直接作为上线预检门禁。
/Users/xingzhai/TOPEMS/scripts/ops/pg-basebackup.sh --check

# 首次备份（不清理旧份）
/Users/xingzhai/TOPEMS/scripts/ops/pg-basebackup.sh

# 确认产物、校验标记与日志（过滤掉 *.FAILED 失败现场，避免 head -1 选到半成品）
BASE=/Users/xingzhai/mnt/TC/topems-basebackups
ls -1dt "$BASE"/topems_prod-base-* 2>/dev/null \
  | grep -v '\.FAILED$' | head -1
ls -1 "$BASE"/topems_prod-base-*/.verified   # 存在即校验通过
tail -20 "$BASE/basebackup.log"
```

脚本内部使用本地 socket peer 超管 `xingzhai`，`pg_basebackup -Fp -Xs` 流式拉取 WAL，完成后自动 `pg_verifybackup`，通过才写 `.verified`。备份或校验失败时，目录会被改名为 `*.FAILED` 保留现场并以非零退出；`--prune` 只轮转带 `.verified` 的目录，失败目录永不自动删除（仅告警计数），避免半成品凭最新时间戳占掉 KEEP 名额、把最老的好备份删掉。选“最新备份”做恢复/核对时，一律先 `grep -v '\.FAILED$'`，不要直接对 `topems_prod-base-*` 取 `head -1`。

### 4.3 异机 WAL 同步与定时任务

```bash
# 预检 QNAP 挂载/可写（未挂载、落在本机盘、不可写时均 exit 非 0）。
# 只读探测：结果写独立的 offsite.check.state，并在 stdout 打印最近一次同步态 last_sync_state；
# 不会把运维态 offsite.state 里的 rsync 失败/僵死 FAILED 洗成 OK。
/Users/xingzhai/TOPEMS/scripts/ops/pg-wal-offsite-sync.sh --check

# 手动同步一次
/Users/xingzhai/TOPEMS/scripts/ops/pg-wal-offsite-sync.sh

# 安装 launchd（每 15 分钟）
mkdir -p /Users/xingzhai/topems/pg-wal-archive   # launchd 不会替你建 StandardOutPath 的父目录
cp /Users/xingzhai/TOPEMS/ops/launchd/com.topems.pg-wal-offsite.plist ~/Library/LaunchAgents/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.pg-wal-offsite.plist
launchctl print gui/$(id -u)/com.topems.pg-wal-offsite | grep -E 'state|pid'
```

每周基础备份（周日 04:30，`--prune`；目标保留 8 份，实际按容量动态收敛，见 §4.4）：

```bash
# 1) 确认 TC 已挂载（tc-mount 每 5 分钟自愈；未挂载时脚本拒绝备份、不写系统盘）
ls -d /Users/xingzhai/mnt/TC >/dev/null || { echo "TC 未挂载，先执行 scripts/ops/tc-mount.sh"; exit 1; }
# 2) launchd stdout/stderr 父目录（本地盘；TC 上的数据目录由脚本挂载校验通过后自建）
mkdir -p /Users/xingzhai/topems/logs
cp /Users/xingzhai/TOPEMS/ops/launchd/com.topems.pg-basebackup.plist ~/Library/LaunchAgents/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.pg-basebackup.plist
```

> plist 通过 `TOPEMS_BASEBACKUP_DIR=/Users/xingzhai/mnt/TC/topems-basebackups` 显式指定目标；脚本自身详细日志在 `$BASE_DIR/basebackup.log`（TC），launchd 的 stdout/stderr 在 `/Users/xingzhai/topems/logs/pg-basebackup.launchd.{out,err}.log`（本地盘，保证 TC 未挂载时 launchd 仍能启动并记录失败）。若要临时改回本地盘演练，需同时设 `TOPEMS_BASEBACKUP_ALLOW_LOCAL=1`（仅对 `~/mnt`、`/Volumes` 下路径的挂载守卫生效；`/tmp`、`~/topems` 等本地路径本就不校验）。

> **状态文件分工**：`pg-wal-archive/offsite.state` 是运维态，只在真实同步成功时写 `OK`、同步/预检失败时写 `FAILED`；`--check` 是只读环境探测，结果写独立的 `offsite.check.state` 并在 stdout 回显 `last_sync_state`，**不会**把上一轮 rsync 失败/僵死留下的 `FAILED` 覆盖成 `OK`。
>
> **挂载真伪校验**：脚本通过设备号（`st_dev`）比对证明目标位于独立挂载卷，且对 `stat`/`df`/写探测统一加 6–10 秒超时（SMB 硬挂载僵死时不会无限阻塞 launchd）。失败原因分两类写入 `pg-wal-archive/offsite.state`（`status=FAILED`）：
> - `offsite-not-mounted`：SMB 未挂载，`/Users/xingzhai/mnt/qnap` 只是本机盘上的普通目录（设备号相同）；
> - `offsite-stalled`：挂载点无响应/探测超时（网络中断、SMB 僵死），与“根本没挂”分开告警，便于区分“需重新挂载”与“需恢复网络/服务”。
>
> 两种情况都非零退出，**不会**在本机盘创建假的 `topems-pg-wal` 目录，也不会 rsync；本地 WAL 仅在同步成功后才清理。若 QNAP 不是开机自动挂载，需先配置稳定自动挂载（或改用 TC），否则每 15 分钟记录一次 FAILED（launchd 非零退出）——这是预期的可见告警，不是“静默跳过”。
>
> 本地 WAL 积压超过 `TOPEMS_WAL_BACKLOG_MAX_FILES`（默认 5000 段）或 `TOPEMS_WAL_BACKLOG_MAX_GB`（默认 50GiB）时只发 `WARN`，并在 `--check` 输出的 `wal_files/wal_size/backlog` 字段体现；它不改变同步成败，只提示“异机长期不可用、本地暂存在增长”，需人工扩容或恢复挂载。rsync 同步时排除本地 `offsite-sync.log`、`offsite.state`、`offsite.check.state`、`.sync.lock/`、`*.tmp.*`，这些运维文件不会复制到异机。

### 4.4 保留策略与容量账

- 本地 WAL 暂存：同步成功后清理 3 天前的段（脚本按严格的 24 位十六进制段名/`.backup`/`.history` 判据清理）。
- 异机 WAL：v1 只增不删；观测 2–4 周 WAL 增长后，再实现“按最老保留基础备份的起始 LSN 清理”。
- 基础备份：**目标**保留 8 份（`TOPEMS_BASEBACKUP_KEEP` 可调），但实际保留数由磁盘容量决定。脚本预检按 `单份估算 = 数据量×1.2+2GiB（且不低于 `TOPEMS_BASEBACKUP_MIN_FREE_GB`，默认 20GiB）`、`容量上限 = 总盘 − 保留余量 − 非备份占用` 算出可容纳份数，取 `有效 KEEP = min(KEEP, 容量上限)` 写入日志；`--check` 会打印 `keep_target` 与 `effective_keep`。
- `--prune` 的删除时机是**备份之前**：若当前可用空间不足一份，先从最老的已验证份开始回收，直到够放新备份或到达保留安全下限 `TOPEMS_BASEBACKUP_MIN_KEEP`（默认 **2** 份）；到达下限仍放不下时**本轮放弃并告警**，不把恢复点压成单点（确需恢复旧的“只留最新一份”可设 `MIN_KEEP=1`）。新备份校验通过后，再按 `max(EFFECTIVE_KEEP, MIN_KEEP)` 轮转。这样不会出现“先备份、发现放不下、整轮 SKIP 且旧份也没回收”的死循环。`*.FAILED` 目录永不自动删除；其数量达到 `TOPEMS_BASEBACKUP_FAILED_MAX`（默认 5）或最老目录超过 `TOPEMS_BASEBACKUP_FAILED_AGE_DAYS`（默认 7 天）时，日志/`--check` 升 `ALERT`。
- **目标卷容量**：默认 `BASE_DIR=/Users/xingzhai/mnt/TC/topems-basebackups`（TC SMB，930Gi、2026-12-16 实测可用约 426Gi），按当前数据量 8 份（约 8 周）可容纳；脚本仍会按上面的公式动态收敛，数据量增长到放不下时自动降 KEEP 并在日志/`--check` 中体现，这是容量保护而非 bug。
- **若改回系统盘**：`/Users/xingzhai/topems/basebackups` 所在系统盘约 228GiB、可用约 68GiB，单份超过约 7GiB 时 8 份无法同时容纳，有效 KEEP 会降到 1–3 份；此时应下调 `TOPEMS_BASEBACKUP_KEEP`/`MIN_FREE_GB` 或继续使用 TC。注意 `~/mnt`、`/Volumes` 下的路径有挂载守卫：TC 未挂载时脚本直接失败，不会在系统盘挂载点目录里写“假备份”；本地演练可用 `TOPEMS_BASEBACKUP_ALLOW_LOCAL=1` 关闭该守卫。
- **TC 是同场地 SMB 异机副本，不是异地容灾**：网络/整机/机房事件下与生产同网段，仍需按 §8 建真正异地副本；SMB 僵死时备份会因挂载探测超时/写失败而非零退出并保留现场，不会静默成功。
- 逻辑备份（每日/每小时）：PITR 验证通过后，可评估停用小时级任务（`launchctl bootout ... com.topems.backup-hourly`），但**每日逻辑备份建议保留**，作为快速误删恢复与跨版本迁移的兜底。

**容量上限（必须实测，不能只凭定性描述）**：`archive_timeout=300` 且持续有写活动时，约每 5 分钟切一个 16MB 段，上限约 4.5 GiB/天、1.6 TiB/年；QNAP 5.1 TiB 按此上限约 3 年填满（实际取决于写入量与段大小）。在确定异机保留期前：

1. 记录基线 `select archived_count from pg_stat_archiver;`，7 天后取差值除以 7 得到日均归档段数；
2. 同时记录 `df -h /Users/xingzhai/mnt/qnap` 与 `du -sh /Users/xingzhai/mnt/qnap/topems-pg-wal`；
3. 据此设定异机保留天数/容量告警阈值，并在 §8 记录最终保留策略。

## 5. 恢复演练（必须先在隔离实例验证）

**严禁直接覆盖在线数据目录。** 每次演练使用独立端口（5433）、独立目录，且演练目录放在**独立卷**（不要放在与生产库同一块、仅剩约 68 GiB 的系统盘）；若只能放本机，先确认可用空间 ≥ 基础备份大小的 2 倍，否则中止。

**恢复前必须逐项确认（hbtykj 建议）：**

1. **异机 WAL 可用**：QNAP/TC 已挂载（`pg-wal-offsite-sync.sh --check` 退出 0），且本地 `offsite.state=OK`；若为 `FAILED`（`offsite-not-mounted`/`offsite-stalled`/`rsync-failed`），先排除故障并确认目标时间点所需 WAL 段已在异机，不能假设归档完整。
2. **备份可信**：选中的基础备份目录有 `.verified`、名字不含 `.FAILED`（见下方选备份命令）。
3. **WAL 覆盖目标时间**：目标时间必须落在“基础备份起点之后、最后一个已归档 WAL 段之前”。先在本地 `pg-wal-archive` 与异机目录核对该时间点前后的段（`pg_wal` 段名按时间线/LSN 递增）；缺段则 PITR 只能恢复到最后一个完整一致点，需明确告知业务方。
4. **RTO 估算**：恢复耗时 ≈ 基础备份拷贝/解包时间 + 所需 WAL 段逐段 rsync/重放时间。按“缺失段数 × 单段大小（默认 16MiB）÷ 实测异机吞吐”估算网络部分；首次演练记录实际 RTO 并回填本节，作为后续容量/带宽与告警阈值依据。

> **`-Xs` 流式备份校验待实测**：脚本用 `pg_basebackup -Fp -Xs` 流式拉 WAL，备份后自动 `pg_verifybackup`。该组合在当前 PG18 隔离实例上的完整校验输出尚未留存；首次真实演练必须把 `pg_verifybackup` 输出贴入演练记录，确认无 `WAL`/`manifest` 报错后，才能在验收清单勾选“校验通过”。

```bash
# 选最新“已验证”备份：必须排除 *.FAILED（失败现场时间戳可能最新，但不可用于恢复）
BASE=/Users/xingzhai/mnt/TC/topems-basebackups
TS=$(ls -1dt "$BASE"/topems_prod-base-* 2>/dev/null \
  | grep -v '\.FAILED$' | head -1)
[[ -f "$TS/.verified" ]] || { echo "最新备份缺少 .verified，拒绝用于恢复: $TS" >&2; exit 1; }
# 演练目录放独立卷 TC（不要放仅剩约 68GiB 的系统盘）；可用 PITR_TEST_DIR 覆盖
TEST="${PITR_TEST_DIR:-/Users/xingzhai/mnt/TC/pitr-restore-test}"
rm -rf "$TEST"; mkdir -p "$TEST"
cp -a "$TS/." "$TEST/"   # -a 保留属性，且能复制 dotfile；不要用 cp -R "$TS/"*（会漏隐藏文件）

# 恢复目标时间：
#   - 冒烟演练：取该备份最近 checkpoint 时间（见下），验证可启动即可；
#   - 真实“回到误操作前”：显式设为误操作发生前、且在备份 WAL 覆盖范围内的时间点。
CKPT="$(pg_controldata "$TS" | sed -n 's/^Latest checkpoint time:[[:space:]]*//p')"
echo "checkpoint=$CKPT"
TARGET="${RECOVERY_TARGET_TIME:-$CKPT}"

# 配置恢复：优先本地 WAL，缺失时从异机 QNAP 拉取（rsync 带超时，避免 SMB 挂死时无限等待）
cat > "$TEST/postgresql.auto.conf" <<EOF
restore_command = 'test -f /Users/xingzhai/topems/pg-wal-archive/%f && cp /Users/xingzhai/topems/pg-wal-archive/%f %p || rsync -a --timeout=180 /Users/xingzhai/mnt/qnap/topems-pg-wal/%f %p'
recovery_target_time = '$TARGET'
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
- [ ] 首次基础备份 `pg_verifybackup` 通过、目录内有 `.verified`，产物在 TC `topems-basebackups/`（`--check` 显示 `effective_keep` 与目标卷）。
- [ ] QNAP 异机目录出现 WAL 段，`offsite-sync.log` 为 OK，`offsite.state=OK`；拔盘/卸载演练时状态为 `offsite-not-mounted`（或僵死时 `offsite-stalled`）且本机不产生假目录。
- [ ] 两个 launchd 任务已加载且下次触发时间正确（`launchctl print gui/$(id -u)/com.topems.pg-wal-offsite`）。
- [ ] 隔离实例 PITR 演练成功并记录 RTO（含目标时间是如何确定的）。
- [ ] 每日逻辑备份与小时备份仍正常（过渡期不急于停用）。
- [ ] 监控告警覆盖：归档失败、WAL 堆积、磁盘水位、异机挂载 FAILED、基础备份失败/`*.FAILED` 残留（见 Q-9 告警渠道）。

## 7. 风险与回滚

- **归档失败导致 WAL 堆积**：`archive_command` 失败时 PG 会把该段记为**未归档**、保留在 `pg_wal` 并持续重试，不会在 checkpoint 后回收，可能写满磁盘。监控 `pg_stat_archiver.failed_count` 与磁盘；紧急时若要“停止归档动作”，应让命令**失败**（例如临时改成 `/bin/false`，或 `ALTER SYSTEM SET archive_mode=off` 后重启），WAL 会堆积在 `pg_wal`，由 `max_wal_size` 与磁盘水位兜底，修复后恢复。**切勿改成 `/bin/true`**：它返回成功，PG 会认定该段已归档并在 checkpoint 后回收/删除它，形成 PITR 空洞（缺失 WAL 段无法重放，且无法事后补回）。
- **archive_command 健壮性**：源 WAL 不存在会单独报 `source missing`（不再误报成内容冲突）；`sync` 失败会在 PG 日志留一行警告。归档命令本身不删任何文件。
- **`sync` 的代价**：脚本里的无参 `sync` 会把整机脏页刷盘（macOS 的 `sync` 不接受文件参数，且会连带刷 SMB 挂载卷）。QNAP 挂载/网络抖动时，每次归档都可能被全局刷盘拖慢，表现为 `pg_stat_archiver` 积压。若实测归档延迟明显，应在低峰窗口评估改用文件级落盘（如 Python `os.fsync`/`fcntl F_FULLFSYNC` 只刷目标文件），改动前先在隔离实例验证原子性与崩溃一致性，不要直接删掉 `sync`。
- **回滚到无归档状态**：
  ```bash
  psql -h /tmp -U xingzhai -d postgres -c "ALTER SYSTEM RESET archive_mode;" \
    -c "ALTER SYSTEM RESET archive_command;" -c "ALTER SYSTEM RESET archive_timeout;"
  brew services restart postgresql@18
  # 已归档的 WAL 与基础备份文件保留，不影响在线库
  ```
- **基础备份占用空间**：脚本预检按数据量估算单份需求（默认硬下限 20 GiB）并算出容量允许的有效 KEEP；`--prune` 会在备份前先回收最老已验证份，且至少保留 `MIN_KEEP`（默认 2）份，到达下限仍不足时非零退出、不删既有好备份；失败目录改名 `*.FAILED` 保留、不参与轮转，超数量/超龄升 ALERT。默认目标为 TC（约 426Gi 可用）；若显式改回系统盘导致放不下 8 份，有效 KEEP 会自动下调（见 §4.4）。TC 未挂载时挂载守卫直接失败，不会在系统盘写假备份。
- **QNAP 凭据/挂载**：历史上 QNAP 账号密码与 URL 编码有问题；挂载走钥匙串（`qnap-mount.sh`），上线前必须用 `--check` 验证为独立挂载卷且可写，失败则切 TC。

## 8. 待决策（不阻塞脚本准备）

- **真正的异地副本**：当前 QNAP/TC 都在同一场地，机房级事件（火灾/盗窃/断网）会同时丢失。需另建异地目标（air 离线仓、对象存储、异地机），并把“异地 WAL/备份”纳入验收；在此之前只能声称“异机冗余”。
- 异机 WAL 保留期与“按最老基础备份 LSN 清理”的自动策略（需先完成 §4.4 的 7 天增速实测）。
- 是否把 PITR 恢复演练纳入月度巡检与 CI/运维看板。
- 告警渠道（Q-9）确定后，把归档失败、异机挂载 FAILED、备份失败/`*.FAILED` 接入通知。
