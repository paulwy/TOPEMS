# Windows 侧计划任务载荷（C:\ProgramData\topems\bin）

这些文件由 Windows 计划任务（S4U / HIGHEST）调用，运行面在 `C:\ProgramData\topems`，不在 Linux 侧。
2026-12-28 起入库，纳入 `systemd-manifest.tsv` 基线（path 用 `/mnt/c/ProgramData/topems/...` 的 WSL 视图）。

## 布局

- `shared/` 全池同一份：`wsl-keepalive.cmd`（锚点启动器，带幂等守卫）、`wsl-keepalive-run.cmd`、
  `wsl-idle-reload.ps1`、`runner-idle-maintain.ps1`
- `WSxx/` 该台特有：`wsl-watchdog.ps1`（6 台各自一份）、`runner-idle-wait.ps1`（WS04/WS07）、
  `window-reload-run.cmd`（WS03/WS04/WS07/WS08/WS10）、`ws01-runner-health.{ps1,sh}`
- `WS03/ws03-sshd-{audit,harvest}.ps1` 不落 `bin/`，目标路径是 `C:\ProgramData\topems\tools\`
  （与计划任务载荷分开存放，避免给 `bin` 制造「非任务载荷」的混淆）。用途见下节「SSH 审计取证」。

## 口径

- **字节即真相**：仓库文件 sha 与宿主实际文件逐台一致；本期是「v0 现状导入」，历史分叉不强行合并，
  要收敛就单独立 PR。
- **编码照旧**：`wsl-watchdog.ps1` / `wsl-idle-reload.ps1` / `runner-idle-*.ps1` 是 GBK；
  `ws01-runner-health.ps1` 是 UTF-8。没有实测不要批量转码。`.cmd` 必须 CRLF + 纯 ASCII
  （LF-only 或含坏字节会让 cmd 把注释行撕成命令）。
- **判据是「锚点进程恰 1」**：`wsl-keepalive.cmd` 带幂等守卫，锚点已存在时任务立刻退出、状态变 Ready，
  所以不能拿「任务 Running」当存活信号。
- **发行版来自事实表（2027-01-02）**：`wsl-keepalive.cmd` 先按 `%COMPUTERNAME%` 从
  `C:\ProgramData\topems\host-ip.tsv` 第 3 列取 distro（清单登记、可 drift 校验），取不到才用任务动作里的
  `RUNNER_WSL_DISTRO`，再退回 `Ubuntu`；解析结果每轮单行覆盖到 `state\wsl-keepalive-distro.txt`。
  因此「哪台跑哪个发行版」只有一处真相，不再靠 8 份任务 XML 里的 `set`。
  读取时先用 `findstr /b /r "^WS[0-9]"` 筛出数据行再交给 `for /f`：事实表带中文注释且 LF 行尾，cmd 在 936 代码页
  下会吞掉注释后的 LF，把第一行数据（WS04）粘进注释块而静默失配（2027-01-02 实测），findstr 按字节分行可免疫。
- **部署**：`ops/runner/systemd-apply.sh` 的 `/mnt/c/*` 行走 `cp`（drvfs 上 chmod/chown 无效），
  属主/ACL 由 Windows 侧 `icacls` 管，不触发 daemon-reload。
- **9p 令牌边界**：`/mnt/c` 读权限跟拉起 distro 的 `wsl.exe` 客户端身份走 —— 提权任务拉起的 distro 能读，
  普通会话重启的 distro 读不了。drift 对这种情形报 `UNREAD`，不静默通过。

## SSH 审计取证（WS03，2026-12-29，2026-12-29 二次更正）

**结论更正**：WS03 的 `OpenSSH/Operational` 通道本身没有问题（`wevtutil gp` 正常、通道 enabled、
注册表与 WS09 一致、evtx 换新后仍为 0）。真正的开关是 **`sshd -E`**：同机同二进制（9.5.4.1）A/B 验证 ——
不带 `-E` 时 sshd 注册提供程序并写事件（抓包 `ETL=57344B`、20 条；通道 `REC` 0→29，含
`Accepted publickey … SHA256:<fp>`）；带 `-E` 时一条不写（`ETL=8192B`、0 条）。**`-E` 与 ETW 互斥**，
服务启动带 `-E` 就等于把 ETW 静默关掉。

因此 WS03 的服务 ImagePath 改为 **不带 `-E`**（`"C:\Windows\System32\OpenSSH\sshd.exe"`），
审计证据源从「`sshd.log` + VSS」改为 **ETW 通道增量收割**，粒度同样含
`Accepted publickey … from <ip> … SHA256:<fp>`，且 evtx 可直接读、不再需要 VSS 快照与独占锁绕行。

- `ws03-sshd-harvest.ps1`：增量收割，由 SYSTEM 计划任务 `TOPEMS-WS03-SSHDLogHarvest` 每 15 分钟跑一次。
  用 `C:\ProgramData\topems\state\ws03-sshd-etw-cursor.state` 记上次的 `RecordId`，经
  `Get-WinEvent -LogName 'OpenSSH/Operational'` 取新增事件，按 `<事件时间> | <消息>` 追加进
  `C:\ProgramData\topems\log\ws03-sshd-audit.log`，超过 20MB 轮转为 `.1`。
  通道被清空/轮转（cursor > max）时写一行 `[harvest] channel cursor …` 标记并从 0 重来；
  单次取数上限 20000，若跳过区间会写 `[harvest] GAP …`，不静默丢。
  时间戳是**事件时间**（不再有「抓取时间 vs 真实时间」的区间误差）。
  每次运行还会比对自身 sha 并记进日志：首跑写 `[harvest] self sha <16位> (baseline)`，之后脚本被换过写
  `[harvest] self sha <旧> -> <新> (harvest script replaced)` —— 口径是「审计脚本被换」必须能在审计日志里看见，
  不能只依赖 `systemd-drift.sh` 的 5 分钟巡检（巡检只报不修，且跨 9p 视图）。
- `ws03-sshd-audit.ps1`：按需取证，保留原样（开 VSS 快照读 `sshd.log`，`-Pattern`/`-Full`）。
  仅用于翻查 `-E` 时代的历史文件日志（`C:\ProgramData\ssh\logs\sshd.log` 已停止增长，归档保留）。

放置口径：这两个脚本在 `tools/` 而不是 `bin/`；`bin/` 只放计划任务载荷。清单里对应
`/mnt/c/ProgramData/topems/tools/ws03-sshd-*.ps1` 两行，hosts 只写 WS03，避免其他台报 MISSING。
- **`-E` 与 ETW 互斥**：Windows OpenSSH 的 `sshd -E <file>` 只写文件日志、不写 ETW。要 ETW 就别加 `-E`，两者不可兼得。
