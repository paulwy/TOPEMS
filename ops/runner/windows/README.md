# Windows 侧计划任务载荷（C:\ProgramData\topems\bin）

这些文件由 Windows 计划任务（S4U / HIGHEST）调用，运行面在 `C:\ProgramData\topems`，不在 Linux 侧。
2026-12-28 起入库，纳入 `systemd-manifest.tsv` 基线（path 用 `/mnt/c/ProgramData/topems/...` 的 WSL 视图）。

## 布局

- `shared/` 全池同一份：`wsl-keepalive.cmd`（锚点启动器，带幂等守卫）、`wsl-keepalive-run.cmd`、
  `wsl-idle-reload.ps1`、`runner-idle-maintain.ps1`
- `WSxx/` 该台特有：`wsl-watchdog.ps1`（6 台各自一份）、`runner-idle-wait.ps1`（WS04/WS07）、
  `window-reload-run.cmd`（WS03/WS04/WS07/WS08/WS10）、`ws01-runner-health.{ps1,sh}`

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
