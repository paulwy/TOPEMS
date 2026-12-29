# 宿主管理员 SSH 授权基线

八台 Windows 宿主的 `C:\ProgramData\ssh\administrators_authorized_keys` 统一基线。
建立日期 2026-12-29，落地时八台 sha256 一致 `E32626CB938DE363`（前值 `158534FC148AFBBB`）。

## 一、钥匙清单

| 指纹 | 注释 | 允许来源 `from=` | 持钥方 | 用途 |
| --- | --- | --- | --- | --- |
| `SHA256:bIOgM2cyzeVeroOaQyte4qIJ4fFg4t1KAdeacSFIRM4` | `topems-deploy` | `192.168.130.6,192.168.100.104,192.168.110.61,192.168.100.106` | WS04 `admin`、xingzhai(110.61)、WS10（已归档至系统目录） | 部署与巡检 |
| `SHA256:bg4GNgBN34Ax8hqMzbzyRLh1KZv0C0Tz7Op0Z5c/TuA` | `ws-pool@ws04` | `192.168.130.6,192.168.100.104` | WS04 WSL `tykj` | 池内互访（`systemd-drift.sh`、`lane-reconcile.sh`） |
| `SHA256:OppazDvdYafzDYi2shZsEY5G2XDtHcN/0rcvhUoSbPw` | `mac-to-ws09` | `192.168.110.95,192.168.130.6,192.168.100.104` | Mac.lan(110.95)、WS04 | Mac 侧巡检 WS09 |
| `SHA256:FLKQFPaQ8J7lQbQ3SZMqUf+XuGc534Dv4fMXhdg25cs` | `air-ws@192.168.110.95` | `192.168.110.95` | air 开发机 | 开发机直连 |

`from=` 的取值来自 2026-12-29 对八台 `OpenSSH/Operational` 事件（Id=4，近 24h、按客户端端口去重）的实测来源集合，不是估算。

## 二、规则

1. **每条钥匙必须带 `from=`**，且只列实测来源 IP。禁止用 `/24` 网段放行——改前四条钥匙各自放开 `100/110/130` 三段，等于三个网段内任何主机都能登全部宿主。
2. **私钥只允许放在 `SYSTEM` / `Administrators` 可读的位置**（如 `C:\ProgramData\topems\` 下的归档目录）。非管理员用户的 profile（`C:\Users\<user>\.ssh`）内不得存在任何能登宿主的私钥。
3. **改这个文件必须按顺序**：备份到 `archive-<日期>` → 原位替换（不允许先删后加）→ 用一条新连接实测 → 失败立即回滚。改本机（WS04）放在最后做，脚本内自测两个网卡，0/2 通过即回滚。
4. **改完必须复核**：`bash ops/runner/ssh-key-baseline.sh` 要求八台全部 `drift=0`；单台用 `--host WS04`。

## 三、校验

```bash
bash ops/runner/ssh-key-baseline.sh            # 八台
bash ops/runner/ssh-key-baseline.sh --host WS04
bash ops/runner/ssh-key-baseline.sh --brief    # 只列有问题的台
```

只读脚本：只取指纹比对，不写文件、不 ssh 改任何东西。退出码 0 全一致 / 1 有漂移 / 2 基线缺失或主机不可达。

## 四、已知缺口

- **WS03 的 `OpenSSH/Operational` 近 24h `accepts=0`**（其余七台 2100+）。授权本身正常，但该台登录审计面是空的，待查日志服务与 `ProgramData\ssh\logs` 配置。
- 仍存在「一把 `topems-deploy` 开八台」的横向风险。按主机拆分钥匙需要新增 8 把主机专用钥匙并同步改 `ops/runner/{lane-reconcile,deploy-mirror-sync,webhook-rollout,systemd-drift}.sh` 的调用点，属跨仓库改动，另开 PR。

## 五、历史

- 2026-08~2026-12：四条钥匙按网段放行，私钥散落多机。
- 2026-12-29：按实测来源收紧 `from=`；回收 WS10 非管理员用户 `pc` 手中的 `topems-deploy` 私钥到 `C:\ProgramData\topems\archive-20261229\pc-deploy-key\`（ACL 仅 SYSTEM/Administrators）。
