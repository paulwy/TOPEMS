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
- **部署**：`ops/runner/systemd-apply.sh` 的 `/mnt/c/*` 行走 `cp`（drvfs 上 chmod/chown 无效），
  属主/ACL 由 Windows 侧 `icacls` 管，不触发 daemon-reload。
- **9p 令牌边界**：`/mnt/c` 读权限跟拉起 distro 的 `wsl.exe` 客户端身份走 —— 提权任务拉起的 distro 能读，
  普通会话重启的 distro 读不了。drift 对这种情形报 `UNREAD`，不静默通过。

## SSH 审计取证（WS03，2026-12-29）

WS03 的 `OpenSSH/Operational` ETW 通道坏了（事件在发、EventLog 不消费，重启与在线停 EventLog 都修不动，
详见 `docs/audit` 同期记录），审计改走 **`sshd -E` 文件日志 + VSS 快照**，粒度比 ETW 更强
（`Accepted publickey … from <ip> … SHA256:<fp>`）。两个工具（`C:\ProgramData\topems\tools\`）：

- `ws03-sshd-audit.ps1`：按需取证。开 VSS 快照读 `C:\ProgramData\ssh\logs\sshd.log`（该文件被 sshd 独占，
  普通读会“文件正由另一进程使用”），落一份快照副本，按 `-Pattern` 过滤或 `-Full` 全量输出。
- `ws03-sshd-harvest.ps1`：增量收割，由 SYSTEM 计划任务 `TOPEMS-WS03-SSHDLogHarvest` 每 15 分钟跑一次。
  用 `C:\ProgramData\topems\state\ws03-sshd-audit.state` 记上次读到的字符数，只把新增行按
  `<抓取时间> | <原行>` 追加进 `C:\ProgramData\topems\log\ws03-sshd-audit.log`，超过 20MB 轮转为 `.1`。
  时间戳是**抓取时间**，真实事件时间落在 [本批时间戳, 下一次抓取] 区间内。

放置口径：这两个脚本在 `tools/` 而不是 `bin/`；`bin/` 只放计划任务载荷。清单里对应
`/mnt/c/ProgramData/topems/tools/ws03-sshd-*.ps1` 两行，hosts 只写 WS03，避免其他台报 MISSING。
