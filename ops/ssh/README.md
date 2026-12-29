# 宿主管理员 SSH 授权基线

八台 Windows 宿主的 `C:\ProgramData\ssh\administrators_authorized_keys` 统一基线。
建立日期 2026-12-29，停止「一把钥匙开八台」的改动也在同日。

## 一、共用钥匙（四把，仍挂在八台）

| 指纹 | 注释 | 允许来源 `from=` | 持钥方 | 用途 |
| --- | --- | --- | --- | --- |
| `SHA256:bIOgM2cyzeVeroOaQyte4qIJ4fFg4t1KAdeacSFIRM4` | `topems-deploy` | `192.168.130.6,192.168.100.104,192.168.110.61,192.168.100.106` | WS04 `admin`、xingzhai(110.61)、WS10（已归档至系统目录） | 部署与巡检 |
| `SHA256:bg4GNgBN34Ax8hqMzbzyRLh1KZv0C0Tz7Op0Z5c/TuA` | `ws-pool@ws04` | `192.168.130.6,192.168.100.104` | WS04 WSL `tykj` | 池内互访（`systemd-drift.sh`、`lane-reconcile.sh`） |
| `SHA256:OppazDvdYafzDYi2shZsEY5G2XDtHcN/0rcvhUoSbPw` | `mac-to-ws09` | `192.168.110.95,192.168.130.6,192.168.100.104` | Mac.lan(110.95)、WS04 | Mac 侧巡检 WS09 |
| `SHA256:FLKQFPaQ8J7lQbQ3SZMqUf+XuGc534Dv4fMXhdg25cs` | `air-ws@192.168.110.95` | `192.168.110.95` | air 开发机 | 开发机直连 |

`from=` 的取值来自 2026-12-29 对八台 `OpenSSH/Operational` 事件（Id=4，近 24h、按客户端端口去重）的实测来源集合，不是估算。

## 二、主机专用钥匙（七把，2026-12-29 起；WS03 那把当日已拆除）

每台宿主**只再信任自己那把**，钥匙由 WS04 生成并持有：`/home/tykj/.ssh/ws_keys/id_ws_<host>`（0600），
公钥以 `from="192.168.100.104,192.168.130.6"` 追加进该台授权文件，注释 `ws-deploy@ws04-<host>`。

| 主机 | 指纹 |
| --- | --- |
| WS01 | `SHA256:V3hyZpfzo6C+QaC4sre5jWMeX1CRFGyCck2uUGbmmJQ` |
| WS04 | `SHA256:qyBaRrqPKqWsDxfT07oINoMnVXzlpIOx2K2grl4hnBI` |
| WS06 | `SHA256:uuCLGZ1mPB/0g/p6X91LuZYPYyyhrOz+0g4CKX0LZBI` |
| WS07 | `SHA256:gd3zmWdWumqM7dC3R0HKWJL7opCe6ZeESLNtTiDuy7A` |
| WS08 | `SHA256:t8rjiAhM4+THMa4kB13omXKwAWs8j3sd7aAFg7wIsRg` |
| WS09 | `SHA256:0/dBfcxrwOC3U1IprKa8NbCbSOfBGFg8y5PpigRRozs` |
| WS10 | `SHA256:RMjYEbDDIKKc31ifn24RWQZI7dKY2HFQpHoeQeJzCKM` |

八把均已实测：`ssh -i ws_keys/id_ws_<host> -o IdentitiesOnly=yes admin@<ip>` 全部 `NEWKEY_OK`。

### 灰度开关（当前状态：已收回，全部走共用钥匙）

脚本按台选钥匙的入口有两级，都不设时维持共用钥匙（行为与拆分前完全一致）：

1. 环境变量 `TOPEMS_SSH_KEY_DIR=<目录>`；
2. 环境变量没设时读 `/etc/topems/ssh-key-dir`（一行，`#` 可注释）。

目录里存在 `id_ws_<host 小写>` 就用它，否则回退 `id_ws_pool`。**单台灰度 = 只把那一台放进目录**。

