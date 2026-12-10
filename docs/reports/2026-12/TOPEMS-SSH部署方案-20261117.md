# TOPEMS 部署方案 — 通过 SSH 部署到 192.168.110.127（WS04）

| 项 | 内容 |
|---|---|
| 文档版本 | v1.0 / 2026-11-17 |
| 部署目标 | `192.168.110.127`（主机名 `WS04`，Windows 10 + WSL2 Ubuntu 26.04.1 LTS） |
| 入口方式 | SSH 两跳：`admin@192.168.110.127`（Windows OpenSSH）→ `wsl -d Ubuntu -u root` |
| 对外地址 | `http://192.168.110.127:3000` |
| 部署工具 | `scripts/pack-deploy-artifacts.sh`（打包）+ `scripts/deploy-local-from-pkg.sh`（部署） |
| 验证工具 | `deploy/verify-deploy.sh`（本方案新增，已在本机实测） |
| 编制依据 | 本方案所有"实测"数据取自 2026-11-17 11:5x 对目标机的只读探测；仓库脚本按当前 HEAD 的用法说明编写 |

> **先读这一句**：目标机**当前已有一套完整部署在运行**（今日 10:31 完成，库 724 条账本、29 个服务单元、局域网 3000 可访问）。
> 因此本方案不是"从零文档"，而是**可重复执行的部署方案**，同时覆盖两条真实路径：
> **路径 A｜现网升级/重装**（有旧部署，走 `--mode update`）和 **路径 B｜全新机器首装**（干净 Ubuntu，走 `--mode fresh`）。
> 两者 80% 步骤相同，差异集中在 §6.1 数据库来源与 §7.3 部署形态。

---

## 0. 摘要

### 0.1 部署对象规模（实测）

| 维度 | 数量 | 说明 |
|---|---|---|
| 后端可执行 | **31 个文件** | 29 个服务 + `topems-unified-core`（原名副本）+ `admin-pass-service`（建号工具） |
| systemd 服务 | **29 个** + `topems.target` | 仓库 `deploy/systemd/` 另有 `grafana.service` / `prometheus.service`，本机未安装 |
| 前端 | 2587 个文件 | `apps/web/dist` → `/opt/topems/web` |
| 服务配置 | 29 份 `*.env` | `/opt/topems/config/`，权限 0700，属主 `topems:topems` |
| 数据库 | 1 库 `topems` | 1272 个表对象（info_schema 口径）、1009 RLS 策略、65 MB |
| 迁移账本 | **724 条**，max `20261115142500` | 只有账本齐，部署脚本才判定"无需迁移" |
| 参考数据 | 26 角色 / 1157 权限点 / 2155 绑定 / 452 菜单 | 配置类数据，业务表为 0 行 |

### 0.2 时间与窗口（估算）

| 场景 | 耗时 | 是否停服 |
|---|---|---|
| 复用已打好包做升级（本机实际路径） | 20–40 分钟 | 是，29 个服务全停约 1–3 分钟 |
| 全新机器首装（含装 PG/Redis/nginx） | 2–4 小时 | 不涉及 |
| 从源码重新编译 | +2–4 小时（Rust 全量），**不要在生产机做** | 不涉及 |
| 灌库（结构快照 3 MB + 参考数据 142 KB） | 3–8 分钟 | 是（该库期间不可用） |

### 0.3 结论与建议

1. **可行**，且已在目标机验证过完整链路（详见 §11 门禁结果）。
2. **有两个坑必须先接受再动手**：① 空库不能跑迁移链（§6.1）；② WSL2 会空闲自杀，不做常驻三件套（§10.3）服务活不过半分钟。
3. **本轮实测发现 1 个 P1 缺陷**：`topems-ai.service` 处于重启循环（`NRestarts=48`），根因是 unit 里的 `WatchdogSec=30` 与未实现 `sd_notify` 的应用冲突。**这是仓库自带 unit 的缺陷，每次全新部署都会复现**，方案 §8.1 给出处置。
4. 另发现 3 个 P2/P3 项（ai 文档目录只读、portproxy 22 端口规则与 Windows sshd 冲突、`monitor.env` 与其余 28 份不一致），见 §8。

---

## 1. 现状核对（实测，2026-11-17 11:50–11:55）

> 这一节的意义：**先确认你面对的是哪台机器、什么状态**，再决定走路径 A 还是 B。所有数字都是本轮 SSH 进去实测的，不是抄旧文档。

### 1.1 主机与运行时

| 项目 | 实测值 |
|---|---|
| 操作系统 | Windows 10（`WS04`），Windows OpenSSH 服务端 `sshd` Running |
| WSL 发行版 | `Ubuntu`，**Running**，version 2 |
| Ubuntu | **26.04.1 LTS**，kernel `6.18.58.1-microsoft-standard-WSL2` |
| WSL IP | `172.31.154.249` |
| PID 1 | `systemd`，`systemctl is-system-running = running` |
| `topems.target` | **enabled + active**（开机自启已生效） |
| 硬件 | 24 核 / 64 GB / 磁盘 1007 G（可用 942 G） |
| 依赖版本 | PostgreSQL **18.6**、Redis **8.0.5**、nginx **1.28.3** |
| 缺什么 | `cargo` / `sqlx` / `jq` / `zstd` 均无 → **生产机不编译**，只接预制包 |

### 1.2 安装物与进程

| 项目 | 实测值 |
|---|---|
| `/opt/topems` | `bin`(31) `config`(29 env) `web`(2587 文件) `web.old-20261117-103020` `svc` `logs` `data` `lib` `offline_tiles` |
| 服务单元 | 29 个 `topems-*.service`，**28 active + 1 个 `activating (auto-restart)`（topems-ai，NRestarts=48）** |
| 监听 | `0.0.0.0:3000`(nginx)、`127.0.0.1:8099`(server/BFF)、`127.0.0.1:8000`(unified-core)、`127.0.0.1:8013`(ai) |
| 健康检查 | `GET /health` → 200，`{"code":200,"success":true,"data":"healthy"}` |
| 首页 | `GET http://192.168.110.127:3000/` → **200**（跨机实测） |

### 1.3 数据库

| 项目 | 实测值 |
|---|---|
| 表对象 | **1272**（`information_schema.tables` 口径，含视图；旧文档的 1271 是基表口径） |
| 迁移账本 | **724**，max `20261115142500` |
| RLS | `pg_policies = 1009` |
| 参考数据 | 26 / 1157 / 452（角色/权限/菜单） |
| 业务数据 | `iam.users = 1`（仅 admin） |
| 库大小 | 65 MB |
| 连接串 | `postgres://topems:topems_secret@127.0.0.1:5432/topems` |

### 1.4 对外暴露与常驻

| 项目 | 实测值 |
|---|---|
| `netsh portproxy` | `0.0.0.0:3000 → 172.31.154.249:3000`（**正确**）<br>`0.0.0.0:22 → 172.31.154.249:22`（**与 Windows sshd 抢 22 端口，见 §8.3**） |
| `.wslconfig` | `[wsl2] localhostForwarding=true` / `vmIdleTimeout=-1`（防空闲自杀已生效） |
| 计划任务 | `TOPEMS-WSL-KeepAlive`（**Running**）、`TOPEMS-PortProxy-Refresh`（Ready） |
| WSL 内 sshd | **已安装且 enabled**（`/etc/ssh/sshd_config` 存在） |
| WS10 的 `~/.ssh/config` | **尚无 `Host ws04` 条目**（每次要写全 `admin@… -i <私钥>`） |

### 1.5 与既有运维文档的 6 处偏差（以本方案为准）

| # | 既有文档说法 | 本轮实测 | 影响 |
|---|---|---|---|
| 1 | "29 个服务全部 active" | 28 active + **ai 重启循环** | 需处置，见 §8.1 |
| 2 | 后端二进制 30 个 | **31 个**（多 `topems-unified-core` + `admin-pass-service`） | 门禁阈值按 ≥29 判定，不卡死 |
| 3 | 29 份 env "内容完全相同" | **28 份同（md5 `37c5bb0a…`）+ `monitor.env` 不同（`93ebfb4f…`）** | 升级前要确认 monitor.env 差异，避免被覆盖 |
| 4 | env 里有 `TOPEMS_SERVICE_NAME` 且全被标成 `finance-service` | **29 份 env 里 grep 0 命中**，该键不存在 | 日志标签问题不成立，无需处理 |
| 5 | §3.1 用 `if not exist`（cmd 语法）建目录 | 远端默认 shell 是 **PowerShell**，cmd 语法不可用 | 本文所有 Windows 侧命令改用 PowerShell |
| 6 | 表数 1271 | 1272（口径差异） | 门禁用 ≥1270，避免口径之争 |

---

## 2. 部署架构

### 2.1 拓扑与数据流

