# 备份可靠性落地与磁盘告急处置（2026-12-01）

> 取代此前"外接盘做 Time Machine"的备份设想：本机 macOS 27 已无 AFP 客户端，Time Machine 走 TC 不成立。现方案为 **restic 双仓**。

## 1. 备份架构（已运行）

```
xingzhai 03:00 pg_dump → backups/
        03:40 restic 主仓   → TC 192.168.110.200:/Volumes/TC/backup-topems/restic
        03:40 restic 第二仓 → QNAP 192.168.110.41:home/TOPEMS-BACKUP/restic（SMB，优先）
                            └─ air 100.77.157.1:/Users/air/TOPEMS-BACKUP/restic（sftp/Tailscale，QNAP 失败时兜底）
```

备份集：`backups`、`.secrets`、`ops`、`scripts/ops`、`~/Library/LaunchAgents`、`/opt/homebrew/etc/nginx`、`~/.cloudflared`；周日额外 `git bundle --all`。

保留：TC 14 日 / 8 周 / 6 月；QNAP、air 第二仓均 7 日 / 4 周 / 3 月。

> 2026-12-15 起第二仓优先 QNAP（局域网独立设备，不依赖 Tailscale/air 开机）；air 仅在 QNAP 未成功时尝试，避免重复搬运整库。详见 §9。

## 2. launchd 任务

| Label | 周期 | 作用 |
|---|---|---|
| `com.topems.restic` | 每日 03:40 | 双仓备份 + forget/prune |
| `com.topems.restic-check` | 每周日 04:30 | `restic check --read-data-subset=10%` |
| `com.topems.health` | 每 30 分钟 | 统一门禁，FAIL 桌面通知 |
| `com.topems.disk-guard` | 每小时 | 磁盘 < 12% 且无编译时跑 `clean_target.sh --auto` |
| `com.topems.tc-mount` | 开机 + 5 分钟 | TC 掉线自动重挂 |
| `com.topems.qnap-mount` | 开机 + 5 分钟 | QNAP home 共享掉线自动重挂（状态 `ops/qnap-mount.state`，实际挂载点 `ops/qnap-mount.root`） |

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
| 第二存储（已接入） | QNAP `hbtykj`（192.168.110.41） | 局域网第二仓 `home/TOPEMS-BACKUP/restic`（SMB，优先于 air）；私有 home 共享 | 暂用共享账号 `share`，QTS 侧最小权限专用账号/独立共享仍建议后续加固（见 §9） |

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

1. ~~**QNAP `hbtykj`（192.168.110.41）未接入**~~ → **2026-12-15 已作为第二仓接入**（见 §9）。遗留加固：当前用共享账号 `share` 挂私有 `home`，建议在 QTS 新建专用账号 + 独立 `TOPEMS-BACKUP` 共享并收紧 ACL；`scripts/ops/reliability/qnap-probe.sh` 仍可用于新账号/新共享的容量与写权限判定。
2. **告警只有桌面通知**：需 `.secrets/ops-alert.env` 填飞书 Webhook，否则人不在机器前收不到。
3. ~~restic 密码须离线副本~~ → **已落**（air，见 §6）；仍建议存一份到密码管理器。
4. TC 既有 501G 资料仍是单盘单点；QNAP 虽为独立设备，但与 TC 同处 `192.168.110.0/24` 同一物理场地，火灾/盗窃/勒索/断电等场地级故障会同时摧毁两份。仍需 4TB 离线盘（定期异地轮换）或加密云冷备，满足 3-2-1 中的“异地”一份。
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

## 9. 2026-12-15 更新：QNAP 接入为优先第二仓

背景：air 第二仓因本机公钥未被 Air 授权（`Permission denied (publickey)`）长期 OFFLINE，`ops/backup-state.json` 持续 degraded；QNAP `hbtykj`（192.168.110.41，SMB 445）局域网可达，遂接入替代。

