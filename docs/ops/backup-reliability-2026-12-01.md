# 备份可靠性落地与磁盘告急处置（2026-12-01）

> 取代此前"外接盘做 Time Machine"的备份设想：本机 macOS 27 已无 AFP 客户端，Time Machine 走 TC 不成立。现方案为 **restic 双仓**。

## 1. 备份架构（已运行）

```
xingzhai 03:00 pg_dump → backups/
        03:40 restic 主仓 → TC 192.168.110.200:/Volumes/TC/backup-topems/restic
        03:40 restic 第二仓 → air 100.77.157.1:/Users/air/TOPEMS-BACKUP/restic（sftp/Tailscale）
```

备份集：`backups`、`.secrets`、`ops`、`scripts/ops`、`~/Library/LaunchAgents`、`/opt/homebrew/etc/nginx`、`~/.cloudflared`；周日额外 `git bundle --all`。

保留：TC 14 日 / 8 周 / 6 月；air 7 日 / 4 周 / 3 月。

## 2. launchd 任务

| Label | 周期 | 作用 |
|---|---|---|
| `com.topems.restic` | 每日 03:40 | 双仓备份 + forget/prune |
| `com.topems.restic-check` | 每周日 04:30 | `restic check --read-data-subset=10%` |
| `com.topems.health` | 每 30 分钟 | 统一门禁，FAIL 桌面通知 |
| `com.topems.disk-guard` | 每小时 | 磁盘 < 12% 且无编译时跑 `clean_target.sh --auto` |
| `com.topems.tc-mount` | 开机 + 5 分钟 | TC 掉线自动重挂 |

已停用：`com.topems.backup-offsite(-verify)`（原 SMB 到 192.168.110.213，长期失败，plist 改名 `.disabled`）。

## 3. 恢复能力实测（2026-12-01）

| 项 | 结果 |
|---|---|
| TC 仓恢复 dump | sha256 与源文件一致（80M） |
| air 仓恢复同一 dump | sha256 一致 |
| launchd 上下文跑备份 | exit 0，快照 `b8b30cd2` |
| DB 恢复演练 `restore-drill.sh` | 835 迁移 / 1381 表 / 7 用户，11s，临时库已删 |

## 4. 磁盘告急（已处置，需持续关注）

11-30 23:47 → 12-01 00:47 门禁连续报警，可用 12% → 10% → 7%。

- 主因：`target` 从 38G 涨到 80G，其中 `debug/incremental` 独 47G；新增 `target-web-smoke` 12G
- 处置：删除上述可再生缓存，**释放 59G**，可用回到 73G（32%）
- 保留：`target/release`、`target/debug/deps`、`bin`、`backups`、`.secrets`、`.git`
- 现 `target` 32.5G，incremental 0

复发风险：debug 构建量本身很大。可选手段（需拍板）：`.cargo/config.toml` 设 `incremental = false`，或 `CARGO_TARGET_DIR` 外置。

## 5. 分工（谁负责什么）

| 角色 | 机器 | 职责 | 不负责 |
|---|---|---|---|
| 生产+开发主机 | xingzhai（192.168.110.61） | pg_dump、跑 restic 双仓、门禁、磁盘自愈、**唯一写入方** | 不做自身离线副本 |
| 部署/离线副本机 | air（Tailscale 100.77.157.1） | 存放第二仓 + 密码副本；离线时只告警不阻断 | 不承载生产、不反向同步 |
| 近线存储 | Time Capsule `Apple`（192.168.110.200） | 主仓 `/Volumes/TC/backup-topems/restic` | 不做 Time Machine（macOS 27 无 AFP） |
| 第二存储（待接入） | QNAP `hbtykj`（192.168.110.41） | 目标：多盘快照主仓，TC 降为副本 | 现无可用账户，暂未参与 |

自动化承担了全部例行动作（备份、校验、巡检、清理），人工只需三件事：
1. 每周看一眼桌面成功通知是否有、门禁是否连续 WARN；
2. 每月确认 `.secrets/restic-pass` 有仓库外的副本（已在 air，见 §6）；
3. 每季度跑一次 `restore-drill.sh` 并记录耗时。

## 6. RPO / RTO 与演练

| 项 | 目标 | 依据 |
|---|---|---|
| RPO（可接受丢多少） | ≤ 24h | dump 每日 03:00，restic 03:40 打包 |
| RTO（多久恢复） | ≤ 1h（DB 单库） | 实测 `restore-drill.sh`：835 迁移 / 1381 表 / 11s；加解压与人工确认约 20 分钟 |
| 全量重建（含配置、密钥、代码） | ≤ 4h | restic 恢复 2.4GiB 快照 + 重装依赖 |

演练日历：每周日 04:30 `restic check --read-data-subset=10%` 自动跑；每季度人工 `restore-drill.sh`。

**密钥副本**：2026-12-01 已把 `restic-pass` 复制到 `air:/Users/air/.topems-secrets/restic-pass`（600，sha256 与本机一致）。代价是 air 上同时有密钥和仓库，air 失守则该仓可被解密——权衡后接受：air 为单用户设备，且比"本机盘坏、密钥跟着没"的风险低一个量级。建议用户再把口令存一份到密码管理器（仓库外）。

## 7. 未闭环

1. **QNAP `hbtykj`（192.168.110.41）未接入**：现有 SMB 账号认证被拒，需新建专用备份账户。探针已备好（`scripts/ops/reliability/qnap-probe.sh` + `.secrets/qnap.env.example`），拿到账号后填 env、跑一条命令即判定"能否当主仓"（会测 ping/445/认证/挂载/写入/剩余容量是否 ≥1TB）。
2. **告警只有桌面通知**：需 `.secrets/ops-alert.env` 填飞书 Webhook，否则人不在机器前收不到。
3. ~~restic 密码须离线副本~~ → **已落**（air，见 §6）；仍建议存一份到密码管理器。
4. TC 既有 501G 资料仍是单盘单点，需 4TB 离线盘或云冷备。
5. **air 空间收紧**：122G → 52G 可用（机器名也从 `airdeMacBook-Air.local` 变成 `Mac.lan`）。第二仓保留 7日/4周/3月约需 15–20G，暂够，但已纳入门禁（<30G WARN）。
6. **今晚 03:40 无人值守首跑**尚未观察（此前只验证过 `kickstart` 手工触发）。门禁的"快照 ≤26h"会兜住失败。

## 8. 本轮新增门禁项（2026-12-01）

| 检查 | 级别 |
|---|---|
| 增量缓存 0 文件 / 有文件 / ≥5G | OK / WARN / FAIL |
| 磁盘可用 ≥25% / <25% / <15% | OK / WARN / FAIL |
| air 可达、密码副本在位、快照 ≤8d、可用 ≥30G | WARN 级（不阻断） |
| FAIL / WARN | 桌面通知；FAIL 且有 Webhook 时同步飞书 |

顺带修掉三处同类隐患：`$VAR` 紧跟中文全角括号会被 bash 当成变量名的一部分（如 `pid=$PID）`），在 `set -u` 下报 unbound variable，且**只出现在报错分支**——平时跑得通、真出事时脚本自己先崩。位置：`tc-mount.sh`、`restic-backup.sh`、`health-gate.sh`，已全部改为 `${VAR}` 并复扫 47 个脚本确认 0 残留。