```
办公网 / 任意终端
      │  HTTP :3000
      ▼
┌──────────────────────────── WS04 Windows (192.168.110.127) ────────────────────────────┐
│  sshd (0.0.0.0:22)  ← SSH 第一跳（认证 Windows 账户 admin，非 Linux root）              │
│  netsh portproxy: 0.0.0.0:3000 ──► 172.31.154.249:3000      (IP 每次启动会变)            │
│  计划任务: TOPEMS-WSL-KeepAlive（钉住 WSL） / TOPEMS-PortProxy-Refresh（刷新转发）      │
│                                                                                          │
│  ┌──────────────── WSL2 Ubuntu (NAT 172.31.154.249) ────────────────────────────────┐   │
│  │  systemd (PID 1)                                                                  │   │
│  │  nginx :3000  ── /api/* /ws/* /health ──► server-service :8099 (BFF, 统一入口)     │   │
│  │        └───── / /assets/* ─────────────► /opt/topems/web （静态前端 2587 文件）   │   │
│  │                                                                                   │   │
│  │  server-service :8099 ── 聚合/转发 ──► 28 个业务服务 :8000–8099                   │   │
│  │     unified-core:8000 (iam/doc/flow/file)  pm:8023  erp:8010  finance:8011        │   │
│  │     ai:8013  hrm:8020  crm:8029  mes:8030  pdm:8031  scm:8040  wms:8041 …          │   │
│  │                                                                                   │   │
│  │  PostgreSQL :5432 (127.0.0.1)   Redis :6379   Ollama :11434 (可选, AI 用)          │   │
│  │  产物: /opt/topems/{bin,web,config,svc,logs,data}   仓库: /root/topems            │   │
│  └───────────────────────────────────────────────────────────────────────────────────┘   │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

**三个必须理解的事实：**
1. **SSH 是两跳**。`admin@192.168.110.127` 认证的是 **Windows 账户**；`root` 只在第二跳 `wsl -d Ubuntu -u root` 里出现。`root@192.168.110.127` 永远登不上（Windows 没有 root 账户）。
2. **WSL2 走 NAT**，`192.168.110.127:3000` 不是 Ubuntu 的网卡，是 Windows 的 portproxy 转发出来的。
3. **WSL 发行版会空闲自杀**（实测空闲约 25 秒转 `Stopped`），WSL 一停，IP 和 3000 端口一起消失 → 转发目标失效 → 局域网 502/超时。这是本环境的第一号故障源。

### 2.2 端口分配（`config/services.yaml` → `scripts/services.conf` 唯一信源）

| 端口 | 服务 | 二进制 | 监听 |
|---|---|---|---|
| 3000 | nginx（对外唯一入口） | — | `0.0.0.0` ✅实测 |
| 8000 | iam / unified-core | `unified-core-service` | `127.0.0.1` ✅实测 |
| 8010 | erp | `erp-service` | `127.0.0.1`（按约定） |
| 8011 | finance | `finance-service` | 同上 |
| 8013 | ai | `ai-service` | `127.0.0.1` ✅实测 |
| 8020 | hrm | `hrm-service` | 同上 |
| 8023 | pm | `pm-service` | 同上 |
| 8029 | crm | `crm-service` | 同上 |
| 8030 | mes | `mes-service` | 同上 |
| 8031 | pdm | `pdm-service` | 同上 |
| 8040 | scm | `scm-service` | 同上 |
| 8041 | wms | `wms-service` | 同上 |
| 8042 | srm | `srm-service` | 同上 |
| 8050 | qms | `qms-service` | 同上 |
| 8051 | lims | `lims-service` | 同上 |
| 8052 | ehs | `ehs-service` | 同上 |
| 8053 | rd | `rd-service` | 同上 |
| 8060 | bi / analytics | `analytics-service` | 同上 |
| 8063 | portal | `portal-service` | 同上 |
| 8070 | mobile | `mobile-service` | 同上 |
| 8071 | gis | `gis-service` | 同上 |
| 8072 | integration | `integration-service` | 同上 |
| 8073 | tms | `tms-service` | 同上 |
| 8082 | search | `search-service` | 同上 |
| 8084 | communication | `communication-service` | 同上 |
| 8086 | ticket | `ticket-service` | 同上 |
| 8090 | master-data | `master-data-service` | 同上 |
| 8095 | monitor | `monitor-service` | 同上 |
| 8096 | plugin-registry | `plugin-registry-service` | 同上 |
| **8099** | **server（BFF 统一入口）** | `server-service` | `127.0.0.1` ✅实测 |
| 5432 / 6379 / 11434 | PG / Redis / Ollama | — | 仅本机 |

> 除 3000/8000/8013/8099 外，其余监听地址本轮未逐一抓包确认，按 unit + env 约定应为 `127.0.0.1`。**对外只开 3000**，业务端口不出 WSL。

---

## 3. 前置条件（P0–P7，逐项打勾再开工）

### P0 目标机规格

| 要求 | 本机实际 | 结论 |
|---|---|---|
| CPU ≥ 8 核 | 24 核 | ✅ |
| 内存 ≥ 16 GB（29 进程 + PG + Redis） | 64 GB | ✅ |
| 磁盘 ≥ 100 GB | 1007 G（可用 942 G） | ✅ |
| Ubuntu ≥ 22.04 | 26.04.1 LTS | ✅ |

### P1 打通 SSH（两跳都要通）

**第一跳**：Windows 账户公钥认证。

```powershell
# 本机（WS10）确认私钥存在
Test-Path "$env:USERPROFILE\.ssh\id_ed25519_topems"

# 免密验证：BatchMode 禁用一切交互认证，只有公钥真生效才会返回
& "C:\Windows\System32\OpenSSH\ssh.exe" -o BatchMode=yes -o IdentitiesOnly=yes `
  -i "$env:USERPROFILE\.ssh\id_ed25519_topems" admin@192.168.110.127 "whoami; hostname"
# 期望：ws04\admin / WS04
```

**第二跳**：Windows → WSL Ubuntu root。

```powershell
& "C:\Windows\System32\OpenSSH\ssh.exe" -o BatchMode=yes -o IdentitiesOnly=yes `
  -i "$env:USERPROFILE\.ssh\id_ed25519_topems" admin@192.168.110.127 `
  "wsl -d Ubuntu -u root -- bash -lc 'ps -p 1 -o comm='"
# 期望：systemd
```

**建议先补 `C:\Users\pc\.ssh\config`（当前尚缺）**，之后全部简化为 `ssh ws04`：

```
Host ws04
    HostName 192.168.110.127
    User admin
    IdentityFile ~/.ssh/id_ed25519_topems
    IdentitiesOnly yes
    ServerAliveInterval 30
```

> 公钥装错文件是 Windows 上最常见的隐形坑：管理员组成员读
> `C:\ProgramData\ssh\administrators_authorized_keys`（且必须 `SYSTEM:F` + `Administrators:F`、无继承），
> 普通用户读 `C:\Users\<u>\.ssh\authorized_keys`。内容对、ACL 不对，sshd 一句日志都不报。

### P2 WSL 内 systemd 已启用（**漏了这步 29 个服务全起不来**）

```bash
ps -p 1 -o comm=                  # 必须输出 systemd
systemctl is-system-running       # running 或 degraded 均可
```

若输出 `init`：在 Windows 侧写入 `C:\Users\admin\.wslconfig` 的 `[boot] systemd=true`，然后 `wsl --shutdown` 再进。
`deploy-local-from-pkg.sh --install-units` 与 `--topo systemd` 都依赖它；没有 systemd，拓扑会退化成脚本/裸进程，重启即全丢。

### P3 依赖齐全

```bash
psql --version; redis-server --version; nginx -v; curl --version | head -1
```
本机：PG 18.6 / Redis 8.0.5 / nginx 1.28.3 / curl 已装。
缺失时由 `--deps auto` 自动 `apt-get install`（需外网源；离线环境用 `--offline` 会 fail-closed 并给出安装命令）。

### P4 端口 3000 空闲

```bash
ss -ltnp | grep ':3000'
```
若被**其他** nginx server 块占用，部署脚本会 fail-closed 中止。处置：停用旧块或换 `--web-port 3001`。

### P5 磁盘与权限

```bash
df -h / | tail -1          # 需 ≥ 60 GB 余量（包 360 MB + 前端 17 MB + 库 65 MB + 备份）
id -u                      # 部署全程以 root 执行
ls -ld /opt/topems /root/topems
```

### P6 时区与时间

```bash
timedatectl | head -5      # 期望 Asia/Shanghai，NTP 已同步（日志与令牌有效期依赖时间）
```

### P7 变更授权

| 事项 | 本方案动作 | 是否需签批 |
|---|---|---|
| 覆盖二进制/前端 | 有备份，可回滚 | 建议知会 |
| **重建数据库** | **不可逆**（旧库 1 个真实用户会被替换） | **必须确认 + 先备份** |
| 改 `.wslconfig` / 注册计划任务 | 影响整机 WSL 生命周期 | 建议知会 |
| 改 JWT 密钥 | 所有已签发令牌失效 | 需知会（用户需重新登录） |

---

## 4. 制品准备（二选一）

### 4.1 路径一：复用已打好的包（推荐，本机实际走的就是这条）

位置：WS10 WSL 内 `/root/.topems-deploy/ws04-20261117/`，共约 360 MB。

| 文件 | 大小 | 作用 |
|---|---|---|
| `topems-bins-20261116-165352.tar.gz` | 340 M | 29 个服务可执行（2026-11-16 16:55 构建） |
| `topems-web-20261116-165352.tar.gz` | 16 M | 前端 `dist` |
| `topems-schema-20261117.dump` | 3.0 M | **纯结构快照**（TABLE DATA 条目 0） |
| `topems-ledger-20261117.dump` | 63 K | 迁移账本 724 条 |
| `topems-refdata-20261117.sql.gz` | 142 K | 参考数据 4117 行 |
| `topems-config-20261117.tar.gz` | 18 K | 29 份服务 env（**含密钥，仅限内网**） |
| `topems-repo-skeleton-20261117.tar.gz` | 1.3 M | 仓库骨架：`.env`、`config/`、756 条迁移、`deploy/systemd/`、部署脚本 |
| `topems-admin-pass` | 447 K | 预编译建号工具（生产机无 cargo，必须带） |
| `SHA256SUMS.txt` | — | 校验清单 |

