# 宿主管理员 SSH 授权基线

八台 Windows 宿主的 `C:\ProgramData\ssh\administrators_authorized_keys` 统一基线。
建立日期 2026-12-29，停止「一把钥匙开八台」的改动也在同日。

## 一、共用钥匙（四把，仍挂在八台）

| 指纹 | 注释 | 允许来源 `from=` | 持钥方 | 用途 |
| --- | --- | --- | --- | --- |
| `SHA256:bIOgM2cyzeVeroOaQyte4qIJ4fFg4t1KAdeacSFIRM4` | `topems-deploy` | `192.168.130.6,192.168.100.104,192.168.110.61` | WS04 `admin`、xingzhai(110.61)；WS10 已于 #2468 收回（私钥归档 `C:\ProgramData\topems\archive-20261229\pc-deploy-key\`） | 部署与巡检；**常设管理权，永不回收**（2026-12-29 owner 拍板） |
| `SHA256:bg4GNgBN34Ax8hqMzbzyRLh1KZv0C0Tz7Op0Z5c/TuA` | `ws-pool@ws04` | `192.168.130.6,192.168.100.104` | WS04 WSL `tykj` | 池内互访（`systemd-drift.sh`、`lane-reconcile.sh`） |
| `SHA256:OppazDvdYafzDYi2shZsEY5G2XDtHcN/0rcvhUoSbPw` | `mac-to-ws09` | `192.168.110.95` | Mac.lan(110.95) | Mac 侧巡检 WS09；WS04 侧的私钥副本已于 2026-12-29 归档删除、`from` 收回（原从 WS04 发起的采集脚本改走 `ws-pool@ws04`） |
| `SHA256:FLKQFPaQ8J7lQbQ3SZMqUf+XuGc534Dv4fMXhdg25cs` | `air-ws@192.168.110.95` | `192.168.110.95` | air 开发机 | 开发机直连 |

`from=` 的取值来自 2026-12-29 对八台 `OpenSSH/Operational` 事件（Id=4，近 24h、按客户端端口去重）的实测来源集合，不是估算。

## 二、主机专用钥匙（2026-12-29 生成，同日下午全部回收）

每台宿主曾各持一把 `ws-deploy@ws04-<host>`，私钥由 WS04 生成并持有：`/home/tykj/.ssh/ws_keys/id_ws_<host>`（0600），
公钥以 `from="192.168.100.104,192.168.130.6"` 追加进该台授权文件，注释 `ws-deploy@ws04-<host>`。

**2026-12-29 全部回收（owner 拍板，八把 → 0 把）**：

- WS03 那把（`ws-deploy@ws04-ws03`）上午先拆：该钥 11:27:37 被用于一次外部「按旧基线重装工具」的换版；
- 其余七把（WS01/WS04/WS06/WS07/WS08/WS09/WS10）下午整体回收，八台授权文件各删本机行：**784B → 645B、五把 → 四把**，八台内容一致（sha256 前缀 `e32626cb938de363`，2026-12-29 12:53 实测）；
- WS04 `/home/tykj/.ssh/ws_keys/` 与 `ws_keys_gray/` 已清空，私钥移入 `/root/archive/ssh-ws_keys-20261229/`（WS03 那把）与 `/root/archive/ssh-ws_keys-recall-20261229/`（其余七把），目录 700；
- 回收后跨机一律走共用 `ws-pool@ws04`，实测 `id_ws_pool` 连八台全部返回正确主机名（WS01/WS03/WS04/WS06/WS07/WS08/WS09/WS10）。

下表是原八把指纹，仅存档备查——授权面已无对应行：

| 主机 | 指纹 | 状态 |
| --- | --- | --- |
| WS01 | `SHA256:V3hyZpfzo6C+QaC4sre5jWMeX1CRFGyCck2uUGbmmJQ` | 已回收 2026-12-29 12:53 |
| WS03 | `SHA256:K5RoXFpFodDG7…` | 已回收 2026-12-29 12:27 |
| WS04 | `SHA256:qyBaRrqPKqWsDxfT07oINoMnVXzlpIOx2K2grl4hnBI` | 已回收 2026-12-29 12:53 |
| WS06 | `SHA256:uuCLGZ1mPB/0g/p6X91LuZYPYyyhrOz+0g4CKX0LZBI` | 已回收 2026-12-29 12:53 |
| WS07 | `SHA256:gd3zmWdWumqM7dC3R0HKWJL7opCe6ZeESLNtTiDuy7A` | 已回收 2026-12-29 12:53 |
| WS08 | `SHA256:t8rjiAhM4+THMa4kB13omXKwAWs8j3sd7aAFg7wIsRg` | 已回收 2026-12-29 12:53 |
| WS09 | `SHA256:0/dBfcxrwOC3U1IprKa8NbCbSOfBGFg8y5PpigRRozs` | 已回收 2026-12-29 12:53 |
| WS10 | `SHA256:RMjYEbDDIKKc31ifn24RWQZI7dKY2HFQpHoeQeJzCKM` | 已回收 2026-12-29 12:53 |

### 灰度开关（当前状态：整条链路已作废，全部走共用钥匙）

脚本按台选钥匙的入口有两级，都不设时维持共用钥匙（行为与拆分前完全一致）：

1. 环境变量 `TOPEMS_SSH_KEY_DIR=<目录>`；
2. 环境变量没设时读 `/etc/topems/ssh-key-dir`（一行，`#` 可注释）。

