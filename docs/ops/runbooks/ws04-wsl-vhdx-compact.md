# WS04 WSL2 vhdx 压缩（compact）Runbook

> 状态：**低峰窗口操作手册**。停机与 compact 属高危磁盘写操作：优先由人在 WS04 本机管理员 PowerShell 执行；在 §3 前置齐备且本轮明确授权的前提下，agent 可经 SSH 远程执行停机与压缩。删除 vhdx、`wsl --unregister`、注册表/计划任务/服务改动仍为永久禁令（见 §2）。
> 适用：内网 runner 机 **WS04**（SSH 别名 `ws04`），WSL2 Ubuntu，9 个 runner 单元 `actions.runner.paulwy-TOPEMS.topems-ws04-01..09.service`。
> 替代：旧根目录草稿 `WS04-compact-runbook-2026-12-14.md` 已不在仓库；真实路径与基线以本文件 §1 实测为准。

## 1. 现状基线（2026-12-22 实测）

| 项 | 值 | 说明 |
|---|---|---|
| vhdx 路径 | `D:\WSL\Ubuntu\ext4.vhdx` | Disk1 NVMe SSD（D 盘）。**旧路径 `E:\WSL\Ubuntu\ext4.vhdx`（HDD）已失效，勿用** |
| 宿主 vhdx 体积 | 285.34 G | 2026-12-18 基线 248.06 G，累计 +37.28 G（占用上涨，非 compact 后回落） |
| 内部 ext4 占用 | 约 132 G / 1007 G（14%） | 内部不缺空间；差额是已释放但动态盘未归还宿主的部分 |
| sccache | 32 G（命中率 90%+） | 在用，**保留不清** |
| `_work-*` 工作区 | 约 45 G | runner 工作副本/临时残留，处置口径见 §7 |
| D 盘可用 | 约 223.4 G | compact 可能产生临时占用，动手前再核余量 |
| C / E 盘可用 | C 约 42 G、E 盘随数据波动大 | 仅作参照，vhdx 不在这两盘；数值以停机前现场 `Get-CimInstance Win32_LogicalDisk` 实测为准 |

**原理**：WSL2 动态 vhdx 只增不减。文件在内部删除后，宿主侧体积不会自动下降，必须停机后 compact 才把未用块归还宿主。

## 2. 红线（分级）

### 2.1 永久禁令（本机/远程都不做，agent 一律禁止）

- ❌ 删除 vhdx 文件、`wsl --unregister`；
- ❌ 改注册表、计划任务、系统服务；单独停 runner systemd 单元或计划任务；
- ❌ 把任何生产库 DSN 传入检查/测试脚本（本任务不连生产库）；
- ❌ 在 vhdx 仍锁定的状态下强行 compact（解锁确认见 §3、§4.2）。

### 2.2 停机与压缩的执行口径（A 档：可授权远程）

- 本机管理员 PowerShell 为首选执行路径；
- 仅当 §3 前置全部齐备、且本轮/任务存在明确授权时，agent 可经 SSH 远程执行：`wsl --shutdown`、`diskpart` / `compact vdisk` / `Optimize-VHD`；
- 前置未满足、无授权、或授权过期后，agent 只做只读巡检与事后复核，不远程停机、不远程压缩；
- 远程停机只走 `wsl --shutdown`，不单独停 runner 服务或计划任务（见 2.1）。

## 3. 前置条件（停机/压缩前逐项核对）

在停机前确认窗口已空闲，避免中途打断正在跑的 CI：

1. GitHub 仓库 `paulwy/TOPEMS` 无 `in_progress`、无 `queued` 的 workflow run；
2. WSL 内 `Runner.Worker` 进程数为 **0**；
3. 9 个 `Runner.Listener` 在线（`topems-ws04-01..09`）；
4. 无其他 `fleet-check` / `watch.sh` / 交互 bash 会话持有 WSL；
5. D 盘余量充足（见 §1）；已备份或确认无需保留 vhdx 内未提交的本地改动（见 §7 注意事项）；
6. 执行口径：本机人工执行无需额外授权；agent 远程执行须本轮明确授权，且授权不覆盖 §2.1 永久禁令。

> 说明：VM 在线（Listener 在线）时 vhdx 必然被挂载锁定，`UNLOCKED` 只有在 `wsl --shutdown` 之后才出现。巡检代理运行态下读到 `LOCKED` 是正常现象，不作为阻断条件；是否解锁由执行方（本机人工或授权远程）停机后确认。

## 4. 操作步骤（本机管理员 PowerShell；授权远程时同步骤经 SSH 在 WS04 Windows 侧下发）