> 结构快照有 a/b 两版，**统一用 b 版**（`058bcd0f…`）。a 版内容完整但 sha256 不同，混用会踩 §6.3 的坑。

### 4.2 路径二：按最新代码重打包

工具链（`rust-toolchain.toml` / `.nvmrc`）：

| 组件 | 版本 |
|---|---|
| Rust | `nightly-2026-07-01`（含 rustfmt / clippy） |
| Node | `22.22.3` |
| 包管理 | pnpm（`pnpm-workspace.yaml`） |

```bash
# 1) 编译（只在开发机/构建机做，不要在生产机）
bash scripts/build.sh                 # 逐包 cargo build --release，前端 pnpm 构建（内置 vite 降级）

# 2) 打包（产物 → 输出目录，含 sha256 清单与解包级自检）
bash scripts/pack-deploy-artifacts.sh --mode multi \
  --build-repo /root/topems \
  --web-dist /root/topems/apps/web/dist \
  --out /opt/topems-pkg
```

输出 `topems-bins-<stamp>.tar.gz` + `topems-web-<stamp>.tar.gz` + 校验清单，之后同样走 §7。
**前提**：`target/release/` 下有 29 个 `topems-*` 可执行、`apps/web/dist/` 已构建。生产机从零编译是数小时级，不在本方案范围。

---

## 5. 传包（Windows → 目标机）

### 5.1 建落地目录

远端默认 shell 是 **PowerShell**（不是 cmd）：

```powershell
$ssh = "C:\Windows\System32\OpenSSH\ssh.exe"
$k   = "$env:USERPROFILE\.ssh\id_ed25519_topems"
& $ssh -i $k admin@192.168.110.127 "New-Item -ItemType Directory -Force -Path C:\topems-pkg | Out-Null; Test-Path C:\topems-pkg"
```

### 5.2 先小后大，两批传

**推荐在 WSL 里传**（包在 `/root` 下时，从 Windows 侧走 `\\wsl$\...` 访问对普通会话不稳定，WSL 内 scp 最可靠）：

```bash
# WS10 的 WSL 里执行
SRC=/root/.topems-deploy/ws04-20261117
DST=admin@192.168.110.127
KEY=/mnt/c/Users/pc/.ssh/id_ed25519_topems

# 第一批：小文件，先验证链路与权限
scp -i $KEY "$SRC/SHA256SUMS.txt" "$SRC/topems-admin-pass" \
    "$SRC/topems-config-20261117.tar.gz" "$SRC/topems-refdata-20261117.sql.gz" \
    "$SRC/topems-schema-20261117.dump" "$SRC/topems-ledger-20261117.dump" \
    "$SRC/topems-repo-skeleton-20261117.tar.gz" "$DST:C:/topems-pkg/"

# 第二批：两个大包（340M + 16M，断了可单文件重传）
scp -i $KEY "$SRC/topems-bins-20261116-165352.tar.gz" \
    "$SRC/topems-web-20261116-165352.tar.gz" "$DST:C:/topems-pkg/"
```

**若包已在 Windows 盘上**，用 PowerShell 侧 scp（逐文件传，别指望 PowerShell 帮你展开通配符）：

```powershell
$scp = "C:\Windows\System32\OpenSSH\scp.exe"
$k   = "$env:USERPROFILE\.ssh\id_ed25519_topems"
& $scp -i $k "C:\topems-downloads\topems-bins-20261116-165352.tar.gz" admin@192.168.110.127:C:/topems-pkg/
& $scp -i $k "C:\topems-downloads\topems-web-20261116-165352.tar.gz"  admin@192.168.110.127:C:/topems-pkg/
```

> 目标一律写 `C:/topems-pkg/`（Windows 侧路径），**不要写 `/root/...`** —— 第一跳落在 Windows，不是 Linux。

### 5.3 校验（**不 OK 不许往下走**）

```bash
cd /mnt/c/topems-pkg && sha256sum -c SHA256SUMS.txt
```
8 项必须全部 `OK`。任何 `FAILED` 停下重传，不要"先装后补"。

---

## 6. 数据库准备（本方案最关键的一段）

### 6.1 为什么"空库 + 迁移链"走不通（先接受这个事实）

| 尝试路径 | 实测结果 |
|---|---|
| 空库 + `sqlx migrate run` 全链 756 条 | **第 300 条中断**：`20261005000004` 报 `relation "public.qa_lab_tasks" does not exist` |
| 空库 + `unified-core --init-db` + 迁移链 | `--init-db` 直接 panic（`Default JWT_SECRET cannot be used`），建表 0 张 |
| 空库 + `provision-env.sh`（官方基线 + 前向） | **在 `20261114100000` 中断**：约束 `ehs.ck_qa_ehs_disease_cases_status_standard` 不存在 |

根因仓库自己写在 `scripts/db/provision-env.sh` 头注释：历史迁移链存在**断点**（`20261005000004` 依赖的表由更晚的 `20261007000009` 才创建），从零重放必然失败。

**所以"空库部署"的正确含义是：空业务数据，不是空结构。** 做法 = 已验证结构快照 + 迁移账本 + 配置类参考数据。

### 6.2 备份（路径 A 必做，不可逆操作前）

```bash
BK=/opt/topems-backup/$(date +%Y%m%d)
mkdir -p "$BK"

# 1) 旧库全量 + 结构
su postgres -c "pg_dump -Fc -d topems"                        > "$BK/topems-old-$(date +%F).dump"
su postgres -c "pg_dump -Fc -d topems --schema-only"          > "$BK/topems-old-schema-$(date +%F).dump"

# 2) 旧配置 / 旧 .env / 旧前端
cp -a /opt/topems/config/*.env "$BK/config-old/" 2>/dev/null
cp -a /root/topems/.env        "$BK/env-before"  2>/dev/null
ls -1d /opt/topems/web* > "$BK/web-dirs.txt"

# 3) 关键数据留痕
su postgres -c "psql -d topems -tAc \"select count(*) from iam.users\""
ls -lh "$BK"
```

> **停下确认**：dump 大小应与库大小（65 MB）同量级。几百 KB 或 0 字节说明 `pg_dump` 失败，**绝不能继续删库**。
> 回退点：`pg_restore -d topems "$BK/topems-old-YYYY-MM-DD.dump"`。

### 6.3 建库：结构 + 账本 + 参考数据

```bash
# 依赖（已装则 apt 自动跳过）
apt-get update && apt-get install -y postgresql postgresql-contrib redis-server nginx curl ca-certificates

# 角色（已存在则跳过；口令必须与 .env 的 DATABASE_URL 一致）
su postgres -c "psql -tAc \"select 1 from pg_roles where rolname='topems'\"" | grep -q 1 \
  || su postgres -c "psql -c \"CREATE ROLE topems LOGIN PASSWORD 'topems_secret'\""

# 重建库（DROP 前请确认 6.2 备份已完成）
su postgres -c "psql -X -q -c 'DROP DATABASE IF EXISTS topems' -c 'CREATE DATABASE topems OWNER topems'"

# 6.3.1 纯结构快照（b 版）
su postgres -c "pg_restore -d topems /opt/topems-pkg/topems-schema-20261117b.dump"

# 6.3.2 迁移账本（724 条，让部署脚本判定"迁移已完成"）
su postgres -c "pg_restore --data-only -d topems /opt/topems-pkg/topems-ledger-20261117.dump"

# 6.3.3 参考数据（先关 FK 触发装载，再清孤儿引用）
{ echo "SET session_replication_role = replica;"; zcat /opt/topems-pkg/topems-refdata-20261117.sql.gz; } \
  | psql "postgres://topems:topems_secret@127.0.0.1:5432/topems" -X -q -v ON_ERROR_STOP=1

psql "postgres://topems:topems_secret@127.0.0.1:5432/topems" -X -q -c "
DELETE FROM public.core_role_permissions rp
 WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.id = rp.permission_id)
    OR NOT EXISTS (SELECT 1 FROM public.core_roles r WHERE r.id = rp.role_id)"
```

**⚠️ 三条硬规则（都是实测踩出来的）：**

1. **绝不用 `pg_restore --role=topems` 灌结构**：会丢 26 条 RLS 策略（1009 → 983），且 `wms.safety_stock_settings` 缺 `tenant_id` / `deleted_at` 两列，日志刷 178 条列不存在错误。要用超级用户直接 `pg_restore -d topems`，保留 owner 与 ACL（源库 owner 分布 `topems=1253 / topems_app=17`，装完必须一致）。
2. **关 FK 是必须的**：参考数据里 `core_role_permissions` 有 102 条指向已删权限点的孤儿，直接装会外键报错。关触发装载 → 删孤儿 → 得 2155 条有效绑定。
3. **不要用 `provision-env.sh --admin-only`**：在当前结构 + 基线参考数据组合下会 fail-closed（`✗ admin 角色缺少 iam:read`）。建号走 §9 手工 SQL。

### 6.4 核对（数字必须逐项对上，对不上就停）