- **账号/共享**：用现有账号 `share` 挂载私有 `home` 共享（约 5.1Ti 可用），仓库 `TOPEMS-BACKUP/restic`。未使用全公司可见的「图宇共享网盘」。
- **凭据（2026-12-16 生产实测后定稿，取代 12-15 “一律钥匙串”口径）**：launchd 主路径使用 `.secrets/qnap.env`（600、gitignore）中的 `QNAP_PASS`，脚本 URL 编码后以 `mount_smbfs //share:<enc>@192.168.110.41/home` 挂载；该方式在生产长期稳定，`QNAP_PASS` 需保留，**不要**在导入钥匙串后删除。`QNAP_CREDENTIAL_MODE` 控制凭据顺序：`auto`（默认，有 `QNAP_PASS` 走 URL、无口令走钥匙串）、`url`（仅 URL，缺口令即失败）、`keychain`（先 `mount_smbfs -N`，失败且有口令时自动回退 URL，避免备份盘掉线）。
  - **钥匙串是可选增强，不是唯一来源**：2026-12-16 在本机实测，即便用 Finder `⌘K` 交互连接并勾选“在我的钥匙串中记住此密码”（系统写入条目 `path=home`、无前导 `/`、port=0），并对 `/sbin/mount_smbfs`、`/usr/bin/security` 补 `-T` ACL，无头/launchd 会话里 `mount_smbfs -N` 仍返回 `Authentication error (rc77)`；`security find-internet-password -w` 读取还可能因登录钥匙串授权而阻塞。若要尝试让 `-N` 可用，需在交互终端执行 `security set-key-partition-list -S apple-tool:,apple: -s ~/Library/Keychains/login.keychain-db`（输入 Mac 登录密码），再 `launchctl kickstart -k gui/$(id -u)/com.topems.qnap-mount` 验证；仍失败则保持 URL 主路径。
  - **`--install-keychain`（可选）**：从 `QNAP_PASS` 写入 SMB internet password，`-p "$SHARE"` 对齐 Finder 条目；默认 `-U` 原地更新、不删除旧条目，`--rebuild` 才删除该 share 路径条目，`--with-netauth` 额外授权 NetAuthSysAgent（需交互；`security_authtrampoline` 因 setuid 不能作为 `-T` 目标）。`security find-internet-password` 预检因进程是 `security` 自身而天然放行，**不能**证明 `mount_smbfs` 可取用；最终以 `ops/qnap-mount.state` 的 `mounted` 与挂载点可写探测为准。导入结果单独落 `ops/qnap-keychain.state`（`installed` / `keychain-install-failed`），不写挂载状态文件——否则一次失败的导入会把正常的 `mounted` 覆盖掉。
  - **argv 窗口（hbtykj 建议 1）**：URL 口令与 `-w "$QNAP_PASS"` 都会在对应进程 argv 短暂可见（`ps`/spindump）。URL 是 launchd 无人值守的既定取舍（env 文件 600、不入库、日志不回显完整 URL）；一次性导入钥匙串时请在备份窗口外执行，结束后用 `ps aux | grep -F "$QNAP_PASS"` 确认无残留。口令的 URL 编码改走 stdin（`printf | python3 -c ...`），不再出现在 `python3` 的 argv 里；`security add-internet-password -w` 仍是 argv（该命令无 stdin 传值方式），窗口限于一次本地写入。
- **自动挂载**：`scripts/ops/qnap-mount.sh` + `com.topems.qnap-mount`（开机 + 300s，plist 已入库 `ops/launchd/`），复用 tc-mount 的 ping 可达性、限时探测、死挂载强卸、备用挂载点；新增 `mkdir` 原子单实例锁（带 5 分钟陈旧回收；macOS 无 `flock`），避免 5 分钟 timer 与后台 `umount` 叠加对同一挂载点双轮操作；状态 `ops/qnap-mount.state`（挂载）、`ops/qnap-keychain.state`（钥匙串导入），实际挂载点 `ops/qnap-mount.root`。`--install-keychain`/`--help` 在取锁之前分发，不会被正在运行的挂载轮次阻塞（hbtykj 建议 2：此前 install 撞锁会静默 `exit 0` 让人误以为导入成功）；挂载轮次撞活锁则记日志后跳过。
- **备份脚本**：`restic-backup.sh` 5b 段改为 QNAP 优先、air 兜底（QNAP 成功即不再重复搬运整库）；`--retry-lock 60s` 仅在 restic ≥0.16 时启用（旧版不识别会让 forget/init 失败且被 `|| true` 吞掉，脚本按版本自动判定；版本串带 `-dev/-rc` 后缀时用正则取数字段，无法解析会显式记 WARN 而非静默禁用，hbtykj 建议 5），QNAP 首次 `init` 同样带锁等待，init/备份失败时把最近错误写入 `backup-state.json` 消息；`backup-state.json` 消息标注实际第二仓 `qnap`/`air`。
  - **仓库可读性探测（hbtykj 建议 3）**：QNAP 仓是否可用改用全版本支持的 `restic cat config`（能证明可解密/可读），不再依赖较新版本才有的 `snapshots --latest 1`，避免旧版 restic 把“不识别 flag”误判成仓库损坏而反复 init。
  - **流式落日志（hbtykj 建议 4）**：`restic backup` 输出经 `tee` 实时追加到日志并写临时文件，SMB 卡死时也能看到中间进度；失败时从临时文件提取关键错误行，不再等整轮结束才一次性缓冲。