### 4.1 关闭 WSL VM

```powershell
wsl --shutdown
wsl -l -v    # 状态应为 Stopped（等价 `wsl --list --running` 应为空），确认 VM 已退出、vhdx 锁已释放
```

### 4.2 确认 vhdx 已解锁（可选）

以独占方式打开探测；能打开即锁已释放：

```powershell
$p = "D:\WSL\Ubuntu\ext4.vhdx"
$fs = [System.IO.File]::Open($p, "Open", "ReadWrite", "None")
$fs.Close()
"UNLOCKED"
```

若仍报占用，先排查是否还有 WSL 进程或句柄持有，**不要在锁定状态下 compact**。

### 4.3 压缩 vhdx（二选一，优先 diskpart）

方式 A：diskpart（通用保底，不依赖 Hyper-V 模块）

```powershell
diskpart
select vdisk file="D:\WSL\Ubuntu\ext4.vhdx"
compact vdisk
detach vdisk
exit
```

> 若 `compact vdisk` 报未挂载类错误，可先 `attach vdisk readonly`，再 `compact vdisk`，完成后 `detach vdisk`。

方式 B：Optimize-VHD（仅当本机已装 Hyper-V 模块时可用）

```powershell
Optimize-VHD -Path "D:\WSL\Ubuntu\ext4.vhdx" -Mode Full
```

压缩时长取决于内部碎片与数据量，期间不要断电、不要强行关闭窗口。

### 4.4 重新拉起 WSL 与 runner

```powershell
wsl -d Ubuntu
```

> `wsl -d Ubuntu` 不带命令时，会话进入该发行版交互式 shell；本机远程登录或断开后 VM 可能按 WSL 空闲策略再被回收。runner 单元由本机 systemd/计划任务在 VM 起来后自动拉起。

进 WSL 后确认 9 个单元的 Listener 正常拉起；回到 GitHub 侧确认 9 台 runner 回到 Idle / Online。

## 5. 事后复核

1. 宿主 vhdx 体积应明显回落（内部仅约 132 G used，预期回落幅度显著高于基线 248.06 G 与当前 285.34 G）；
2. WSL 内 `df -h /` 正常，sccache、各 `_work-*` 目录仍在；
3. 9 个 runner 单元 active、Listener 在线，GitHub runner Idle/Online；
4. 无新的 WSL/Hyper-V 致命事件。

## 6. 异常与回滚

- compact **失败/中断**：不要删除 vhdx，保留现场；检查 D 盘余量、磁盘健康（`chkdsk` 只读扫描），再决定是否重试。
- 拉起后 runner 不在线：先看 WSL 内单元服务状态与 Listener 日志；不要在未定位原因时重复停机压缩。
- compact 前若 vhdx 内有需要保留的本地改动，先在 WSL 内备份出来（见 §7），停机后工作区不可访问。

## 7. 内部清理口径（compact 前可选，需人工拍板）

| 目录 | 处置 | 说明 |
|---|---|---|
| `~/.cache/sccache` | **保留** | 32 G，命中率 90%+，清掉会显著拖慢后续编译 |
| `~/work` | **保留** | 含未推送的本地分支独有提交，清前必须先推送/备份 |
| `~/TOPEMS-sparse`、`~/snapshots` | 保留 | 稀疏检出与快照，非任务残留 |
| `~/_work-*/_temp`、`~/_work-*/_actions` | 可清 | 任务临时/动作残留，runner 会重建 |
| `~/_work-*/TOPEMS` 工作副本 | 空闲时可清 | 各任务检出副本与构建产物；**须在 W=0、无 Worker 在用时清理**，在用工作区跳过；各副本无 `.git` 元数据，不能按分支判陈旧度 |
| `~/_work-*/_tool` | 保留 | runner 工具缓存，跨任务复用 |

> 编号映射：`_work-N` 与 runner 单元编号**非一一对应**，清理前须逐个确认目录当前未被占用；`_work-N` 与在用工作区的对应关系以现场 `ps`/目录锁为准。

> 内部清理属于删文件操作，不在只读巡检范围内；清理后再 compact，回收更彻底。

## 8. 关联

- 只读巡检：定时任务「WS04 compact 窗口只读巡检」，每小时第 7 分跑；判定口径为 W=0、9 Listener、无并行外部会话、CI 无 in_progress/queued；锁状态仅记录，不参与运行态阻断。
- 体积轨迹与历史回收记录：巡检日志 `patrol-ws04.log`（定时任务本地工作区，不入版本库）。
- 长期治理：按宿主 vhdx 体积阈值或每周低峰安排定期 compact；为 `_work`、sccache 设上限与自动轮转。
