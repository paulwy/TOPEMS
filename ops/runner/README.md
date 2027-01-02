# ops/runner — 自托管 runner 集群运维脚本

这里的脚本**必须**与机器上实际运行的那份保持一致。机器上 `/home/tykj/bin/` 下的文件
不是权威副本，本目录才是。

## gh-mirror-sync.sh

本地 git 镜像的定时同步器。实际部署在 **7 台** runner 宿主（ws03/04/06/07/08/09/10）的
`/home/tykj/bin/gh-mirror-sync.sh`；ws01 见下方「为什么 ws01 不在部署面」。
由 `/etc/cron.d/topems-gh-mirror` 每 3 分钟以 `tykj` 身份调用。

镜像路径统一 `/home/tykj/gh-mirror/TOPEMS.git`，由
`git daemon --base-path=/home/tykj/gh-mirror --export-all --listen=127.0.0.1 --port=9418`
对外提供，`/usr/bin/git`（topems-git-shim）指向它。

### 它解决的两个历史故障

| 故障 | 现象 | 根因 |
|---|---|---|
| ws03 checkout 卡死 616 秒 | `Frontend Gate` / `OpenAPI AST` steps=0、整 job 616s | 镜像攒到 58 个 pack / 8286 loose，`clone --depth=1` 从 3s 退化到 39s |
| Rust Lint 45 分钟超时 | `timeout-minutes: 45` 被触发、PR 显示 UNSTABLE | 全量 repack 把同宿主 runner 的 IO 打满，clippy 链接阶段被拖死 |

### 三道保护

1. **compact 自愈** — pack 数 > 20 且距上次 compact（成功或失败）超 1 小时，才做一次
   `repack -a -d`。稳态 pack 数 ≤ 20，测试实测 25 pack → 1 pack / 1s。失败也退避：
   否则 `timeout 300` 打断的 repack 会被 3 分钟 cron 每轮重放，占空比 5/6。
2. **与 CI 互斥（忙时让路 + 超期保底）** — compact 前先数宿主上的 `Runner.Worker`。
   只有「有 worker」**且**「load1 > 核数 × 70%」**且**「距上次 compact 不足 12 小时」
   三个条件同时成立，才跳过本轮（写 `compact deferred`，3 分钟后 cron 自然重试）；
   超过 12 小时则无条件做一次（仍走 ionice），否则多 runner 宿主 24 小时都有 job 时
   compact 会被永久饿死（2026-12-22 实测：WSL 常驻 8 个 worker，首版判据一次都没跑到）。
   所以说它是「忙时让路」而不是硬隔离：worker>0 本身不足以让它停手。
3. **最低优先级** — `ionice -c3 nice -n 19`。即使开跑，也不抢 CI 的 IO/CPU。

### 部署

```bash
bash ops/runner/deploy-mirror-sync.sh            # 全部（ws01 打 SKIP，实际 7 台）
bash ops/runner/deploy-mirror-sync.sh ws03 ws09  # 指定主机
```

### ws01 的 WSL 访问口径（2026-12-28 更正）

`docs/ci/lan-mirror.md` 记的是 8 台宿主，而 ws01 一直被打 SKIP。**原先记的「WSL 需要交互
登录会话、ssh 里 wsl.exe 返回拒绝访问」是误判**；真正的原因是 wsl.exe 的路径：

- ws01 装的是**系统级 WSL**（`pool.yaml` 里 `WS01.wsl_path: 'C:\PROGRA~1\WSL\wsl.exe'`）。
  System32 里那个 `wsl.exe` 在 ws01 上执行 `wsl -l -q` 只会返回「没有已安装的分发版」
  （换 `-d Ubuntu` 则是「拒绝访问」），看上去像发行版不存在或权限问题；
- 用系统级路径就正常：`& 'C:\PROGRA~1\WSL\wsl.exe' -l -v` 返回 `* Ubuntu Running 2`，
  `-d Ubuntu -u root -e bash /mnt/c/Temp/xxx.sh` 可直接进 root；
- 实证（2026-12-28）：用该路径在 ws01 上装 `topems-runner-chown.{sh,service,timer}` 并分发
  `/etc/topems/systemd-manifest.tsv`，`systemd-drift.sh --local` 报 `ok=36 drift=0`，
  属主复扫 `TOTAL=0`。

因此连宿主 WSL 的统一姿势是：

```bash
# 通用（ws03/ws07 的发行版名是 Ubuntu-26.04，其余是 Ubuntu）
ssh admin@<ip> "wsl -d <distro> -u root -e bash /mnt/c/Temp/<script>.sh"

# ws01 专用：走系统级 wsl.exe，并用 ps1 把输出落到文件再取回（ssh 回显是 UTF-16/GBK）
# C:\Temp\go.ps1:
#   & 'C:\PROGRA~1\WSL\wsl.exe' -d Ubuntu -u root -e bash /mnt/c/Temp/<script>.sh *>&1 |
#     Out-File -Encoding utf8 C:\Temp\out.txt
ssh admin@192.168.100.101 "powershell -NoProfile -ExecutionPolicy Bypass -File C:\Temp\go.ps1"
scp admin@192.168.100.101:C:/Temp/out.txt .
```

`deploy-mirror-sync.sh` 里 ws01 仍保留 SKIP（该脚本还没改成走系统级路径，未验证），
将来验证通过再摘掉 SKIP 条目即可，无需改循环。

脚本会先 `bash -n` 校验、备份旧版为 `.bak-YYYYmmdd`、`install -o tykj -g tykj`，
最后逐台比对 md5，不一致即非零退出。目录属主为 root 的机器（ws04）会自动走
`sudo -n install`。

### 验证

```bash
# 镜像布局
git -C /home/tykj/gh-mirror/TOPEMS.git count-objects -v | egrep '^(count|packs):'

# 同步与 compact 日志
tail -5 /home/tykj/gh-mirror/sync.log
# 正常:    [..] ok via https://ghfast.top/... <sha>
# compact: [..] compact ok packs=25 -> 1 1s
# 让路:    [..] compact deferred: packs=25 active_workers=3

# clone / 完整 sha 直取耗时（应 < 5s / < 300ms）
git clone -q --depth=1 --no-checkout git://127.0.0.1/TOPEMS.git /tmp/probe
```

### 已知边界

- `uploadpack.allowAnySHA1InWant=true` 必须手工打开一次（daemon 需重启才生效）；
  打开后只能按**完整 40 位 sha** 取对象，短 sha 会走 ref 名解析、必然 `couldn't find remote ref`。
- 脚本不负责重启 daemon。daemon 必须由 `tykj` 启动 —— 用 root 启动会因
  `detected dubious ownership` 拒绝服务（2026-12-22 踩过）。