```bash
DBURL="postgres://topems:topems_secret@127.0.0.1:5432/topems"
psql "$DBURL" -tAc "select count(*) from information_schema.tables where table_schema not in ('pg_catalog','information_schema')"   # 1272
psql "$DBURL" -tAc "select count(*)||'|'||max(version) from public._sqlx_migrations"                                                # 724|20261115142500
psql "$DBURL" -tAc "select count(*) from pg_policies"                                                                               # 1009
psql "$DBURL" -tAc "select r.rolname||'='||count(*) from pg_class c join pg_roles r on r.oid=c.relowner
                    where c.relkind='r' and c.relnamespace not in (select oid from pg_namespace where nspname in ('pg_catalog','information_schema'))
                    group by 1"                                                                                                      # topems=1253, topems_app=17
psql "$DBURL" -tAc "select (select count(*) from core_roles)||'/'||(select count(*) from core_permissions)||'/'||(select count(*) from core_role_permissions)||'/'||(select count(*) from core_menus)"   # 26/1157/2155/452
psql "$DBURL" -tAc "select count(*) from iam.users"                                                                                 # 0（此步还没有管理员）
```

### 6.5 路径 B（全新机器）的差异

干净 Ubuntu 上没有旧库可备份、也不需要 `DROP DATABASE`：

```bash
su postgres -c "psql -c \"CREATE ROLE topems LOGIN PASSWORD 'topems_secret'\""
su postgres -c "psql -c \"CREATE DATABASE topems OWNER topems\""
# 之后 6.3.1 → 6.3.3 完全一致
```
其余核对（6.4）同样必须对上。**新机器的库结构仍然来自快照，不是迁移链。**

---

## 7. 安装二进制、前端与配置

### 7.1 准备目录与仓库骨架

```bash
mkdir -p /root/topems /opt/topems-pkg
cp /mnt/c/topems-pkg/topems-*.tar.gz /mnt/c/topems-pkg/topems-*.dump \
   /mnt/c/topems-pkg/topems-admin-pass /opt/topems-pkg/
cp /mnt/c/topems-pkg/topems-refdata-*.sql.gz /opt/topems-pkg/

tar -xzf /opt/topems-pkg/topems-repo-skeleton-20261117.tar.gz -C /root/topems
cd /root/topems
chmod +x scripts/deploy-local-from-pkg.sh scripts/pack-deploy-artifacts.sh scripts/migrate.sh
ls scripts/deploy-local-from-pkg.sh deploy/systemd/topems.target
```

### 7.2 改 `.env`（**密钥必须是本环境自己的**）

```bash
cd /root/topems
sed -i "s#^DATABASE_URL=.*#DATABASE_URL=postgres://topems:topems_secret@127.0.0.1:5432/topems#" .env
sed -i "s#^MIGRATE_URL=.*#MIGRATE_URL=postgres://topems:topems_secret@127.0.0.1:5432/topems#" .env
sed -i "s#^REDIS_URL=.*#REDIS_URL=redis://127.0.0.1:6379#" .env

# 换掉开发默认密钥（两套环境共用同一密钥 = 互相能签发对方令牌）
sed -i "s#^JWT_SECRET=.*#JWT_SECRET=$(openssl rand -hex 32)#" .env
sed -i "s#^JWT_REFRESH_SECRET=.*#JWT_REFRESH_SECRET=$(openssl rand -hex 32)#" .env

grep -E "^(DATABASE_URL|MIGRATE_URL|REDIS_URL)=" .env
grep -cE "^JWT_SECRET=.{32,}" .env      # 期望 1
```

> `.env` 是**仓库根的单文件**，29 个服务单元读的是 `/opt/topems/config/<svc>.env`。两者密钥口径必须一致，否则刷新令牌校验会莫名失败。

### 7.3 安装 29 份服务配置

```bash
# 路径 A：先备份旧配置（可回退）
mkdir -p /opt/topems-backup/$(date +%Y%m%d)/config-old
cp -a /opt/topems/config/*.env /opt/topems-backup/$(date +%Y%m%d)/config-old/ 2>/dev/null

tar -xzf /opt/topems-pkg/topems-config-20261117.tar.gz -C /opt/topems
ls /opt/topems/config/*.env | wc -l     # 期望 29
chown topems:topems /opt/topems/config/*.env
chmod 700 /opt/topems/config
```

> 本机现状：29 份里 28 份 md5 相同（`37c5bb0a…`），`monitor.env` 不同（`93ebfb4f…`）。
> 你若改过 `monitor.env`（例如告警阈值/接收人），**升级前先 diff 出来**，别被包内版本静默覆盖：
> `diff /opt/topems/config/monitor.env /opt/topems-backup/<日期>/config-old/monitor.env`

### 7.4 干跑（**必做**，不改任何文件）

```bash
cd /root/topems
bash scripts/deploy-local-from-pkg.sh --pkg-dir /opt/topems-pkg --migrate skip --dry-run
```

干跑输出里只确认三件事：

| 检查点 | 期望 |
|---|---|
| 识别到的包对 | `20261116-165352`（后端与前端同 stamp） |
| 部署形态 | 路径 A → `DEPLOY_MODE=update`；路径 B → `fresh` |
| 迁移步骤 | **`skip`**（账本已齐，绝不能重跑迁移链） |

### 7.5 正式部署

```bash
# 路径 A｜现网升级（本机实际路径）
bash scripts/deploy-local-from-pkg.sh --pkg-dir /opt/topems-pkg --mode update \
  --skip-db-backup --migrate skip --install-units --topo systemd --deps auto

# 路径 B｜全新机器（无旧 TOPEMS）
bash scripts/deploy-local-from-pkg.sh --pkg-dir /opt/topems-pkg --mode fresh \
  --migrate skip --install-units --topo systemd --deps auto
```

关键参数（`--help` 可看全量 30+ 项）：

| 参数 | 取值 | 为什么 |
|---|---|---|
| `--mode update\|fresh` | 按场景 | update = 备份→停服→装→启→生效断言→健康检查，失败自动回滚 |
| `--migrate skip` | **必须** | 账本 724 已齐，再跑 `sqlx migrate run` 会从第 300 条炸 |
| `--install-units` | 建议 | 装 29 个 service + `topems.target` 进 `/etc/systemd/system` 并 enable |
| `--topo systemd` | **WSL2 必给** | 脚本 `auto` 判定在"单元还没起来"时会退化成 script 拓扑 |
| `--skip-db-backup` | 仅路径 A | 库是我们刚灌的，无需二次备份 |
| `--deps auto` | 默认 | 缺 PG/Redis/nginx 就 apt 装 |
| `--api-port` / `--web-port` | 默认 8099 / 3000 | 一般不用传 |

**成功判读**：最后一行形如

```
RESULT action=deploy-local status=ok deploy=update mode=multi bins=30 web=/opt/topems/web migration=skipped start=auto backup=...
```

`status=ok` + `bins=30`（打包口径 29 服务 + unified-core 原名）+ 29 个端口全监听才是真的成功。
退出码：`0` 成功 / `1` 前置失败 / `2` 校验或解包失败 / `3` 部署失败已尝试回滚 / `4` 依赖缺失。

> **库不会被重建**：脚本建库段只做"角色不存在才建、库不存在才 createdb"，已存在的 `topems` 原样保留。
> **nginx 端口冲突**：脚本只安全覆写 `conf.d/topems-local.conf`；若别的 server 块也 listen 3000，会 fail-closed 中止 → 停旧块或 `--web-port 3001`。

---

## 8. 部署后必须处理的 4 项（本轮实测发现）

> 这一节是本方案与既有文档最大的差异。**§8.1 是 P1，不处理则每次部署都会带一个假 active 的服务。**

### 8.1 P1｜`topems-ai.service` 看门狗自杀（重启循环）

**证据（实测日志）：**

```
topems-ai[12701]: ✅ TOPEMS-AI 服务运行在 http://0.0.0.0:8013
systemd[1]: topems-ai.service: Watchdog timeout (limit 30s)!
systemd[1]: topems-ai.service: Killing process 12701 (ai-service) with signal SIGABRT.
systemd[1]: topems-ai.service: Failed with result 'watchdog'.
```

**根因**：`deploy/systemd/topems-ai.service` 里有 `WatchdogSec=30`，但应用**没有实现 `sd_notify(WATCHDOG=1)`**，systemd 等 30 秒收不到心跳就 `SIGABRT` 杀掉，`Restart=always` 再拉起 —— 形成每 30–60 秒一轮的循环。当前累计 `NRestarts=48`，状态永远是 `activating (auto-restart)`，`systemctl is-active` 看起来"没死"，但**AI 功能实际不可用**。

> 该 unit 的注释里就写了「如果应用不支持，可以注释掉 WatchdogSec」——但默认是开着的。**仓库未修，所以每次全新部署都会复现。**

**修复 A（推荐，1 分钟，改配置不改代码）：**

```bash
cp /etc/systemd/system/topems-ai.service /etc/systemd/system/topems-ai.service.bak
sed -i 's/^WatchdogSec=30$/# WatchdogSec=30  # 应用未实现 sd_notify，开启会导致 30s 被 SIGABRT/' \
  /etc/systemd/system/topems-ai.service
systemctl daemon-reload
systemctl enable topems-ai.service        # 当前是 disabled，重启机器不会自启
systemctl restart topems-ai.service
sleep 45
systemctl is-active topems-ai.service     # 必须稳定为 active
systemctl show topems-ai.service -p NRestarts   # 45 秒后应仍为 0
journalctl -u topems-ai.service -n 5 --no-pager | grep -i watchdog && echo "仍被看门狗杀，回退修复 A" || echo "OK"
```

