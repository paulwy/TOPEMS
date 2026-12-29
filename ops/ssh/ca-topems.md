# TOPEMS SSH CA 短期证书（P1 灰度）

状态：**已全八台生效（2026-12-29 19:09）**。2026-12-29 17:49 首版在 WS03 落地并实测；18:39 CA 本体迁至 xingzhai（mini）并换新；19:03–19:09 按 owner「确认，执行」把 `TrustedUserCAKeys` 铺到其余七台（WS01/WS04/WS06/WS07/WS08/WS09/WS10），八台 `sshd -T` 全部回显 `C:\ProgramData\ssh\ca_topems.pub`，`sshd` 全 Running、22 端口全 Listen。新 CA 的**正向签发—登录只在 WS03 实测过**，其余七台待 owner 在 mini 签证书各验一次（§十 末「仍未验证」）。
定位：为「共用长期钥」准备替代通道。先单台灰度验证「可归因、可撤销、不破基线」，再按台推进；
`topems-deploy` 属常设管理权（owner 2026-12-29 拍板），**不在任何回收对象里**。

## 一、CA 本体与托管位置

| 项 | 值 |
| --- | --- |
| 类型 | ed25519 |
| 公钥 | `ca-topems@xingzhai`，`SHA256:YIv5z4fR+RWeCldNik6c2fwijbvnMDMGWn8pHLNdKGo`（本目录 `ca-topems.pub`，100B/单行；宿主侧文件 sha256 `4ebab26659c9…`） |
| 私钥托管 | xingzhai（`192.168.110.61`，mini，**不跑 lane**）`~/.ssh/ca/id_ca_topems`（`0600`），由 owner 在 mini 侧生成，**私钥从未经过 WS04 与聊天渠道**；WS04 侧已无 CA 私钥 |
| 旧 CA 归档 | 首版 WS04 CA `ca-topems@ws04`（`SHA256:G1xecqhc…`）私钥已停用，移 `/root/archive/ssh-ca-20261229/ws04-ca-retired/`（目录 `700`）；mini 侧备份由 owner 自持 |
| 已退役 | RSA 3072 CA `ca-topems-rsa@ws04`（`SHA256:1CCoqABnzqWQEH1bTormhewrR0v6wTuqWAbptPyHCoA`）仅用于对照实验：证书可通，但密钥尺寸与收益不符，已移 `/root/archive/ssh-ca-20261229/retired/` 并从宿主信任文件撤出 |

托管口径（2026-12-29 owner 拍板后调整）：**CA 私钥不在跑 CI 的机器上**。WS04 的 runner 以 `tykj` 运行、该用户在 WSL 内 `NOPASSWD: ALL`、属 `docker` 组，任何 CI job 在 WS04 上等价 root，所以「与共用钥同目录 0600」不构成隔离；改为在 mini 侧生成与保管。
退役件仍一律移 `/root/archive/…`（700）。Windows 侧规则「非管理员 profile 内不得存在能登宿主的私钥」不受影响——CA 私钥不落 Windows。

## 二、宿主侧启用（每台三步，缺一不可）

1. **落 CA 公钥**：`C:\ProgramData\ssh\ca_topems.pub`（单行；`icacls /inheritance:r /grant SYSTEM:(F) /grant "BUILTIN\Administrators":(F)`）。
2. **sshd_config 指令**：`TrustedUserCAKeys C:\ProgramData\ssh\ca_topems.pub`，**必须插在 `Match` 行之前**；
   `& sshd.exe -T -f <候选配置>` 必须回显该路径才允许安装。
3. **重启 sshd**（Windows 无 reload）：S4U 一次性任务 `TOPEMS-SSHD-CA-Restart`（`admin` / S4U / `RunLevel Highest`），
   脚本 `restartsshd.ps1`（`Start-Sleep 3` → `Restart-Service sshd -Force` → 记 `service=` 状态），跑完注销任务。
   日志 `C:\Windows\Temp\ws03-restart.log`。