### systemd 定时器台账（2026-12-25 对齐入库）

运行态 14 条 timer 全部入库，重建宿主时可据此还原。收敛前为 16 条，停用 2 条重复项（见下）。

| timer | 周期 | 脚本 | 职责 | 状态 |
|---|---|---|---|---|
| actions-janitor.timer | 5min | /opt/gh/actions-janitor.sh | 清理 runner `_actions` 残留 + `<target>/*/deps` 下 0 字节编译产物 | 在用（八台全铺） |
| codeload-mirror-guard.timer | 5min | codeload-mirror-guard.sh | 保 nginx，失败则撤 hosts 覆盖退回直连 | 在用 |
| docker-health.timer | 2min | docker-health.sh | 守护 docker daemon | 在用 |
| runner-health.timer | 5min | runner-health.sh | 本机 inactive 单元拉起 + 宿主基线体检 + **Conflict 死循环处置** | **在用（唯一自愈入口）** |
| runner-health-guard.timer | 10min | runner-health-guard.sh | GitHub 侧 online 状态巡检 | 在用 |
| sccache-guard.timer | 1min | sccache-guard.sh | sccache 缓存上限守护 | 在用 |
| tool-perm-guard.timer | 3min | tool-perm-guard.sh | 修工具目录权限（`.completed` EACCES） | 在用 |
| topems-codeload-upstream-refresh.timer | 15min | topems-codeload-upstream-refresh.sh | 刷新镜像上游 refs | 在用 |
| topems-flap-watch.timer | 2min | topems-flap-watch.sh | 记录 GitHub 侧非 online 事件 | 在用（只读观测） |
| topems-label-reconcile.timer | 5min | topems-label-reconcile.sh | 按仓库基线 `docs/ci/runner-inventory.json` **补齐**标签（只加不删，prune 记日志待人工） | 在用 |
| topems-lane-reconcile.timer | 5min | lane-reconcile.sh | 缺 runner 时 `config.sh --replace` 重注册 | **在用（唯一注册入口）** |
| topems-log-archive.timer | 2min | topems-log-archive.sh | 日志归档 | 在用 |
| topems-runner-chown.timer | 5min | topems-runner-chown.sh | 修 runner 目录属主 | 在用 |
| wsl-keepalive-ensure.timer | 60s | （inline） | 保 `wsl-keepalive.service` 存活 | 在用 |

**已删除（2026-12-26：unit 与脚本一并从仓库移除）**

| timer | 原停用原因 |
|---|---|
| topems-runner-sync.timer | 与 `runner-health.sh` 功能完全重复（脚本注释自述「规则与 runner-health.sh v3 一致」），保留 runner-health |
| topems-lane-heal.timer | 与 `lane-reconcile.sh` 重复（后者每台自跑、天然覆盖全池）；且原脚本含明文口令 |

删除依据（逐台复核 8 台，结论一致）：`/etc/systemd/system/` 无这两个 unit、`timers.target.wants/` 无链接、
`/usr/local/bin/` 无同名脚本、`systemctl list-timers --all` 零命中；仓库内除本 README 与
`SYSTEMD-INVENTORY.md` 外无任何引用。留着只会让「仓库有、机器没有」这条噪音长期存在。

### 口令处理（历史记录）

`topems-lane-heal.sh` 曾在入库前把 `sshpass -p <明文>` 改为从 `/etc/topems/ssh-pw`（root:root 600）读取，
失败回落环境变量 `TOPEMS_SSH_PW`。该脚本已于 2026-12-26 随 `topems-lane-heal` 一并删除；
现行 `runner-fleet-check.py` 的 `_load_ssh_pw()` 仍是同口径。

2026-12-29 复核：WS04 `/usr/local/sbin/topems-lane-heal.sh` 是 2026-12-26 删除动作漏掉的本机残留
（无 systemd unit、无 timer、全仓无引用，最后修改 12-25 17:59），已移入
`/root/archive/topems-lane-heal-20261229/` 归档，不入库、不进清单。

### 巡检通道：公钥优先、口令回落（2026-12-29）

`runner-fleet-check.py` 的 pspw 通道（WS01/WS06/WS08/WS09）与 `systemd-drift.sh` 同口径：
先 `ssh -i /home/tykj/.ssh/id_ws_pool`（`BatchMode=yes`、`IdentitiesOnly=yes`），只有
`Permission denied`（rc=255）才回落到 `sshpass`。回落不是兼容老机器，而是「授权面被改坏时
巡检仍能取证」的保险丝；这四台的授权面自 2026-12-29 起都已含 `ws-pool`。
日频口令认证量因此从每台约 190–200 次降到 0，`/etc/topems/ssh-pw` 只留给回落与迁移期。

### 巡检口径三项校正（2026-12-29）

- **sccache 上限**：`runner-fleet-check.py` 的水位判定改为**取该台 `sccache --show-stats` 的
  `Max cache size`**（采集侧 `SCH|` 行第 4 列，`_size_to_mb()` 归一成 MB），`SCCACHE_CAP_BY_HOST`
  只做兜底（WS10 已按拍板记 120G）。此前常量写死 80G，把 WS10 的 31.1G 算成 39%、并持续给出
  「80G→120G」的过期建议。命中率 <95% 的告警文案也改为写「该台当前生效上限」而不是固定数字。
- **`ram_low` 判据（2026-12-30 起改用 WSL 口径）**：`RunnerMonitor/collect.ps1` 只看宿主
  `FreePhysicalMemory < 4GB`，但 WSL2 的 vmmem 会把内存吃成 buff/cache（WS07 实测 host free 2.7GB /
  vmmem 63.9GB / WSL MemAvailable 53GB）。`runner_hw_report.py` 遇 `ram_low` 时补一次 WSL
  `/proc/meminfo` 的 `MemAvailable` 与 `/proc/pressure/memory` 的 PSI，**以 PSI 为主判据**：
  `PSI some avg10 ≥ 5.0` 判真实压力（异常）；`MemAvailable ≥ 8GB`、或（`PSI some avg10 < 1.0`
  且 `MemAvailable ≥ 2GB`）降级为附注；其余判异常。取不到 WSL 读数时用 vmmem 兜底，兜底判据是**两个条件同时成立**——vmmem 占宿主 ≥30% **且**
  `host free + vmmem` 仍过半数（只到 30% 就降级会把真实内存短缺静默成附注）。
  读数按 `WSL_DISTRO` 显式 `-d` 取（WS03/WS07 是 `Ubuntu-26.04`，其余 `Ubuntu`），且当 System32
  `wsl.exe` 回的不是预期内容时自动改用 AppX `C:\Program Files\WSL\wsl.exe`（WS01 非交互会话
  只回本地化报错）。该模块部署位置不变（WS04 `/home/tykj/bin/runner_hw_report.py`）。
