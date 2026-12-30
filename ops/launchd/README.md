# ops/launchd — 本机常驻单元

这些 launchd 单元跑在生产机（Mac mini，`xingzhai`）上；`com.topems.release-fastlane` 是**开发机 air** 的发布快车道单元（路径为 `/Users/air/...`），不在 xingzhai 安装。

| 单元 | 机器 | 频率 | 查什么 / 做什么 | 包装脚本 | 产出 |
|------|------|------|----------------|----------|------|
| `com.topems.patrol-migration-drift` | xingzhai | 1800s | 迁移插队 + 状态词表 | `scripts/ci/patrol-launchd-wrapper.sh` | `ops/patrol/` |
| `com.topems.wsl-session-hold-audit` | xingzhai | 1800s | WSL 宿主是否真有常驻客户端会话（跨机保活是否真挂住；判据 age>300s 的 `tail -f /dev/null`） | `scripts/ci/patrol-wsl-hold.sh`（+ `ops/runner/wsl-session-hold.sh`，装在 `~/bin`） | `ops/patrol/wsl-hold.log`、`wsl-hold.state`、`wsl-hold-last-{red,error}.log` |
| `com.topems.ledger-drift-watch` | xingzhai | 3600s | 生产账本 checksum ↔ 仓库字节 | `scripts/ci/ledger-drift-launchd-wrapper.sh` | `ops/ledger/` |
| `com.topems.qnap-mount` | xingzhai | 300s | QNAP SMB 共享断线/死挂载自愈 | `scripts/ops/qnap-mount.sh` | `ops/qnap-mount.{state,log,root}`、`ops/qnap-keychain.state` |
| `com.topems.backup-hourly` | xingzhai | 每小时 :17 | 小时级逻辑 pg_dump（留 24） | `backup-hourly.sh` | `~/topems/backups-hourly/` |
| `com.topems.pg-wal-offsite` | xingzhai | 900s | WAL 增量同步到 QNAP/TC 异机副本 | `scripts/ops/pg-wal-offsite-sync.sh` | `~/topems/pg-wal-archive/`（含 `offsite.state`） |
| `com.topems.pg-basebackup` | xingzhai | 周日 04:30 | 物理基础备份 + `pg_verifybackup`；按可用容量动态保留（目标 8 份，先 prune 再备份）；默认写 TC SMB 卷，未挂载即失败不写系统盘 | `scripts/ops/pg-basebackup.sh` | `~/mnt/TC/topems-basebackups/`（launchd 日志在 `~/topems/logs/`） |
| `com.topems.release-fastlane` | **air** | 300s | 检查 origin/main，有新提交则构建安装 | `scripts/release/fastlane-release.sh --run` | `~/topems-release/` |

> 调度时间以各 plist 的 `StartInterval` / `StartCalendarInterval` 为准；上表为摘要。

## 退出码口径（巡检类单元）

`patrol` / `ledger-drift` 遵守同一套退出码，`ERROR`（读不到）不等于 `RED`（真漂移）：

- `0` 一致 → 只追加日志；从红/错恢复时发一条「已恢复」通知
- `1` DRIFT / RED → 写 `*-last-red.log` + 通知
- `2` 核对不可信 → 写 `*-last-error.log` + 通知（不当成漂移）
- `3` DB-UNREACHABLE → 写 `*-last-error.log` + 通知（不当成漂移）

通知只在**状态变化**时弹一次，不会每小时重复。

备份/同步类单元（`backup-hourly`、`pg-wal-offsite`、`pg-basebackup`）在预检失败（磁盘不足、PG 不可达、异机未挂载等）时**非零退出**并写状态/日志，目的是让 launchd 与后续告警能看到“停了”，而不是静默成功。

## 安装 / 重载

推荐用现代 `bootstrap` / `bootout`（旧的 `load`/`unload` 仍可用但已废弃）：

```bash
# 首次安装：先确保日志/产物父目录存在（launchd 不会替你创建 StandardOutPath 的父目录）
# pg-basebackup 的数据目录在 TC 卷（~/mnt/TC/topems-basebackups），由脚本在挂载校验通过后自建；
# launchd 的 stdout/stderr 放在本地 ~/topems/logs，故这里只需建本地日志目录。
mkdir -p ~/topems/backups-hourly ~/topems/pg-wal-archive ~/topems/logs

cp ops/launchd/com.topems.<unit>.plist ~/Library/LaunchAgents/
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.<unit>.plist

# 重载（改了 plist 或脚本后）
launchctl bootout gui/$(id -u)/com.topems.<unit> 2>/dev/null || true
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.<unit>.plist

launchctl print gui/$(id -u)/com.topems.<unit> | grep -E 'state|pid|last exit code'
```