**修复 B（治本，需改代码）**：在 `svc/ai` 启动路径里加 `sd_notify` 心跳（`Type=notify` + 周期 `WATCHDOG=1`），然后保留 `WatchdogSec=30`。这属于代码变更，走正常发版流程。

> **部署门禁已内置这条**：`deploy/verify-deploy.sh` 的 G2（非 active 单元）+ G3（累计重启 ≥10）都会抓到这个服务，不依赖人工点数。

### 8.2 P2｜ai 文档目录只读

**证据**：`WARN topems_ai::services::embedding: Failed to create documents directory error=Read-only file system (os error 30) dir=/opt/topems/bin/ai-docs`

**根因**：unit 用了 `ProtectSystem=strict`，整个 `/opt` 只读，白名单 `ReadWritePaths=/opt/topems/logs /opt/topems/data`。应用想往 `/opt/topems/bin/ai-docs` 写，被内核拒绝。

**处置（二选一）：**

```bash
# 方案 1（最小改动）：把该目录加进白名单，并预建目录
mkdir -p /opt/topems/bin/ai-docs && chown -R topems:topems /opt/topems/bin/ai-docs
sed -i 's#^ReadWritePaths=/opt/topems/logs /opt/topems/data$#ReadWritePaths=/opt/topems/logs /opt/topems/data /opt/topems/bin/ai-docs#' \
  /etc/systemd/system/topems-ai.service
systemctl daemon-reload && systemctl restart topems-ai.service

# 方案 2（更干净）：把文档目录指到 /opt/topems/data 下
# 先确认 env 里的键名（键名以 ai.env 实际内容为准，不要猜）：
grep -iE "doc|dir|path" /opt/topems/config/ai.env
# 然后把该键指向 /opt/topems/data/ai-docs，再 restart
```

> 这条不影响服务启动（只是向量库文档落盘失败），但会影响 AI 知识库类功能可用性。**先按方案 1 止血，再评估方案 2。**

### 8.3 P3｜22 端口的 portproxy 规则与 Windows sshd 抢端口

**现状：**

| 监听 | 所有者 | 说明 |
|---|---|---|
| `0.0.0.0:22` | Windows `sshd`（PID 26740）+ `[::]:22` | **SSH 第一跳真正在用的** |
| `0.0.0.0:22 → 172.31.154.249:22` | portproxy 规则 | 指向 WSL 内已安装并 enabled 的 sshd |

**风险**：两条路径抢同一个 22。一旦 Windows sshd 重启、或 WSL 那个 sshd 抢先绑定，`admin@192.168.110.127` 可能被劫持到 Linux 侧 —— 这时 `wsl -d Ubuntu` 这类 Windows 命令会全部抛 `command not found`，部署脚本第一步就崩。

**处置（推荐做）：**

```powershell
# 删掉 22 的转发规则，SSH 第一跳只留 Windows sshd
& $ssh -i $k admin@192.168.110.127 "netsh interface portproxy delete v4tov4 listenaddress=0.0.0.0 listenport=22"
& $ssh -i $k admin@192.168.110.127 "netsh interface portproxy show all"   # 只剩 3000
```

如果确实需要"纯 Linux SSH 入口"，**改用 2222**（不要占用 22）：

```powershell
netsh interface portproxy add v4tov4 listenport=2222 listenaddress=0.0.0.0 `
  connectport=22 connectaddress=172.31.154.249
New-NetFirewallRule -DisplayName "TOPEMS-SSH-WSL-2222" -Direction Inbound -LocalPort 2222 -Protocol TCP -Action Allow
```

> WSL 的 IP 每次启动会变，2222 的转发目标也要跟着刷新——本机的 `refresh-portproxy.ps1` 目前只刷 3000，需要一并加 2222 才稳。

### 8.4 P4｜`monitor.env` 与其余 28 份不一致

28 份 `md5=37c5bb0afd3c4f3a0f479c4b0e5b8846`，`monitor.env = 93ebfb4f38006c387220ff25b7ce3d64`。

处置：升级前 `diff` 出差异、判断是有意定制还是历史残留；有意定制的话，升级后要重新覆盖，否则监控告警配置会被包内版本改回默认。

---

## 9. 建管理员（登录前提）

空库没有任何用户。用随包带过去的预编译工具生成 bcrypt 哈希：

```bash
# 密码走 stdin 单行；必须给 --out（不给会直接报错并阻塞等 stdin）
printf '%s\n' 'Topems@Ws04#2026' | /opt/topems-pkg/topems-admin-pass hash --out /tmp/adminhash.txt
# 期望：OK 哈希已写入 0600 文件；verify_password 正/反向自校验通过
HASH=$(cat /tmp/adminhash.txt)      # $2b$12$... 共 61 字符
```

```bash
su postgres -c "psql -d topems -X -q -v ON_ERROR_STOP=1 -v hash='$HASH'" <<'SQL'
INSERT INTO iam.users
  (id, username, email, password_hash, full_name, role_id, status, email_verified,
   phone_verified, failed_login_attempts, must_change_password, mfa_enabled,
   created_at, updated_at, is_active, is_superuser, roles)
VALUES
  (gen_random_uuid(), 'admin', 'admin@topems.local', :'hash', '系统管理员',
   NULL, 'active', true, false, 0, false, false, now(), now(), true, true,
   ARRAY['admin']::text[])
ON CONFLICT (username) DO UPDATE
  SET password_hash = EXCLUDED.password_hash, status='active', is_active=true,
      is_superuser=true, roles=EXCLUDED.roles, updated_at=now();

INSERT INTO public.core_user_roles (user_id, role_id, created_at)
SELECT u.id, r.id, now() FROM iam.users u, public.core_roles r
WHERE u.username='admin' AND r.name='admin'
ON CONFLICT DO NOTHING;
SQL
```

**两个必须踩准的点：**

1. `iam.users.role_id` 的外键指向 **`iam.roles`（空表）**。塞 `core_roles` 的 id 会报
   `violates foreign key constraint "users_role_id_fkey" ... not present in table "roles"`。
   **正解**：`role_id` 留 `NULL`，RBAC 关系走 **`core_user_roles`**（它才是 `user_id→iam.users`、`role_id→core_roles` 的绑定表）。
2. `iam.users.status` 有检查约束，合法值只有 `active / inactive / archived / pending`。

**核对（必须全中）：**

```bash
DBURL="postgres://topems:topems_secret@127.0.0.1:5432/topems"
psql "$DBURL" -tAc "select username||' status='||status||' super='||is_superuser||' roles='||array_to_string(roles,',') from iam.users"
psql "$DBURL" -tAc "select count(*) from core_user_roles"                                   # 1
psql "$DBURL" -tAc "select count(*) from core_role_permissions rp join core_roles r on r.id=rp.role_id where r.name='admin'"   # 1156
psql "$DBURL" -tAc "select exists(select 1 from core_role_permissions rp join core_roles r on r.id=rp.role_id
                    join core_permissions p on p.id=rp.permission_id where r.name='admin' and p.code='iam:read')"            # t
```

> **口令强度策略的坑**：`topems-admin-pass hash` 内置校验会拒绝弱口令（"必须同时包含大写字母、小写字母和数字"），所以 `admin123` 这类口令过不了工具。若业务要求弱口令，只能用 python 生成哈希后直接 UPDATE 入库（本机当前 admin 就是这样建的，登录已实测 200）。**对外暴露前建议换成合规强口令，并把 `must_change_password` 置 `true`。**

---

## 10. 对外暴露（WSL2 专属，缺一步就"局域网打不开"）

### 10.1 Ubuntu 侧：确认监听与自启

```bash
ss -ltn | grep 3000                  # 0.0.0.0:3000
systemctl is-enabled topems.target   # enabled
```

### 10.2 Windows 侧：3000 转发

```powershell
# 目标必须是 WSL 的 IP，不能写 127.0.0.1（会打回自己成环）
$wslIp = (wsl -d Ubuntu -u root -- hostname -I).Trim().Split()[0]
netsh interface portproxy delete v4tov4 listenaddress=0.0.0.0 listenport=3000 2>$null
netsh interface portproxy add v4tov4 listenaddress=0.0.0.0 listenport=3000 `
  connectaddress=$wslIp connectport=3000
netsh interface portproxy show all

# 防火墙（本机规则 TOPEMS-WSL-3000 已存在，此处为换机时用）
New-NetFirewallRule -DisplayName "TOPEMS-WSL-3000" -Direction Inbound -LocalPort 3000 -Protocol TCP -Action Allow
```

> `netsh portproxy` 增删**必须提权**。经 SSH 直接执行可以；塞进普通子 `powershell -File` 里会报"拒绝访问"。

### 10.3 防 WSL 空闲自杀（三件套，缺一件服务就活不过半分钟）

**① `.wslconfig`（`C:\Users\admin\.wslconfig`）**

```ini
[wsl2]
localhostForwarding=true
vmIdleTimeout=-1
```

**② 保活任务**（S4U + 最高权限，不存密码）

```powershell
$action = New-ScheduledTaskAction -Execute "C:\Windows\System32\wsl.exe" `
  -Argument '-d Ubuntu -u root --exec /bin/bash -c "while :; do sleep 300; done"'