- **WS07 命中率按已知接受项**：owner 2026-12-29 拍板 WS07 维持 80G（目录未触顶、根盘余量小、
  升值收益低），因此该台命中率 <95% 只记账为附注（`SCCACHE_HIT_ACCEPTED`），不再作为异常项、
  也不再提「应扩该台上限」。告警文案同时补一句：**改 `sccache-guard.env` 只对之后新起的 server
  生效，运行中的 server 得停一次才会按新上限起**——否则会出现「env 写 120G、show-stats 仍 80 GiB」
  的口径不一致（2026-12-29 WS10 实测：09:42 起的旧 server 一直按 80G 跑，停一次后新 server 为 120 GiB）。

- **`runner-nic-check.sh` 入库 + 钥匙优先（2026-12-29）**：该脚本原只在 WS04 `/home/tykj/bin/`（清单外、无版本），
  且对 WS01/03/06/07/08/09 六台**只走口令**（`sshpass` + `PreferredAuthentications=password`）。
  主机侧 `OpenSSH/Operational` 近 24h 实录口令登录 WS01 279、WS06 262、WS08 260、WS09 263 次，
  而这些台用 `/home/tykj/.ssh/id_ws_pool` 本来就通。现改为 `probe()` 统一「钥匙优先、取不到结果行才口令回落」，
  WS10/WS04 走同一函数；部署路径不变（`/home/tykj/bin/runner-nic-check.sh`），由巡检调用。
  实测口径：改造后一轮巡检六台应为 `Accepted publickey`，`Accepted password` 归零。


### 巡检口径两项校正（2026-12-31）

- **130 段丢包不再等同于链路劣化**：`runner-nic-check.sh` 取的 `ReceivedDiscardedPackets` 是
  RX 缓冲/驱动侧丢包；线缆劣化会先表现为**错包上涨 + `e1dexpress` 断链/100M 回落**，而不是丢包数。
  WS04 实测：累计 248444 丢弃 / 191941285 单播收包 = **0.13%**，错包 26 小时仅 4 个，
  `e1dexpress` 24 小时零事件；全天序列是「窗口突发」而非持续劣化（重启后 10 小时内 5.8k→44.6k/h，
  随后连续 6 轮 0/h，第 19 小时再爆一次 22k/h）。故判定改为：**错包增量 ≥ `NIC_ERR_BAD`(50/h) 判异常**；
  丢包需**连续两轮** ≥ `NIC_DISC_BAD`(5000/h，RX 缓冲溢出级) 才判异常，其余只记
  「RX 缓冲丢包，非链路层」。原「易触发 lost communication」提示删除——0.13% 丢包由 TCP 重传兜住。
- **命中率 <95% 不再直接判「应扩上限」**：只有命中率 <95% **且** 该台缓存占用
  ≥ `SCCACHE_HIT_EXPAND_MIN_PCT`(90%) 才判扩容。WS10 实测（server 2026-12-30 12:46 起、26 小时）：
  命中率 90.13%，其中 C/C++ 与 Assembler 均 **100%**、**Rust 84.77%**（714 次 miss 全在 Rust），
  缓存只占 **35G/120G（29%）**，cache errors/timeouts 全 0。缺口是「单机 14 台 runner 共享一个 cache
  的并发竞速 miss + Rust 单语言特性」，扩容无收益（该台 12-29 已 80G→120G）。现值按观察项记账，
  真要提升应压并发/收敛 feature 组合，不改上限。

### sccache 命中率状态文件迁移（修法 C，2026-12-31）

`runner-fleet-check.py` 的「命中率 <95% 连续 3 轮」判据依赖状态文件做跨轮记账。该文件长期写不进去
（每轮 `[Errno 13] Permission denied`），连续计数冻结、窗口基线不推进 —— 判据在关键时刻静默失效。
根因不是属主配错，而是**规则层面要求「文件属主 == 写入身份」**：

- `/var/tmp` 是 `1777`（世界可写 + 粘滞），内核 `fs.protected_regular=2` 禁止
  「非属主 + `O_CREAT|O_TRUNC`」打开**已存在**文件，且 mode 2 **连 root 也拦**；
  Python 的 `open(path, "w")` 恰好就是这两个 flag。
- 实测对照（同一文件）：root 用 `os.open(..., O_WRONLY)` 成功、用 `open(..., "w")` 必 EACCES；
  属主换成 tykj 则反过来。所以「谁跑」都只是把失败方换到另一边。
  参考对照：`/var/lib/topems/systemd-drift.state` 长期可写，正因为该目录 `root:root 0755` **非粘滞**。

后果两层：① 7 台基线 `count=0`，任何一台真开始掉到 95% 以下，每轮都从 0 重算成「连续 1 轮」，
**永远到不了 3**；② 判据按窗口增量算，基线冻结后 Δhits/Δmisses 退化成「上轮至今」的长窗口，
单轮劣化被历史 hits 稀释。

落地三项（同 PR）：

1. **换路径**：状态文件改为 `/var/lib/topems/fleet-sccache-hit.json`（`SCCACHE_HIT_STATE`），
   `/var/tmp` 旧路径只作**只读回退**（`SCCACHE_HIT_STATE_LEGACY`，迁移期读一次、不再回写）。
2. **原子写**：新增 `_write_hit_state()`，同目录 `mkstemp`（新建不受该规则限制）+ `fsync`
   + `os.replace`，落权 `0664 root:tykj` —— 顺带消除半截 JSON 风险；`rename` 覆盖非己属主文件
   需要 `CAP_FOWNER`，root 有。
3. **陈旧基线自愈**：读到旧路径、或 `updated_at` 距今超 `SCCACHE_HIT_STATE_STALE_H`(2h) 时，
   本轮按「窗口首轮」重建基线并打 note —— 否则修完首轮会把断档累积的 Δ 当成一轮。

宿主侧配套（不进清单，与 `systemd-drift.state` 同目录同口径）：`/var/lib/topems` 已 `root:root 0755`，
状态文件由巡检首轮自建，无需预置。验证：一轮巡检后
`stat -c '%U:%G %a %y' /var/lib/topems/fleet-sccache-hit.json` 应随轮更新，日志不再出现写失败 note。

### 补充台账（2026-12-25 晚）