2026-12-29 下午的灰度（WS03 单台，`ws_keys_gray/id_ws_ws03`）已收回：
- `ws_keys_gray/` 清空，WS03 的私钥归档，`/etc/topems/ssh-key-dir` 不存在 ⇒ 两级入口都不设，全台回退 `id_ws_pool`；
- 顺带修掉一个错名配置：此前 `/etc/topems/ssh-key-di`（少一个 `r`）写了 `ws_keys_gray` 路径，
  两个脚本读的是 `ssh-key-dir`，所以这条灰度开关**从未真正生效**（这正是 11:27 那次只能手工指定钥的原因）。
  该文件已移入 `/root/archive/etc-topems-20261229/ssh-key-di.typo-retired`。

用 `-i` 时必须同时带 `-o IdentitiesOnly=yes`：否则 ssh-agent 里的旧钥匙会先被服务器接受，
灰度看起来"生效"、审计日志里却还是旧指纹——2026-12-29 实测踩过一次。

## 三、规则

1. **每条钥匙必须带 `from=`**，且只列实测来源 IP。禁止用 `/24` 网段放行——改前四条钥匙各自放开 `100/110/130` 三段，等于三个网段内任何主机都能登全部宿主。
2. **私钥只允许放在 `SYSTEM` / `Administrators` 可读的位置**（如 `C:\ProgramData\topems\` 下的归档目录）。非管理员用户的 profile（`C:\Users\<user>\.ssh`）内不得存在任何能登宿主的私钥。
3. **改这个文件必须按顺序**：备份到 `archive-<日期>` → 原位替换（不允许先删后加）→ 用一条新连接实测 → 失败立即回滚。改本机（WS04）放在最后做；WS04 自身只能通过 ssh 回环（管理员令牌）改，普通 PowerShell 会话是过滤令牌，写不动 `C:\ProgramData`。
4. **改完必须复核**：`bash ops/runner/ssh-key-baseline.sh` 要求八台全部 `drift=0`；单台用 `--host WS04`。
5. **清单里每行都带 hosts 列**（`all` 或逗号分隔主机名）：某台出现不属于它的专用钥匙会被判 `EXTRA`，不是只看指纹在不在。

## 四、校验

```bash
bash ops/runner/ssh-key-baseline.sh            # 八台
bash ops/runner/ssh-key-baseline.sh --host WS04
bash ops/runner/ssh-key-baseline.sh --brief    # 只列有问题的台
```

只读脚本：只取指纹比对，不写文件、不 ssh 改任何东西。退出码 0 全一致 / 1 有漂移 / 2 基线缺失或主机不可达。
已挂进 `runner-health.sh`（只在 WS04、每小时一次），结果进 `/var/log/runner-health.log`，前缀 `ak-baseline`。

## 五、已知缺口与后续

- **WS03 的 `OpenSSH/Operational` 已恢复**：2026-12-29 复核该通道 `IsEnabled=True`、有事件，并且 `sshd.log`+VSS 兜底与 15 分钟收割任务（`TOPEMS-WS03-SSHDLogHarvest`）在跑，`ws03-sshd-audit.log` 已有 401 条 `Accepted publickey`。审计面不再是空的；此前"24h accepts=0"的结论作废。
- **共用钥匙回收**：八台专用钥匙稳定运行一周后，把 `topems-deploy` / `ws-pool@ws04` 从八台授权文件移除，脚本切到 `ws_keys`（整目录），再删清单里的共用行。回收前这两行不能删，否则 checker 报 `MISSING`。

## 六、历史

- 2026-08~2026-12：四条钥匙按网段放行，私钥散落多机。
- 2026-12-29 上午：按实测来源收紧 `from=`；回收 WS10 非管理员用户 `pc` 手中的 `topems-deploy` 私钥到 `C:\ProgramData\topems\archive-20261229\pc-deploy-key\`（ACL 仅 SYSTEM/Administrators）。
- 2026-12-29 下午：WS03 专用钥拆除、灰度收回，WS04→WS03 改走池内钥（同 PR 同步基线文件与清单 sha）
- 2026-12-29 下午：生成并铺设八把主机专用钥匙（各台备份在 `C:\ProgramData\topems\archive-20261229\ak2\`），WS03 单台灰度；基线文件加 hosts 列，checker 支持按台期望集。