$trigger   = New-ScheduledTaskTrigger -AtLogOn
$principal = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\admin" -LogonType S4U -RunLevel Highest
$settings  = New-ScheduledTaskSettingsSet -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::Zero)
Register-ScheduledTask -TaskName "TOPEMS-WSL-KeepAlive" -Action $action -Trigger $trigger `
  -Principal $principal -Settings $settings -Force
Start-ScheduledTask -TaskName "TOPEMS-WSL-KeepAlive"
```

**③ 转发刷新任务**（WSL IP 每次启动会变，不能写死）

`C:\ProgramData\topems\refresh-portproxy.ps1`：

```powershell
$ip = $null
for ($i = 0; $i -lt 90; $i++) {
  $out = wsl -d Ubuntu -u root -- bash -c "hostname -I" 2>$null
  if ($out) {
    $cand = ("$out".Trim() -split "\s+")[0]
    if ($cand -match '^\d+\.\d+\.\d+\.\d+$') { $ip = $cand; break }
  }
  Start-Sleep -Seconds 5
}
if (-not $ip) { exit 1 }
netsh interface portproxy delete v4tov4 listenaddress=0.0.0.0 listenport=3000 | Out-Null
netsh interface portproxy add v4tov4 listenaddress=0.0.0.0 listenport=3000 connectaddress=$ip connectport=3000 | Out-Null
```

```powershell
$action = New-ScheduledTaskAction -Execute "C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe" `
  -Argument "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\ProgramData\topems\refresh-portproxy.ps1"
$t1 = New-ScheduledTaskTrigger -AtLogOn;    $t1.Delay = "PT20S"
$t2 = New-ScheduledTaskTrigger -AtStartup;  $t2.Delay = "PT30S"
$principal = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\admin" -LogonType S4U -RunLevel Highest
$settings  = New-ScheduledTaskSettingsSet -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::FromMinutes(15))
Register-ScheduledTask -TaskName "TOPEMS-PortProxy-Refresh" -Action $action -Trigger @($t1,$t2) `
  -Principal $principal -Settings $settings -Force
Start-ScheduledTask -TaskName "TOPEMS-PortProxy-Refresh"
```

本机状态：两项任务均已存在（KeepAlive = Running，Refresh = Ready），`.wslconfig` 两项均已生效 —— **换同构机器时按本节重做即可。**

---

## 11. 验证门禁（可执行，不靠肉眼）

### 11.1 一键门禁

`deploy/verify-deploy.sh`（本方案附带，已在本机实测跑通）在**目标机 Ubuntu root** 内执行，只读、不启停服务、不改库：

```powershell
# 从 WS10（PowerShell）把脚本送进去并执行
$scp = "C:\Windows\System32\OpenSSH\scp.exe"
$ssh = "C:\Windows\System32\OpenSSH\ssh.exe"
$k   = "$env:USERPROFILE\.ssh\id_ed25519_topems"

& $scp -i $k "C:\tywork\topems0929\topems\deploy\verify-deploy.sh" `
  admin@192.168.110.127:C:/Users/admin/AppData/Local/Temp/verify-deploy.sh

& $ssh -i $k admin@192.168.110.127 `
  "wsl -d Ubuntu -u root -- bash /mnt/c/Users/admin/AppData/Local/Temp/verify-deploy.sh"
```

可选参数：`--web-port 3000 --api-port 8099 --db topems --user admin --pass '口令'`（给了账号才跑登录链路）。
退出码：`0` 全通过 / `1` 有 FAIL / `2` 运行环境不满足。

> 长期用法：把脚本放进 `/root/topems/deploy/`，之后在 Ubuntu 内直接
> `bash /root/topems/deploy/verify-deploy.sh` —— 升级前后各跑一次，形成对比。

### 11.2 门禁项与判据

| 门禁 | 检查 | 判据 |
|---|---|---|
| G1 | 发行版 / PID1 / `is-system-running` | systemd，running 或 degraded |
| G2 | `topems.target` active + enabled；29 个单元全部 active | 任一 `activating` 即 FAIL |
| G3 | **NRestarts 20 秒窗口增量 = 0**；无单元累计 ≥10 次重启 | 抓 restart 循环（"假 active"） |
| G4 | 表数 ≥1270、账本 =724、策略 ≥1000、`iam.users` ≥1、参考数据 26/1157/452 | 数字不符即停 |
| G5 | 3000 / 8099 / 8000 已监听 | — |
| G6 | 8099/health、8000/health、3000/、3000/health 全 200 | 分层排除 nginx 与 WSL |
| G7 | （可选）登录返回 `access_token` + 带 token 访问 `users/me` = 200 | 整链可用 |
| G8 | bin ≥29、`web/index.html` 存在、前端文件 >1000、env =29 份 | 防空包 |

### 11.3 本轮实测结果（2026-11-17 12:0x，两次运行）

**运行 1（不带账号，跳过登录）**

```
PASS=23  FAIL=2   结论：未通过
FAIL 1：非 active 单元: topems-ai.service(activating)          ← §8.1
FAIL 2：已累计大量重启: topems-ai.service(48)                   ← §8.1 同一根因
```

**运行 2（`--user admin --pass …`，含登录链路）**

```
PASS=24  FAIL=3   结论：未通过
G7 登录链路：登录返回 access_token = PASS；带 token 访问 users/me = 200 = PASS
FAIL 项仍全部集中在 topems-ai（G2 非 active + G3 窗口内重启增长 + G3 累计重启）
```

**结论**：27 个检查项里，**除 ai 的 2–3 项外全绿** —— 库数字逐项对上、四个 HTTP 端点全 200、
31 个二进制与 2587 个前端文件在位、29 份 env 齐全、**登录与 `users/me` 整链 200**。
即：**这套部署"能用"，但门禁不放行**，正是门禁该有的表现（把"假 active"挡在门外）。
修完 §8.1 后重跑，应得 `PASS=27 FAIL=0`。

### 11.4 跨机验证（必须从别的机器验，不要本机自测）

```powershell
# WS10 上
Invoke-WebRequest -Uri "http://192.168.110.127:3000/health" -NoProxy -TimeoutSec 15 -UseBasicParsing | Select-Object StatusCode
Invoke-WebRequest -Uri "http://192.168.110.127:3000/" -NoProxy -TimeoutSec 15 -UseBasicParsing | Select-Object StatusCode
```
期望 200 / 200。若报"发送请求时出错"，确认 `-NoProxy`（公司代理会拦内网地址）。

### 11.5 已知时序坑（别误判）

`server-service` 启动要建 31 个 DB 连接池，**约 10–12 秒后**才开始监听 8099。这 10 秒内 nginx 转发必然 **502**。
判据：等 `ss -ltn | grep 8099` 出现后再测；`journalctl -u topems-server` 里应出现 `监听于 http://127.0.0.1:8099`。

---

## 12. 回滚方案（4 层，逐层可独立执行）

| 层 | 对象 | 位置 / 命令 | 适用 |
|---|---|---|---|
| L1 | 二进制 + 前端 + env | `/root/topems-deploy/backups/<时间戳>`（脚本自动生成）<br>`--mode update` 失败会**自动回滚** | 新版本起不来 / 生效断言失败 |
| L2 | 仅前端 | `/opt/topems/web.old-<时间戳>` → 换回并 `nginx -s reload` | 页面白屏/报错，后端正常 |
| L3 | 数据库 | `/opt/topems-backup/<日期>/topems-old-*.dump`<br>`pg_restore -d topems <dump>` | 灌库后数据不对 |
| L4 | 整机 | `/root/topems.old-<日期>` + 旧 `deploy/systemd/` 重新 `--install-units` | 结构性失败，需整体退回 |

**L1 手动回滚：**

```bash
BK=/root/topems-deploy/backups/20261117-103020
systemctl stop topems.target
cp -a "$BK"/bin/*  /opt/topems/bin/           # 若备份含 bin
cp -a "$BK"/web/*  /opt/topems/web/
systemctl daemon-reload && systemctl start topems.target
bash deploy/verify-deploy.sh
```

**L3 数据库回滚：**

```bash
systemctl stop topems.target
su postgres -c "psql -c 'DROP DATABASE IF EXISTS topems'"
su postgres -c "psql -c 'CREATE DATABASE topems OWNER topems'"
su postgres -c "pg_restore -d topems /opt/topems-backup/20261117/topems-old-20261117.dump"
systemctl start topems.target
```

**何时必须回滚（不要"再调调看"）：**

- 门禁 G4 数字对不上（表数/账本/策略任一偏差）→ 库层回滚，不要带病上线
- 29 个单元里有 ≥3 个起不来或反复重启 → L1 回滚
- 局域网 3000 在 WSL Running 且 8099 已监听的前提下仍不通 → 先查 §14 排查表，10 分钟未定位则回滚

> 回滚不是"撤销一切"：备份目录、日志都保留，便于复盘。**唯一不可逆的是库**——所以 §6.2 的备份是整套方案的安全带。

---

## 13. 升级与日常运维

### 13.1 标准升级流程（每次发版照做）