| timer | 周期 | 脚本 | 职责 | 部署范围 |
|---|---|---|---|---|
| `runner-lane-guard.timer` | 30s | `runner-lane-guard.sh` | inventory 内 unit 确保 `enabled`+`active`；re-lock `/opt/gh/retired`；unit 被删后重装 | WS03/06/07/08/09/10 |
| `topems-runner-watchdog.timer` | 5min | `runner-watchdog.sh`（部署名 `topems-runner-watchdog.sh`） | 超时 / active 但无 listener / 磁盘水位；**v4 起超时只告警不重启** | 7 台（WS04 除外） |
| `topems-mirror-sync.timer` | — | `gh-mirror-sync.sh` 分机变体 | 分机镜像同步 | WS01/06/08 |

**全池停用 `topems-runner-sync.timer`**（2026-12-25）

此前仅 WS04 停用，WS03/06/07/08/09/10 仍在跑，现全部 `disable --now` 对齐。理由：其唯一动作是「本机 enabled 且非 active 的 unit → start」，与 `runner-health.sh` 完全重复；`enabled` 状态的纠正已由 `runner-lane-guard` 覆盖。三者并存无额外收益，只会重复拉起。

**四层自愈链职责划分（互不重复）**

| 脚本 | 周期 | 独有职责 |
|---|---|---|
| `runner-lane-guard` | 30s | `enabled` 纠正、unit 存在性重装、`/opt/gh/retired` 不可变锁 |
| `runner-health` | 5min | `inactive→start`（`MAX_PER_RUN` 限速）+ 宿主基线体检 + Conflict 死循环处置（stop→150s→start） |
| `runner-watchdog` | 5min | 超时 / 无 listener / 磁盘水位，只告警或条件重启 |
| `topems-lane-reconcile` | 5min（WS04/WS09） | GitHub 侧缺 runner 时 `config.sh --replace` 重注册 |

**已知缺口（2026-12-25 收官：全部补齐）**

- ~~WS03 / WS07 无 `tool-perm-guard.timer`~~ → 已补装，8 台脚本 `3cf6eba43a2c` 一致。
- ~~WS01 无 `runner-health.timer` 与 `runner-lane-guard.timer`~~ → 已补装（`rh=126f040e87` / `lg=3070821d1f50`），7 台业务宿主自愈链完全一致。
- WS09 宿主 sshd 自 2026-12-25 18:47 起在 kex 阶段 `Connection reset by peer`（22 端口 open），**6/6 lane 仍 online、CI 不受影响**，但巡检对 WS09 暂时失明，待人工恢复宿主 SSH 后补最后一步。

**`runner-guard` 退役（2026-12-25）**

`/usr/local/bin/runner-guard.sh`（3min，仅 WS09/WS10 装了且均为 `disabled`）承担两件事：
「非 active 单元 → `runner-safe-restart.sh` 拉起」与「Conflict 死循环处置（3min 内冲突 ≥2 次 → stop → 150s → start）」。
前者与 `runner-health` 完全重复；后者是它独有的——但因为 `disabled`，这条自愈实际从未生效过。

处置：把 Conflict 处置并入 `runner-health.sh` 的 `conflict_heal()`（10min 启动窗口 + 3min 冲突阈值 + `MAX_HEAL_PER_RUN=1` 限速 + 支持 `--dry-run`），
随后停用并删除各机 `runner-guard.{service,timer}` 与脚本。能力不丢、自愈层数不增、台账里少一条从未入库的链路。

## systemctl 审计包装层（systemctl-audit.sh）

2026-12-18 WS04 有一次对九个 runner 单元的滚动重启，把在跑的 job 打成 143/Canceled，事后查不到调用者
（WSL 内无 ssh、auditd 未装、journal 不记调用者、system bus 策略禁止 eavesdrop）。此后宿主上的
`/usr/bin/systemctl` 被换成了审计壳：

| 路径 | 是什么 |
|---|---|
| `/usr/bin/systemctl` | 壳（`ops/runner/systemctl-audit.sh` v2）：改状态动词先落 `/var/log/runner-restart-audit.log` 再 exec 真身；runner 单元的 restart 类动词硬拦，唯一入口是 `runner-safe-restart.sh` |
| `/usr/bin/systemctl.real` | 真身（发行版原版二进制） |
| `/usr/local/bin/systemctl-audit-install.sh` | 安装/自愈：apt 升级把真身换回来后跑一次即恢复（旧真身先备份成 `.bak-<时间戳>`） |

三者在 `systemd-manifest.tsv` 里都有登记，所以壳被 apt 覆盖时 `systemd-drift.sh` 会先红。

### 写 `systemctl` 的规矩：运维脚本一律用绝对路径

`ops/runner/sudoers-tykj-runner:23` 的白名单是**按路径字符串**匹配的：

```
Cmnd_Alias TOPEMS_SVC = /usr/bin/systemctl, /bin/systemctl
```

而 `sudo` 不继承 tykj 的 PATH，走的是 `Defaults secure_path="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:…"`。
两条叠加的结果：裸写 `sudo -n systemctl` 能不能过，取决于**执行那一刻 PATH / secure_path 里第一个命中的
是不是那两条白名单路径**。`/usr/local/bin/systemctl` 一旦出现（别处装过同名壳、或将来有人把壳挪过去），
`sudo -n` 立刻掉进「需要密码」分支；而脚本普遍是 `sudo -n … 2>/dev/null || true` 的写法——
表现就是**什么都没发生，日志里也没有红**。

2027-01-01 实测 WS03/04/07/08/09：五台都没有 `/usr/local/bin/systemctl`，裸写
`sudo -n systemctl is-active docker` 与绝对路径均为 rc=0。所以这不是现网故障，是「换一台机器就静默失效」的
隐患；规矩按最坏情况写死：新脚本一律 `/usr/bin/systemctl`。

2027-01-02 起这两个调用点已统一改成绝对路径（`#2758`）：`lane-reconcile.sh` 5 处（远端注册/启停）、
`webhook-rollout.sh` 1 处（daemon-reload）；`systemctl is-active` 这类只读调用不需要 sudo，保持原样。
改 `lane-reconcile.sh` 要连带重算清单 sha 并在 WS04/WS09 重分发——当时同批做完，全池 `drift=0`。

## 漂移比对（systemd-drift.sh）

`systemd-manifest.tsv` 是 8 台宿主 systemd unit / drop-in 的 sha256 基线，每行
`path<TAB>hosts<TAB>sha256<TAB>source[<TAB>mode]`：`path` 相对 `/etc/systemd/system`，**以 `/` 开头时视为绝对路径**
（指被 `ExecStart` 调用的脚本，2026-12-26 起纳入）；`hosts` 为 `all` 或逗号分隔宿主名。