## 三、签发与登录

```bash
# 在 xingzhai（mini）上执行；key-id 约定 <持有人>@<签发机>/<用途>/<日期T时刻>
ssh-keygen -q -s ~/.ssh/ca/id_ca_topems -I "xingzhai@xingzhai/<用途>/<日期T时刻>" -n admin -V +8h -z <serial> <key>.pub
ssh -F /dev/null -o IdentitiesOnly=yes -o PreferredAuthentications=publickey -o BatchMode=yes \
    -i <key> -o CertificateFile=<key>-cert.pub admin@<host>
```

当前约定：TTL 8h、principal `admin`、serial 单调递增（`ssh-keygen -Lf` 可读）、key-id 里带签发时刻。

## 四、审计归因（实测证据）

WS03 `OpenSSH/Operational` Id=4：

```
sshd: Accepted publickey for admin from 192.168.100.104 port 61158 ssh2: ED25519-CERT
  SHA256:dU4j3U8rwKNSyjroUEhfjfYvSJuhwqvQybOfBLCH0RE
  ID tykj@ws04-ed/2026-12-29T13:49 (serial 2) CA ED25519 SHA256:G1xecqhcJzS4eu1Ydhyan5RQQIicJ3mZCtUX9qnZRcw
  ← 旧 CA（`ca-topems@ws04`）的取证，保留作格式样例：换 CA 只换指纹，key-id / serial 字段不变
```

证书指纹、key-id（谁/何时签发）、serial、CA 指纹齐全 —— 这是共用钥做不到的归因能力，也是 P1 的主要收益。

## 五、踩坑（均已实测，勿重走）

1. **`@cert-authority * …` 不能写在 Windows 的 `administrators_authorized_keys` 里**：OpenSSH 9.5p1 上 ed25519、RSA 两种 CA 均被拒
   （客户端 `-v` 已 Offered `ED25519-CERT`，服务器仍回 `Permission denied`），必须走 `TrustedUserCAKeys`。
2. **`TrustedUserCAKeys` 追加到 `sshd_config` 末尾无效**：文件末尾是 `Match Group administrators` 块，指令落在 `Match` 内被静默忽略，
   `sshd -T` 回 `trustedusercakeys none` 且 `rc=0`。必须前置到 `Match` 之前并断言回显。
3. **`sshd -d -p 2222` 调试不可用**：2222 被防火墙挡（connect timed out），不要在灰度机上指望这个法子。
4. **测试证书必须 `-F /dev/null` + `IdentitiesOnly=yes`**：`~/.ssh/config` 的 `IdentityFile`、或 agent 里的旧钥，会在证书被拒后顶替成功，
   造成「证书通了」的假阳性（2026-12-29 踩过一次）。
5. **CA 信任文件内容变更立即生效，不需重启**：撤掉 RSA CA 行后同一张证书当场 `Permission denied`，ed25519 证书不受影响；
   但 **`sshd_config` 改动必须重启**。
6. **远端 `.ps1` 必须纯 ASCII**（含中文注释会被按 GBK 解码，ParseError）；带引号的内联 `powershell -Command` 会被吃掉引号，
   一律写成 `.ps1` 用 `-File` 调；PowerShell 里调用可执行要 `& $exe -T -f $f`（`$exe -T` 语法错误）。

## 六、回滚与吊销

- **单台回滚**：删 `sshd_config` 里那一行 `TrustedUserCAKeys` + 重启 sshd。备份与母本：
  `C:\ProgramData\topems\archive-20261229\sshd_config.bak-20261229-134711`、`C:\ProgramData\ssh\sshd_config.orig-ca`。
  `ca_topems.pub` 可留着（无指令即不信任）。
- **吊销 CA**：从 `ca_topems.pub` 删行，立即生效（无需重启）。
- **吊销单张证书**：当前只有 8h TTL 兜底（无 KRL），故 TTL 就是吊销窗口。