| 步 | 动作 | 判据 |
|---|---|---|
| 1 | 拉取新代码 / 拿到新包，`sha256sum -c` | 全 OK |
| 2 | 备份库 + `cp -a /opt/topems/{bin,config,web}` | dump 大小与库同量级 |
| 3 | `diff` 现有 `config/*.env` 与包内版本（**尤其 monitor.env**） | 差异已确认 |
| 4 | `--dry-run` | 包对正确、mode=update、migrate=skip |
| 5 | 正式 `--mode update --migrate skip --install-units --topo systemd` | `RESULT status=ok` |
| 6 | 等 12 秒让 server 建池，再跑 `verify-deploy.sh` | PASS 全绿 |
| 7 | 从另一台机器验 3000 + 登录 | 200 + token |
| 8 | 记录：版本、时间、操作人、备份路径、门禁结果 | 落到变更台账 |

**升级窗口**：29 个服务全停约 1–3 分钟，期间 API 不可用。建议业务低峰。

### 13.2 日常巡检（建议每日一次，5 分钟）

```bash
# 1) 是否还活着（最常见故障：WSL 被关）
ssh admin@192.168.110.127 "wsl -l -v"

# 2) 服务与重启计数
ssh admin@192.168.110.127 "wsl -d Ubuntu -u root -- bash -lc '
  systemctl is-active topems.target;
  systemctl list-units \"topems*.service\" --state=failed --no-legend;
  systemctl show -p NRestarts --value topems-server.service'"

# 3) 业务探针 + 库容量
curl -s -o /dev/null -w '%{http_code}\n' --noproxy '*' http://192.168.110.127:3000/health
su postgres -c "psql -d topems -tAc \"select pg_size_pretty(pg_database_size('topems'))\""

# 4) 磁盘（日志与 journal 会涨）
df -h / | tail -1; du -sh /opt/topems/logs
```

**巡检异常对照**：`wsl -l -v` 显示 `Stopped` → 先看 `TOPEMS-WSL-KeepAlive` 任务是否在跑（§10.3）；`failed` 有单元 → `journalctl -u <unit> -n 50`。

### 13.3 日志与备份

| 对象 | 位置 | 保留建议 |
|---|---|---|
| 服务日志 | `journalctl -u topems-<svc>`、`/opt/topems/logs/` | journal 限 500 MB，应用日志按天轮转 |
| nginx | `/var/log/nginx/{access,error}.log` | 按周轮转 |
| 部署日志 | `/root/topems-deploy/logs/deploy-*.log` | 保留全部（复盘用） |
| 库备份 | `/opt/topems-backup/<日期>/` | 每日 `pg_dump -Fc`，保留 7 天；月度归档 1 份 |
| 配置/前端 | 随部署自动备份 | 保留最近 3 次 |

每日备份 cron（目标机 Ubuntu）：

```bash
0 2 * * * su - postgres -c "pg_dump -Fc -d topems" > /opt/topems-backup/daily/topems-$(date +\%F).dump
```

### 13.4 容量基线（本机实测）

| 项 | 值 |
|---|---|
| 库 | 65 MB（空业务数据）；随业务数据增长，需按月看 |
| 二进制 | 931 MB 解包后 |
| 前端 | 17 MB（2587 文件） |
| 磁盘余量 | 942 G（当前无压力） |
| 内存 | 29 进程 + PG + Redis，64 GB 充裕；`ai` 单进程峰值 7.6 MB |

---

## 14. 风险登记与未验证项

### 14.1 风险

| # | 风险 | 影响 | 处置 | 状态 |
|---|---|---|---|---|
| R1 | WSL 空闲自杀 | 服务全不可达（502/超时） | 三件套 §10.3 | 已落地，需持续观察 |
| R2 | `WatchdogSec` 缺陷 | ai 功能不可用、门禁不放行 | §8.1 修 A | **未修（待你确认）** |
| R3 | 空库跑迁移链 | 迁移第 300 条中断 | `--migrate skip` + 账本 dump | 方案已固化 |
| R4 | `pg_restore --role` | 丢 26 条 RLS、缺列 | 用超管直装 | 方案已固化 |
| R5 | 22 端口转发冲突 | SSH 跳错目标，部署第一步崩 | §8.3 删除/改 2222 | **未修（待你确认）** |
| R6 | 弱口令 `admin123` / SSH `123456` | 越权风险 | 换强口令 + `must_change_password=true` | 待整改 |
| R7 | `monitor.env` 定制被覆盖 | 监控告警配置回退 | 升级前 diff | 待确认 |
| R8 | `C:\topems-pkg` 余 360 MB 包 | 占盘、含密钥文件 | 验证通过后清理 | 待清理 |
| R9 | 磁盘无自动备份 | 库丢失不可恢复 | 加每日 pg_dump | 待落地 |

### 14.2 仍未验证（如实说明，不作为承诺）

- 前端登录后的**业务功能页逐页点检**（本方案只验到首页 200、health 200、`users/me` 200）
- 29 个服务**长时间（数小时/数天）稳定性**（当前 ai 已证明会循环，其余 `NRestarts=0` 但观察窗口短）
- 结构快照与目标库 **PG 大版本兼容的边界情况**（本次 18.6 灌入成功，未做跨版本矩阵）
- 路径 B（`--mode fresh`）**未在本机演练**（本机只有路径 A 的实证）；首次用于新机器时建议先在一台测试 WSL 上跑一遍
- AI 功能端到端（依赖 Ollama 11434 与 `qwen2.5:7b-instruct`，本方案未验证模型是否可用）

---

## 15. 附录

### A. 一键命令速查

```bash
# ── 本机（WS10, PowerShell）──
$ssh = "C:\Windows\System32\OpenSSH\ssh.exe"; $k = "$env:USERPROFILE\.ssh\id_ed25519_topems"

# 进 Ubuntu root
& $ssh -i $k admin@192.168.110.127 "wsl -d Ubuntu -u root -- bash"

# 单条远端 Ubuntu 命令
& $ssh -i $k admin@192.168.110.127 "wsl -d Ubuntu -u root -- bash -lc 'systemctl is-active topems.target'"
```

```bash
# ── 目标机 Ubuntu（root）──
cd /root/topems
bash scripts/deploy-local-from-pkg.sh --pkg-dir /opt/topems-pkg --migrate skip --dry-run
bash scripts/deploy-local-from-pkg.sh --pkg-dir /opt/topems-pkg --mode update \
  --skip-db-backup --migrate skip --install-units --topo systemd --deps auto
bash deploy/verify-deploy.sh --user admin --pass '<口令>'

systemctl status topems.target
systemctl list-units 'topems*.service' --state=failed
journalctl -u topems-ai.service -n 50 --no-pager

su postgres -c "pg_dump -Fc -d topems" > /opt/topems-backup/manual-$(date +%F).dump
```

### B. 故障排查表

| 现象 | 根因 | 处置 |
|---|---|---|
| 局域网 3000 超时/502 | **WSL 已 Stopped**，IP 与监听一起消失 | `wsl -l -v` → §10.3 三件套 |
| `System has not been booted with systemd` | WSL2 未启用 systemd | `[boot] systemd=true` + `wsl --shutdown` |
| 3000 返回 502，WSL Running | server 还在建 31 个连接池（10–12 秒） | 等 `ss -ltn \| grep 8099`；久不通查 `journalctl -u topems-server` |
| portproxy 改 `127.0.0.1` 后不通 | 监听是 `0.0.0.0:3000`，转发回自身成环 | 目标必须是 **WSL IP** |
| `relation "public.qa_lab_tasks" does not exist` | 空库跑了全链迁移 | 不要跑迁移链，用 `--migrate skip` |
| `Default JWT_SECRET cannot be used` | `.env` 缺密钥或用开发默认值 | §7.2 换随机值 |
| `core_role_permissions ... violates foreign key` | 库里有孤儿权限引用 | 关 FK 装载后删孤儿（§6.3.3） |
| `✗ admin 角色缺少 iam:read` | 用了 `provision-env.sh --admin-only` | 改手工 INSERT（§9） |
| `users_role_id_fkey ... not present in table "roles"` | `role_id` 指向空的 `iam.roles` | `role_id=NULL`，走 `core_user_roles` |
| `topems-admin-pass` 报"必须指定 --out" | 工具强制要求 | `printf 'pwd\n' \| topems-admin-pass hash --out /tmp/h` |
| 登录 404 | 路径写错 | 正确为 `/api/core/iam/auth/login` |
| `端口 3000 已被其它 nginx 配置占用` | 旧 server 块占用 | 停旧块或 `--web-port 3001` |
| 子进程 `netsh portproxy` 报"拒绝访问" | netsh 需提权 | 放最高权限计划任务里执行 |
| ssh 进去 `wsl` 命令找不到 | 22 端口被转发到 WSL，进了 Linux 侧 | §8.3 删除 22 转发 |
| `Watchdog timeout (limit 30s)` | unit 开了 `WatchdogSec` 但应用不喂狗 | §8.1 注释 `WatchdogSec` |
| 服务名对不上、端口错 | 装错了二进制名 | 脚本把包内 `topems-<x>` 改名 `<x>-service` 装进 `/opt/topems/bin` |

### C. 关键文件清单（目标机）