**第 5 列 `mode`（2026-12-31 加，可选）**：期望权限，4 位八进制（`0440` / `0644` / `0755`）；空或 `-` = 不校验。
只对普通文件生效，`/mnt/c` 下的 Windows 载荷一律 `-`（drvfs 上 mode 不可靠：实测 8 台里 `777` 与 `555` 混杂，
校验只会制造假红）。4 列老清单等价于全 `-`，行为与改前完全一致。

- `systemd-drift.sh` 判它：sha 一致时才比权限，失配打印 `MODE` 行并**计入 drift 计数**（不新增第四类，
  避免 `drift=` 的下游解析面扩散）；`/var/lib/topems/systemd-drift.state` 追加 `mode_drift=` 子集计数。
- `systemd-apply.sh` 按它落盘，**优先于扩展名推定**。后者对无扩展名的 `/etc/sudoers.d/tykj-runner` 会推成 `0755`
  （`sudo` 只接受 `0440`/`0644` 这类非组/其他可写），这条路径正是加 mode 列的直接动因；同时「内容对、权限错」
  也会被判 `MODE` 待修，不再静默放过。
- 取值口径：**类规则优先、实测兜底**（sudoers `0440`；`*.service|*.timer|*.conf` `0644`；`/usr/local/{bin,sbin}`
  与 `/home/tykj/**`、`/usr/bin/*`、`/opt/gh/*.sh` `0755`；`/etc/topems/*` `0644`）。取值前先在 8 台逐行实测，
  与类规则冲突的**先修再冻结**，不许把事故值冻成基线（2026-12-31 实测 153 行 141 个文件，冲突 0 条）。
- 部署顺序：**先脚本、后清单**。新脚本读 4 列清单 = 全部不校验（安全降级）；反序会让旧脚本把第 5 列并进 `src`
  字段（`src` 变成 `ops/x 0440`），静默污染。

```bash
sudo install -m 644 ops/runner/systemd-manifest.tsv /etc/topems/
sudo install -m 755 ops/runner/systemd-drift.sh /usr/local/bin/
systemd-drift.sh --brief          # 只列有问题的台
systemd-drift.sh --host WS03      # 单台
```

当前基线：**138 行覆盖 138 个文件，对应 8 台共 451 个实际文件**
（47 行 unit + 40 行 drop-in（含 32 个 sccache 容量 drop-in）+ 29 条被 systemd 调用的脚本 + 22 行 Windows 载荷）。
其中 29 行为 `all`，其余按角色分布。

2026-12-29 起 `/usr/local/bin/systemd-drift.sh`（drift 工具自身）与 `/usr/local/bin/systemd-apply.sh`（落盘工具自身）都纳管：改工具必须同 PR 改它的期望 sha，否则每台自检会报 `DRIFT`。后者此前一直没进清单，8 台 `/usr/local/bin` 上都没有它，每次落盘只能临时从仓库源跑，属口径不一致。

**已知盲区**：`EXTRA` 只比对 `*.timer`。一个只有 `.service`、没有 timer 的常驻单元，只要不在基线里，
`EXTRA` 也发现不了它——这正是 2026-12-26 之前那 5 个 service-only 单元能长期躲在视野外的原因。

**只读**：只 `sha256sum` + `ls`，不 install、不 `daemon-reload`、不 restart、不 enable。

| 标记 | 含义 |
|---|---|
| `DRIFT` | 文件在，sha256 与基线不符（有人改了没入库） |
| `MODE` | 文件在、sha256 对，但权限与清单第 5 列不符（计入 `drift` 计数；清单写 `-` 的行不判） |
| `MISSING` | 基线要求该台装，实际没有 |
| `EXTRA` | 该台 `/etc/systemd/system` 下有 timer，基线里没有（新加的东西没人管） |

退出码：`0` 全一致、`1` 有任一类问题、`2` 基线缺失或全部主机不可达，可直接当巡检判据。

**基线更新纪律**：改 unit/drop-in 时，先改仓库文件 → `install` 到宿主 → 重算该文件 sha256 写回
`systemd-manifest.tsv`。三步漏任一步，drift 就会报出来——这是有意的：**基线只能由仓库改动驱动**，
不允许「照着机器现状回填」。

仓库侧由 pre-commit 门禁 `systemd-manifest`（`scripts/ci/check-systemd-manifest.py`）守同一件事：
清单第 3 列 sha256 必须等于第 4 列指向的仓库文件，`ops/runner` 下的 unit / drop-in 必须登记
（确实不该登记的写进脚本的 `NOT_REGISTERED_OK` 并给理由）。漏回填 sha、加了 unit 不登记，提交时就红，
不用等宿主上的 drift。

### 基线要覆盖「systemd 实际启动了什么」（2026-12-26）

第一版基线是从「20 种自建 timer」反推出来的，于是整类漏掉了只有 `.service`、靠 `Restart=always` 常驻、
**没有 `.timer`** 的单元。按每台 `ExecStart` 反查 + 全量 `*.service` 枚举补采，挖出 5 个：

| unit | 宿主 | 结论 |
|---|---|---|
| `topems-opt.service` | WS04 | 保留（自适应 cargo jobs，STUCK 只记不重启） |
| `codeload-warm.service` | WS04 | 保留（缓存预热，一轮 266M / 94 对象） |
| `ws07-keepalive.service` | WS04 | 保留（从 WS04 长连 ssh 保 WS07 会话；删了 WS07 4 台 runner 会集体掉线） |
| `ws07-worker-stall-watch.service` | WS07 | 保留（只读取证看门狗） |
| `topems-ws-wait.service` | WS04 | **退役**（等 192.168.110.x 授钥的一次性任务，脚本还依赖 chat 目录里的临时 ps1，反复重启） |

`topems-ws-wait` 按「停用自动化就彻底删除、不留 disable 残骸」处置：`disable --now` → 删 unit / drop-in /
`/home/tykj/bin/ws-wait.sh` → `daemon-reload` → `reset-failed`，三项核对 GONE。

同批把 23 条被 `ExecStart` 调用的脚本也纳入基线（按 sha256 内容对齐，不按文件名），
并修回 2 处「部署版旧于仓库版」（7 台 `runner-watchdog.sh`、WS09 `lane-reconcile.sh`）。

**新纪律**：基线要从「systemd 实际启动了什么」出发（`ExecStart` 反查 + 全量 `*.service` 枚举），
不能只从 timer 出发。

### sccache 容量 drop-in 整批纳管（2026-12-26）