- **换 CA（整把替换）**：换 CA 和「基线认为哪把 CA 对」是同一个变更的两半，**必须在同一个 PR 里**完成前三项，否则八台巡检恒报 `CA_DRIFT`：
  1. `ops/ssh/ca-topems.pub` 换成新公钥——尽量直接落宿主原字节，避免 LF/CRLF 差异造成同钥不同 sha；
  2. `ops/runner/ssh-key-baseline.sh` 的 `CA_FP` 默认值换成新公钥指纹（`ssh-keygen -lf` 的 `SHA256:…`）；
  3. `ops/runner/systemd-manifest.tsv` 回填脚本新 sha（脚本一改 sha 必变）与 `ca_topems.pub` 那行的宿主 sha；
  4. 分发后 WS03 重启 sshd（Windows 无 reload），再八台 `systemd-drift.sh --local` + 全量 `ssh-key-baseline.sh` 复验，期望 `drift=0`、`ca_ok=8 ca_bad=0`。
  两个方向都不静默放行，这是有意设计：只改宿主 pub 不改 `CA_FP` → `CA_DRIFT`（期望值过期）；只改 `CA_FP` 不改宿主 pub → `CA_DRIFT`（宿主没换）。
  2026-12-29 第一次换 CA（`ca-topems@ws04` → `ca-topems@xingzhai`）就是只改了 pub、漏了 `CA_FP`，巡检当场报 `ca_bad=1`，按本清单补齐后转 `ca_ok=8`。

## 七、灰度边界与待拍板

- 覆盖范围：**全八台**（2026-12-29 19:03–19:09 扩铺，见 §十一）。每台都有 `C:\ProgramData\ssh\ca_topems.pub`（100B、`D:PAI` 仅 SY/BA、指纹 `SHA256:YIv5z4fR+…`）且 `sshd_config` 首行为 `TrustedUserCAKeys`；基线 `CA_ON_HOSTS` 默认已改为八台全列，名单外再出现指令或 pub 仍判 `CA_EXTRA`（留判据，避免边界被悄悄改回来）。
- 基线不受影响：`ssh-key-baseline.sh` 只比对 `administrators_authorized_keys`，CA 面单列；灰度后八台 `ok=32 drift=0 missing=0 extra=0`、
  `systemd-drift.sh` 全量 `ok=470 drift=0`。
- 待拍板：① 证书 TTL（现 8h）与 CA 私钥是否加口令 / 双人保管；② principal 是否按人分（现统一 `admin`）；
  ③ ~~灰度满一周（至 2026-01-05）后的推开节奏~~ 与共用钥回收顺序 —— 推开节奏作废：owner 2026-12-29 晚「确认，执行」，扩铺未等满一周即推到八台；回收顺序仍按第 4 项拍板「外部设备优先」执行；④ ~~`sshd_config` 与 `ca_topems.pub` 不在清单覆盖范围（巡检盲区）~~ ——
  **已关闭（2026-12-29）**：CA 面由 `ssh-key-baseline.sh` 的 CA 段断言，三项硬判据为「指令在首个 `Match` 之前」「路径为 `ca_topems.pub`」
  「公钥指纹 = `CA_FP`」，另加「未登记台出现指令或留 pub 即 `CA_EXTRA`」；汇总行 `ca_ok/ca_bad` 计入退出码。
  `ca_topems.pub` 本体是否再单列进 `systemd-manifest.tsv` 仍延后（§六 3：等 CA 在 mini 落定后一次到位）。

## 八、owner 拍板记录（2026-12-29，四项）