- **门禁**：`health-gate.sh` 第 4 节新增 QNAP 快照时效（26h）检查；仅当 QNAP 不新鲜/不可用时才检查 air，避免 QNAP 正常时被 air 离线打扰；「全灭」判定为 TC/QNAP/air 均无 26h 内快照。**异地语义（回应评审阻断）**：TC（192.168.110.200）与 QNAP（192.168.110.41）同在 `192.168.110.0/24`、同一物理场地，QNAP 只是**局域网第二副本，不是异地副本**；air 异地仓已删除，云对象存储/离线盘尚未建立，因此两仓都新鲜时门禁也持续 WARN「同场地、非异地」，避免 PASS 掩盖场地级全损风险。
  - **异地状态落盘（hbtykj 建议 6）**：`ops/state.json` 新增 `offsite` 字段（`unknown`/`local-only`/`air`/`none`），供巡检与看板消费，避免“仅日志 WARN”；当前 WARN 仍不改变退出码（0=通过含 WARN）。“连续 N 天无异地即升级通知/FAIL”需先定 N 天阈值与告警渠道（Q-9），暂不擅自改门禁级别。
  - **网段为人工声明（hbtykj 建议 7）**：`SITE_CIDR=192.168.110.0/24` 是人工填写的场地拓扑常量，脚本未从 mount/smbutil/ARP 实时推导；拓扑变更须同步更新或用 `BACKUP_SITE_CIDR` 覆盖。
- **首备验证**：2026-12-15 15:13 主仓快照 `a187e131`、QNAP 首快照（900M 压缩去重），`backup-state.json=ok 双仓成功（qnap）`；QNAP `restic check --read-data-subset=10%` 无错误；门禁 PASS。
- **同类隐患复扫**：新写的 `qnap-mount.sh` 两处 `$MP，` 与历史 `scripts/ci/sync-mirror-pr-refs.sh` 一处 `$state，` 已补花括号，全仓 `scripts/**/*.sh` 复扫 0 残留。

air 空间回收（2026-12-15 晚）：air 数据卷本就有 241G 可用（460G/已用 190G），并非容量告急。经确认后：① 删除 `~/cargo-target`（13G，9 天未用的 Rust 缓存，可再生）；② 删除 air 备份仓 `~/TOPEMS-BACKUP/restic`（1.5G，12 快照，QNAP 已接管）；③ 用 `worktree-reaper.sh --idle-hours 24` 回收 39 个空闲 PR/评审 worktree，保留 30 个 24h 内有改动的（b*/rb* 等）。合计可用 241G→262G。两个脏 worktree（wt-base、wtmirror）的改动已在 air 本地提交到 `salvage/wt-base-20261215`、`salvage/wtmirror-20261215`，**未 push**（air git 身份为 topmap163，按作者策略需经 topems-push-as-author 推送）。`restic-backup.sh`/`health-gate.sh` 已识别「air 仓已移除」，QNAP 正常时不再尝试 air。

遗留：

1. ~~air 公钥授权未修~~ → 2026-12-15 晚已将 `id_ed25519_paulwy_macmini.pub` 装入 air `authorized_keys`，免密恢复。air 备份仓已于 2026-12-15 为腾空间删除，仅在 QNAP 故障且在 air 重新建仓后才会作为兜底。**注意：QNAP 与 TC 同处一个局域网/物理场地，不构成异地副本；真正的异地（离线盘或加密云对象存储）仍未建立，见 §7 第 4 条。**
2. QNAP 侧建议建专用账号 + 独立 `TOPEMS-BACKUP` 共享并收紧 ACL；当前 `share` 为共享账号，`home` 虽私有但仍在同一 NAS 管理员域内。
3. 本次改动经 PR #1815（分支 `ops/qnap-offsite-backup-20261215`）评审合入，不自行 approve/merge；具体提交以 PR 最新 head 为准。