`SCCACHE_CACHE_SIZE` 只有**第一个拉起 sccache server 的进程**说了算：同一个 `SCCACHE_DIR` 下
声明不一致时，谁先起谁定容量，后起的声明被静默忽略（server 已存在则直接复用）。
所以「统一 30G」必须整批改，改一处没有意义。

| 位置 | 数量 | 原值 | 现值 | 模板 |
|---|---|---|---|---|
| WS04 `topems-*.service.d/sccache.conf`（`SCCACHE_DIR=/home/tykj/.cache/sccache`） | 31 | 20G | 30G | `dropins/sccache-home-30g.conf` |
| WS10 `topems-gov.service.d/sccache.conf`（`SCCACHE_DIR=/opt/gh/sccache`） | 1 | 24G | 30G | `dropins/sccache-optgh-30g.conf` |

31 个文件的 sha 统一为 `c1caea7100e2`，WS10 因 `SCCACHE_DIR` 不同而单独一个模板（`1a2a1ce6539a`）。
改 drop-in 只 `daemon-reload`，**不重启在跑的 sccache server**：当前 server 已是 30G（`Max cache size`
实测 30 GiB），重启会打断正在编译的 job，而文件改动对下一次 server 启动才生效。

### 巡检覆盖非 `topems-` 前缀的常驻单元（2026-12-26）

巡检的 `CHECK` 模板原先只 glob `__PFX__*`（`topems-`），三个不带前缀的常驻单元在视野外。
新增 `XTRA|` 采集段，判据两条：**非 `topems-` 前缀** 且 **没有同名 `.timer`**（有 timer 说明是 oneshot，
平时 inactive 正常，不能当常驻单元判死）。只报 `is-active` / `NRestarts`，不进 `rows`、不参与 `fix`
（`fix_local` 用 `PFX+short` 重建 unit 名，混进来会拼错）。

踩过的坑：第一版 glob 只按前缀，把 timer 驱动的 `codeload-mirror-guard.service` 当常驻单元报了
「未运行」——它平时本来就 inactive。加 `.timer` 排除条件后只剩 `codeload-warm` / `ws07-keepalive` /
`ws07-worker-stall-watch` 三个真常驻。

### 三段式：自检 / 汇总 / 落盘（2026-12-26）

上面那条纪律靠三件工具闭环，各管一层，都不碰在跑 job：

| 层 | 谁跑 | 频率 | 成本 | 落地 |
|---|---|---|---|---|
| 本机自检 | 每台 `runner-health.sh` 调 `systemd-drift.sh --local --quiet` | 5 分钟（复用同一个 timer） | 一次批量 `sha256sum` 约 5ms，占 runner-health 基线开销 0.5% | 写 `/var/lib/topems/systemd-drift.state`（一行 kv：`ts= host= ok= drift= missing= extra= mode_drift= status=`） |
| 跨台汇总 | WS04 的 `runner-fleet-check.py` 复用巡检通道读各台 state | 每轮巡检 | 0 额外 ssh | 巡检打一行 `systemd 漂移自检 8/8 台 status=ok（合计 302 个文件指纹一致）`；有 `status=bad` 进「异常项」，巡检退出码变 1 |
| 漂移落盘 | 人跑 `systemd-apply.sh --src <仓库目录> [--apply]` | 手动 | — | 默认 dry-run 只报；`--apply` 才 install，写完一次 `daemon-reload`，**不 enable/restart** |

为什么自检不单开 timer：涉及 runner 的定时任务只留一条（`runner-health.timer`）；`--local` 不联网、
不读 `/etc/topems/ssh-pw`，不依赖 WS04 在线，单台失联不影响其他台自检，检测延迟仍是 5 分钟。

`systemd-apply.sh` 落盘前先校验源文件 sha256 与 manifest 一致（不符报 `SRC-BAD` 并拒装），所以
「机器上被手改的文件」不会被当成基线回灌；`--apply` 前把原文件备份到 `/var/backups/topems-systemd/<ts>/`。
退出码：`0` 一致或已修好、`1` dry-run 仍有差异或源不匹配、`2` 用法/环境错误。
## Windows 载荷基线（2026-12-28）

覆盖 `C:\ProgramData\topems\bin` 下 8 台 Windows 计划任务载荷，来源文件在 `ops/runner/windows/`。
manifest 里以 `/mnt/c/ProgramData/topems/bin/<name>` 作 path（WSL 内可直接比对），`hosts` 按实际部署集合分组；
同一路径不同内容分多行（watchdog 6 份、idle-wait 2 份、window-reload-run 3 份），共 20 行
（2027-01-02 起多一行 `/mnt/c/ProgramData/topems/host-ip.tsv`，它不在 `bin/` 下，是宿主事实表的 Windows 视图）。

- **v0 现状导入例外**：本期不强行把历史分叉合成一份，先把「每台实际是什么」锁进基线；
  keepalive 已在 2026-12-28 统一成 `windows/shared/wsl-keepalive.cmd` 一份（2027-01-02 外置 distro 后为全池 2205B / 05eba453）。
- **drift 不再静默吞权限故障**（2026-12-28）：原来 `sha256sum "${ex[@]}"` 对「存在但读不了」的文件
  既不产 `F` 也不产 `M`，ok 少一个、status 仍 ok = 假阴性。现在逐项取指纹，读不了报 `U`，
  `report` 打 `UNREAD`，并计入 `missing` 与退出码。
- **状态文件字段顺序不变**：`ts= host= ok= drift= missing= extra= status=`，UNREAD 并入 missing，
  既有解析器不用改。
- **9p 令牌边界**：`/mnt/c` 的读权限跟拉起 distro 的 `wsl.exe` 客户端身份走（提权任务拉起的能读，
  普通会话重启后的不能）。看到一批 `/mnt/c` 行同时报 UNREAD，先查 distro 是谁拉起的，别当内容漂移。
- **部署**：`systemd-apply.sh` 的 `/mnt/c/*` 行只 `cp` 字节，不改属主/模式、不触发 daemon-reload；
  Windows 侧 ACL 单独用 `icacls` 管（`bin/state/log/etc` 为 SYSTEM+Administrators 独占）。
- **值守件只有一份**：`bin\wsl-watchdog-v2.ps1`（`shared/wsl-watchdog.ps1`，8 台同一字节）是
  唯一被计划任务 `TOPEMS-WSL-KeepAlive-Watchdog` 调用的看护脚本；`WSxx/wsl-watchdog.ps1`
  那几条是 2026-12-28 之前的历史变体（v0 导入，已无任务引用，保留只为可追溯）。