1. **CA 私钥迁出 runner 宿主**：目标是 xingzhai（`192.168.110.61`，mini，不跑 lane）。理由是 WS04 的 runner 以 `tykj` 运行、
   该用户在 WSL 内 `NOPASSWD: ALL`、属 `docker` 组，**任何 CI job 在 WS04 上等价 root**，所以 CA 私钥放哪一级目录都不构成隔离；
   只有换机器才改变信任域。ADR 要点：此决定**偏离**「私钥托管与共用钥同约定（WS04 `/home/tykj/.ssh`）」的口径，按「保护等级优先」处理。
   落地方式：mini 侧新生成 CA，只回传公钥（私钥不经过 WS04、不经过任何聊天渠道）；WS04 侧旧 CA 归入 `/root/archive/` 并停用。
   当前阻塞：WS04 → `110.61` **无授权通道**（`id_ws_pool` / `id_xingzhai_topems` / `id_ed25519_topems` × `admin`/`tykj` 全部
   `Permission denied`），需在 mini 上手动作一次。
2. **证书 TTL 保持 8h**（不缩到 2h）。归因改进照做：key-id 规范为 `<持有人>@<签发机>/<用途>/<签发时刻>`，例如
   `tykj@xingzhai/ops-drift/2027-01-06T09:00`；`principal` 保持 `admin`（Windows 侧登录账户只有 `admin`，principal 必须等于账户名，无法按人分）。
3. **巡检**：`ssh-key-baseline.sh` 增加 CA 面断言（本文件 §五 的盲区已关闭；位置 / 路径 / 指纹三条判据 + 越界 pub，见 §五 ④）；`ca_topems.pub` 单独纳管到 `systemd-manifest.tsv`
   延到 CA 在 mini 上落定后一次到位，避免同一行 sha 连改两次。
4. **共用钥回收顺序改为「外部设备优先」**：`mac-to-ws09`、`air-ws@192.168.110.95`（持钥方是管不到的外部机器，属真第三方长期权）先行；
   `ws-pool@ws04` 放最后——它与 CI job 同机同信任域，在 CA 未迁出 WS04 前回收它只有形式收益。`topems-deploy` 永久保留不变。

### 已知风险（记录，不隐藏）

WS04 的 `/home/tykj/.ssh` 里除 `id_ws_pool` 外还有 `id_ed25519_topems`、`id_topems_pool`、`userkey_topems`、`id_xingzhai_topems`
四把私钥，全部在 CI job 可读面内；CA 私钥迁走后这个面仍在，属既有问题，需单独一轮处理。

## 九、迁移执行记录（2026-12-29 18:39）

| 项 | 值 |
| --- | --- |
| 新 CA | `ca-topems@xingzhai`，ed25519，`SHA256:YIv5z4fR+RWeCldNik6c2fwijbvnMDMGWn8pHLNdKGo`，私钥 `~/.ssh/ca/id_ca_topems`（mini，0600） |
| WS03 信任文件 | `C:\ProgramData\ssh\ca_topems.pub`：97B（旧）→ 100B，sha256 `4ebab26659c9a34508d71eb986b41ae1e15eecf52beab9f51cf199da8b173019`；备份 `C:\ProgramData\topems\archive-20261229\ca_topems.pub.bak-20261229-143936-ws04ca`；ACL 仅 SYSTEM/Administrators |
| 生效方式 | 仅替换文件内容，`sshd_config` 路径未变 ⇒ **无需重启**；旧 CA 证书当场 `Permission denied` |
| 回归 | 池内钥 `POOL-OK`；`ssh-key-baseline.sh --host WS03` → `ca=on`、`ca_bad=0`（CA_FP 随本 PR 同步为新指纹） |
| WS04 侧 | `id_ca_topems`(私) 与 `.pub` 移入 `/root/archive/ssh-ca-20261229/ws04-ca-retired/`；`/home/tykj/.ssh` 内已无 `id_ca_*` |
| 清单 | `systemd-manifest.tsv` 新增 `/mnt/c/ProgramData/ssh/ca_topems.pub`（hosts=WS03，源 `ops/ssh/ca-topems.pub`）；`ssh-key-baseline.sh` 行 sha 随 `CA_FP` 变更同步 |
| **仍未验证** | 新 CA 的正向签发—登录链路：私钥只在 mini，需在 mini 签一张证书并登录 WS03 一次，之后补 `Id=4` 新指纹证据 |
| ACL 断言 | 已由 #2491 落地（判据与实测见 §十）；本行原写「未纳入断言、建议后续补」，已过期——避免后来者照它重做一遍 |