目录里存在 `id_ws_<host 小写>` 就用它，否则回退 `id_ws_pool`。**单台灰度 = 只把那一台放进目录**。

2026-12-29 下午的灰度（WS03 单台，`ws_keys_gray/id_ws_ws03`）已收回，且当日随后专用钥整体回收，按台选钥匙已无对象：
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
- **授权面 = 共用四把钥 +（灰度中）CA 证书通道**：主机专用钥已于 2026-12-29 全部回收（八把 → 0 把），`administrators_authorized_keys` 里只剩共用四把（`topems-deploy` / `ws-pool@ws04` / `mac-to-ws09` / `air-ws@192.168.110.95`），基线 `ok=4 drift=0 extra=0`。原「专用钥稳定一周后回收共用钥」路线图随之作废。
- **`topems-deploy` 永久保留（owner 2026-12-29 拍板）**：WS04 管理员与 xingzhai(`192.168.110.61`，mini 管理机) 对八台的管理权是**常设权利**，`topems-deploy`（`SHA256:bIOgM2cy…`）必须长期留在授权面与基线里，**不得列入任何「共用钥回收」清单**。要收共用钥只能针对其他钥（`ws-pool@ws04` / `mac-to-ws09` / `air-ws@192.168.110.95`），且须先设计替代通道并单独拍板。

## 六、历史

- 2026-08~2026-12：四条钥匙按网段放行，私钥散落多机。
- 2026-12-29 上午：按实测来源收紧 `from=`；回收 WS10 非管理员用户 `pc` 手中的 `topems-deploy` 私钥到 `C:\ProgramData\topems\archive-20261229\pc-deploy-key\`（ACL 仅 SYSTEM/Administrators）。
- 2026-12-29 下午：WS03 专用钥拆除、灰度收回，WS04→WS03 改走池内钥（同 PR 同步基线文件与清单 sha）
- 2026-12-29 下午：生成并铺设八把主机专用钥匙（各台备份在 `C:\ProgramData\topems\archive-20261229\ak2\`），WS03 单台灰度；基线文件加 hosts 列，checker 支持按台期望集。
- 2026-12-29 下午：七把主机专用钥匙整体回收（八台授权文件 784B → 645B、五把 → 四把，sha256 前缀 `e32626cb938de363`），WS04 私钥目录清空归档，基线文件改为只登记共用四把；清单同日同步 sha。
- 2026-12-29 傍晚：SSH CA 短期证书在 WS03 单台灰度打通（`TrustedUserCAKeys` + 重启 sshd，证书登录与 Id=4 归因均实测）；CA 公钥与设计文档入库。

## 七、SSH CA 短期证书（P1 灰度：仅 WS03）

2026-12-29 起，WS03 额外信任一把 SSH CA（`ca-topems@xingzhai`，ed25519，`SHA256:YIv5z4fR+RWeCldNik6c2fwijbvnMDMGWn8pHLNdKGo`；私钥托管在 xingzhai mini，**不在 WS04**），
用 8h 短期证书登录，作为「共用长期钥」的第一条替代腿。设计、启用步骤、签发命令、审计证据、踩坑与回滚见
[`ca-topems.md`](./ca-topems.md)，CA 公钥在 [`ca-topems.pub`](./ca-topems.pub)。

- 宿主侧靠 `TrustedUserCAKeys C:\ProgramData\ssh\ca_topems.pub`（**必须写在 `Match` 块之前**）+ 重启 sshd 生效；
  `@cert-authority` 写法在 Windows OpenSSH 9.5p1 的 `administrators_authorized_keys` 上无效，别试。
- 证书登录在 `OpenSSH/Operational` Id=4 里带 `ID <key-id> (serial N) CA <指纹>`，可按签发记录归因——共用钥做不到。
- 其余七台未启用。`ssh-key-baseline.sh` 已补 CA 面断言：灰度名单（`TOPEMS_CA_HOSTS`，默认 `WS03`）内的台必须配 `TrustedUserCAKeys`，且三条硬判据全过——路径就是 `ca_topems.pub`、**指令行号在首个 `Match` 行之前**、`ca_topems.pub` 的**公钥指纹**等于 `TOPEMS_CA_FP`（默认即 WS03 登记的那把）；名单外的台只要出现该指令、或只留下 `ca_topems.pub` 文件，即判 `CA_EXTRA`。判据一律用指纹而非文件 sha：仓库内为 LF、宿主为 CRLF（96B / 97B），同一把钥两处字节不同，文件 sha 比对会恒红。汇总行带 `ca_ok=… ca_bad=…`，`ca_bad` 计入退出码 1。
- CA 私钥托管在 xingzhai（`192.168.110.61`，mini，不跑 lane）`~/.ssh/ca/id_ca_topems`（0600），**不在 WS04**；首版 WS04 CA 已停用，归档 `/root/archive/ssh-ca-20261229/ws04-ca-retired/`（700）。
- ACL 面也在同一脚本里判（第三段，取 SDDL）：`administrators_authorized_keys`（全台）与 `ca_topems.pub`（灰度台）必须 DACL 受保护、无 Deny/继承 ACE、`SY` 与 `BA` 各一条 FullControl、其他主体不带写权限；汇总行带 `acl_ok=… acl_bad=…`。判据与基线形态见 [`ca-topems.md`](./ca-topems.md) 第十节。