- **不要随手把 `C:\ProgramData\topems` 根目录下的文件搬走**：计划任务动作路径是绝对路径，
  2026-12-28 把根上的 `wsl-watchdog-v2.ps1` 挪进 `archive-*/root-strays/` 后，8 台的看护任务
  全部以 `0xFFFD0000`（动作文件不存在）失败；搬动前先 `schtasks /query /xml` 核一遍动作路径。
- **判据**：锚点进程恰 1（keepalive 带幂等守卫，锚点在时任务退出、状态 Ready），不以外层任务 Running 为准。
- **distro 外置，不靠任务动作（2027-01-02）**：`wsl-keepalive.cmd` 每跑一次按 `%COMPUTERNAME%` 从
  `C:\ProgramData\topems\host-ip.tsv` 取本机行第 3 列当发行版，并把结果单行覆盖写到
  `C:\ProgramData\topems\state\wsl-keepalive-distro.txt`；任务动作里的 `set RUNNER_WSL_DISTRO` 只作兜底
  （文件缺失时才生效），最后才退回 `Ubuntu`。所以 WS03/WS07 的 `Ubuntu-26.04` 从此由事实表决定，
  改发行版＝改 `ops/runner/host-ip.tsv`（同 PR 回填清单第 3 列 sha）→ 分发 → drift=0，不用去编计划任务 XML。
  解析只用 `for /f` 取第 1、3 个空白分隔字段，不 spawn PowerShell，PT1M 频率下开销可忽略。
  但**必须先用 `findstr /b /r "^WS[0-9]"` 把数据行筛出来再喂给 `for /f`**：`host-ip.tsv` 是 UTF-8 中文注释 + LF
  行尾，cmd 在 CJK 代码页（936）下会把某条注释末尾的多字节对当作双字节字符吃掉紧随的 LF，导致注释块和第一行
  数据（正是 WS04 行）粘成一行、该行静默匹配不上——2027-01-02 实测 WS04 掉回默认 `Ubuntu`，其它七台因为各自的
  行在后面所以照常命中，故障完全无声。`findstr` 按原始字节走行尾、不受代码页影响，先筛一遍即可。
  回归时判据：八台 `state\wsl-keepalive-distro.txt` 的 `src=` 必须等于本机 distro（空串＝事实表没生效）。

## runner-fleet-check-run.sh（只读巡检包装）

把巡检的 `timeout` 与无缓冲输出固化成代码：`ops/runner/runner-fleet-check.py` 只在结束时一次性落盘，
被 `timeout` 杀掉就留下 0 字节日志，而这种空日志很容易被误读成「无异常」。2026-12-29 实测
275s 包装撞线（exit=124、日志 0 字节），放宽到 600s 才完整跑完（约 8 分钟），因此包装器把下限锁在 600s。

- **部署位置**：WS04 `/home/tykj/bin/runner-fleet-check-run.sh`。主调用方是 WS04 本机
  `runner-fleet-check.timer`（`User=tykj`，`OnUnitActiveSec=30min`，`FLEET_LOG_DIR=/var/lib/topems-fleet`）；
  豆包侧「runner 池巡检」定时任务自 2026-12-31 晚起不再以 root 调用本包装器，只读最新一轮日志
  做汇报与日报（见下节）。
- **行为**：`timeout ${FLEET_TIMEOUT:-600} python3 -u runner-fleet-check.py`；stdout 写
  `/mnt/c/Temp/<PREFIX>NNNN.log`（自动取现有最大编号 +1，不覆盖历史证据），stderr 写 `/tmp/<PREFIX>NNNN.err`。
- **下限保护**：`FLEET_TIMEOUT` 低于 600 时打警告并按 600 执行；`flock`（`${FLEET_LOCK:-${FLEET_LOG_DIR:-/mnt/c/Temp}/.runner-fleet-check-run.lock}`，
  服务下即 `/var/lib/topems-fleet/.runner-fleet-check-run.lock`）保证同刻只有一轮，重叠请求直接跳过。
- **退出码**：透传检查脚本（0 全部正常 / 1 存在异常项 / 2 采集失败）；另有 `124` 撞 timeout、
  `9` 并发跳过、`127` 检查脚本缺失。
- **只读**：不执行任何 systemctl 变更、不重注册 runner、不搬目录、不删文件、不动 PR。

### 巡检通道分工：tykj 定时器为主、豆包任务只做日报（2026-12-31 晚 owner 拍板）

全池只读巡检定时化之后，WS04 上已经有一条独立主通道；豆包侧定时任务退为「读日志 + 日报」，
不再重复跑一轮巡检。

- **主通道**：`runner-fleet-check.timer`/`.service`（`User=tykj`，`OnBootSec=20min` +
  `OnUnitActiveSec=30min`，`FLEET_LOG_DIR=/var/lib/topems-fleet`），每轮落
  `/var/lib/topems-fleet/runN.log`；`rc` 从 `journalctl -u runner-fleet-check.service` 的
  `log=… rc=` 行取。
- **豆包侧定时任务**：只取最新 `runN.log` 做 3–6 行巡检汇报；10:00–10:59 那轮追加
  队列 / 近 24 小时失败归因 / 待审 PR / 趋势行。不再以 root 跑包装器，双通道并发重叠随之消失。
- **失效判读**：最新 `runN.log` 距今 >90 分钟无新增，视为主通道自身失效并直接告警，
  不得当成「无异常」；空日志、`rc=124`、`rc=9`、`rc=127` 同样作废。
- **锁文件不进 `/var/tmp`**（#2663 已迁到状态目录）：该目录 1777 粘滞 + `fs.protected_regular=2`，
  锁一旦由「非属主身份」创建，另一身份写打开必然 EACCES，表现为每轮静默 `exit 9`
  （2026-12-31 实测停摆，日志侧完全无感知）。现除默认改到 `${FLEET_LOG_DIR}` 外，包装器
  还做写打开 → 只读 fd 的两段回退，两者都失败才带原因退出。

## provision-noble-runner.sh

新 noble（24.04）发行版内的主机对齐脚本：aliyun apt 源、PGDG `noble-pgdg`、PG18/pgvector/client-18、
Node 22.23.5 + pnpm 9.15.9、`tykj` 视角 Rust `nightly-2026-07-01`。`--check` 只读复核（不落变更），
`--apply` 才写配置/安装。

脚本**不做**发行版重建、`_work` 迁移、runner 重注册（人工停机窗口流程，见
`docs/ops/runbooks/runner-noble-provision.md`）。钉版锚点改前先核对仓库 `rust-toolchain.toml`、根 `package.json`。

## 停机窗口开关（runner-window.sh）与 lane-hold（2027-01-02）