## 十、ACL 断言（2026-12-29 补充）

`ssh-key-baseline.sh` 第三段把 `administrators_authorized_keys`（全台）与 `ca_topems.pub`（仅灰度台）的 DACL 纳入比对，采集走 SDDL（`(Get-Acl …).Sddl`），不做文本 ACL 解析——SDDL 里主体是 `SY`/`BA`/`AU` 固定别名、权限是 `FA`/`0x…` 掩码，不受系统语言本地化影响，且 `D:PAI` 直接给出「DACL 是否受保护」。

四条判据与对应结果：

| 判据 | 不合格结果 |
| --- | --- |
| DACL 受保护（`D:P…`，无继承） | `ACL_DRIFT  … 的 DACL 未受保护（存在继承）` |
| 无 Deny、无仅继承 ACE | `ACL_DRIFT  … 存在非 Allow ACE` / `存在继承/仅继承 ACE` |
| `SY` 与 `BA` 各一条 `FA`（FullControl） | `ACL_WEAK  … 缺 SYSTEM(SY) / Administrators(BA) 的 FullControl` |
| 其他主体不带写权限 | `ACL_DRIFT  … 给非特权主体 AU 带写权限` |

补充：读权限不判（`AU` 的 `0x1200a9`、`FR` 这类通过）；`ca_topems.pub` 的「该不该存在」仍由 CA 面（`CA_MISSING`/`CA_EXTRA`）负责，ACL 面只管「存在时权限对不对」。基线形态（WS03 实测）：

```
ca_topems.pub                  O:BAG:S-1-5-21-…-513D:PAI(A;;FA;;;SY)(A;;FA;;;BA)
administrators_authorized_keys O:BAG:S-1-5-21-…-513D:PAI(A;;FA;;;SY)(A;;FA;;;BA)
```

这两条即 `icacls <文件> /inheritance:r /grant:r "SYSTEM:(F)" "Administrators:(F)"` 后的形态。

验证（2026-12-29 16:45，跑在 WS04，脚本为 main 版 `09227391…`）：

- 单测 `judge_acl`（纯函数，喂合成 SDDL）：真实 `D:PAI(A;;FA;;;SY)(A;;FA;;;BA)` → `ok`；改 `D:AI` → `ACL_DRIFT 未受保护`；加 `(D;;FA;;;AU)` → `ACL_DRIFT 非 Allow ACE`；加 `(A;ID;FA;;;AU)` → `ACL_DRIFT 继承/仅继承 ACE`；`SY` 权限换 `0x1301bf` → `ACL_WEAK 不是 FullControl`；删 BA → `ACL_WEAK 缺 BA`；加 `(A;;FA;;;AU)` → `ACL_DRIFT 给非特权主体 AU 带写权限`；加 `(A;;FR;;;AU)` → `ok`（读不判）；`ABSENT` → `ACL_ABSENT`；空串 → `ACL_UNREAD`。
- 现场负向（不碰真实 ak）：WS03 上复制 ak 成 `C:\Windows\Temp\ak_test` 并 `icacls … /grant '*S-1-5-11:(W)'`，SDDL 变 `D:AI(A;;0x100116;;;AU)(A;ID;FA;;;BA)(A;ID;FA;;;SY)`；把脚本副本的 `AK` 指向该文件跑 `--host WS03` → `acl=bad`、`ACL_DRIFT … DACL 未受保护（存在继承）`、`acl_bad=1`；删副本后用正式脚本复跑恢复 `acl=ok`。
- 八台全量：`acl_ok=8 acl_bad=0`，与 `ca_ok=8 ca_bad=0`、`ok=32 drift=0` 同一次运行。

## 十一、2026-12-29 19:03–19:09 扩铺全八台（owner「确认，执行」）

