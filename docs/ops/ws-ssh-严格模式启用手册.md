# WS03 / WS07 SSH 严格模式启用手册

2026-12-15 首次执行 OPS-001 后按要求回退：口令恢复 `123456`、`sshd_config` 恢复允许密码认证。
严格模式（仅公钥）**暂不启用**，需要时按本手册一次做完两台。

## 当前状态（2026-12-15 19:30）

| 主机 | 地址 | 口令 | sshd 认证 |
|---|---|---|---|
| WS03 | 192.168.110.60 | `123456` | publickey + password + keyboard-interactive |
| WS07 | 192.168.110.59 | `123456` | 同上 |

`sshd_config` 备份：`C:\ProgramData\ssh\sshd_config.bak-20261215`（注意：该备份是**弱配置**，仅用于回滚比对，不能拿来启用严格模式）。

## 启用步骤（两台各跑一次）

前置：确认没有脚本/计划任务依赖密码登录（`grep -rn "ssh.*admin@192.168.110" ~/ /etc` 之类先扫一遍），确认 RDP 不是唯一入口。

1. `ssh ws03` / `ssh ws07` 确认公钥免密可用（这是启用后唯一的入口）。
2. 改强口令（`Set-LocalUser` 比 `net user` 可靠，WS07 的默认 shell 是 cmd，`net user` 走 ssh 会报"拒绝访问"）：
   ```powershell
   Set-LocalUser -Name admin -Password (ConvertTo-SecureString '新口令' -AsPlainText -Force)
   ```
3. 收敛认证（脚本 `ws_harden.ps1` 曾放在 `C:\Windows\Temp`，可能已被清理，按下面 4 行重写）：删掉 `sshd_config` 里所有 `PasswordAuthentication` / `PubkeyAuthentication` / `KbdInteractiveAuthentication` / `ChallengeResponseAuthentication` 行，追加：
   ```
   PubkeyAuthentication yes
   PasswordAuthentication no
   KbdInteractiveAuthentication no
   ```
   （`KbdInteractiveAuthentication` 必须一起关，否则键盘交互式仍可用口令登录。）
4. `Restart-Service sshd`，然后从 air 复验：
   ```bash
   ssh ws03 'echo OK'                                                    # 应成功
   ssh -o PreferredAuthentications=password,keyboard-interactive \
       -o PubkeyAuthentication=no -o BatchMode=yes admin@ws03 'echo x'    # 应 403
   ```
5. 记一条：`22/3389 仍对全网段开放`，严格模式不等于收口，防火墙规则要单独做。

## 回退（若启用后有人掉线）

口令改回可用值 + 把 `PasswordAuthentication` / `KbdInteractiveAuthentication` 置 `yes` + `Restart-Service sshd`，公钥登录不受影响，所以回退不需要物理接触。