旧写法等价：

```bash
launchctl unload ~/Library/LaunchAgents/com.topems.<unit>.plist 2>/dev/null
launchctl load   ~/Library/LaunchAgents/com.topems.<unit>.plist
```

手动跑一次（不依赖 launchd）：

```bash
bash scripts/ci/ledger-drift-launchd-wrapper.sh; echo rc=$?
bash scripts/ops/pg-wal-offsite-sync.sh --check; echo rc=$?
# pg-basebackup 默认写 TC（~/mnt/TC），--check 会先校验 TC 已挂载且可写；
# 仅在本机临时演练时可用 TOPEMS_BASEBACKUP_ALLOW_LOCAL=1 或 TOPEMS_BASEBACKUP_DIR 指向本地目录。
bash scripts/ops/pg-basebackup.sh --check; echo rc=$?
```

## QNAP 挂载单元（com.topems.qnap-mount）

QNAP 私有 home 共享（`//share@192.168.110.41/home`）由该单元每 5 分钟自愈挂载。
默认 `auto` 凭据模式：`.secrets/qnap.env`（600、gitignore）有 `QNAP_PASS` 时走
URL 内嵌口令（生产长期验证），无口令时才尝试钥匙串 `-N`；可用
`QNAP_CREDENTIAL_MODE=url|keychain` 覆盖（`keychain` 失败会自动回退 URL）。
plist 内不写口令。首次部署或更换口令时：

```bash
# 1) 配置 .secrets/qnap.env（600）：QNAP_HOST/QNAP_USER/QNAP_SHARE/QNAP_MOUNT/QNAP_PASS
#    QNAP_PASS 是 launchd URL 主路径所需，保留即可，不要在导入钥匙串后删除。

# 2)（可选）把口令导入钥匙串；无头 -N 在本机实测可能 rc77，仅作增强。
#    -T 已授权 /sbin/mount_smbfs；-w 仅在该次进程 argv 短暂可见，建议在无人值守
#    窗口外执行，结束后用 ps aux | grep -F "$QNAP_PASS" 确认无残留。
bash scripts/ops/qnap-mount.sh --install-keychain

# 3) 安装/重载单元
cp ops/launchd/com.topems.qnap-mount.plist ~/Library/LaunchAgents/
launchctl unload ~/Library/LaunchAgents/com.topems.qnap-mount.plist 2>/dev/null
launchctl load  ~/Library/LaunchAgents/com.topems.qnap-mount.plist

# 4) 真实触发一次（不要只在终端手工 mount 验证，那不会经过 launchd 环境）
launchctl kickstart -k gui/$(id -u)/com.topems.qnap-mount
cat ops/qnap-mount.state        # 期望 mounted <挂载点>；mount-failed 需查日志
cat ops/qnap-keychain.state     # 仅 --install-keychain 后更新：installed / keychain-install-failed
tail -n 50 ops/qnap-mount.log
```

> 注意：`security find-internet-password` 预检只证明钥匙串里有条目，不能证明
> `mount_smbfs` 有权读取（预检进程是 `security` 自身，ACL 天然放行）。2026-12-16
> 实测 Finder“记住密码”+补 ACL 后无头 `-N` 仍可能 rc77；因此 URL 口令是默认主路径，
> 钥匙串仅在 `QNAP_CREDENTIAL_MODE=keychain` 且授权完整时作为首选，失败自动回退。

## 数据通道

`ledger-drift-launchd-wrapper.sh` 按优先级三选一，全部只读：

1. `TOPEMS_PROD_LEDGER_JSON=/path/to/prod_ledger.json` — 离线快照，不连库（适合 runner / 断网）
2. `TOPEMS_PROD_SSH_HOST=topems-prod` — 只读 ssh + psql
3. `TOPEMS_AUDIT_DSN`（默认 `dbname=topems_prod`）— 本机直连，与插队巡检同一条

plist 里不写任何口令或 DSN；要换通道改环境变量或 shell profile，不要写进单元文件（`check-launchd-secrets.sh` 会拦）。

## 与发布链的关系

`scripts/release.sh` 打 tag 前也会跑同一次核对（`prod_ledger_preflight`），
所以这里是「日常兜底」，发布时是「硬前置」：漂移（1）和不可信（2）阻断打 tag，不可达（3）只告警。

快照用法（先导出再离线比对）：

```bash
python3 scripts/ci/check-prod-ledger-drift.py --ssh-host topems-prod \
  --emit-ledger scripts/ci/data/prod_ledger.json
python3 scripts/ci/check-prod-ledger-drift.py --ledger-json scripts/ci/data/prod_ledger.json
```