做法（单台串行，每台同一套动作，失败自动回滚）：`sshd_config` 归档到 `C:\ProgramData\topems\archive-20261230-sshdca\sshd_config.bak-<host>-<ts>` → 落 `ca_topems.pub`（100B，`D:PAI` 仅 SY/BA）→ 在**首行**插入 `TrustedUserCAKeys C:\ProgramData\ssh\ca_topems.pub` → `sshd -T` 断言生效值 → 用 `Win32_Process.Create` detach 起 reload 脚本（`Restart-Service sshd`），脚本自己复查 `SVC`/`EFF`/`LISTEN22`，服务没起来就还原最近备份再起一次。

| 宿主 | sshd | 改后 `sshd_config` sha256 | `sshd -T` 生效值 | 重启后 |
| --- | --- | --- | --- | --- |
| WS01 | 8.1p1 | `6fc9e5a1f61e9e55c38f9583d1aa19accba14cd5a2c31ed270f73bc4a3a45c8c` | ok | Running / LISTEN22=True |
| WS04 | 9.5p1 | 同上 `6fc9e5a1…` | ok | Running / LISTEN22=True |
| WS06 | 8.1p1 | `cc15056a59276e53ea8697fc713f5e411f8750edcaa3c5a222263b9ee0cfb81f` | ok | Running / LISTEN22=True |
| WS07 | 9.5p1 | `9e934ed0de42e7de7790b69153b86b282c361835bf057f2e4237f66e124e1c90` | ok | Running / LISTEN22=True |
| WS08 | 9.5p1 | `6fc9e5a1f61e9e55c38f9583d1aa19accba14cd5a2c31ed270f73bc4a3a45c8c` | ok | Running / LISTEN22=True |
| WS09 | 9.5p2 | 同上 `6fc9e5a1…` | ok | Running / LISTEN22=True |
| WS10 | 9.5p1 | `131a0911756309989abb2345f1d0b6e611b5c3e15192235d5baa29b6a33dfd76` | ok | Running / LISTEN22=True |

要点与坑：
1. **扩铺前先做无创支持性验证**：把 `sshd_config` 复制到临时文件、首行插 `TrustedUserCAKeys` 指向一个**哑 CA 公钥**（放 `C:\Windows\Temp`，不进 `C:\ProgramData\ssh`），跑 `sshd -T -f <副本>`。八台（含最老 8.1p1）全部 `rc=0` 且回显生效值 ⇒ 不需要为这条指令升级 sshd。
2. **只看 `rc=0` 会假绿**：必须回读 `sshd -T` 的 `trustedusercakeys` 值，且指令必须在首个 `Match` 之前（本仓踩过「追加末尾被 `Match Group administrators` 吞掉、`sshd -T` 回 `none` 但 rc=0」）。
3. **重启 sshd 会掐断当前 SSH 会话**：reload 必须 detach（`Invoke-CimMethod Win32_Process Create`），并把 `SVC`/`EFF`/`LISTEN22` 写日志 `C:\ProgramData\topems\logs\sshd-ca.log`，否则会话一断就拿不到结果。
4. **WS10 首次尝试无效**：脚本从 WS04 的 `C:\Windows\Temp` 取件，而本机非提权会话对该目录的读写被拒（`Get-Acl` 都 `Unauthorized`，目录列不出来），`scp` 报 `No such file`；改从 `C:\Users\admin\ca-stage-20261230\` 取件后一次通过。WS10 当时**未改任何配置**（`sshd_config` sha 仍 `a8132098…`、无 pub 文件），属零变更。
5. 回滚素材齐备：八台各有一份 `sshd_config.bak-<host>-<ts>`（含 WS03 旧的 `archive-20261229` 备份），还原后 `Restart-Service sshd` 即回到铺开前状态。

未做：没删 `ca-gray` 测试钥、没动 `administrators_authorized_keys`、没回收任何共用钥、没改 `tykj` 的 `NOPASSWD` 面。