| 路径 | 内容 |
|---|---|
| `/opt/topems/bin/*-service` | 29 个服务可执行（+ `topems-unified-core`、`admin-pass-service`） |
| `/opt/topems/config/<svc>.env` | 29 份服务配置，0700，`topems:topems` |
| `/opt/topems/web/` | 前端（入口 `index.html`） |
| `/opt/topems/svc/` | 各服务 WorkingDirectory |
| `/opt/topems/logs`、`/opt/topems/data` | 日志与运行数据（unit 白名单可写） |
| `/root/topems/` | 仓库骨架（`.env`、756 条迁移、`deploy/systemd/`、脚本） |
| `/etc/systemd/system/topems-*.service`、`topems.target` | 29 + 1 个单元 |
| `/etc/nginx/conf.d/topems-local.conf` | 入口配置（`3000 → 127.0.0.1:8099`） |
| `/root/topems-deploy/{backups,logs}` | 部署备份与日志 |
| `/opt/topems-backup/` | 手工库/配置备份 |
| `C:\topems-pkg\` | Windows 侧落地包（验证后可清理） |
| `C:\ProgramData\topems\refresh-portproxy.ps1` | 转发刷新脚本 |

### D. 本方案附带物

| 文件 | 说明 |
|---|---|
| `TOPEMS-SSH部署方案-20261117.md` | 本文档 |
| `deploy/verify-deploy.sh` | 部署后门禁脚本（只读），已在本机实测：`PASS=23 / FAIL=2`（不带登录）、`PASS=24 / FAIL=3`（带登录），FAIL 全部指向 `topems-ai`，退出码 1 |

---

*编制说明：本文所有标"实测"的数据均来自 2026-11-17 对 192.168.110.127 的只读探测（SSH → WSL → systemd/psql/curl/ss），未改动目标机任何状态；标"估算"的耗时、以及 §14.2 列出的项目未经验证，不作为承诺。*

---

## 附录 E：20261117 全量清除记录（目标机已回到未部署状态）

> 本章记录清除前的现场、清除动作、清除后校验结果，以及**重新部署时必须先补回的东西**。
> 结论先说：按用户要求"全都不保留"，**清除前的状态已不可恢复**（连备份一并删除），只能按本方案从零重装。

### E.1 已删除对象（Ubuntu side，WSL `Ubuntu`）

| 对象 | 清除前体积 | 处理 |
|---|---|---|
| `/opt/topems`（bin/config/web/svc/logs/data/web.old） | 1002 M | `rm -rf` |
| `/root/topems.old-20261117`（上一次的旧仓库） | 6.3 G | `rm -rf` |
| `/root/topems-deploy`（部署备份与日志） | 1.2 G | `rm -rf` |
| `/root/topems`（仓库骨架、`.env`、756 条迁移） | 941 M | `rm -rf` |
| `/opt/topems-pkg`（安装包） | 363 M | `rm -rf` |
| `/opt/topems-backup`（旧备份） | 9.6 M | `rm -rf` |
| 数据库 `topems`（1272 表，`iam.users` 1 个管理员） | 65 M | `DROP DATABASE` |
| 角色 `topems`、`topems_app` | — | `DROP ROLE` |
| 29 个 `topems-*.service` + `topems.target` | — | stop / disable / 删除单元 / `daemon-reload` / `reset-failed` |
| `/etc/nginx/conf.d/topems-local.conf` | — | 删除 |
| 系统用户/组 `topems` | — | `userdel` / `groupdel` |
| 依赖包 postgresql(18) + pgvector + client/common、redis-server/tools、nginx/common | — | `apt-get purge` + `autoremove --purge` |
| `/var/lib/postgresql`、`/etc/postgresql`、`/var/log/postgresql`、`/var/lib/redis`、`/etc/redis`、`/var/log/redis`、`/etc/nginx` | — | `rm -rf` |
| 清理前备份 `/root/topems-preclean-20261117`（dump 7.1M + schema 2.3M + 29 env + 29 unit + nginx conf + `.env`） | 9.8 M | **最后一步删除**（按"全都不保留"） |

`autoremove` 连带移除 `sysstat`、`ssl-cert`、`libc6-dev`、`libc-dev-bin`、`linux-libc-dev` —— 均为被卸载包的依赖，非独立部署产物。

### E.2 已删除对象（Windows side，主机 WS04）

| 对象 | 处理 |
|---|---|
| `netsh portproxy` 规则 `0.0.0.0:3000 → 172.31.154.249:3000` | 已删除 |
| `netsh portproxy` 规则 `0.0.0.0:22 → 172.31.154.249:22`（与 Windows sshd 抢 22 的隐患项） | 已删除 |
| 计划任务 `TOPEMS-WSL-KeepAlive`、`TOPEMS-PortProxy-Refresh` | 已注销（剩余 0） |
| 防火墙规则 `TOPEMS-WSL-3000`（同名重复 2 条） | 已删除（剩余 0） |
| `C:\topems-pkg` | 已删除（362.7 MB） |
| `C:\ProgramData\topems`（含 `refresh-portproxy.ps1`） | 已删除 |
| `C:\Users\admin\AppData\Local\Temp\*.sh` 临时脚本 | 已删除 |
| `C:\Users\admin\.wslconfig` 中部署期添加的 `vmIdleTimeout=-1` | 已移除，文件恢复为 `[wsl2]` + `localhostForwarding=true` |

### E.3 清除后校验（实测，2026-11-17）

| 检查项 | 结果 |
|---|---|
| `systemctl list-unit-files 'topems*'` | 0 |
| 运行中 `/opt/topems` 进程 | 0 |
| 监听端口 3000 / 80xx / 8099 | 0 |
| `systemctl --state=failed` 单元 | 0 |
| `/opt/topems`、`/opt/topems-pkg`、`/opt/topems-backup`、`/root/topems`、`/root/topems.old-*`、`/root/topems-deploy`、`/root/.topems-deploy` | 全部"已清除"；`/opt` 已空 |
| `psql` / `redis-server` / `nginx` 命令 | 均"未安装" |
| `dpkg -l` 中 postgresql/redis/nginx 残留 | 无 |
| 用户/组 `topems` | 已删除 |
| `/var/lib/postgresql` | 已清除 |
| 悬挂软链（`multi-user.target.wants/topems*`） | 0 |
| Windows：portproxy 列表 / TOPEMS 任务 / TOPEMS 防火墙规则 | 空 / 0 / 0 |
| 跨机探针 `http://192.168.110.127:3000`（从 WS10 发起） | 超时不可达（入口已关闭） |
| WSL 主机状态 | Ubuntu 26.04.1 LTS，PID1=systemd，`systemctl is-system-running` = `running`，磁盘 950G free / 1007G |

### E.4 有意保留（非部署产物，未删）

| 项 | 说明 |
|---|---|
| WSL 发行版 `Ubuntu` 本身 | 基础环境，非本部署创建 |
| `journalctl` 历史日志 232.1 MB | 其中大部分是 29 个 topems 单元的运行日志。**未清理**：`journalctl --vacuum-*` 是机器级操作，会连带删除非 topems 的系统日志；如需一并清空，执行 `journalctl --rotate && journalctl --vacuum-time=1s`（不可恢复，慎用） |
| `~/.ssh/id_ed25519_topems` 等 SSH 凭据（本机侧） | 后续重装仍要复用 |
| 项目本机目录 `C:\tywork\topems0929\topems` | 源码与本文档，未受影响 |

### E.5 重新部署前必须先补回（相对本方案正文的增量）

清除把**运行时依赖也卸载了**，所以 `PATH A/路径 B` 的步骤不变，但下列前置项现在是"空的"，必须显式重建：

| # | 必须补回 | 对应章节 | 备注 |
|---|---|---|---|
| 1 | 系统包 | §3 P3 | `apt-get install -y postgresql postgresql-contrib postgresql-18-pgvector redis-server nginx curl ca-certificates`（`--deps auto` 需可达 apt 源；**离线环境必须先备 `.deb`**） |
| 2 | 数据库与角色 | §6 | 库 `topems`、角色 `topems` / `topems_app` 均已 DROP，需重新 `initdb` 后的集群上创建 |
| 3 | 系统用户 | §7.1 | `topems` 用户/组已 `userdel`，装二进制前需 `useradd -r -s /usr/sbin/nologin topems` 并 `chown` |
| 4 | 仓库骨架 | §4 | `/root/topems` 与 `/root/topems.old-20261117` 都已删，需重新上传/解包（含 `.env`，需重生成 `JWT_SECRET` 等密钥） |
| 5 | Windows 侧暴露 | §8.3 | portproxy 两条规则、`TOPEMS-WSL-KeepAlive` / `TOPEMS-PortProxy-Refresh` 任务、`TOPEMS-WSL-3000` 防火墙规则全部为空，需按 §8.3 重建（**不要重建 22 那条**） |
| 6 | `.wslconfig` | §10.3 | `vmIdleTimeout=-1` 已移除，WSL 会按默认空闲策略停机；长跑部署前建议恢复该行 |

### E.6 本次操作踩到的两个坑（已解决，供复用时避坑）

| 现象 | 根因 | 正确做法 |
|---|---|---|
| 远端执行 `.ps1` 报 `字符串缺少终止符`、中文全成乱码 | Windows PowerShell 5.1 无 BOM 时按 ANSI(GBK) 解码 `.ps1`，中文把引号吃掉 | 远端脚本**全部用 ASCII 输出**（或存 UTF-8 **带 BOM**） |
| 在 ssh 拉起的子 `powershell -File` 里跑 `netsh interface portproxy delete` 报"拒绝访问" | 子进程令牌未提升，netsh 改注册表需管理员 | **直接经 ssh 会话执行 netsh**（本机实测 exit=0）；或放进"最高权限"计划任务 |