停机窗口（WSL 重建、compact、换发行版）过去只有「手工停守卫 + 手工关计划任务」一条路，
原因是两条自动拉回都在跑：WSL 内 `runner-lane-guard.timer`（30s）+ `topems-runner-watchdog.timer`（~5min），
Windows 侧 `TOPEMS-WSL-KeepAlive-*`（PT1M）+ `TOPEMS-WSL-KeepAlive-Watchdog`（PT10M）。
2026-12-31 WS03 那次窗口为此停机 44 分钟、中断 7 个作业。两处结构性修补：

### 1. `/etc/topems/lane-hold`：让「停某条 lane」不必停守卫、不必关 WSL

`runner-lane-guard.sh` 以前**不读**这个文件（文件里那句「列入即视为有意下线，自愈不拉起」
是死约定）。现在它被真正消费：

- 文件格式：每行一个 lane 名（= runner 名，如 `topems-ws03-03`）；`#` 起为注释，空行忽略；
  行首尾空白容忍；缺失文件不报错（视为无 hold）。
- 命中后守卫**不 enable、不 start、不重装**该 lane 的 unit，其余 lane 照旧自愈。
- 守卫**不主动杀**正在跑的实例：停服仍由操作者 `systemctl stop`。这样「hold 一条 lane」
  不会掐断在跑作业，也不会因为先写 hold 后 stop 造成状态竞争。
- 日志节流：同一 unit 每 10 分钟最多一条 `hold skip …`（`/var/log/runner-lane-guard.log`），
  避免 30 秒一轮把日志刷满。
- 摘掉 hold 后**不需要重启守卫**：下一轮（≤30s）自动 enable + start，即自愈恢复。

### 2. `runner-window-blockers.tsv`：窗口工具不依赖任务名

`/etc/topems/runner-window-blockers.tsv`（仓库源 `ops/runner/runner-window-blockers.tsv`，
清单登记为 WS04 / 0644）是「哪台宿主的哪个任务会阻窗」的唯一事实源：

```
host  keepalive_task  watchdog_task  distro_override  note
```

- 2027-01-02 实测命名漂移：WS01/03/04/06/07/08 是 `TOPEMS-WSL-KeepAlive-S4U`，
  WS09/WS10 是 `TOPEMS-WSL-KeepAlive-User`；但后者 `LogonType` 实测同样是 **S4U**、
  `RunLevel=HighestAvailable`、间隔 PT1M、action 与脚本 sha 相同 —— 纯命名差异，**不改名**，
  登记实名即可，工具按表取名字。
- `distro_override` 记 WS03/WS07 的 `set RUNNER_WSL_DISTRO=Ubuntu-26.04`：这是必要差异
  （这两台的默认发行版不是 runner 用的那个），清单只**记录**，不做抹平。
- 各台残留在册但 Disabled 的历史任务（`TOPEMS-WSL-Keeper`、`WSLKeepAlive`、
  `TOPEMS-WSL-KeepAlive`、非 WS09/10 台的同名 `-User` 等）不进表：它们不阻塞窗口。

### 3. 用法

```
runner-window.sh status [--hosts WS03,WS07] [--lanes nm1,nm2]
runner-window.sh open   [--hosts …] [--lanes …] [--stop-wsl]
runner-window.sh close  [--hosts …] [--lanes …]
```

- `status`：逐台打印 keepalive/watchdog 任务状态 + WSL 内 active runner 数 + hold 行数。
- `open`：按表 Disable 两个计划任务（等状态真的到 `Disabled`），`--lanes` 则写 hold 并
  `systemctl stop` 对应 unit，`--stop-wsl` 再 `wsl --shutdown`（compact 前必需）。
- `close`：从 hold 摘掉这些 lane（改前备份 `lane-hold.bak.<ts>`）→ Enable 计划任务 → 起发行版 → 复验。
- 只读部分是 `status`；`open/close` 会改宿主状态，属窗口动作，别在巡检链路里调用。
- 默认排除 WS04（控制面：无 WSL 内 lane-guard / runner-watchdog，窗口只关那两个任务）。
- 远端 PowerShell 一律 `-EncodedCommand` 传，避免远端 shell 剥引号；SSH 循环用 `exec 3<` 读表，
  防 `ssh` 吃 stdin。

### 4. 事故与两条硬约束（2027-01-02）

**① 不要在 SSH 会话里 `wsl -d …` 去「拉起」发行版。**
`runner-window.sh close` 最初会顺手执行一次 `wsl -d Ubuntu-26.04 -u root -e true`，结果：

```
Error code: Wsl/Service/CreateInstance/MountDisk/HCS/ERROR_SHARING_VIOLATION
D:\WSL\Ubuntu-26.04\ext4.vhdx
```

发行版被打成 `Stopped`、8 个 lane 全离线（12:41→12:47），清 `vmmem`/`wslrelay`、重启
`WSLService`、`wsl --shutdown`（System32 与 `C:\Program Files\WSL\wsl.exe` 两路都试）都没解开
vhdx 上的残留句柄，最后靠**重启宿主**才恢复；重启后 keepalive 任务在 S4U 会话里把发行版正常
拉起，8 lane 全部回 `online`。

结论：发行版只能让 **keepalive 计划任务**在它自己的 S4U 会话里起。窗口工具的 `close` 现在只做
`Start-ScheduledTask <keepalive>` + 轮询 `wsl -l -v`，绝不再自己 `wsl -d`。`--stop-wsl` 走
`C:\Program Files\WSL\wsl.exe --shutdown`（Store 那份，与 keepalive 同一个二进制）。

**② lane-hold 必须同时管住看门狗，否则等于没有。**
`runner-watchdog.sh` 第 2 段遍历 `systemctl list-units 'actions.runner*'`（**包含 inactive**），
对「无 listener 且无 Worker」的单元直接 `RESTART`。手工停掉的 lane 会被它 5 分钟内拉回来。
现在看门狗读同一份 `/etc/topems/lane-hold`：命中即 `SKIP … 在 lane-hold 中（有意下线，不重启、
不告警）`，每轮一条（PT10M 一轮，可接受）。守卫与看门狗用的是同一套解析：每行一个 lane 名，
`#` 起为注释，空行忽略，行首尾空白与 CR 容忍。

**③ 自证（WS03，2027-01-02 12:51）**

| 步骤 | 结果 |
|---|---|
| 写 hold + `systemctl stop topems-ws03-01` | +3s `inactive` |
| 等 65s（过两轮守卫） | 仍 `inactive`，日志 `hold skip … state=inactive, listed in /etc/topems/lane-hold` |
| 摘掉 hold | +40s 自动 `start … (was inactive)`，unit 回 `active` |
| GitHub 侧 | `topems-ws03-01` 回 `online`，8/8 lane `online` |
