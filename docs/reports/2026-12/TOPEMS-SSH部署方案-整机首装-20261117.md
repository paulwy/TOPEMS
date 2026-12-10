# TOPEMS 部署方案（整机首装版）— 通过 SSH 部署到 192.168.110.127

| 项 | 内容 |
|---|---|
| 文档版本 | **v2.8 / 2026-11-22**（附录 G 增补 G.8：2026-11-22 发版（`3dd037faa`、38 条迁移）的两条必查项——`topems_app` 属主表授权、`EXPECT_LEDGER` 随基线更新）<br>v2.7 / 2026-11-22：新增**附录 G｜增量更新（发版）流程**（七步、三条收口、`X-Tenant-ID`、阈值、执行器边界、回滚、已踩坑）<br>v2.6 / 2026-11-18 10:55（勘误一轮：修 2 处表格竖线转义、备份命令的 `/tmp` 前置、`§2.5/§2.6` 标注为 macOS 文档章节、`cron` 残留口径、`参考数据 2155` 漏项、时间戳；新增附录 F 脚本与文件清单） |
| 部署目标 | `192.168.110.127`（主机名 **WS04**，Windows 10 + WSL2 **Ubuntu 26.04.1 LTS**） |
| 入口方式 | SSH 两跳：`admin@192.168.110.127`（Windows OpenSSH）→ `wsl -d Ubuntu -u root` |
| 对外地址 | `https://192.168.110.127`（80 自动 301 到 443；nginx 443 → BFF 8099 + 静态前端）；`http://<ip>:3000` 仅 WSL 回环，不对外 |
| 部署形态 | **整机首装**（目标机已被清空回"未部署态"，无旧库、无旧服务、无旧配置可复用） |
| 制品 | 离线包 `deploy/topems-wsl-offline-20261116.tar.gz`（323 MiB，30 个 ELF 二进制）<br>库制品 `deploy/stage-20261117/`（结构/账本/参考数据 + 安装脚本） |
| 门禁 | `deploy/verify-deploy.sh`（G1–G8）+ `smoke-prod.sh` 层1（G9）+ `verify-nginx-prod.sh`（G10）+ TLS 自检（G11）；实测 `PASS=27 FAIL=0`，见 §12.8 |
| 编制依据 | 目标机只读探测（2026-11-17 12:30）、本机库"导出→重建"完整演练（13:12–13:20）、仓库脚本与 unit 原文核对；对照 `docs/deploy/macos-deployment.md`（xingzhai 生产）补齐验收层，差异见附录 E |

> **先读这一句**：目标机现在**什么都没有**——`/opt` 是空的、`systemctl list-unit-files 'topems*'` 计数为 0、`psql/redis-server/nginx` 均未安装、库 `topems` 不存在、Windows 侧 `portproxy` / 计划任务 / 防火墙规则全为空。
> 所以本方案**只有一条路径**：从零装齐依赖 → 建库（结构快照，不是迁移链）→ 铺二进制/前端/配置 → 起 systemd → 打通 Windows 侧暴露 → 门禁验收。
> 数据库不使用 `sqlx migrate run` 全链重放（仓库自己的 `scripts/db/provision-env.sh` 头注释已写明历史链存在断点），这是本方案最重要的约定。

---

## 0. 摘要

### 0.1 与上一版方案的关系

| 项 | v1.0（`TOPEMS-SSH部署方案-20261117.md`） | **本版 v2.0** |
|---|---|---|
| 前提 | 目标机已有一套完整部署在跑 | **目标机已清空，零起点** |
| 路径 | 路径 A 现网升级 / 路径 B 全新机器 | 仅"整机首装"一条 |
| 数据库来源 | 旧机上的三份 dump（已随清空删除） | **本机 WSL 开发库重新导出**（已演练验证） |
| 安装方式 | `scripts/deploy-local-from-pkg.sh`（依赖 `topems-bins-*` 包对） | **离线包按目标机文件树直接落盘**（包内已按 `/opt`、`/etc` 布局，无需重打包） |
| 已有实测 | 是（旧部署上跑过门禁） | **已按方案在 WS04 执行完毕**：§5–§9 部署、§11 暴露、§10 建号、§12 门禁 G1–G11 全绿（`PASS=27 FAIL=0`），见 §7.6 / §8.8 / §10.4 / §11.7 / §12.8 |

### 0.2 已实测项（本节所有数字都能复现，不是抄文档）

| 类别 | 实测内容 | 时点 |
|---|---|---|
| 目标机主机态 | 24 核 / 62 GB / 1007 G 盘（可用 950 G）；WSL IP `172.31.154.249`；`PID1=systemd`、`is-system-running=running`；WSL 内 sshd `enabled` | 12:30 |
| 目标机清空态 | `/opt` 空；`topems*` 单元 0；`psql/redis-server/nginx/cargo/sqlx/jq/zstd` 全 MISSING；`id topems` 无此用户；`/var/lib/postgresql` 不存在 | 12:30 |
| Windows 侧 | `portproxy` 空、`TOPEMS*` 计划任务 0、`TOPEMS*` 防火墙规则 0、`.wslconfig` 仅 `[wsl2]+localhostForwarding=true` | 12:30 |
| 依赖源 | apt 可解析：`postgresql 18.6`、`postgresql-18-pgvector 0.8.1`、`redis-server 5:8.0.5`、`nginx 1.28.3`；`python3-bcrypt 5.0.0` **已预装** | 12:40 |
| 制品 | 离线包 338,552,118 B；bin 30（抽检 `erp-service` 头 `0x7F 45 4C 46` = ELF x86-64）；web 2285 文件；config 32 文件 | 13:00 |
| 库制品 | 本机开发库 `topems`：1271 表 / 724 账本（max `20261115142500`）/ 1009 RLS / 26-1157-2257-452；导出三件后在临时库**完整重建成功**、数字逐项对上 | 13:12–13:20 |
| 铺装与起服 | 29/29 单元 `active`；34 个端口在监听（`80/443/3000(回环)/5432/6379` + 28 个服务口）；`topems-ai` / `topems-gis` `NRestarts=0` | 16:30–16:50 |
| WSL 常驻行为 | **无会话即整机停机**：会话结束 4–15 秒后 `Stopped target multi-user.target`，下次连入才重新 boot（`Startup finished in 11.031s`）。`vmIdleTimeout=-1` 只保 VM，不保发行版 | 16:41–16:48 |
| Windows 侧暴露 | 从 WS10 实测：`https://192.168.110.127/health` 200、`http://…/` 301、首页 200（6,333 B）、80/443 `open=True`、3000 `open=False`；`portproxy` 恰两条且无 3000 | 17:05–17:15 |
| 管理员 | `admin` 建成（bcrypt 12 rounds、20 位口令存台账 `300`、哈希 `/root/adminhash.txt` `600`）；`core_user_roles=1`、admin 权限 1156、`iam:read=t`、`role_id=NULL` | 18:20 |
| 门禁 | G1–G8 `PASS=27 FAIL=0`；G9 冒烟 `20 通过 / 0 失败`；G10 `NGINX_T_OK + UPSTREAM_OK + SMOKE 6/6`；G11 `https 200 / http 301 / 3000 仅回环 / SAN 含 IP` | 18:20–18:35 |
| 基线备份 | `topems-baseline-20261117.dump` **3,793,670 B**，sha256 `e2fdfba9…74b983`，目标机与 WS10 两侧一致 | 18:30 |
| 重启存活 | 连做两次真实重启：① 暴露 `max_connections=100` 不足（BFF 卡 8099、health 502）→ 改 **300**；② 干净重启全自动恢复（WSL `19:24:54` boot、`29/29` active、`health` 200、`conn 127/300`、门禁全绿） | 19:12–19:35 |
| B 案收敛 | 80 段删掉明文 `location = /health`：`http/health` 由 200 变 **301 → https**，任意路径一律 301；G10 `PASS`、G11 四项全中、G1–G8 仍 `27/27` | 11-18 09:21–09:26 |
| 四件收尾 | ① journald 加 `SystemMaxUse=200M` + `vacuum-size=100M`：**272.1M → 96M**；② 三份二进制制品**不进 git**（dump 含 bcrypt 哈希）；③ TLS 混合内容实测未触发，R19 降级为应急路径；④ 改密链路实测 200/401/新 token 全通，并量出 `must_change_password=true` 会 **403 拦全部业务 API**（故仅在交付时置） | 11-18 09:30–10:45 |
| 备份自动化 | 弃 WSL `cron`，改 Windows 任务 `TOPEMS-DB-Backup`（S4U/每日 02:00）：手动 + 任务各跑一次，dump **3,797,878 B**、`toc=7712`、月度快照与 Windows 侧第二副本均落地；新增交付清单与签收单 | 11-18 10:39–10:45 |

### 0.3 时间与窗口

| 阶段 | 内容 | 预计耗时 | 是否中断 |
|---|---|---|---|
| P0–P2 | SSH/WSL/.wslconfig 前置 | 5–10 min（含 `wsl --shutdown` 重启） | 是（WSL 内无业务，无影响） |
| §5 | 传包 323 MiB + 3.4 MB stage | 3–8 min（千兆直连；9p 复制再 +1–3 min） | 否 |
| §6 | apt 装 PG/Redis/nginx/pgvector/jq | 5–15 min | 否 |
| §7 | 建库 + 恢复三件 | 4–8 min | 否 |
| §8 | 铺文件 + 起服（含 443 入口配置与自签证书） | 6–12 min | 是（80/443 从无到有） |
| §11 | Windows 侧暴露（80 + 443） | 5–10 min | 否 |
| §10/§12 | 建管理员 + 门禁验收（G1–G11） | 12–18 min | 否 |
| §12.6 | 基线备份 + 留档 | 3–5 min | 否 |
| §12.7 | 重启存活验证（**必做**，双保险） | +10 min（含重启等待 4 min） | 是（3–5 min） |
| **合计** | | **55–105 min**（含 §12.7 则 65–115 min） | 首装无业务，不涉及停服窗口 |

### 0.4 结论与建议

1. **可行**：制品齐全、依赖可在线安装、库路径已演练通过，剩下的都是确定性步骤。
2. **两个必须先接受的约束**：① 库结构只能来自快照（迁移链重放会中断）；② WSL2 必须做常驻三件套（`.wslconfig vmIdleTimeout=-1` + KeepAlive 任务 + portproxy 刷新任务），否则服务活不过空闲期。
3. **三处已知缺陷要顺手修**：`topems-ai.service` 的 `WatchdogSec=30`（应用未实现 `sd_notify`，会 30 秒一轮自杀）、ai 文档目录只读、`monitor.env` 与其余 28 份不一致。
4. **本次不承诺的**：真实部署未执行过；§15 列出的未验证项必须在现场用门禁逐项确认。
5. **与 macOS 生产文档（xingzhai）比对后补了三层**：业务冒烟 G9、nginx 口径 G10、备份留档 §12.6；不可照搬的部分（launchd / brew / 证书 / `install.sh`）在附录 E 逐条说明理由。
6. **2026-11-17 已完成 8 项前置准备的实测（§3.0.1）**：提权、网络、apt 通过；IP 已由网管做 DHCP 保留；Windows 版 PG 18 已卸载；WSL vhdx 已迁至 E 盘（C 可用 56.8 GB）。
7. **四项待拍板事项已按"一步到位"定稿**：① 入口 **B 案**——80 → 301 → 443（TLS 自签），3000 只绑 `127.0.0.1`，门禁脚本口径不变；② 库口令**必换**（§8.4，必须在 §7 之前）；③ admin 用**四类强口令**并登记变更单台账（§10.1），配合 JWT 双密钥轮换；④ 验收拆成**技术验收当日闭环**（G1–G11 + 层1 冒烟 + 跨机 https）与**业务验收延后交接**（§12.9）。重启存活**不需要自动登录**：实测 S4U + `BootTrigger` 单独就能在无人登录的 session 0 拉起 WSL（§12.7.1），自动登录只作为①失效时的备用手段保留（§12.7）。

---

## 1. 实测基线

### 1.1 目标机运行时

| 项目 | 实测值 |
|---|---|
| 主机 / 账户 | `WS04` / `admin`（SSH 第一跳 `ws04\admin`） |
| 操作系统 | Windows 10，Windows OpenSSH 服务端在跑（TCP 22 开放、`ping` 通） |
| WSL | 发行版 `Ubuntu`，version 2，Running；`Ubuntu 26.04.1 LTS`，kernel `6.18.58.1-microsoft-standard-WSL2` |
| WSL IP | `172.31.154.249`（**每次启动会变**，唯一可用于 portproxy 的目标地址） |
| PID 1 | `systemd`；`systemctl is-system-running` = `running` |
| 硬件 | 24 核 / 62 GB 内存（可用 61 GB）/ `/dev/sdd` 1007 G，已用 6.1 G |
| 已装工具 | `git` `/usr/bin/git`、`curl`、`python3-bcrypt 5.0.0`、`pg_config`（残留路径，来自已卸载包，无害） |
| 缺什么 | `psql`、`redis-server`、`nginx`、`cargo`、`sqlx`、`jq`、`zstd` —— **生产机不编译，只接预制包** |

### 1.2 清空证据（决定本方案形态的关键）

| 检查 | 结果 |
|---|---|
| `systemctl list-unit-files 'topems*'` | 0 |
| `/opt` 内容 | 空（`drwxr-xr-x 2 root root`，只有 `.` 与 `..`） |
| `/opt/topems`、`/opt/topems-pkg`、`/opt/topems-backup`、`/root/topems`、`/root/topems-deploy` | 全部 ABSENT |
| 监听端口 3000 / 8099 / 5432 / 6379 | 无 |
| `id topems` | 无此用户 |
| `pg_lsclusters` / `/var/lib/postgresql` | 无集群 / 目录不存在 |
| `dpkg -l` 中 postgresql/redis/nginx | 0 行 |
| WSL `sshd` | `enabled`（可留可不用，本方案 SSH 只走 Windows 侧） |
| Windows `portproxy` | 空 |
| Windows `TOPEMS*` 计划任务 | 0 |
| Windows `TOPEMS*` 防火墙规则 | 0 |
| `C:\Users\admin\.wslconfig` | `[wsl2]` + `localhostForwarding=true`（**无 `vmIdleTimeout`**） |
| Windows 侧 PostgreSQL | 原有一套 PG 18（`D:\Program Files\PostgreSQL\18`，`0.0.0.0:5432`），**已于 2026-11-17 卸载**，5432 与磁盘均已释放 |
| WSL `/home` | 仅 `tykj`（96 KB，无进程、无监听）；`/opt` 确为空 |

> 这意味着：没有旧配置要 diff、没有旧库要备份、没有旧单元要停 —— 但也意味着**依赖、用户、目录、库、单元、Windows 暴露全部要从零建**。
>
> 一句提醒：**本方案所有 Linux 命令都在 WSL 内执行**。Windows 侧那套 PG 18 是独立存在的，`ssh ... "psql ..."` 会连到它，不是你要的库。

### 1.3 可用性与依赖源（只读探测，未安装任何东西）

| 项 | 结果 |
|---|---|
| `Test-NetConnection 192.168.110.127 -Port 22` | `TcpTestSucceeded=True`，`PingSucceeded=True` |
| `apt-cache policy postgresql` | `18+290ubuntu1`（`postgresql-18` = `18.6-0ubuntu0.26.04.1`） |
| `apt-cache policy postgresql-18-pgvector` | `0.8.1-2`（universe） |
| `apt-cache policy redis-server` | `5:8.0.5-1ubuntu0.1` |
| `apt-cache policy nginx` | `1.28.3-2ubuntu1.12` |
| 在线性 | `archive.ubuntu.com` / `security.ubuntu.com` 均可达（apt 模拟安装可解析依赖） |
| 实测下载速度 | `jq+libjq1+libonig5` 691 kB / 5 s（**143 kB/s**）；`postgresql-18` 6.0 MB / 7 s（**861 kB/s**）—— 波动大，取保守值 |
| 依赖预缓存 | `/var/cache/apt/archives` 已有 **584 个 deb / 300 MB**（镜像预置）；`--download-only` 装 24 个包，仅补 4 个（1.1 MB）即 "Download complete" |

### 1.4 本机制品（可直接用，不用重编译）

| 制品 | 大小 | 关键属性 |
|---|---|---|
| `deploy/topems-wsl-offline-20261116.tar.gz` | 338,552,118 B（322.9 MiB） | build `2026-11-16 12:59:00 +0800` host=WS10；`bin` 30 / `web` 2285 / `config` 32 / `etc/systemd` 30 / `etc/nginx` 1；sha256 `345c39f9…08724` |
| `deploy/stage-20261117/` | 3.4 MB（打包 541,948 B） | 库三件 + `load-db.sh` + 三份验收脚本 + **`nginx/topems-tls.conf`** + Windows 侧脚本；sha256 `62821e33…476fb` |
| 二进制平台 | — | `erp-service` 头字节 `7F 45 4C 46 02 01 01`（ELF 64-bit LSB），可直接在 Ubuntu 26.04 运行 |
| 前端 | 2285 文件 | 含 `offline_tiles` 753 个离线瓦片，`index.html` 在 `web/` 根 |

> 二进制是 11-16 12:59 打的，最后一次代码提交是 11-15 17:32（`f9ce1b495`），**制品比 HEAD 新，不需要重编译**。

### 1.5 与既有运维文档的偏差（以本方案为准）

| # | 既有说法 | 本次实测 | 处置 |
|---|---|---|---|
| 1 | `deploy-local-from-pkg.sh` 直接可部署 | 它要 `topems-bins-*` / `topems-web-*` 包对，而现存制品是**整树离线包**（已按 `/opt`、`/etc` 布局） | 本方案走"直接落盘"，不重打包 |
| 2 | 后端二进制 31 个 | 离线包内 **30 个**（29 服务 + `unified-core-service` 与 `topems-unified-core` 同 sha 的副本） | 门禁按 ≥29 判定 |
| 3 | 前端 2587 文件 | 包内 **2285**（旧机多出的部分是运行期产物/备份目录） | 门禁判 `index.html` 存在且 >2000 |
| 4 | 29 份 env 内容相同 | **28 份 md5 `37c5bb0a` + `monitor.env` `93ebfb4f`** | 首装无风险；升级时先 `diff` |
| 5 | 22 端口 portproxy 与 Windows sshd 抢端口 | 本次**已无 22 规则** | **不要重建**；只建 3000 |
| 6 | 目标机默认 shell 是 cmd | 实测是 **PowerShell**（`&` 会被当语法错误） | 所有 Windows 侧命令按 PowerShell 写 |
| 7 | macOS 文档方案 A 用 `scripts/deploy/install.sh` 一键装 | `install.sh` 从 `target/release/` 取二进制、从 `apps/web/dist` 取前端；本机 `target/release` 只有 28 个 Windows `.exe`，没有 Linux 产物也没有 `dist`，`--skip-build` 同样绕不过取件路径 | 本方案改为离线包整树落盘；`install.sh` 仅作参考，不在目标机执行 |
| 8 | 基线记"`psql` 未装" | 那只指 **WSL 内**；Windows 侧曾另有一套 PG 18（已于 11-17 卸载） | 不动它、不映射 5432；全部 Linux 命令明确走 `wsl -d Ubuntu -u root -- bash -lc` |

---

## 2. 部署架构

### 2.1 拓扑与数据流

```
办公网 / 任意终端
      │  https://192.168.110.127      （http 304/301 自动跳转，明文不承载业务）
      ▼
┌──────────────────────────────── WS04 (Windows 10) ─────────────────────────────┐
│  netsh portproxy 0.0.0.0:3000  →  172.31.154.x:3000        (WSL IP 动态)         │
│  Windows Firewall: TOPEMS-WSL-3000 (Inbound TCP 3000 Allow)                     │
└───────────────────────────────┬─────────────────────────────────────────────────┘
                                ▼
┌──────────────────── WSL2 Ubuntu 26.04.1（PID1 = systemd） ──────────────────────┐
│  nginx 0.0.0.0:3000   root=/opt/topems/web   /api/ → upstream 127.0.0.1:8099    │
│        │                                                                        │
│        ├── topems-server (BFF)        127.0.0.1:8099                            │
│        ├── topems-unified-core        127.0.0.1:8000   (IAM/Doc/Flow/File)      │
│        ├── 28 个业务服务              127.0.0.1:8010–8096                       │
│        ├── PostgreSQL 18.6            127.0.0.1:5432   库 topems（1271 表）      │
│        └── Redis 8.0.5                127.0.0.1:6379                            │
│  二进制 /opt/topems/bin（30）  配置 /opt/topems/config（0700，29 份 env）         │
│  前端 /opt/topems/web（2285）  日志 /opt/topems/logs  数据 /opt/topems/data       │
└─────────────────────────────────────────────────────────────────────────────────┘
```

### 2.2 服务与端口（唯一信源 `scripts/services.conf` ← `config/services.yaml`）

| # | 服务 | 源码目录 | 二进制（`/opt/topems/bin/`） | 端口 |
|---|---|---|---|---|
| 1 | iam | `svc/unified-core` | `unified-core-service` | **8000** |
| 2 | pm | `svc/pm` | `pm-service` | 8023 |
| 3 | erp | `svc/erp` | `erp-service` | 8010 |
| 4 | finance | `svc/finance` | `finance-service` | 8011 |
| 5 | ai | `svc/ai` | `ai-service` | 8013 |
| 6 | hrm | `svc/hrm` | `hrm-service` | 8020 |
| 7 | crm | `svc/crm` | `crm-service` | 8029 |
| 8 | mes | `svc/mes` | `mes-service` | 8030 |
| 9 | pdm | `svc/pdm` | `pdm-service` | 8031 |
| 10 | scm | `svc/scm` | `scm-service` | 8040 |
| 11 | wms | `svc/wms` | `wms-service` | 8041 |
| 12 | srm | `svc/srm` | `srm-service` | 8042 |
| 13 | qms | `svc/qms` | `qms-service` | 8050 |
| 14 | lims | `svc/lims` | `lims-service` | 8051 |
| 15 | ehs | `svc/ehs` | `ehs-service` | 8052 |
| 16 | rd | `svc/rd` | `rd-service` | 8053 |
| 17 | bi | `svc/analytics` | `analytics-service` | 8060 |
| 18 | portal | `svc/portal` | `portal-service` | 8063 |
| 19 | mobile | `svc/mobile` | `mobile-service` | 8070 |
| 20 | gis | `svc/gis` | `gis-service` | 8071 |
| 21 | integration | `svc/integration` | `integration-service` | 8072 |
| 22 | tms | `svc/tms` | `tms-service` | 8073 |
| 23 | search | `svc/search` | `search-service` | 8082 |
| 24 | communication | `svc/communication` | `communication-service` | 8084 |
| 25 | ticket | `svc/ticket` | `ticket-service` | 8086 |
| 26 | master-data | `svc/master-data` | `master-data-service` | 8090 |
| 27 | monitor | `svc/monitor` | `monitor-service` | 8095 |
| 28 | plugin-registry | `svc/plugin-registry` | `plugin-registry-service` | 8096 |
| 29 | server (BFF) | `svc/server` | `server-service` | **8099** |

> 29 个 unit 全部 `User=topems`、`Group=topems`、`WorkingDirectory=/opt/topems/svc/<svc>`、`EnvironmentFile=/opt/topems/config/<svc>.env`。
> **`WorkingDirectory` 指向的目录不在离线包内**（包内只有 `bin/config/web`）—— 必须先建，否则 unit 直接失败。这是首装最容易漏的一步。

### 2.3 启动依赖

- `topems.target` 用 `Requires=` 拉起全部 29 个单元；`WantedBy=multi-user.target`（开机自启）。
- 所有单元 `After=network.target postgresql.service redis.service`、`Wants=postgresql.service redis.service` → **PG 与 Redis 必须先可用**。
- 端口分层：`nginx(3000)` → `server(8099)` → 各业务服务（8010–8096）+ `unified-core(8000)`；`server-service` 启动时要建 31 个 DB 连接池，**约 10–12 秒后才开始监听 8099**（这 10 秒内访问 `/api/*` 必然 502，属正常）。

---

## 3. 前置条件（P0–P7，逐项打勾再开工）

以下命令都在 **WS10 的 PowerShell** 里执行，先固定三个变量：

```powershell
$key = "$env:USERPROFILE\.ssh\id_ed25519_topems"   # 已验证可用
$t   = "admin@192.168.110.127"
```

### 3.0 必须提前做（部署当天做不了或做完就晚了）

P0–P7 是"当天开工前的检查"，下面 8 件是**有前置期、必须在部署日之前处理**的。按"卡住概率"排序：

| # | 事项 | 为什么必须提前 | 怎么确认 | 卡住的后果 |
|---|---|---|---|---|
| **1** | **Windows 远程执行的提权能力** | `netsh portproxy` 写注册表、`schtasks` 注册任务都要完整管理员令牌。`admin` 若不是内置 Administrator，SSH 远程会受 UAC "LocalAccountTokenFilterPolicy" 限制，拿到的只是过滤令牌 | `ssh -i $key $t "whoami /groups \| findstr /i S-1-5-32-544"`（有输出=在管理员组）<br>`ssh -i $key $t "reg query HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v LocalAccountTokenFilterPolicy"` | 部署到最后 §11 才暴露，3000 映射不出去，等于白装。修法：`reg add ... /v LocalAccountTokenFilterPolicy /t REG_DWORD /d 1` 后**重启目标机**（提前做，别当天做） |
| **2** | **目标机电源策略与重启后恢复** | 服务全在 WSL 里；机器休眠/关机/重启后，若无人登录桌面，`TOPEMS-WSL-KeepAlive` 的 AtLogOn 触发不会发生（脚本已补 AtStartup 兜底，但 session 0 能否拉起 WSL 未实测） | `ssh -i $key $t "powercfg /q SCHEME_CURRENT SUB_SLEEP"` 看休眠超时；`ssh -i $key $t "query user"` 看是否有人登录 | 第二天早上"局域网打不开"，实际是 WSL 没了。要么设"永不休眠 + 自动登录"，要么把 AtStartup 路径实测通过（§12.7） |
| **3** | **IP 是否固定** | portproxy/防火墙/使用者书签都绑这个地址 | 问网管：`192.168.110.127` 是静态还是 DHCP 保留 | 换 IP = 所有人访问不了，且 portproxy 与 `windows-expose.ps1` 都要改 |
| **4** | **公司代理/终端安全软件** | 代理会把内网地址拦成"发送请求时出错"；某些 EDR 会拦 `netsh portproxy` 与计划任务 | 在**另一台机器**上 `curl -m 5 http://192.168.110.127:3000`（现在应超时/拒绝，说明路由可达） | 部署完从别人机器打不开，误判成服务问题 |
| **5** | **入口形态定稿：3000 明文 / 443 TLS / 80** | 决定 nginx.conf、portproxy 端口、防火墙规则三处；装完再改要重做三处 | 见 §11.5 的 A/B/C；要 TLS 就提前准备证书（自签可用 openssl 现做，企业证书要申请期） | 二次返工，且 TLS 改完要重跑 G10 |
| **6** | **口令与密钥的归属** | 首装要定三样：库口令（包内 env 里是开发期口令）、admin 口令、轮换后的 JWT 密钥。它们会写进 29 份 `0700` 的 env | 谁保管、放在哪、是否需要改库口令（见 §8.4 的补充说明） | 口令散落或沿用开发口令，等于把两套环境串起来 |
| **7** | **apt 真能下载** | 现在只验证了"索引里有包"，没验证"能拉下来"。5 个包 + 依赖约 200–300 MB | 目标机 `apt-get download nginx` 试一次（几 MB，秒级）；失败则提前准备离线 `.deb` 包 | 部署到 §6 卡住，前面步骤全停 |
| **8** | **业务数据与验收人** | 首装库**没有任何业务数据**（`iam.users=0`）；G9 层2 冒烟（财务凭证/工单/质量事件）跑不了 | 定谁验收、验收清单是什么（登录后看哪些菜单）、业务数据从哪来（旧库 dump 已删，只剩本机开发库的样例数据） | 装完"能登录但没数据"，验收通不过，返工争议 |

> 另外两件小事顺手做掉：① 目标机 `journalctl` 历史日志 232 MB，可 `journalctl --vacuum-size=100M` 清一下（不影响功能）；② 确认这台机器**没有别人在用 WSL**（`wsl --shutdown` 会中断所有会话）。

#### 3.0.1 实测结果（2026-11-17 14:37–14:52，WS10 → 192.168.110.127）

| # | 事项 | 实测结果 | 结论 |
|---|---|---|---|
| 1 | 远程提权 | `whoami`=`ws04\admin`，在 `BUILTIN\Administrators`（S-1-5-32-544）内；`LocalAccountTokenFilterPolicy=0x1` 已存在；`WORKGROUP` 非域 | ✅ **通过**。上一轮 `netsh exit=5` 不是令牌过滤导致，应属命令写法/会话问题（换写法后已成功） |
| 2 | 电源策略 | 交流：睡眠 `0x0`（**从不**）、硬盘 `0x4b0`（20 min 后关盘，不影响服务）；直流：睡眠 15 min（台式机无电池，无影响）；console 有人登录（`admin`，10-27 起） | ✅ 电源侧无需改。但**重启后仍需有人登录**，见 §12.7 |
| 3 | IP 稳定性 | 原为 DHCP，租期仅 30 分钟；**网管已按 MAC 设定保留**（2026-11-17 确认） | ✅ **已解决**：`192.168.110.127` 固定（MAC `40-B0-76-0F-F7-FA`） |
| 4 | 网络可达 | 从 WS10：22 开放、3000 关闭（符合未部署状态）、3389 关闭；WS10 无系统代理（`Direct access`），无 `HTTP_PROXY` | ✅ 通过。3000 关闭正说明没有旧的暴露配置 |
| 5 | 入口形态 | Windows 侧 80 / 443 空闲；5432 已随 Windows 版 PG 卸载释放 | ✅ **已定 B 案**：80 → 301 → 443（TLS），3000 只绑 `127.0.0.1`（§11.5） |
| 6 | 口令归属 | — | ✅ **已定**：库口令必换（§8.4，须在 §7 之前）、admin 四类强口令 + 变更单台账（§10.1）、JWT 双密钥轮换 |
| 7 | apt 真能下载 | 实测：`jq+libjq1+libonig5` 691 kB / 5 s（143 kB/s）；`postgresql-18` 6.0 MB / 7 s（861 kB/s）；**`--download-only` 全量 24 个包已完成**，`/var/cache/apt/archives` 已有 **584 个 deb、300 MB**（镜像预缓存），本次只补了 4 个包（1.1 MB） | ✅ **通过，且比预期好**：依赖安装不会卡在网络上，§6 预计 3–6 min（主要是解包） |
| 8 | 业务数据/验收人 | 首装库空（`iam.users=0`），本机开发库有样例数据 | ✅ **已定**：技术验收由部署人闭环（G1–G11 + G9 层1 + 跨机 https）；业务验收（层2）延后并以清单交接（§12.9） |

**实测中新发现的三件事（原基线没记录）：**

| 发现 | 细节 | 影响 / 处置 |
|---|---|---|
| ~~**Windows 侧另有一套 PostgreSQL 18**~~ | `D:\Program Files\PostgreSQL\18` 监听 `0.0.0.0:5432` → **已于 2026-11-17 卸载**，进程与监听均已消失，C 盘因此回收约 18 GB | R17 关闭。仍保留一条纪律：**所有 Linux 命令都在 WSL 内执行**，不要在 Windows 侧直接 `psql` |
| **C 盘空间** | 卸载 PG + vhdx 迁走后：C 可用 **56.8 GB**，E 盘可用 **640 GB**（vhdx 现位于 E） | ✅ 空间不再是约束；WSL 内 `/` 仍显示 950 G（虚拟上限） |
| **WSL 内有 `tykj` 用户** | `/home/tykj` 96 KB，无进程、无监听端口 | ✅ 已确认**可中断**（`wsl --shutdown` 不影响他人），无需清理 |

> 附带确认：网卡是 100 Mbps（`vEthernet (WSL)` 10 Gbps）。322.9 MiB 主包经 SSH 传过去约 30–45 秒，不是瓶颈。

### P0｜SSH 两跳都要通（**必须用 `-i` 显式指定私钥**）

```powershell
# 第一跳
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i $key $t "whoami; hostname"
# 期望：ws04\admin / WS04

# 第二跳（Windows → WSL root）
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'ps -p 1 -o comm=; systemctl is-system-running'"
# 期望：systemd / running
```

> 坑：`~/.ssh/config` 里没有 `Host ws04` 条目时，**裸 `ssh admin@192.168.110.127` 不会自动带这把钥匙**（默认身份里没有它），会报 `Permission denied (publickey,password,keyboard-interactive)`。要么每次 `-i`，要么加一条：
>
> ```
> Host ws04
>     HostName 192.168.110.127
>     User admin
>     IdentityFile ~/.ssh/id_ed25519_topems
>     IdentitiesOnly yes
>     ServerAliveInterval 30
> ```
>
> 装了公钥却没生效，通常是装错文件：管理员组成员读 `C:\ProgramData\ssh\administrators_authorized_keys`（且 ACL 必须 `SYSTEM:F` + `Administrators:F`、无继承），普通用户读 `C:\Users\<u>\.ssh\authorized_keys`。

### P1｜WSL 内 systemd 必须启用（漏了 29 个服务全起不来）

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'ps -p 1 -o comm=; systemctl is-system-running; systemctl --version | head -1'"
```
期望 `systemd` + `running`。若输出 `init`：在 `C:\Users\admin\.wslconfig` 的 `[boot]` 段写 `systemd=true`，再 `wsl --shutdown` 重进。

### P2｜先把 `.wslconfig` 改掉，再重启 WSL（**顺序不能反**）

```powershell
# 1) 把 stage 里的 .wslconfig 送到目标机（内容：[wsl2] localhostForwarding=true vmIdleTimeout=-1）
scp -i $key "C:\tywork\topems0929\topems\deploy\stage-20261117\windows\.wslconfig" `
  "$($t):C:/Users/admin/.wslconfig"

# 2) 核对
ssh -i $key $t "type C:\Users\admin\.wslconfig"

# 3) 关掉 WSL 让其重读配置（此刻 WSL 内无业务，安全）
ssh -i $key $t "wsl --shutdown"

# 4) 重新拉起（第一条 wsl 命令会自动启动，也可显式）
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'hostname -I; systemctl is-system-running'"
```

> `vmIdleTimeout=-1` 必须在**部署开始前**生效：部署后 WSL 一旦空闲被回收，29 个服务全没了，排查会误判成"服务崩了"。

### P3｜磁盘与资源

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'nproc; free -g | head -2; df -h / | tail -1'"
```
期望：24 / 62 GB / 1007 G（可用 ≥ 900 G）。本方案占用：二进制 931 MB（解包）、前端 17 MB、库 65 MB、HTTP 包 323 MB × 2（Windows 落地 + WSL 落地），合计 < 2 GB。

#### P0–P3 只读预检实测结果（2026-11-17 15:45–15:57，WS10 → WS04）

只读执行，未改任何配置、未重启 WSL。

| 项 | 实测 | 结论 |
|---|---|---|
| **P0 两跳** | 第一跳 `ws04\admin` / `WS04`；第二跳 PID1=`systemd`、`is-system-running`=`running`；单条跨跳命令约 **1.6 s** | ✅ PASS |
| **P1 systemd** | `systemd 259 (259.5-0ubuntu3.4)`、kernel `6.18.58.1-microsoft-standard-WSL2`、`wsl -l -v` = `Ubuntu / Running / 2` | ✅ PASS（无需改 `systemd=true`） |
| **P2 `.wslconfig`** | 原文件 34 B，内容仅 `[wsl2]` + `localhostForwarding=true`，**缺 `vmIdleTimeout=-1`**。实测印证：15:56 这次查询时这一实例是**新起的**（`uptime -s`=15:56:03、`vmmem` StartTime 15:56:02、uptime 16 s），说明前一个实例已被空闲回收。**处置已执行**（16:03–16:04）：备份 → `C:\Users\admin\.wslconfig.bak-20261117`（34 B），写入新配置 **49 B**（`[wsl2]` / `localhostForwarding=true` / `vmIdleTimeout=-1`），`wsl --shutdown` 后重启；重启后 `vmmem` StartTime=16:04:09、uptime 29 s、PID1=`systemd`、`is-system-running`=`running`，配置已生效 | ✅ **已修复**（唯一需要动的写操作，已落地） |
| **P3 资源** | 24 核 / 62 GB（61 可用）/ `/dev/sdd` 1007 G，已用 6.1 G、可用 **950 G**；Windows 侧 C 可用 **56.3 GB**、E 可用 **640.3 GB**；vhdx `E:\WSL\Ubuntu\ext4.vhdx` **16.2 GB** | ✅ PASS，容量不是约束 |
| **附加（顺带核）** | WSL IP `172.31.154.249`；时区 `Asia/Shanghai`、`NTP active`、与 WS10 差 < 1 s；`/opt` 无 topems 残留、无 `topems*.service`、无 `/etc/nginx/conf.d`、`postgresql/redis/nginx` 均 `inactive`；`ss` 里 3000/8000/8099/5432/6379 **全空**（PORTS_FREE）；Windows 侧 80/443/3000/5432/6379/8000/8099 **无监听**、`portproxy` 为空、无 `TOPEMS*` 防火墙规则、无 `TOPEMS*` 计划任务；`/home` 仅 `tykj`；Windows uptime 510 h（10-27 09:43 起） | ✅ 干净的"未部署态"，可直接开工 |

**实测印证（P2 为什么不是可选项）：** 本轮两次查询之间隔了约 10 分钟，第二次拿到的 WSL 是全新实例（uptime 16 s）。也就是说**原配置下 WSL 空闲就会被回收**——这正是 R1。部署后 29 个服务全跑在这个实例里，一旦被回收，现象是"局域网突然打不开"，而 `systemctl` 全绿、机器也活着，极难第一时间想到是 WSL 没了。

**已完成处置（2026-11-17 16:03–16:04）：** 备份原文件 → 写入 49 B 新配置（含 `vmIdleTimeout=-1`）→ `wsl --shutdown` → 重启验证（`vmmem` StartTime 16:04:09、uptime 29 s、systemd running、IP 仍 `172.31.154.249`）。**闲置观察**：16:04:09 起到 16:10:00 约 3.5 分钟内无任何访问，`vmmem` PID `25788` 与 `uptime -s`=16:04:09 **均未变化**（对照：改配置前约 10 分钟不访问即被回收、下次访问是新实例）。回退办法：`copy /Y C:\Users\admin\.wslconfig.bak-20261117 C:\Users\admin\.wslconfig` 后 `wsl --shutdown`。**注意**：真正结论要看长时运行，因此 §12.7 重启存活验证要把这一条一并看（重启后 WSL 起来、且此后长时间不掉，才算闭环）。

**引号踩坑（本轮实测）：** 直接在 WS10 用 `ssh ... "wsl ... bash -lc '...'"` 跑含 `|`、`"`、`$` 的命令，极易被 PowerShell 先吃掉一层引号（本轮 `grep -E ":3000|:8000"`、`awk "{print \$1}"` 各失败一次，报 `command not found` / `syntax error`）。**稳定写法**：把 bash 脚本存成字符串 → Base64(UTF-8) → `ssh ... "wsl -d Ubuntu -u root -- bash -lc 'echo <b64> | base64 -d | bash'"`；Windows 侧 PowerShell 同理用 `-EncodedCommand`（UTF-16LE Base64）。本方案后续所有多行命令都按这个口径走。

### P4｜apt 源可用 + 依赖包可解析

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'apt-cache policy postgresql-18 postgresql-18-pgvector redis-server nginx | grep -E \"^(postgresql|redis|nginx)|Candidate\"'"
```
期望全部有 `Candidate:`。若 `Candidate: (none)`，先 `apt-get update`；若整段为空，说明源被墙/被代理拦，走离线 `.deb`（本方案不覆盖，需另备）。

### P5｜时区与时钟

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'timedatectl | head -5; date'"
```
期望 `Asia/Shanghai`（CST，+0800）、时间与 WS10 差 < 30 s。JWT 有时效校验，时钟漂移会导致"登录后立刻 401"。

### P6｜端口不冲突

```powershell
# 写成多 -e 形式，避免在 PowerShell 双引号里再套 grep 的引号（本轮实测该写法会失败）
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'ss -ltnp | grep -E -e :3000 -e :8000 -e :8099 -e :5432 -e :6379 || echo PORTS_FREE'"
```
期望 `PORTS_FREE`。Windows 侧还要确认 3000 没有被别的程序占用：
```powershell
ssh -i $key $t "Get-NetTCPConnection -LocalPort 3000 -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1"
```
无输出即可。

### P7｜变更授权与操作人

| 项 | 要求 |
|---|---|
| 授权 | 目标机 `admin` 账户可 sudo（WSL 内 root 直达）；Windows 侧 `netsh`/计划任务需提权（见 §11.3） |
| 操作人 | 1 人执行 + 1 人复核门禁结果 |
| 窗口 | 首装无存量业务；若与其他人共用这台机器，建议约在无人使用时进行（`wsl --shutdown` 会中断所有 WSL 会话） |
| 记录 | 每一步的 `RESULT` 行、门禁 `PASS/FAIL` 计数、时间点，落到变更台账 |

---

## 4. 制品清单与校验

### 4.1 清单

| 制品 | 路径（WS10） | 大小 | sha256 |
|---|---|---|---|
| 主包 | `deploy/topems-wsl-offline-20261116.tar.gz` | 338,552,118 B | `345c39f98d20c3a9457e6989a4699fa59058862450cdb22bf56b4e40f6908724` |
| 制品包 | `deploy/stage-20261117.tar.gz` | 541,948 B | `62821e332e4492a95edeebbc526b8bac093bf24e54ab44ff4e52b46ea22746fb` |

`stage-20261117/` 目录结构：

```
stage-20261117/
├── MANIFEST.txt                 制品清单（含主包 sha256、演练结果、验收脚本适用范围）
├── SHA256SUMS.txt               11 条，供目标机 sha256sum -c
├── db/
│   ├── topems-schema.dump       3,105,349 B  结构快照（1271 表 / 1009 RLS / 属主 1253+17）
│   ├── topems-ledger.dump          63,608 B  _sqlx_migrations 724 条（max 20261115142500）
│   └── topems-refdata.sql.gz      147,015 B  参考数据（26/1157/2257/452，装后清孤儿→2155）
├── scripts/
│   ├── load-db.sh               一键建库+恢复+核对（门禁数字内置）
│   └── rehearsal-local.sh       本机演练脚本（留档，目标机上不必执行）
├── tools/
│   ├── verify-deploy.sh         部署后门禁 G1–G8（只读）
│   ├── smoke-prod.sh            业务冒烟 层1 A/B/C/D（需 jq + 显式账号口令）
│   └── verify-nginx-prod.sh     nginx 复核：-t / upstream→8099 / 域冒烟
└── windows/
    ├── .wslconfig               目标机 C:\Users\admin\.wslconfig 的替换内容
    └── windows-expose.ps1       portproxy / 防火墙 / 保活与刷新任务（ASCII，可 EncodedCommand 执行）
```

> 两份验收脚本取自仓库 `scripts/deploy/smoke-prod.sh`、`scripts/verify-nginx-prod.sh` 的原文（未改一字），因为它们是 macOS 生产机（xingzhai）实际用于验收的同一套。`web_contract_smoke.py` 与 `migration/validate.sh` **没有**放进包：它们依赖仓库内的前端源码与迁移文件，目标机没有仓库，只能在 WS10 侧执行。

### 4.2 本机校验（传之前先验一遍）

```powershell
cd C:\tywork\topems0929\topems
(Get-FileHash "deploy\topems-wsl-offline-20261116.tar.gz" -Algorithm SHA256).Hash.ToLower()
(Get-FileHash "deploy\stage-20261117.tar.gz" -Algorithm SHA256).Hash.ToLower()
```
应与 §4.1 两行完全一致。**不一致就不要传**，先查是不是打包过程中被改写。

---

## 5. 传包（Windows → 目标机 → WSL）

### 5.1 在目标机 Windows 侧建落地目录

```powershell
ssh -i $key $t "New-Item -ItemType Directory -Force C:\topems-pkg | Out-Null; Test-Path C:\topems-pkg"
# 期望：True
```

### 5.2 先传小包（验证链路与权限）

```powershell
scp -i $key "C:\tywork\topems0929\topems\deploy\stage-20261117.tar.gz" `
  "$($t):C:/topems-pkg/stage-20261117.tar.gz"
```

### 5.3 再传大包（323 MiB，断了可单文件重传）

```powershell
scp -i $key "C:\tywork\topems0929\topems\deploy\topems-wsl-offline-20261116.tar.gz" `
  "$($t):C:/topems-pkg/topems-wsl-offline-20261116.tar.gz"
```
典型 3–8 min（千兆）。进度条卡住不动不一定是断，`scp` 默认关闭压缩，进度按块刷新。

### 5.4 进 WSL 并放到 `/opt`（避开 9p 直接跑服务）

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'mkdir -p /opt/topems-pkg && cp /mnt/c/topems-pkg/*.tar.gz /opt/topems-pkg/ && ls -lh /opt/topems-pkg'"
```
> 为什么要复制、不直接用 `/mnt/c`：`/mnt/c` 是 9p/drvfs，读 323 MiB 包解压会慢 2–5 倍，且 Windows 侧文件被占用时会出现神秘 I/O 错误。复制到 ext4 后一切正常。

### 5.5 校验（**不 OK 不许往下走**）

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'cd /opt/topems-pkg && sha256sum topems-wsl-offline-20261116.tar.gz stage-20261117.tar.gz'"
```
期望：
```
345c39f98d20c3a9457e6989a4699fa59058862450cdb22bf56b4e40f6908724  topems-wsl-offline-20261116.tar.gz
62821e332e4492a95edeebbc526b8bac093bf24e54ab44ff4e52b46ea22746fb  stage-20261117.tar.gz
```

解 stage 包并逐项校验：

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'cd /opt/topems-pkg && tar -xzf stage-20261117.tar.gz && sha256sum -c SHA256SUMS.txt'"
```
期望 11 行全 `OK`（其中 `tools/smoke-prod.sh`、`tools/verify-nginx-prod.sh` 为比对 macOS 后新增的验收脚本，`nginx/topems-tls.conf` 为 443 入口配置）。

---

## 6. 系统依赖安装

### 6.1 安装（root，在线源）

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y postgresql postgresql-contrib postgresql-18-pgvector redis-server nginx curl ca-certificates zstd jq python3-bcrypt'"
```

| 包 | 预期版本（实测候选） | 用途 |
|---|---|---|
| `postgresql` / `postgresql-18` | 18.6 | 库主体 |
| `postgresql-contrib` | 同 18.6 | `uuid-ossp` 扩展 |
| `postgresql-18-pgvector` | 0.8.1-2 | `vector` 扩展（结构快照里 5 个向量列） |
| `redis-server` | 5:8.0.5 | 会话/缓存 |
| `nginx` | 1.28.3 | 入口 3000 |
| `zstd` | 1.5.7 | 备用解压（本方案用 gz） |
| `jq` | 1.7.x | `smoke-prod.sh` 的硬依赖（解析登录返回的 token），缺了层1A 直接失败 |
| `python3-bcrypt` | 5.0.0（**已预装**） | 生成管理员 bcrypt 哈希 |

> **实测补充（2026-11-17）**：这套组合共 **24 个新装包**；`/var/cache/apt/archives` 已有 584 个 deb（300 MB），本次 `--download-only` 只补了 4 个包（1.1 MB）就 "Download complete"。所以这一步的耗时主要在**解包**，不是下载，预计 **3–6 min**。
>
> 如果目标机哪天断网，先做离线预取（在能联网时跑一次）：`apt-get -y --download-only install postgresql postgresql-contrib postgresql-18-pgvector redis-server nginx zstd jq`，之后 `apt-get install` 会直接吃缓存。

### 6.2 安装后核对

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'psql --version; redis-server --version; nginx -v; systemctl is-active postgresql redis-server; pg_lsclusters'"
```
期望：`psql (PostgreSQL) 18.6`、`Redis 8.0.5`、`nginx/1.28.3`、两个 `active`、集群 `18 main 5432 online`。

扩展依赖是否到位（**以 `load-db.sh` 第 0 步为准**，它会真的查 `pg_available_extensions` 并打印 `OK psql/postgres/扩展 就绪`）：

> **实测修正（2026-11-17，Ubuntu 26.04）**：原先写的"`dpkg -l | grep -c` 期望 2"在本机**恒为 1**，不是装漏了。原因：`postgresql-contrib` 在 26.04 已是空壳——`apt-cache policy postgresql-contrib` 显示 `Installed: (none)` / `Candidate: (none)`，contrib 的内容（含 `uuid-ossp`）已并入 `postgresql-18` 本体；`pgvector` 则是独立包 `postgresql-18-pgvector 0.8.1-2`。所以不要用"包数量"当门禁，用能力当门禁：实测 `select name from pg_available_extensions where name in ('uuid-ossp','vector')` 返回两行，且在库里 `CREATE EXTENSION` 两个都成功（随后已 DROP 清理 `postgres` 维护库）。`load-db.sh` 第 0 步通过即为准。

> `uuid-ossp` 来自 `postgresql-contrib`，`vector` 来自 `postgresql-18-pgvector`；结构快照里有 5 个向量列，缺了就 `pg_restore` 直接失败。真正的可用性检查在 `load-db.sh` 第 0 步（`pg_available_extensions`），失败会给出安装命令。

**顺手必须改的一个参数（不改则真实重启必挂，见 §9.7）**：

```bash
su postgres -c "psql -X -tAc 'alter system set max_connections=300'"
systemctl restart postgresql
su postgres -c "psql -X -tAc 'show max_connections'"      # 期望 300
```

默认 100 条连接撑不住"29 个服务 + BFF 的 29 个模块池"同时冷启动，实测会顶到 106/100、97 条排队，BFF 直接降级卡死。写入 `postgresql.auto.conf`，重启后依旧生效。

---

## 7. 数据库准备（本方案最关键的一段）

### 7.1 为什么不用 `sqlx migrate run`

| 依据 | 内容 |
|---|---|
| 仓库自述 | `scripts/db/provision-env.sh` 头注释：「历史链存在断点（如 `20261005000004` 依赖 `public.qa_lab_tasks`，而该表由更晚的 `20261007000009` 才创建），从零重放必然失败」 |
| v1 实测 | 空库全链 756 条在第 300 条中断；`--init-db` panic；基线+前向在 `20261114100000` 中断（约束缺失） |
| 本机数据 | 迁移文件 756 条，开发库账本只有 **724** 条 → 有 32 条从未在该库应用（重放会尝试补齐并失败） |
| 结论 | **库结构只能来自快照**；账本确保 `sqlx` 认为"已迁移"；参考数据保证能登录 |

**"空库部署"的正确含义：空业务数据，不是空结构。**

### 7.2 三条硬规则（都是实打实踩出来的）

1. **绝不用 `pg_restore --role=topems` 灌结构**：会丢 26 条 RLS 策略（1009→983），且 `wms.safety_stock_settings` 缺 `tenant_id`/`deleted_at`。要用**超级用户**直接 `pg_restore -d topems`，保留属主与 ACL（源库属主分布 `topems=1253 / topems_app=17`）。
2. **参考数据装载必须在同一 psql 会话内关 FK 触发**：`{ echo "SET session_replication_role = replica;"; gunzip -c refdata.sql.gz; } | psql ...`。
   本机演练反证：分成两个会话执行时，`core_role_permissions` 只装进 **564** 条就报外键错；同一会话执行则 2257 → 清孤儿 → **2155**。
3. **`iam.users.role_id` 的外键指向 `iam.roles`（空表）**：建管理员时 `role_id` 必须留 `NULL`，RBAC 走 `core_user_roles`（§10）。

### 7.3 一键：`load-db.sh`

**第 1 步：先把 29 份 env 抽出来**（库角色口令在 `unified-core.env` 的 `DATABASE_URL` 里，脚本会自己取，不用手工抄）

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'mkdir -p /opt/topems/config /tmp/pkgcfg && tar -xzf /opt/topems-pkg/topems-wsl-offline-20261116.tar.gz -C /tmp/pkgcfg ./opt/topems/config && cp -a /tmp/pkgcfg/opt/topems/config/. /opt/topems/config/ && ls /opt/topems/config/*.env | wc -l'"
# 期望：29
# 抽完立刻收紧权限（此时文件是 644，下一节才换口令，先别留窗口）
chmod 700 /opt/topems/config && chmod 600 /opt/topems/config/*.env
```

**第 2 步：建库并恢复**（`--db-password` 省略时，脚本自动从 `unified-core.env` 提取）

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'bash /opt/topems-pkg/scripts/load-db.sh --pkg-dir /opt/topems-pkg'"
```

> 顺序说明：§8.2 之后会整体解包，会把同一份 `config/` 再覆盖一次（内容相同，无副作用）。若你在两步之间手工改过 env，解包前先备份。
> 角色口令**必须**与 env 里的 `DATABASE_URL` 一致，另设一套的结果是 29 个服务全部连不上库。

脚本做的事（对应 §7.4 的手工步骤，等价）：

| 步 | 动作 | 失败退出码 |
|---|---|---|
| 0 | 检查 `psql`/postgres 就绪、`uuid-ossp` 与 `vector` 扩展可用 | 1 |
| 1 | 建角色 `topems`（口令见上）、`topems_app`（随机，仅供还原属主） | — |
| 2 | 建库 `topems`（owner=topems；`--force` 才 DROP） | — |
| 3 | `pg_restore -j 4` 结构快照（含 RLS、属主、ACL） | 2 |
| 4 | `pg_restore --data-only` 账本 | 2 |
| 5 | 参考数据（同一会话关 FK 触发） | 2 |
| 6 | 清 102 条孤儿权限绑定 | — |
| 7 | 七项数字核对（见 §7.5） | 3 |

期望最后一行：`RESULT db-load status=ok db=topems` + 七行 `PASS`。

### 7.4 手工等价路径（脚本不好用时的兜底）

```bash
# 0) 角色
su postgres -c "psql -X -q -c \"CREATE ROLE topems LOGIN PASSWORD '<取自 env 的口令>'\""
su postgres -c "psql -X -q -c \"CREATE ROLE topems_app LOGIN PASSWORD 'topems_app_local'\""

# 1) 建库
su postgres -c "psql -X -q -c 'CREATE DATABASE topems OWNER topems'"

# 2) 结构（3.0 MB）——超级用户直连，不要加 --role
su postgres -c "pg_restore -d topems --exit-on-error -j 4 /opt/topems-pkg/db/topems-schema.dump"

# 3) 账本（724 条）
su postgres -c "pg_restore -d topems --exit-on-error --data-only /opt/topems-pkg/db/topems-ledger.dump"

# 4) 参考数据（同一会话关 FK）
{ echo "SET session_replication_role = replica;"; gunzip -c /opt/topems-pkg/db/topems-refdata.sql.gz; } \
  | su postgres -c "psql -X -q -d topems -v ON_ERROR_STOP=1"

# 5) 清孤儿
su postgres -c "psql -X -q -d topems -c \"DELETE FROM public.core_role_permissions rp
  WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.id=rp.permission_id)
     OR NOT EXISTS (SELECT 1 FROM public.core_roles r WHERE r.id=rp.role_id)\""
```

### 7.5 门禁数字（本机演练实测，目标机必须逐项相同）

| 检查 | 期望值 | 说明 |
|---|---|---|
| 表/视图对象数 | **1271** | `information_schema.tables`（不含 `pg_catalog`/`information_schema`） |
| 迁移账本条数 | **724** | 只有账本齐，`sqlx` 才认为无需迁移 |
| 账本最大版本 | **20261115142500** | 与最后一条迁移文件名一致 |
| RLS 策略数 | **1009** | `pg_policies`；少于 1000 说明装了 `--role` 版本 |
| 参考数据 | **26 / 1157 / 2155 / 452** | 角色 / 权限点 / 绑定 / 菜单 |
| 属主 | **topems=1253，topems_app=17** | 合计 1270 张基表 |
| `iam.users` | **0** | 此步还没有管理员（§10 建号） |

**任一项不符就停**，按 §13.L3 回滚重灌，不要带病继续（库不对，后面 29 个服务会以各种诡异方式失败）。

### 7.6 本次执行记录（2026-11-17 16:15–16:28，已实际跑完 §5–§7）

| 步骤 | 实测 | 判定 |
|---|---|---|
| §5.1 落地目录 | `C:\topems-pkg` 建成，C 盘可用 55.9 GB | ✅ |
| §5.2 小包传输 | `stage-20261117.tar.gz` 542 KB，**1.6 s** | ✅ |
| §5.3 大包传输 | 322.9 MB，**0.5 min**（约 11 MB/s，远好于按 100 Mbps 估的 3–8 min） | ✅ |
| §5.4 复制进 ext4 | `/opt/topems-pkg` 324 MB，`cp` 秒级 | ✅ |
| §5.5 哈希校验 | 主包 `345c39f9…8724`、stage `62821e33…476fb` 与 §4.1 完全一致；`sha256sum -c` **11/11 OK** | ✅ |
| §6.1 依赖安装 | `update_rc=0`、`install_rc=0`；PG 18.6 集群 `18/main` 在 `initdb` 时建好（locale `C.UTF-8`、编码 UTF8、checksum 开启） | ✅ |
| §6.2 版本核对 | `psql 18.6` / `Redis 8.0.5` / `nginx 1.28.3` / `jq 1.8.1` / `bcrypt ok`；`postgresql`/`redis-server`/`nginx` 三服务 `active`；集群 `5432 online` | ✅ |
| §7.3 第 1 步 抽 env | `29` 份 `.env` 落到 `/opt/topems/config`；改前 `DATABASE_URL` 口令长度 13（开发期口令，需换） | ✅ |
| §8.4 库口令轮换（建库前） | `openssl rand -hex 16` 生成新口令，29 份 `DATABASE_URL` 统一替换：`rotated=29`、`dburl_total=29`；台账 `/opt/topems-backup/变更台账-口令.txt` 权限 **`300`**（109 B，口令只落在目标机台账，未进日志/未回显） | ✅ |
| §7.3 第 2 步 `load-db.sh` | `RESULT db-load status=ok db=topems`，**8 行全 PASS**：表 1271 / 账本 724 / 最大版本 `20261115142500` / RLS 1009 / 参考数据 `26-1157-2155-452` / 属主 `1253` + `17` / `iam.users=0` | ✅ |
| 口令一致性验证（额外） | 用 env 里的口令从 TCP `127.0.0.1:5432` 登录 `topems` 库 → `topems ok`；29 份 env 口令去重后 **1** 个值（同值） | ✅ 这就是"29 个服务能连库"的前提 |
| 清理 | 试装扩展已从 `postgres` 维护库 DROP（余 `plpgsql`）；`topems` 库内 3 个扩展（`plpgsql`+`uuid-ossp`+`vector`，由结构快照带出） | ✅ |

**一条新发现的运维坑（本轮撞到）：WSL 的 `/tmp` 是 tmpfs，且会在会话中被重建。** 实测 16:19 写的 `/tmp/aptinstall.log`、`/tmp/s55.sh`、`/tmp/s6.sh`、`/tmp/s7a.sh`，到 16:27 全部消失（`/tmp` 目录 mtime 变成 16:27，`.X11-unix` 与若干 `systemd-private-*` 同时重建），但 **WSL 实例并未重启**（`uptime -s` 仍是 16:04:09、`vmmem` PID 未变），`/` 上的 `/opt/topems-pkg`（324 MB）与数据库（1271 表）完好。结论：
- **任何需要留存的中间产物不要放 `/tmp`**，放 `/opt/topems/data`、`/root` 或 `/var/tmp`；
- 部署脚本一律"就地生成即执行"（本轮做法：`base64` 解码后 `bash /tmp/x.sh` 立即执行，用完即弃，所以不受影响）；
- 排障时若"日志文件不见了"，先怀疑这一条，别怀疑自己的命令没跑。

---

## 8. 安装文件与目录骨架

### 8.1 用户、组与目录（**先建目录，再解包**）

```bash
# 用户/组（幂等）
id topems >/dev/null 2>&1 || useradd -r -s /usr/sbin/nologin topems

# 主目录 + 29 个 WorkingDirectory（unit 里写死，缺一个对应服务就起不来）
mkdir -p /opt/topems/{bin,config,web,logs,data,offline_tiles}
mkdir -p /opt/topems/bin/ai-docs        # §9.2/§9.5：unit 白名单写死的两个路径，先建好，少两个坑
for s in unified-core pm erp finance ai hrm crm mes pdm scm wms srm qms lims ehs rd \
         analytics portal mobile gis integration tms search communication ticket \
         master-data monitor plugin-registry server; do
  mkdir -p "/opt/topems/svc/$s"
done
ls -d /opt/topems/svc/* | wc -l      # 期望 29
ls -d /opt/topems/offline_tiles /opt/topems/bin/ai-docs   # 两个都要在
```

### 8.2 解包（包内已是目标机文件树）

```bash
# 解包前先备份已换过口令的 config（否则包内旧口令把 §8.4 换好的覆盖掉，白换一遍）
mkdir -p /opt/topems-backup
cp -a /opt/topems/config "/opt/topems-backup/config-before-unpack-$(date +%H%M%S)"
cd /
tar -xzf /opt/topems-pkg/topems-wsl-offline-20261116.tar.gz --exclude='./docs' --exclude='./opt/topems/config'
```

> `--exclude='./opt/topems/config'` 是**必须的**（本轮实测）：包里带着开发期口令的 29 份 env，`tar` 会把 §8.4 刚轮换好的文件覆盖回旧口令，而且不报错——症状是"建库用新口令、服务用旧口令，29 个服务集体连不上库"。解包后用 `grep -h '^DATABASE_URL=' /opt/topems/config/*.env | sort -u | wc -l` 复核：期望 **1**（29 份同值）。

落点与内容：

| 落点 | 内容 |
|---|---|
| `/opt/topems/bin/` | 30 个 ELF 二进制（`<svc>-service`，与 unit 的 `ExecStart` 一一对应） |
| `/opt/topems/config/` | 29 份 `<svc>.env` + `prometheus.yml` + `.env.example` + `.env.template` |
| `/opt/topems/web/` | 前端 2285 文件（`index.html`、`assets/`、`offline_tiles/`） |
| `/etc/systemd/system/` | 29 个 `topems-*.service` + `topems.target` |
| `/etc/nginx/conf.d/topems-local.conf` | `listen 3000` → `upstream 127.0.0.1:8099` + 静态前端 |

核对：

```bash
ls /opt/topems/bin | wc -l                     # 30
ls /opt/topems/config/*.env | wc -l            # 29
find /opt/topems/web -type f | wc -l           # 2285
test -f /opt/topems/web/index.html && echo WEB_OK
ls /etc/systemd/system/topems-*.service | wc -l # 29
test -f /etc/systemd/system/topems.target && echo TARGET_OK
```

### 8.3 权限

```bash
chown -R topems:topems /opt/topems
chmod 700 /opt/topems/config
chmod 600 /opt/topems/config/*.env        # 单文件也要收：默认 644，等于口令世界可读
chmod 755 /opt/topems/bin/*-service
chown -R topems:topems /etc/nginx/conf.d/topems-local.conf
```
> `0700 /opt/topems/config` 是必须的：里面是库口令与 JWT 密钥。`systemd` 以 root 读 `EnvironmentFile`，不受 0700 影响。
> **实测补充**：`§7.3` 第 1 步抽出 env 后、口令刚换完时，文件权限是包内原始的 **`644`**（本轮实测），也就是有一段"新口令世界可读"的窗口。所以**在 §7.3 抽完 env 后立刻** `chmod 700` 目录 + `chmod 600` 文件，不要等到 §8.3 再收；本轮已就地收紧并复测 `700/600`。

### 8.4 密钥轮换（**必须做，且 29 份要同值**）

包内 env 带的是开发期密钥（28 份 md5 相同，说明密钥一致）。两套环境共用同一 `JWT_SECRET` = 互相能签发对方令牌。

```bash
JWT=$(openssl rand -hex 32)
JWT_R=$(openssl rand -hex 32)
for f in /opt/topems/config/*.env; do
  sed -i "s#^JWT_SECRET=.*#JWT_SECRET=$JWT#" "$f"
  sed -i "s#^JWT_REFRESH_SECRET=.*#JWT_REFRESH_SECRET=$JWT_R#" "$f"
done
# 校验：每个键都只出现一次且非空
grep -l "^JWT_SECRET=$JWT$" /opt/topems/config/*.env | wc -l        # 期望 29
grep -c "^JWT_SECRET=" /opt/topems/config/*.env | awk -F: '{s+=$2} END{print s}'   # 期望 29
```

> 若某份 env 里没有这两个键（当前包里 29 份都有），`sed` 不会新增，只跳过 —— 校验数字会立刻暴露差异，别放过。

#### 必换：库口令（**在 §7 之前执行，已定稿**）

包内 29 份 env 的 `DATABASE_URL` 是开发期库口令，**不换等于把开发库凭证带上生产**（已按 §3.0 第 6 项定稿：必须换）。时机只有一个：

| 时机 | 做法 | 后果 |
|---|---|---|
| ✅ 正确：在 §7 建库之前 | 解包后先把 29 份 env 的 `DATABASE_URL` 口令统一改掉，再让 `load-db.sh` 用同一个口令建角色 | 一次成功，服务与库口令一致 |
| ❌ 错误：已经建库/已起服之后 | 需 `ALTER ROLE topems WITH PASSWORD '...'` + 改 29 份 env + `systemctl restart topems.target` | 中间态会有一批服务连库失败，且容易漏改某份 env |

```bash
NEWPW=$(openssl rand -hex 16)          # 只允许字母数字，避免 URI 里出现特殊字符
for f in /opt/topems/config/*.env; do
  sed -i "s#^DATABASE_URL=postgresql://topems:[^@]*@#DATABASE_URL=postgresql://topems:$NEWPW@#" "$f"
done
grep -l "topems:$NEWPW@" /opt/topems/config/*.env | wc -l      # 期望 29
echo "DB_PASS=$NEWPW" | tee -a /opt/topems-backup/变更台账-口令.txt   # 记入台账（0300），别只留在终端
```
> `load-db.sh` 会自动从 `unified-core.env` 取这个新口令建角色，不需要再传 `--db-password`。这条命令要在 §7.3 第 1 步（抽 env）之后、第 2 步（建库）之前执行。台账文件用 `install -m 300` 处理，不要进 git、不要贴进聊天记录。

### 8.5 systemd 单元安装与自启

```bash
systemctl daemon-reload
systemctl enable topems.target
# 单元本身 WantedBy=multi-user.target，target 用 Requires 拉起 29 个，无需逐个 enable
systemctl list-unit-files 'topems*' --no-legend | wc -l      # 期望 30（29 unit + target）
```

> **实测补充（本轮撞到，**会静默失败**）**：包内 29 个 unit 文件是 **CRLF 行尾**（`od -c` 能看到 `\r\n`）。用 `sed 's#^ReadWritePaths=…$#…#'` 这种**带 `$` 锚点**的替换会**匹配不到、也不报错**——`$` 落在 `\r` 之前，命令退出码 0，文件其实没改（本轮 §9.2 就这样"成功"了一次，靠 `grep -n "^ReadWritePaths="` 才暴露）。改 unit 一律二选一：
> - `sed -i 's#^ReadWritePaths=/opt/topems/logs /opt/topems/data\r#ReadWritePaths=/opt/topems/logs /opt/topems/data /opt/topems/bin/ai-docs\r#'`（GNU sed 认 `\r`）；
> - 或先 `sed -i 's/\r//' <unit>` 转成 LF 再按常规写法改（systemd 两种行尾都接受，团队内统一成 LF 更好）。
> **判断是否真改成功，只认 `grep -n` 的实际输出，不认 `sed` 的退出码。**

### 8.6 nginx（入口 = 443 TLS，80 跳转，3000 只留回环）

包内已落 `/etc/nginx/conf.d/topems-local.conf`（`listen 3000`，含 upstream、限流、两组 rewrite）。三步把它改成"内网唯一入口是 HTTPS"：

```bash
# 1) 3000 收回环（外网必须走 443，避免绕过 TLS）
sed -i 's#^    listen 3000;#    listen 127.0.0.1:3000;#' /etc/nginx/conf.d/topems-local.conf
grep -n "listen" /etc/nginx/conf.d/topems-local.conf          # 期望 listen 127.0.0.1:3000

# 2) 生成自签证书（SAN 必须带 IP，否则浏览器连"继续前往"都不给）
install -d -m 700 /etc/nginx/ssl
openssl req -x509 -newkey rsa:2048 -nodes -days 825 \
  -keyout /etc/nginx/ssl/topems.key -out /etc/nginx/ssl/topems.crt \
  -subj "/C=CN/O=TOPEMS/CN=topems-ws04" \
  -addext "subjectAltName=IP:192.168.110.127,DNS:topems.local"
chmod 600 /etc/nginx/ssl/topems.key
openssl x509 -in /etc/nginx/ssl/topems.crt -noout -text | grep -A1 "Subject Alternative Name"   # 必须含 IP:192.168.110.127

# 3) 放入 443/80 入口配置（stage/topems-tls.conf 已经在 /opt/topems-pkg）
cp /opt/topems-pkg/nginx/topems-tls.conf /etc/nginx/conf.d/topems-tls.conf
rm -f /etc/nginx/sites-enabled/default          # 否则 80 端口 default_server 冲突
nginx -t                                        # syntax is ok / test is successfulsystemctl enable --now nginx
systemctl is-active nginx
ss -ltn | grep -E ':(80|443|3000)'              # 三个都要在，且 3000 只绑 127.0.0.1

# 4) 删掉 80 段的明文 /health 例外（stage 里那份是 2026-11-17 的旧版，带 location = /health）
cp -a /etc/nginx/conf.d/topems-tls.conf /etc/nginx/conf.d/topems-tls.conf.bak-$(date +%Y%m%d)
python3 - <<'PY'
p = "/etc/nginx/conf.d/topems-tls.conf"
lines = open(p, encoding="utf-8").read().split("\n")
i = next(k for k, l in enumerate(lines) if l.strip() == "listen 80;")
s = next(k for k in range(i, i + 60) if lines[k].strip() == "location = /health {")
e = next(k for k in range(s, s + 12) if lines[k].strip() == "}")
lines[s:e+1] = ["    # port 80 must ONLY redirect (G11); health probes use https:// or 127.0.0.1:3000"]
open(p, "w", encoding="utf-8").write("\n".join(lines))
print("removed lines %d-%d" % (s + 1, e + 1))
PY
nginx -t && systemctl restart nginx
curl -s -o /dev/null -w 'http_health=%{http_code}\n' http://127.0.0.1/health   # 期望 301
```

> 第 4 步的意义：80 端口只允许 `return 301`。stage 包里的 `nginx/topems-tls.conf` 是**带明文例外**的旧版本（`location = /health` 写在 `return 301` 之前，`http://…/health` 会返回 200）。为了让包内文件与 §4.1/§5.5 的 sha256 保持一致，**不在包里改**，而是在落盘后按上面这段就地删（幂等：已删过的文件第二次跑会因找不到该 location 而报错，可跳过）。

> **实测补充（"配置生效"有三层，只查 `is-active` 会把没生效当通过）**：`apt` 装完 nginx 时它已经是 `active`，此时 `systemctl enable --now nginx` **不重载配置**——实测跑的还是旧配置（`0.0.0.0:3000`、根本没有 443）。
> 1. `systemctl reload nginx` → 443 起来了，但 3000 **仍是 `0.0.0.0:3000`**（reload 会保留旧的监听 socket，没法把 `0.0.0.0` 改成 `127.0.0.1`）；
> 2. **必须 `systemctl restart nginx`** → 才真正变成 `127.0.0.1:3000`。
>
> 所以本步收尾固定写 `nginx -t && systemctl restart nginx`，然后用 `ss -ltn` 三项对照：`0.0.0.0:80`、`0.0.0.0:443`、`127.0.0.1:3000`。三者缺一都不算完成（这是 G11 的前提）。

> **为什么 3000 不直接对外**：门禁脚本（`verify-deploy.sh`）、业务冒烟（`smoke-prod.sh`）、nginx 复核（`verify-nginx-prod.sh`）全部以 `http://127.0.0.1:3000` 为探针口径，改成 TLS 后它们**一行都不用改**；对外则只保留 443 一个入口，不存在"明文口子"。这是"一步到位"和"少改脚本"的折中。
>
> **两份 conf 的路由是拷贝关系**：`topems-tls.conf` 的 `location` 与 `topems-local.conf` 相同。以后改 rewrite/限流，**两个文件都要改**，再 `nginx -t && systemctl reload nginx`。逻辑漂移不会被 `nginx -t` 抓到，只能靠这条纪律。
>
> `nginx -t` 若报 `duplicate upstream` 或 `unknown directive`：多半是把仓库 TLS 版（含 `use epoll`/`user www-data`/brotli）也放进了 `conf.d`，删掉即可。

### 8.7 启服与等待

```bash
systemctl start postgresql redis-server     # 已 active 则跳过
systemctl start topems.target
sleep 15                                     # server 建池 10–12 s
systemctl is-active topems.target
ss -ltn | grep -E ':(3000|8099|8000)'        # 三个都要在
```

判读：`systemctl is-active topems.target` = `active`；29 个单元里允许极短暂 `activating`，**15 秒后仍 `activating` 就是故障**（见 §9.1）。

> **实测补充（BFF 冷启动比想象慢得多，"没起来"先别当故障）**：`topems-server`（统一入口/BFF，8099）启动时会**逐个模块重放 schema 门控**（日志形如 `[hrm schema 门控] … 执行 ensure 全量重放（28 表 / 501 列）`、`[wms …]（33 表 / 900 列）`、`[db-budget] 池 business 已提交…`），29 个模块串行走完 **数分钟**（本轮 16:39:54 启动，16:41:38 还在注册 `wms`）。在这个窗口里：
> - `topems-server` 的状态是 `active`（进程活着、在初始化），**但 8099 还没 listen**；
> - 于是 `curl http://127.0.0.1:3000/health` 返回 **502**（nginx 在，upstream 还没起），这不是 nginx 配置错；
> - 其余 28 个独立服务多数在 10–20 秒内就 listen 了。
>
> 正确判读顺序是：先 `ss -ltn | grep -c :80xx` 看 28 个独立端口齐不齐，再等 BFF 的 `8099` 出现，最后才探 `/health`。等待窗口按 **5–15 分钟**给，别在 15 秒时就下"起不来"的结论。`journalctl -u topems-server -n 5` 里 `注册模块: xxx` 一直在往前走，就说明它没死。

### 8.8 本次执行记录（2026-11-17 16:30–16:50，§8 + §9 已实际跑完）

| 步骤 | 实测 | 判定 |
|---|---|---|
| §8.1 用户与目录 | `topems` 系统用户建成；`/opt/topems/svc/*` **29** 个 | ✅ |
| §8.2 解包 | 解包时额外 `--exclude='./opt/topems/config'`（否则刚换的库口令被包内旧口令覆盖），解包前先备份 `config-before-unpack-HHMMSS`；结果 `bin=30` / `env=29` / `web=2285` / `units=29` / `target=YES` / `nginxconf=YES` | ✅ |
| §8.2 口令未被覆盖 | `dbpw_unique=1`（29 份 `DATABASE_URL` 仍是同一个新口令） | ✅ |
| §8.3 权限 | `700 topems:topems /opt/topems/config`、`755 …/bin/ai-service`、`644 …/topems-local.conf`（属主 `topems`） | ✅ |
| §8.4 JWT 轮换 | `jwt_ok=29` / `jwt_total=29` / `refresh_ok=29`；两个 32 字节 hex 已追加到 `变更台账-口令.txt`（`0300`） | ✅ 29 份同值 |
| §8.5 单元安装 | `daemon-reload` 通过；`topems.target` 已 `enable`（软链落在 `multi-user.target.wants`）；`list-unit-files` **30** | ✅ |
| §8.6 入口 | `listen 127.0.0.1:3000` 落第 14 行；自签证书 SAN `IP Address:192.168.110.127, DNS:topems.local`，有效期 `Nov 17 08:38:20 2026` → `Feb 19 08:38:20 2029`（825 天）；`topems-tls.conf` 已就位（13 行 `listen 80`、28 行 `listen 443 ssl`）；`sites-enabled/` 已空；`nginx -t` 通过 | ✅（含下方三条坑） |
| §8.6 端口 | 最终 `0.0.0.0:80` / `0.0.0.0:443` / `127.0.0.1:3000` | ✅（`reload` 不够，须 `restart`） |
| §8.7 起服 | `topems.target` 拉起 29 个单元，一度 `28 active / 1 activating`（`topems-gis`），修 §9.5 后 **29/29 active** | ✅ |
| §9.1 watchdog | 第 30 行 `WatchdogSec=30` 已注释（`# WatchdogSec=30  # 应用未实现 sd_notify，2026-11-17 部署时注释`）；`topems-ai` = `active`、`NRestarts=0` | ✅ |
| §9.2 ai-docs | 目录建成 + `ReadWritePaths` 改为三段（含 `/opt/topems/bin/ai-docs`），`topems-ai` 重启后 `active`、`NRestarts=0` | ✅（CRLF 坑，见 §8.5 提示） |
| 端口总盘点 | 34 个端口在监听：`22 53 80 443 3000 5432 6379` + `8000 8010 8011 8013 8020 8023 8029 8030 8031 8040 8041 8042 8050 8051 8052 8053 8060 8063 8070 8072 8073 8082 8084 8086 8090 8095 8096` | ⚠️ 缺 `8071`(gis) 与 `8099`(BFF)，见 §9.5 / §8.7 |

---

## 9. 部署后必修七项

### 9.1 P1｜`topems-ai.service` 看门狗自杀（必现）

**证据链**：包内 `etc/systemd/system/topems-ai.service` 与仓库 `deploy/systemd/topems-ai.service` 都含
`WatchdogSec=30`，且 `ExecStart=/opt/topems/bin/ai-service`，而该应用**没有实现 `sd_notify(WATCHDOG=1)`**。
systemd 等 30 秒收不到心跳 → `Watchdog timeout` → `SIGABRT` → `Restart=always` 再拉 → 每 30–60 秒一轮。

v1 在旧部署上实测到的形态：`NRestarts=48`、状态长期 `activating (auto-restart)`。**看起来没死，实际 AI 不可用。**

**处置（配置级，1 分钟，不动代码）：**

```bash
cp /etc/systemd/system/topems-ai.service /etc/systemd/system/topems-ai.service.bak
# 注释掉生效行（保留原值备查，幂等：已注释则不重复改动）
sed -i 's#^WatchdogSec=30#\# WatchdogSec=30  # 应用未实现 sd_notify，2026-11-17 部署时注释#' \
  /etc/systemd/system/topems-ai.service
grep -n "WatchdogSec" /etc/systemd/system/topems-ai.service   # 期望：单个以 "# " 开头的行
systemctl daemon-reload
systemctl enable topems-ai.service
systemctl restart topems-ai.service
sleep 45
systemctl is-active topems-ai.service            # 期望 active（稳定 45 秒）
systemctl show topems-ai.service -p NRestarts    # 期望 NRestarts=0
journalctl -u topems-ai.service -n 10 --no-pager | grep -i watchdog && echo "仍被杀，检查改动是否生效" || echo AI_OK
```

**治本（需发版）**：`svc/ai` 启动路径加 `sd_notify` 心跳，unit 改 `Type=notify`，保留 `WatchdogSec=30`。属于代码变更，走正常发版流程，不在本次部署范围内。

### 9.2 P2｜ai 文档目录只读

**证据链**：unit 用 `ProtectSystem=strict`，`/opt` 整体只读，白名单仅
`ReadWritePaths=/opt/topems/logs /opt/topems/data`；应用却往 `/opt/topems/bin/ai-docs` 写（`error=Read-only file system (os error 30)`）。

```bash
mkdir -p /opt/topems/bin/ai-docs
chown -R topems:topems /opt/topems/bin/ai-docs
sed -i 's#^ReadWritePaths=/opt/topems/logs /opt/topems/data$#ReadWritePaths=/opt/topems/logs /opt/topems/data /opt/topems/bin/ai-docs#' \
  /etc/systemd/system/topems-ai.service
systemctl daemon-reload && systemctl restart topems-ai.service
grep -n "^ReadWritePaths=" /etc/systemd/system/topems-ai.service    # 期望三段路径
```
> **这条 sed 必须带 `\r`（本轮实测踩过）**：unit 文件是 CRLF，写成 `/opt/topems/data$` 会**匹配不到且不报错**，`grep` 会照旧显示两段路径。正确写法：
>
> ```bash
> sed -i 's#^ReadWritePaths=/opt/topems/logs /opt/topems/data\r#ReadWritePaths=/opt/topems/logs /opt/topems/data /opt/topems/bin/ai-docs\r#' \
>   /etc/systemd/system/topems-ai.service
> ```
>
> 判据只认 `grep -n "^ReadWritePaths="` 的输出是否含 `/opt/topems/bin/ai-docs`。

> 不影响服务启动（只是向量库文档落盘失败），但影响 AI 知识库功能。改完与 §9.1 一起验证一次即可。

### 9.3 P3｜22 端口：**本次什么都不做**

当前 Windows 侧 `portproxy` 为空、无 22 规则，SSH 第一跳直接落在 Windows `sshd`。**这是正确状态**。
上一轮曾把 22 转发到 WSL 内 sshd，导致 `admin@…` 可能被劫持到 Linux 侧（`wsl -d Ubuntu` 会全部 `command not found`）。**不要重建这条规则**。若将来真要 Linux 直连入口，用 2222，别占 22。

### 9.4 P4｜`monitor.env` 与其余 28 份不一致

包内 28 份 `md5 37c5bb0a…`，`monitor.env` 为 `93ebfb4f…`（这是仓库既有状态，不是本次引入）。首装无旧配置可比，**不影响本次上线**；但升级/换包时要先 `diff`，否则监控阈值/接收人可能被包内版本静默覆盖。

### 9.5 P5｜`/opt/topems/offline_tiles` 缺失 → `topems-gis` 226/NAMESPACE 重启死循环（本轮新发现，必现）

**证据链**（本轮实测，是最"隐蔽"的一类失败）：

```
Nov 17 16:40:19 topems-gis.service: Failed to set up mount namespacing: /opt/topems/offline_tiles: No such file or directory
Nov 17 16:40:19 topems-gis.service: Main process exited, code=exited, status=226/NAMESPACE
Nov 17 16:40:19 systemd[1]: topems-gis.service: Scheduled restart job, restart counter is at 7.
```

`topems-gis.service` 的 `ReadWritePaths=/opt/topems/logs /opt/topems/offline_tiles`，而 §8.1 只建了 `bin/config/web/logs/data/svc`，**没有 `offline_tiles`**（瓦片数据目录在包里是 `web/offline_tiles`，与 unit 引用的 `/opt/topems/offline_tiles` 不是同一个路径）。`ProtectSystem=strict` + 白名单路径不存在 → systemd 在挂载 namespace 阶段直接失败，**进程根本没被拉起**，`status=226/NAMESPACE`，然后每 5 秒重试一轮（本轮计数到 **16**）。

**处置（30 秒）：**

```bash
mkdir -p /opt/topems/offline_tiles
chown -R topems:topems /opt/topems/offline_tiles
systemctl restart topems-gis.service
sleep 8
systemctl is-active topems-gis.service           # 期望 active
systemctl show topems-gis.service -p NRestarts    # 期望 0
ss -ltn | grep :8071                             # 期望 LISTEN
```

**一次性排查同类问题（建议每台新机都跑）**——把所有 unit 的路径类指令抽出来逐条验存在性：

```bash
for p in $(grep -h -E "^(ReadWritePaths|BindPaths|ReadOnlyPaths|WorkingDirectory)=" \
            /etc/systemd/system/topems-*.service | sed 's/\r//' | sed 's/^[A-Za-z]*=//' \
            | tr ' ' '\n' | sort -u); do
  [ -e "$p" ] && echo "OK   $p" || echo "MISS $p"
done
```

本轮结果：仅 `MISS /opt/topems/offline_tiles` 一条，其余（`logs`、`data`、`bin/ai-docs`、29 个 `svc/*`）全 `OK`。**`226/NAMESPACE` 这个状态码要记住**：它不是应用错误、不是端口冲突，纯粹是 unit 里写的路径不存在。

### 9.6 P6｜WSL 发行版"最后一个会话退出即整机停机"（本轮实测，直接决定能否常驻）

**现象**：把 29 个服务拉起来、状态全 `active` 之后，只要**不再有 ssh/wsl 会话**，十几秒后 systemd 就把整机停掉：

```
16:45:39  <最后一次 ssh 会话结束>
16:45:54  systemd[1]: Stopped target multi-user.target - Multi-User System.
16:45:54  systemd[1]: Stopped target topems.target - TOPEMS Enterprise Management System.
16:47:33  kernel: Linux version 6.18.58.1-microsoft-standard-WSL2 ...   ← 下一次连入时整机重新启动
16:47:43  systemd[1]: Startup finished in 11.031s.
```

**判读要点**：
- 这不是服务崩溃，也不是 `Restart=always` 在打架：`topems.target` 是**被整机关机流程一起停掉的**（日志里 `Stopped target multi-user.target` 先行，随后才是 `topems.target`）；
- 也不是 `.wslconfig` 没配好：`vmIdleTimeout=-1` 保住的是**虚拟机**（`vmmem` 一直在），被杀的是**发行版实例**；
- 表现上很像"服务时好时坏"：每次你连上去，systemd 重新 boot、`topems.target`（已 `enable`）重新拉起 29 个服务，看起来"又能访问了"；你断开十几秒，又全没了。**做门禁时尤其致命**：G1–G11 跑到一半，会话一断，后半段全部 502。

**处置（必须做，且必须在 §12 门禁之前做）**：由 Windows 侧常驻一个会话把发行版"顶住"。`stage/windows/windows-expose.ps1` 里的 `TOPEMS-WSL-KeepAlive` 任务就是干这个的：

```powershell
# 手工等价（先验证思路，正式仍用计划任务，见 §11.2）
Start-Process -FilePath "C:\Windows\System32\wsl.exe" `
  -ArgumentList '-d','Ubuntu','-u','root','--exec','/bin/bash','-c','while :; do sleep 300; done' `
  -WindowStyle Hidden
```

验证方式：起会话后 **断开 ssh 等 3 分钟**再连回来，看 `systemctl show topems.target -p ActiveState` 与 `journalctl` 里有没有 `Stopped target multi-user.target`——**没有停机记录才算通过**。

> 本轮实测教训：手工 `Start-Process` 起的这个 `wsl.exe` 会随 PowerShell 会话/父进程退出而消失（本轮起了一次，随后 `Get-Process wsl` 里没有对应新进程，发行版照样被回收）。**所以最终必须落到计划任务（S4U + 最高权限 + `ExecutionTimeLimit=0`），不能靠手工后台进程。**

### 9.7 P7｜`max_connections=100` 撑不住 29 服务 + BFF 的 29 个模块池（真实重启才暴露）

**现象**：第一次真实重启后，Windows 侧 `443` 起来、`portproxy` 正确、29/29 单元 `active`、`uptime_since` 也正常，但 `https://…/health` 一直 **502**，`127.0.0.1:8099/health` 是 `000`（BFF 根本没绑上端口）。BFF 日志：

```
ERROR topems_shared_db::database: 数据库连接池第 3/3 次尝试仍失败（pool timed out while waiting for an open connection）
ERROR topems_server: ⚠️ 模块 mes 构建失败（降级运行，kind=database）
```

**根因（量出来的）**：

| 指标 | 值 |
|---|---|
| `show max_connections` | **100**（PostgreSQL 18 默认，`/var/lib/postgresql/18/main` 未调过） |
| `pg_stat_activity` 计数 | **106**（已超上限，靠 3 个 superuser 保留位挤压） |
| `application_name` 为空 | **90** 条 —— 全是 BFF 按模块自建的池 |
| `wait_event_type` 非空 | **97** 条在排队等连接 |

BFF 冷启动时**逐个**注册 29 个模块、每个模块建自己的池（`granted=2/3`，即每池约 2 条连接）；29 个独立服务也各有一池。顺序起服时没事（前一批池早建完了），**同时冷启动时总量直接越过 100**，后建的模块只能超时降级，BFF 因此卡在"永远差几个模块"，`8099` 迟迟不 bind。

**处置（一行，持久化）**：

```bash
su postgres -c "psql -X -tAc 'alter system set max_connections=300'"
systemctl restart postgresql
su postgres -c "psql -X -tAc 'show max_connections'"   # 期望 300
```

- 写入的是 `/var/lib/postgresql/18/main/postgresql.auto.conf`（`max_connections = '300'`），重启后仍生效；
- 300 的依据：24 核 / 62 GB，每个 backend 常驻约 10 MB，满额也就 ~3 GB；实测稳态占用 **127/300**（BFF 全模块起来后），留了一倍余量；
- **注意**：改了 `max_connections` 之后，BFF 里已经"降级"的模块不会自己复活，必须 `systemctl restart topems-server` 一次（或整 `topems.target`）。

> 这一步**必须并入 §6 的 PG 安装收尾**（`postgresql.conf` 调参与 `shared_buffers` 一起做），否则"重启能活"只在顺序启动时成立、真实重启必挂。§12.7 的验证脚本里已加入 `conn/max_conn` 采样，就是为了让这类问题一眼可见。


---

## 10. 建管理员（登录前提）

### 10.1 生成 bcrypt 哈希（用目标机已预装的 `python3-bcrypt`）

```bash
# 口令策略（已定稿）：≥16 位，大写/小写/数字/符号四类齐全，不含 topems、ws04、admin 等词，
# 不用键盘序列（qwerty/1qaz2wsx）。生成后立刻记入变更单台账，别只留在终端 scrollback。
ADMIN_PW='<把这里换成你的口令>'
printf '%s' "$ADMIN_PW" | python3 -c "
import sys, bcrypt
pw = sys.stdin.read()
if len(pw) < 16: raise SystemExit('口令太短（要求 >=16）')
if not (any(c.isupper() for c in pw) and any(c.islower() for c in pw) and any(c.isdigit() for c in pw) and any(not c.isalnum() for c in pw)):
    raise SystemExit('口令必须含大写/小写/数字/符号四类')
print(bcrypt.hashpw(pw.encode(), bcrypt.gensalt(rounds=12)).decode())
" > /tmp/adminhash.txt
chmod 600 /tmp/adminhash.txt
head -c 7 /tmp/adminhash.txt          # 期望 $2b$12$
```

> **口令台账（变更单需填，本文档不记录真实值）**：`admin 口令 / 库口令 / JWT_SECRET（8.4 已轮换）/ 证书私钥位置`。建议格式：日期 + 环境 + 项 + 值 + 保管人，存 0300 文件或密码库，**不进 git**。

> 为什么不编译 `topems-admin-pass`：它在 `svc/unified-core` 里（`[[bin]] topems-admin-pass`），离线包未带，现场装 `cargo` 需拉全套依赖（1–2 h）。`bcrypt 12 rounds` 与 `bcrypt::DEFAULT_COST` 一致，v1 已在旧部署上用同样方式建号并实测登录 200。
> 代价：`topems-admin-pass` 内置的**口令强度校验**会缺失，弱口令只能靠自律。

### 10.2 建号 SQL（列名与约束均已核对）

```bash
HASH=$(cat /tmp/adminhash.txt)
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
  SET password_hash = EXCLUDED.password_hash, status = 'active', is_active = true,
      is_superuser = true, roles = EXCLUDED.roles, updated_at = now();

INSERT INTO public.core_user_roles (user_id, role_id, created_at)
SELECT u.id, r.id, now()
  FROM iam.users u, public.core_roles r
 WHERE u.username = 'admin' AND r.name = 'admin'
ON CONFLICT DO NOTHING;
SQL
```

两个必须踩准的点：

1. `iam.users.role_id` 外键指向 **`iam.roles`（空表）**，塞 `core_roles` 的 id 会报
   `violates foreign key constraint "users_role_id_fkey"`。**正解**：`role_id` 留 `NULL`，RBAC 绑定走 `core_user_roles`。
2. `status` 有检查约束，合法值仅 `active / inactive / archived / pending`。

### 10.3 核验（四条必须全中）

```bash
psql "postgresql://topems:<口令>@127.0.0.1:5432/topems" -tAc \
 "select username||' status='||status||' super='||is_superuser||' roles='||array_to_string(roles,',') from iam.users"
# admin status=active super=true roles=admin

psql ... -tAc "select count(*) from core_user_roles"                     # 1
psql ... -tAc "select count(*) from core_role_permissions rp join core_roles r on r.id=rp.role_id where r.name='admin'"   # 1156
psql ... -tAc "select exists(select 1 from core_role_permissions rp join core_roles r on r.id=rp.role_id
              join core_permissions p on p.id=rp.permission_id where r.name='admin' and p.code='iam:read')"               # t
```

> 口令策略提示：对外暴露前把 `must_change_password` 置 `true`，让首次登录强制改密。

### 10.4 本次执行记录（2026-11-17 18:20，已建号并核验）

| 步 | 实测 |
|---|---|
| 口令 | `python3` 的 `secrets` 生成 **20 位**，大写/小写/数字/符号四类齐全，符号集 `!@#%^&*-_+`，排除 `topems/ws04/admin/qwerty/1qaz`；只写入 `变更台账-口令.txt`（`300`）的 `ADMIN_PW=` 行，**未回显、未进本文档** |
| 哈希 | 从台账取值 → `bcrypt.gensalt(rounds=12)` → `$2b$12$…`（20 位口令 + 60 字符哈希），存 `/root/adminhash.txt`（`600`） |
| 建号 | 按 10.2 原文执行，`ON_ERROR_STOP=1` 无报错；`role_id=NULL`、`status='active'`、`is_superuser=true`、`roles=ARRAY['admin']`、`email='admin@topems.local'`、`must_change_password=false` |
| 绑角色 | `core_user_roles` 插入 1 行（`ON CONFLICT DO NOTHING`） |
| 核验 | `user=admin status=active super=true roles=admin role_id=NULL` / `user_roles=1` / `admin_perms=1156` / `iam_read=true` / `users_total=1` —— **四项全中** |

> 顺带确认：`iam.users` 从 0 行变 1 行后，G4 的"至少 1 个管理员"这一项才有了实质含义；登录链路（G7）在同一个口令上直接拿到 `access_token`，说明哈希与 BFF 的校验路径一致（bcrypt 12 rounds 与 `bcrypt::DEFAULT_COST` 同值）。

### 10.5 改密链路与 `must_change_password`（2026-11-18 实测）

**接口**：`POST /api/core/iam/users/me/password`，带 `Authorization: Bearer <token>`，body 两字段 `current_password` / `new_password`（最短 8 位）。

```bash
TOK=$(curl -s -X POST http://127.0.0.1:3000/api/core/iam/auth/login -H 'Content-Type: application/json' \
  -d "{\"username\":\"admin\",\"password\":\"$PW\"}" | python3 -c 'import sys,json;d=json.load(sys.stdin);print(d.get("access_token") or d.get("data",{}).get("access_token"))')
curl -s -X POST -H "Authorization: Bearer $TOK" -H 'Content-Type: application/json' \
  -d "{\"current_password\":\"$PW\",\"new_password\":\"$NEW\"}" \
  http://127.0.0.1:3000/api/core/iam/users/me/password
# → {"success":true,"message":"修改密码成功","data":null,"code":200}
```

实测结果：改密 **200** → 旧口令登录 **401** → 新口令拿到 `access_token`（567 字符）→ DB 侧 `password_changed_at` 写入、`must_change_password=false`。台账同步追加新值（`tail -1` 取到的是新值，旧行保留作审计）。

**`must_change_password` 的语义（关键）**：置 `true` 后**登录照常成功并返回 token**，但除改密/登出外的所有业务 API 一律 **403**：

```json
{"code":403,"success":false,"message":"首次登录须先修改初始密码（POST /users/me/password），当前仅允许改密与登出"}
```

实测 `users/me` = 403、`/api/v1/users` = 404（被网关前拦）。**所以这个标志必须留到"交付给使用者"那一刻再置 `true`**：
- 验收/门禁期间置 `true` → **G7（登录 + `users/me` 200）必然失败**，`PASS=27` 掉一项；
- 交付时置 `true` → 使用者用台账里的临时口令登录，被强制改密，改完自动落 `false`；
- 前端 `LoginPage-yJdMaHF5.js`、`src-BVvo75qa.js`、`index-CTcXrvnu.js` 都引用了该字段，页面有对应提示与入口，不需要自己写 UI。

> 交付动作（一行）：
> ```bash
> su postgres -c "psql -d topems -X -c \"update iam.users set must_change_password=true where username='admin'\""
> ```
> 之后把临时口令**当面/签收**交给使用者，让他在首登时改掉；台账里注明"已置 true、待使用者改密"。若交接周期长、暂时不想置，则保持 `false`，但台账必须补"交付人/接收人/日期"三栏。

---

## 11. 对外暴露（WSL2 专属，缺一步就"局域网打不开"）

### 11.1 已在 P2 完成的

`C:\Users\admin\.wslconfig` 已含 `vmIdleTimeout=-1`（防空闲回收），且 `wsl --shutdown` 已让配置生效。

### 11.2 三件套剩下的两件：portproxy + 防火墙 + 两个常驻任务

用 stage 里的脚本一次做完（ASCII 编写，走 `-EncodedCommand`，可绕开远程 PowerShell 的编码与引号坑）：

```powershell
$ps1 = "C:\tywork\topems0929\topems\deploy\stage-20261117\windows\windows-expose.ps1"
$b64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes((Get-Content -Raw $ps1)))
ssh -i $key $t "powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand $b64"
```

脚本按顺序做：

| 步 | 动作 | 关键点 |
|---|---|---|
| 1 | 取 WSL IP（`wsl -d Ubuntu -u root -- bash -c "hostname -I"`，最多等 90×5 s） | WSL IP 每次启动都变，**不能写死** |
| 2 | 预检 80/443 是否被别的进程占用（`wslrelay`/`svchost` 除外） | 有冲突直接 `FAIL port-conflict`，别硬建 |
| 3 | `netsh ... add v4tov4 listenport=80\|443 connectaddress=<ip> connectport=80\|443` | 先 delete 再 add（幂等）；`connectaddress` 必须是 WSL IP，写 `127.0.0.1` 会成环 |
| 4 | 防火墙 `TOPEMS-WSL-80` / `TOPEMS-WSL-443`（Inbound TCP Allow） | 已存在则跳过；**不建 3000 规则** |
| 5 | 写 `C:\ProgramData\topems\refresh-portproxy.ps1`（内部循环 80、443） | WSL 重启后自动改指新 IP |
| 6 | 注册 `TOPEMS-WSL-KeepAlive`（AtLogOn + **AtStartup**30s）与 `TOPEMS-PortProxy-Refresh`（AtLogOn+20s / AtStartup+30s） | 保活防 WSL 空闲退出；刷新防 IP 变化；AtStartup 是无人登录时的兜底 |

期望输出尾行：`DONE`，`netsh` 段落里正好两条：`0.0.0.0 80 → <wsl ip> 80`、`0.0.0.0 443 → <wsl ip> 443`；**不应出现 3000**。
> 若想临时退回明文（A 案），加参数 `-WebPorts @(3000)` 重跑一次即可（脚本会先删旧规则再加新的）。

### 11.3 提权失败怎么办（实测量到过）

`netsh portproxy` 写的是注册表，**必须提权**。SSH 会话默认令牌可能未提升，表现为 `portproxy-add exit=5`（拒绝访问）。

两条可行路径（按顺序试）：

```powershell
# 路径 1：直接经 ssh 执行（上一轮在本机实测 exit=0，多数情况可用）
ssh -i $key $t "netsh interface portproxy show all"

# 路径 2：先放脚本，再用"最高权限"一次性计划任务跑它（S4U 免密、不落口令）
ssh -i $key $t "New-Item -ItemType Directory -Force C:\ProgramData\topems | Out-Null"
scp -i $key "C:\tywork\topems0929\topems\deploy\stage-20261117\windows\windows-expose.ps1" `
  "$($t):C:/ProgramData/topems/windows-expose.ps1"

# EncodedCommand：一次性提交、避开本地/远端两层引号与编码
$b64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes(@'
$a = New-ScheduledTaskAction -Execute "powershell.exe" -Argument "-NoProfile -ExecutionPolicy Bypass -File C:\ProgramData\topems\windows-expose.ps1"
$p = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\admin" -LogonType S4U -RunLevel Highest
Register-ScheduledTask -TaskName "TOPEMS-ExposeOnce" -Action $a -Principal $p -Force | Out-Null
Start-ScheduledTask -TaskName "TOPEMS-ExposeOnce"
'@))
ssh -i $key $t "powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand $b64"
```
> 跑完用 `ssh -i $key $t "schtasks /query /fo list /tn TOPEMS-ExposeOnce"` 看结果；`windows-expose.ps1` 失败时会打 `FAIL` 行并给出具体是哪一步（取 IP / portproxy / 防火墙 / 计划任务）。

#### 11.3.1 本轮实测：令牌"能跑 cmd、不能直接跑 netsh/schtasks"

WS04 上的实际情况比预估更刁钻，记录如下（后续同类机器可直接照此判断）：

| 探测 | 结果 |
|---|---|
| `whoami /groups` 完整性 | **High Mandatory Level**、`IsInRole('Administrators')` = **True**（看起来"已提权"） |
| PowerShell 里 `& netsh interface portproxy add …` | ❌ `netsh.exe 无法启动: 拒绝访问`（ApplicationFailedException） |
| PowerShell 里 `schtasks /create …` | ❌ 同样的 `拒绝访问` |
| `cmd /c "netsh interface portproxy add …"` | ✅ `D=0 / A=0`，写入成功 |
| `cmd /c "netsh advfirewall firewall add rule …"` | ✅ 规则建成 |
| `Register-ScheduledTask`（S4U + Highest，会话内） | ❌ 静默不落地（随后 `Get-ScheduledTask` 报"找不到任务"） |

**结论（写进操作纪律）**：

1. 在这类机器上，**凡是 `netsh`/`schtasks` 一律用 `cmd /c "<完整命令行>"` 包一层**，不要在 PowerShell 里直接 `& netsh …`；
2. `windows-expose.ps1` 在**计划任务上下文**里跑是正常的（同一份脚本里的 `& netsh advfirewall` 与 `Register-ScheduledTask` 都成功建出了两条防火墙规则和两个常驻任务），失败的只是"ssh 会话内直接跑 PowerShell"这一种；
3. 因此正确的执行顺序是：**先用最高权限任务跑脚本**（§11.3 路径 2）；脚本里 portproxy 若因令牌被拒，再单独用 `cmd /c netsh` 补齐两条映射（本轮就是这样补齐的，`netsh interface portproxy show all` 最终正好两条：`0.0.0.0 80 → 172.31.154.249 80`、`0.0.0.0 443 → … 443`，**无 3000**）。
4. `netsh interface portproxy delete` **不接受 `connectaddress` 参数**（传了会报 `'connectaddress' 后面指定的参数无效`）；删除只写 `listenport=<port>` 即可。本轮还被一个"成环"坑到：取 WSL IP 时 `bash -c hostname -I` 少了引号 → 实际执行成 `hostname`，返回主机名 `WS04`，portproxy 就指到了 Windows 自己。**取 IP 必须 `bash -lc "hostname -I"`（带引号）**，写完用 `show all` 亲眼确认是 `172.31.x.x` 而不是 `WS04`。

### 11.4 跨机验证（必须从别的机器验）

```powershell
# 1) HTTPS 主入口（必须 200）
Invoke-WebRequest -Uri "https://192.168.110.127/health" -NoProxy -TimeoutSec 15 -UseBasicParsing -SkipCertificateCheck |
  Select-Object StatusCode, Content

# 2) HTTP 必须 301 到 https（不许明文直出；**任意路径都要 301，包括 /health**）
try { Invoke-WebRequest -Uri "http://192.168.110.127/" -NoProxy -TimeoutSec 10 -MaximumRedirection 0 -UseBasicParsing } catch { $_.Exception.Response.StatusCode.value__ }
try { Invoke-WebRequest -Uri "http://192.168.110.127/health" -NoProxy -TimeoutSec 10 -MaximumRedirection 0 -UseBasicParsing } catch { $_.Exception.Response.StatusCode.value__ }
# 期望两条都是 301，Location: https://192.168.110.127/…

# 3) 首页（200，返回 index.html）
Invoke-WebRequest -Uri "https://192.168.110.127/" -NoProxy -TimeoutSec 15 -UseBasicParsing -SkipCertificateCheck |
  Select-Object StatusCode, @{n="Len";e={$_.RawContentLength}}

# 4) 3000 不应在局域网可达（portproxy 没发布它）
foreach ($p in 80,443,3000) { "port $p open=" + (Test-NetConnection -ComputerName 192.168.110.127 -Port $p -WarningAction SilentlyContinue -InformationLevel Quiet) }
# 期望：80 True、443 True、3000 False
```

> `-SkipCertificateCheck` 只在 PowerShell 7 上有；PS 5.1 用 `[Net.ServicePointManager]::ServerCertificateValidationCallback = {$true}` 临时放行，或用 `curl.exe -k`。
> 浏览器首次访问会报 `NET::ERR_CERT_AUTHORITY_INVALID`（自签必然如此）。两种收尾：① 点"高级 → 继续前往"（每台机器一次，之后记住）；② 把 `topems.crt` 导入"受信任的根证书颁发机构"（推荐，一次导入全浏览器生效）。把 `.crt` 从目标机拷给使用者的命令见 §11.6。

### 11.5 入口形态：已定 B 案（80 → 301 → 443 TLS）

| 选项 | 结论 |
|---|---|
| A. 3000 明文 | **不采用**。但保留作为应急回退：`windows-expose.ps1 -WebPorts @(3000)` + 把 conf 的 `listen 127.0.0.1:3000` 改回 `listen 3000` |
| **B. 80 → 301 → 443（TLS）** | **采用**。自签证书，SAN 含本机 IP；换企业证书只替换 `topems.crt/.key` 两个文件 + `systemctl reload nginx`，**端口与 portproxy 不用动** |
| C. 入口改 80 | **不采用**。80 只承担跳转，不承载业务 |

选 B 的代价与边界：
- 自签证书不被公共 CA 信任，**每台客户端首次访问会有一次告警**（可导入根证书消除）；这是内网没有企业 CA 时的固有成本，不是配置错误。
- 证书 825 天到期（`openssl` 生成时指定），到期前替换同名文件 + reload，浏览器书签与入口地址不变。
- 未启用 HSTS：自签场景下 HSTS 会把"证书告警可绕过"变成"完全不可访问"，等换成企业证书后再开。
- **80 段只允许一条 `return 301`**：2026-11-18 已删掉 `location = /health` 那个明文例外（原来它让 `http://…/health` 返回 200，等于在"80 只跳转"的口径上开了个后门）。探活请走 `https://…/health -k`（或回环 `http://127.0.0.1:3000/health`）。判据见 G11。

**端口占用提醒**：本方案 nginx 占 **443/80**，3000 仅回环。若以后在同一台 WSL 里加 grafana，默认也是 3000——它会和回环 3000 抢；加监控时把 grafana 改到 3001。

### 11.6 证书分发与信任（一次性收尾）

```powershell
# 从目标机把公钥证书取回 WS10（私钥永不外传）
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'cp /etc/nginx/ssl/topems.crt /mnt/c/topems-pkg/'"
scp -i $key "$($t):C:/topems-pkg/topems.crt" "C:\tywork\topems0929\topems\deploy\topems-ws04.crt"
```

客户端信任（两种，任选）：
1. **只点"继续前往"**：Chrome/Edge 每台机器一次；适合临时试用。
2. **导入根证书**（推荐）：Windows 双击 `.crt` → 安装证书 → "本地计算机" → "受信任的根证书颁发机构"；Firefox 走 `设置 → 隐私与安全 → 证书 → 查看证书 → 导入`。

> **本次执行（2026-11-18 09:21）**：公钥已取回 WS10 → `deploy\topems-ws04.crt`（1,241 B），私钥仍只在目标机。指纹两处可核对：`openssl x509 -noout -fingerprint -sha256` = `73:22:7B:35:…:11:88`；Windows 侧 `Get-PfxCertificate` 的 Thumbprint = `2E757448D7FC194B2D39ED131E5FEDD034D64A4D`。分发方式：把该 `.crt` 发给使用者，双击按上面第 2 种导入即可，**不要发 `topems.key`**。

> 导入后务必**重启浏览器**；仍告警时清 `chrome://net-internals/#hsts` 中该主机的记录。证书到期（825 天）按 §8.6 第 2 步重签、覆盖同名文件、`systemctl reload nginx`；自签每次重签都换根，客户端要重导一次，不想反复导就换企业 CA 证书（替换同名文件即可，客户端不用再动）。

### 11.7 本次执行记录（2026-11-17 17:00–17:10，§11 已实际跑完）

| 项 | 实测 | 判定 |
|---|---|---|
| 基线 | `portproxy` 空、`TOPEMS*` 防火墙规则 0、`TOPEMS*` 计划任务 0 | ✅ 与 §0.2 一致 |
| `windows-expose.ps1`（ssh 内直接跑） | 取 IP 得 `172.31.154.249`、`PREFLIGHT_OK`，但 step 3 起报 `netsh.exe 无法启动: 拒绝访问` | ⚠️ 令牌问题，见 §11.3.1 |
| 计划任务上下文 | 两条防火墙规则 `TOPEMS-WSL-80/443` 建成；`TOPEMS-WSL-KeepAlive`、`TOPEMS-PortProxy-Refresh` 建成；`C:\ProgramData\topems\refresh-portproxy.ps1`（597 B）写出 | ✅ |
| portproxy 补齐 | `cmd /c netsh` 逐条补：`0.0.0.0:80 → 172.31.154.249:80`、`0.0.0.0:443 → 172.31.154.249:443`；探测用的 9999 已删除；**无 3000 映射** | ✅ |
| 常驻效果 | `TOPEMS-WSL-KeepAlive` = `Running`；WSL `uptime -s` 仍是 `16:04:09`（中间断开多次**没有**再停机），`is-system-running=running` | ✅ 印证 §9.6 的修复 |
| 服务终态 | 29/29 `active`；`8071`(gis)、`8099`(BFF) 均已监听；`127.0.0.1:3000/health` = **200** | ✅ |
| 跨机（从 WS10 实测） | `https://192.168.110.127/health` = **200**；`http://192.168.110.127/` = **301**；`https://…/` = **200**（首页 6,333 B）；`port 80/443 open=True`、`port 3000 open=False` | ✅ G11 的对外部分全中 |

> 本轮还验证了刷新任务的幂等性：手工 `schtasks /run TOPEMS-PortProxy-Refresh` 后，映射仍是两条且指向同一 WSL IP（同 IP 场景看不出"改指"效果，但"先删后加"没有把映射搞坏）。**注意**：任务运行期间会占住 `refresh-portproxy.ps1` 的文件句柄，此时用 `scp` 覆盖同名文件会**卡住不返回**——要改这个脚本，先 `schtasks /end /tn TOPEMS-PortProxy-Refresh` 再传。

**2026-11-18 09:21 复测（B 案口径收敛）**：

| 项 | 改动前 | 改动后 |
|---|---|---|
| `http://ip/health` | 200（`location = /health` 明文直通） | **301 → https** |
| `http://ip/` | 301 | 301 |
| `http://ip/somepath` | 301 | 301 |
| `https://ip/health`、`https://ip/` | 200 | 200（未受影响） |
| 3000 绑定 | `127.0.0.1:3000` | 同（未受影响） |

改法：备份 `topems-tls.conf.bak-20261118` → python 精确删掉 80 段那 5 行 → `nginx -t` 通过 → `systemctl reload nginx`（失败自动回滚）。

---

## 12. 验证门禁（可执行，不靠肉眼）

### 12.1 跑门禁

```powershell
# 门禁脚本已在 /opt/topems-pkg/tools/verify-deploy.sh（随 stage 包）
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'bash /opt/topems-pkg/tools/verify-deploy.sh --web-port 3000 --api-port 8099 --user admin --pass <ADMIN_PW>'"
```

> 口令里**不要带空格**，否则需要在内层 `bash -lc` 再套一层引号；若口令必须含空格，改用 `ssh -i $key $t "wsl -d Ubuntu -u root"` 进交互会话后直接执行门禁脚本。

退出码：`0` 全通过 / `1` 有 FAIL / `2` 环境不满足（非 root、命令缺失）。

### 12.2 门禁项与判据

| 门禁 | 检查 | 判据 |
|---|---|---|
| G1 | 发行版 / PID1 / `is-system-running` | systemd、running 或 degraded |
| G2 | `topems.target` active；29 个单元全部 active | 任一 `activating` 即 FAIL |
| G3 | 20 秒窗口内 `NRestarts` 增量 = 0；无单元累计 ≥10 | 抓"假 active"重启循环 |
| G4 | 表数 ≥1270、账本 724、策略 ≥1000、`iam.users` ≥1、参考数据 26/1157/452 | 数字不符即停 |
| G5 | 3000 / 8099 / 8000 已监听 | — |
| G6 | `8099/health`、`8000/health`、`3000/`、`3000/health` 全 200 | 分层排除 nginx 与 WSL |
| G7 | 登录返回 `access_token`；带 token 访问 `users/me` = 200 | 整链可用 |
| G8 | bin ≥29、`web/index.html` 在位、前端 >1000 文件、env =29 份 | 防空包 |
| **G9** | `tools/smoke-prod.sh` 层1：A 登录+`/api/v1/users`、B 14 域 `/api/<域>/health`、C BI 路由、D 插件健康 | 另跑，无 `FAIL` 行（详见 §12.5） |
| **G10** | `tools/verify-nginx-prod.sh`：`nginx -t`、`upstream server_service→127.0.0.1:8099`、无 `$request_uri→$api_upstream`、6 域冒烟全 200 | 另跑，退出码 0（详见 §12.5） |

> G9/G10 不是 `verify-deploy.sh` 的一部分（该脚本固定 27 项），它们是两个独立脚本，各自有退出码。macOS 生产机（xingzhai）的验收就是这三件套并行跑的。

登录链路用的两个端点（脚本内写死，供手工复核）：
`POST http://127.0.0.1:3000/api/core/iam/auth/login` → `GET http://127.0.0.1:3000/api/core/iam/users/me`。

### 12.3 通过标准

| 场景 | 期望 |
|---|---|
| 开跑前置 | §9.6 的 `TOPEMS-WSL-KeepAlive` 已在跑（断开 3 分钟回来服务仍在），否则门禁结果不可信 |
| 修完 §9.1/§9.2/§9.5 后首跑 | `PASS=27 FAIL=0`，退出码 0 |
| 若跳过 §9.1 | `PASS=24 FAIL=3`：G2 非 active（ai）、G3 窗口内重启增长、G3 累计重启 —— **不算通过** |
| 跨机 | `https://192.168.110.127/health` 200、`https://192.168.110.127/` 200；`http://…/` 必须 301；`…:3000` 必须不可达 |
| 登录 | `access_token` + `users/me` 200 |
| 业务冒烟 G9 | `smoke-prod.sh` 层1 A/B/C/D 无 FAIL；层2 E/F/G/H 首装不跑（无业务数据） |
| nginx 口径 G10 | `verify-nginx-prod.sh` 退出码 0：[1/3] `nginx -t` 成功、[2/3] `UPSTREAM_OK`、[3/3] `SMOKE 6/6 200` |
| TLS 入口 G11 | `https://127.0.0.1/health` 200；`http://127.0.0.1/` 301；3000 仅 `127.0.0.1`；证书 SAN 含本机 IP |
| **全部通过的定义** | G1–G8 全 PASS **且** G9/G10 退出码 0 **且** G11 四项全中 **且** 跨机 https 200 **且** §12.7 重启后仍 200 **且** 基线备份已拉回 WS10 |

### 12.4 已知时序坑（别误判为故障）

- **开跑前必须先有常驻会话**：WSL 发行版在最后一个会话退出十几秒后会整机停机（§9.6）。门禁跑到一半断线，会看到 `Stopped target topems.target` 与成片 502。**先确认 `TOPEMS-WSL-KeepAlive` 在跑，且断开 3 分钟回来服务仍在**，再开跑 G1–G11。
- `server-service`（BFF/8099）冷启动不是 10–12 秒，而是**逐模块重放 schema，数分钟**（§8.7 实测：16:39:54 起，16:41:38 仍在注册 `wms`）。期间 `8099` 不 listen、`3000/health` = **502**。判据是 `journalctl -u topems-server` 里 `注册模块:` 持续前进，等到 `ss -ltn | grep 8099` 出现再测；给 **5–15 分钟**窗口。
- `topems-ai` 在修 §9.1 之前必然 `activating`，属已知缺陷，不是部署失败。
- `topems-gis` 若出现 `status=226/NAMESPACE`，不是端口或应用问题，是 `ReadWritePaths` 里的路径不存在（§9.5）。
- 改 unit 文件后**必须** `systemctl daemon-reload`，否则改了等于没改（本轮 §9.2 的 `ReadWritePaths` 就踩过：文件改了、不 reload、服务还按旧白名单跑）。
- WSL 刚启动时 `wsl -d Ubuntu` 首次命令可能 3–8 秒才返回，属正常。
- **Windows 重启后的第一口访问要等约 3.5 分钟**（Windows ~2 min → WSL boot → BFF 注册 29 模块 ~3 min）。这期间的 502 是正常的；**超过 10 分钟仍 502 就去查连接数**：`select count(*) from pg_stat_activity` 与 `show max_connections`，若接近或超过上限，就是 §9.7 那个坑。


### 12.5 业务冒烟（吸收 macOS 生产三件套，按目标机条件裁剪）

macOS 生产机（xingzhai）的验收不是"健康检查通过"就算完，而是**功能链路 + nginx 口径 + 契约**三件并行。本方案把其中能在目标机独立运行的两件收进 stage 包，其余两件因依赖仓库源码而明确排除。

| 脚本 | 目标机能否跑 | 是否列为首装门禁 | 原因 |
|---|---|---|---|
| `tools/smoke-prod.sh` 层1（A/B/C/D） | ✅ 只依赖 `curl` + `jq` | ✅ **G9** | 验业务域路由，补上 G1–G8 只看健康/登录的空白 |
| 同脚本 层2（E/F/G/H） | ❌ | ❌ | 财务凭证借贷平衡、工单下达、质量链事件、WS 看板推送都要真实业务数据；首装库 `iam.users=0`、业务表空，跑不出结论 |
| `tools/verify-nginx-prod.sh` | ✅ | ✅ **G10** | 验 upstream 口径与遗留 map，比 `nginx -t` 更严 |
| `scripts/web_contract_smoke.py` | ❌ | ❌（可选） | 从 `apps/web/src/api/**/*.ts` 提取契约，目标机无仓库；且 prod 拒绝层要求 5 项显式授权 |
| `scripts/migration/validate.sh` | ❌ | ❌（可选） | 需要 `database/migrations` 与 `checksums.txt`，只能对本地仓库跑 |

#### 12.5.1 G9：`smoke-prod.sh` 层1

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'SMOKE_ADMIN=admin SMOKE_PASS=<ADMIN_PW> bash /opt/topems-pkg/tools/smoke-prod.sh --base http://127.0.0.1:3000'"
```

| 段 | 内容 | 判据 |
|---|---|---|
| 层1A | `POST /api/core/iam/auth/login` → `GET /api/v1/users` | 拿到 token 且 `users` 返回 200 |
| 层1B | `core` 走 `/health`，其余 13 域走 `/api/<域>/health`：`erp hrm finance mes qms lims ehs bi pm portal wms scm srm rd` | 14 个全 200 |
| 层1C | `POST /api/bi/datasets/test-sql`、`/datasets/query` | 200/400/422 均算"路由可达"（脚本设计如此） |
| 层1D | `GET /api/plugins/health`（带 token） | 200 |

**通过标准**：输出里没有 `FAIL` 行，层1 四项全 pass。出现 `401` 多半是 `JWT_SECRET` 轮换后 §10.2 建号用的还是旧库会话，重启 `topems.target` 再跑；出现 `502` 先确认 8099 已监听（§12.4 时序坑）。

#### 12.5.2 G10：`verify-nginx-prod.sh`

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'bash /opt/topems-pkg/tools/verify-nginx-prod.sh --conf /etc/nginx/conf.d/topems-local.conf --repo-conf /etc/nginx/conf.d/topems-local.conf --base http://127.0.0.1:3000 --services \"erp bi hrm portal core wms\" --probe /health'"
```

| 步 | 判据 | 与 macOS 的差别 |
|---|---|---|
| [1/3] `nginx -t` | `nginx -t` 真跑并成功 | macOS 上这条会 `NGINX_T_SKIP_WARN`（`use epoll` 不可加载）；**WSL 是 Linux，这条在这里是真门禁**，比 macOS 更严 |
| [2/3] upstream | `UPSTREAM_OK`：`server_service` 指向 `127.0.0.1:8099`、无 `$request_uri → $api_upstream` 遗留 map | `--repo-conf` 传同一份文件时是自比对，因此只保留这两项实质检查；若拿仓库生产 conf 当基线会打印 `UPSTREAM_DIFF`（`ip_hash`/`keepalive 64` 与生产 TLS 版 upstream 文本不同），**这是预期差异，不是故障** |
| [3/3] 域冒烟 | `SMOKE 6/6 200` | 与 macOS 同口径，经 nginx 而非直连 8099 |

#### 12.5.3 G11：TLS 入口自检（本方案新增，走进口形态 B 案才需要）

```powershell
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'curl -sk -o /dev/null -w https_health=%{http_code} https://127.0.0.1/health; echo; curl -s -o /dev/null -w http_code=%{http_code} http://127.0.0.1/; echo; ss -ltn | grep -E -e :80 -e :443 -e :3000'"
```
> 各 `-w` 结尾加 `echo` 换行，否则三行会粘成 `https_health=000http_code=000`（本轮实测）。

| 检查 | 判据 |
|---|---|
| `https://127.0.0.1/health` | `200`（nginx 443 终止 TLS 后转到 BFF） |
| `http://127.0.0.1/` **以及 80 上的任意路径（含 `/health`）** | `301`（不允许明文承载业务）。**2026-11-18 已把 80 段那个 `location = /health` 明文例外删掉**，现在 `http/health` 也是 301，`Location` 指向 443 |
| `ss -ltn` 三个端口 | 80、443 在 `0.0.0.0`；**3000 必须是 `127.0.0.1`**（若显示 `*:3000`/`0.0.0.0:3000`，说明 §8.6 第 1 步的 sed 没生效，明文口子还在） |
| 证书 SAN | `openssl x509 -in /etc/nginx/ssl/topems.crt -noout -text \| grep -A1 "Subject Alternative Name"` 含 `IP Address:192.168.110.127` |
| 跨机 3000 不可达 | 从 WS10 `Test-NetConnection -Port 3000` = `False`（见 §11.4 第 4 条） |

#### 12.5.4 两件"本次明确不做"的

- **契约冒烟**：从 WS10 仓库侧执行时目标是 `192.168.110.127:3000`（非 loopback），除四项 prod 授权（`WEB_SMOKE_ENV=prod`、`ALLOW_PROD_SMOKE=1`、`PROD_SMOKE_CONFIRM=smoke-prod:<hostname>:<仓库目录名>`、`PROD_SMOKE_REASON`）外，还必须 `WEB_SMOKE_ALLOW_REMOTE=1`、显式 `WEB_BFF_URL`、显式 `JWT_SECRET`（轮换后的新值）。
  **关键坑**：它的 prod 识别看 `DATABASE_URL` 库名是否含 `_prod`。本机库名是 `topems`（不含 `_prod`）→ 不加 `TOPEMS_INSTANCE=prod` 会被判成 dev；判成 dev 时 mobile 侧 `prepare_data()` 会直写 `iam.users`/`hrm.employees`。**跑之前必须先设 `TOPEMS_INSTANCE=prod`**，并挂变更单。
- **迁移校验 `validate.sh`**：`DATABASE_URL` 指向本地开发库时，会因"仓库 756 个迁移文件 / 库内 724 条账本"打印 `32 local migration(s) not found` —— 这是 `log_warn`，**不阻塞汇总、也不代表库坏了**（那 32 条是被更晚迁移取代的历史项）。真正的升级期处置按 `docs/deploy-wsl2-remote-from-windows.md §8.3` 的"补登台账"法（sha384 写 `checksum` bytea，实测 24 条补登后 `sqlx migrate run` 3 秒跑通）。首装不需要它，G4 的 724/`20261115142500` 已足够。

### 12.6 验收通过后立刻做的五件事

1. **基线备份**（macOS 生产的硬要求：保留 ≥7 天，且备份要能独立恢复）：

```bash
mkdir -p /opt/topems-backup
# 注意：postgres 用户对 /opt/topems-backup 无写权，必须先落 /tmp 再 mv（本轮实测踩过）
su postgres -c "pg_dump -Fc -d topems -f /tmp/topems-baseline-20261117.dump"
chmod 600 /tmp/topems-baseline-20261117.dump
mv -f /tmp/topems-baseline-20261117.dump /opt/topems-backup/topems-baseline-20261117.dump
ls -lh /opt/topems-backup/topems-baseline-20261117.dump
```
```powershell
# 先经 WSL 落到 Windows 侧，再拉回 WS10（别只留在目标机）
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc 'cp /opt/topems-backup/topems-baseline-20261117.dump /mnt/c/topems-pkg/'"
New-Item -ItemType Directory -Force "C:\tywork\topems0929\topems\deploy\backups" | Out-Null
scp -i $key "$($t):C:/topems-pkg/topems-baseline-20261117.dump" "C:\tywork\topems0929\topems\deploy\backups\"
```
2. **定时备份**（已执行，2026-11-18：Windows 计划任务 `TOPEMS-DB-Backup`，每日 02:00）：

先说为什么不放 WSL 的 `cron`：`cron` 只在 WSL 活着时跑，WSL 一停（`wsl --shutdown`、Windows 更新重启、KeepAlive 任务失效）备份就**静默漏掉**，而且没有任何告警——"以为有备份"比"没有备份"更危险。放 Windows 计划任务还有一个决定性好处：**任务触发时 WSL 若没起，`wsl -d Ubuntu` 会把它拉起来再跑**，停机场景自然覆盖。

```powershell
# 落两个文件：C:\ProgramData\topems\backup-db.ps1（包装 + 日志）、C:\ProgramData\topems\backups（第二副本）
# 建任务：S4U / Highest / 每日 02:00 / StartWhenAvailable
$me = "$env:COMPUTERNAME\$env:USERNAME"
$principal = New-ScheduledTaskPrincipal -UserId $me -LogonType S4U -RunLevel Highest
$settings  = New-ScheduledTaskSettingsSet -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Minutes 30)
$action = New-ScheduledTaskAction -Execute 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' `
  -Argument '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\ProgramData\topems\backup-db.ps1'
$trig = New-ScheduledTaskTrigger -Daily -At 02:00
Register-ScheduledTask -TaskName 'TOPEMS-DB-Backup' -Action $action -Trigger $trig -Principal $principal -Settings $settings -Force
```
> `backup-db.ps1` 只做一件事：`wsl -d Ubuntu -u root --exec /bin/bash -lc "/opt/topems-pkg/tools/backup-db.sh"`，把输出追加进 `C:\ProgramData\topems\backup.log`，命中 `backup_ok=` 才返回 0——**退出码就是任务成功与否**，事件查看器里直接可查。

备份脚本本体（`/opt/topems-pkg/tools/backup-db.sh`）：

```bash
#!/usr/bin/env bash
set -euo pipefail
BK=/opt/topems-backup; WINBK=/mnt/c/ProgramData/topems/backups
STAMP=$(date +%Y%m%d-%H%M); TMP=/tmp/topems-$STAMP.dump; OUT="$BK/topems-$STAMP.dump"
su postgres -c "pg_dump -Fc -d topems -f $TMP"   # postgres 用户对 /opt/topems-backup 无写权，先落 /tmp
chmod 600 "$TMP"; mv -f "$TMP" "$OUT"; chmod 600 "$OUT"
pg_restore -l "$OUT" | grep -vc '^;'             # TOC 条目数，做完整性自检
mkdir -p "$BK/monthly" "$WINBK"
[ -f "$BK/monthly/topems-$(date +%Y%m).dump" ] || cp -f "$OUT" "$BK/monthly/topems-$(date +%Y%m).dump"
ls -1t "$BK"/topems-2*.dump | tail -n +8 | xargs -r rm -f          # 日备留 7 份
ls -1t "$BK"/monthly/topems-*.dump | tail -n +13 | xargs -r rm -f # 月备留 12 份
cp -f "$OUT" "$WINBK/"                                             # 第二副本落到 Windows 卷
echo "backup_ok=$(date -Is)"
```

实测（11-18 10:39 / 10:40 两次，手动 + 任务各一次）：dump **3,797,878 B**、`toc_entries=7712`、月度快照 `topems-202611.dump` 已生成、Windows 侧 `C:\ProgramData\topems\backups\` 有第二副本，任务下次触发 `11-19 02:00`。

> 三个坑记一下：① `postgres` 用户**无权写** `/opt/topems-backup`（目录属 root），必须先落 `/tmp` 再 `mv`；② `/opt/topems-backup` 与库在**同一个 vhdx**，只有这一份等于没有第二副本——所以脚本里强制 `cp` 到 `/mnt/c`；③ **每月至少做一次恢复演练**（这条无法自动化）：把最新 dump 恢复到临时库 `topems_verify`，核对 1271 表 / 724 账本，再 `dropdb`。没验证过恢复的备份等于没有备份。

3. **台账留档**：把 §4 两个 sha256、§7.5 七个数字、G1–G11 结果、备份文件名与大小、执行时间写进变更单。这台机器以后升级/排障都要拿这份基线对账。

4. **日志上限（已执行，2026-11-18）**：29 个服务的 journal 原本无上限，实测已占 **272.1 MB**，且逐日增长。落一个 drop-in 把上限钉住，再做一次清理：

```bash
mkdir -p /etc/systemd/journald.conf.d
cat > /etc/systemd/journald.conf.d/00-size.conf <<'EOF'
[Journal]
SystemMaxUse=200M
SystemMaxFileSize=50M
MaxRetentionSec=30day
EOF
systemctl restart systemd-journald
journalctl --vacuum-size=100M      # 本次实测 272.1M → 96M
journalctl --disk-usage
```
> 只跑一次 `vacuum` 是临时的，一周后长回原样——**必须有 `SystemMaxUse`** 才算收敛。另外 **WSL2 的 vhdx 不会自动缩**：在 WSL 里删掉 176 MB，Windows 的 E 盘并不会因此变小，只是空间在 vhdx 内部可复用。真要回收给 Windows，需关机后 `wsl --manage Ubuntu --set-sparse true` 或 `diskpart` 里 `compact`（前者需较新的 wsl.exe，且会带来一次全盘整理耗时）。

5. **制品不进 git（结论，已定）**：三个二进制件——离线包 338 MB、`stage` 542 KB、基线 dump 3.6 MB——**一律不提交到仓库**。原因：338 MB 的 tar 一旦入库会让克隆/拉取永久变慢且难以清除历史；**dump 里含 `admin` 的 bcrypt 哈希**，进仓库等于把凭据材料发给所有能 clone 的人；二进制也无法 review。
> 做法：仓库只提交 `SHA256SUMS`、`MANIFEST.txt`、本方案与脚本（合计几百 KB）；三个制品放共享盘/档案目录，靠 sha256 与 `MANIFEST` 对账。这样"哪台机器装的是哪个包"仍可追溯，仓库保持干净。

### 12.7 重启存活验证（**已做**：两次真实重启，结果见 §12.7.1）

这是 WSL 方案最脆弱的一环：Windows 重启后，systemd 能不能把 29 个服务带起来，取决于 WSL 是否被自动拉起、portproxy 是否指向新 IP。**不验这一条，等于不知道明天早上能不能用。**

已定稿：**① 为主（S4U + BootTrigger），② 仅作备用**（实测①已足够，故②未启用）：

| 保险 | 机制 | 生效条件 |
|---|---|---|
| ① 计划任务 | `TOPEMS-WSL-KeepAlive` 带 `BootTrigger`（延迟 30 s），与 `TOPEMS-PortProxy-Refresh` 的 `BootTrigger`（延迟 30 s）+ `LogonTrigger`（延迟 20 s）并行 | **本轮已查任务 XML：两个任务都是 `LogonType=S4U` + `RunLevel=HighestAvailable`**。S4U 的语义就是"无人登录也运行"，所以①**不依赖登录** |
| ② 自动登录 | Windows 自动登录 `admin`，落地后 `LogonTrigger` 照常生效 | **本轮决定不启用**：`AutoAdminLogon`、`DefaultUserName` 两个键当前都不存在（未启用），而①在 S4U+BootTrigger 组合下已覆盖同一场景。把 Windows 口令明文写进 Winlogon 是**新增风险、零收益**，除非下面"重启验证"实测证明①拉不起 WSL |

> 因此 §12.7 的验证重点从"双保险是否都生效"收窄为"**S4U 任务在 session 0 里能不能真的拉起 WSL**"——这一条只能靠一次真实重启来回答，实际结果见 §12.7.1（已验证通过）。

下面三条命令**仅在①实测失效时**才用（启用 ② 保险）：

```powershell
# 启用自动登录（② 保险）；口令会落进 Winlogon 注册表，仅本机管理员可读
ssh -i $key $t "reg add ""HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"" /v AutoAdminLogon /t REG_SZ /d 1 /f"
ssh -i $key $t "reg add ""HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"" /v DefaultUserName /t REG_SZ /d admin /f"
ssh -i $key $t "reg add ""HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"" /v DefaultPassword /t REG_SZ /d <ADMIN_PW> /f"
ssh -i $key $t "reg query ""HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"" /v AutoAdminLogon"
```

> 安全边界：自动登录等于"能碰到键盘的人就能进桌面"。缓解：机箱上锁 / BIOS 设开机口令 / 桌面不放敏感文件；所有生产数据在 WSL 内、靠服务访问。撤销：`AutoAdminLogon=0` 并删 `DefaultPassword`。

验证步骤：

```powershell
# 1) 先确认当前一切正常（G1–G11 已过）
# 2) 通知使用者后重启目标机
ssh -i $key $t "shutdown /r /t 0"

# 3) 等 4 分钟（不登录桌面、不用 RDP，只等），从 WS10 直接打 HTTPS
Start-Sleep -Seconds 240
Invoke-WebRequest -Uri "https://192.168.110.127/health" -NoProxy -TimeoutSec 20 -UseBasicParsing -SkipCertificateCheck | Select-Object StatusCode
```

| 结果 | 含义 | 处置 |
|---|---|---|
| 直接 200 | 双保险有效：WSL 被自动拉起，portproxy 已刷到新 IP | 记入台账，收工 |
| 超时/拒绝 | ① 的 `BootTrigger` 没生效（S4U 在 session 0 拉不起 WSL） | 查 `Get-WinEvent -LogName System -MaxEvents 20`；`schtasks /query /tn TOPEMS-WSL-KeepAlive` 看 Last Result；仍不行再启用 ② 自动登录 |
| 登录桌面后 200、之前不通 | AtStartup 路径在 session 0 里无效，只有 LogonTrigger 生效 | 启用 ② 自动登录并保留 `AtStartup` 兜底；再用 `schtasks /run /tn TOPEMS-WSL-KeepAlive` 验证 |
| 都不通 | portproxy 刷新任务未执行 | `schtasks /run /tn TOPEMS-PortProxy-Refresh`；`netsh interface portproxy show all` 看是否指新 IP |

#### 12.7.1 本次真实重启实测（2026-11-17，连做两次）

**第 1 次（19:12:26 重启）——暴露 9.7 那个必修项**

| 时点 | 观测 |
|---|---|
| 19:12:26 | `shutdown /r /t 0` 下发 |
| 19:14:41 | WSL **自动 boot**（`uptime -s`），说明 `TOPEMS-WSL-KeepAlive` 的 `BootTrigger`+S4U **在无人登录情况下真的拉起了发行版** |
| 19:15:31 | Windows `22` 可连、`443` open、`portproxy` 仍是两条并指向 `172.31.154.249`（**本次 IP 没变**）；但 `https/health` = **502** |
| 19:15–19:20 | 29/29 单元 `active`、`units_failed=0`，可 `127.0.0.1:8099/health` = **000**；`pg_stat_activity` = **106/100**、**97** 条在排队、其中 **90** 条无 `application_name`（BFF 模块池） |
| 19:20:07 | 仍 502 —— 判定为**连接池耗尽**（见 §9.7），不是冷启动慢 |
| 19:20:35 | `alter system set max_connections=300` + `systemctl restart postgresql` → `conn` 回落 **15**，`max_conn=300` |
| 19:22:46 | `systemctl restart topems-server` 后 BFF 绑上 8099（**2 分 10 秒**），`nginx3000` = **200**，`conn` = **52** |

**第 2 次（19:22:59 重启，参数已改）——干净重启通过**

| 时点 | 观测 |
|---|---|
| 19:24:54 | WSL 自动 boot |
| 19:25:37 | `ssh22=True`、`tcp443=True`、`portproxy` 正确、`health` 仍 502（冷启动中） |
| 19:25:48→19:28:21 | `conn/max_conn` 一路 `95/300 → 103/300 → 127/300`，**没有再排队**；19:28:21 `nginx3000` = **200**、`bff` = **200** |
| 重启后 | `units_active=29`、`units_failed=0`、`wsl_ip=172.31.154.249`、`uptime_since=19:24:54` |
| 门禁复跑 | G1–G8 `PASS=27 FAIL=0`、G9 `20 通过 / 0 失败`、G10 `NGINX_T_OK + UPSTREAM_OK + SMOKE 6/6`、G11 `200 / 301 / 3000 仅回环` |
| 跨机（WS10） | `https/health` **200**、`http/` **301**、`https/` **200 len=6333**、`portproxy` 两条无 3000 |

**结论**：

1. **① 保险单独就够**——S4U + `BootTrigger` 在没人登录的 session 0 里成功拉起 WSL 并带起 29 个服务；② 自动登录**确认不需要**，也就没有把 Windows 口令写进注册表。
2. **端口映射不用重刷**：WSL 每次 boot 拿到同一个 `172.31.154.249`（WSL2 会尽量复用上次的地址），`portproxy` 原样可用；`TOPEMS-PortProxy-Refresh` 仍留着兜"IP 变了"的情况。
3. **可用的时间预算是 3.5 分钟左右**：Windows 起来 ~2 min → WSL boot → BFF 逐个注册 29 模块 ~3 min。重启当天的第一口访问要等这么久，别当故障。
4. **`max_connections=300` 是重启存活的必要条件**，不是调优项。详见 §9.7。

### 12.8 门禁执行记录（2026-11-17 18:20–18:35，G1–G11 实跑结果）

| 门禁 | 实测输出 | 结论 |
|---|---|---|
| G1 系统 | `Ubuntu 26.04.1 LTS`、`PID1 = systemd`、`is-system-running = running` | PASS |
| G2 单元 | `topems.target = active` + `enabled`、29 个单元齐全且**全部 active** | PASS |
| G3 稳定性 | 20 秒窗口 `NRestarts` 合计 **0**，无高频重启单元 | PASS |
| G4 数据库 | 表 **1271**、账本 `724\|20261115142500`、RLS **1009**、`iam.users = 1`、参考数据 `26/1157/2155/452` | PASS |
| G5 端口 | `3000`、`8099`、`8000` 均监听 | PASS |
| G6 链路 | BFF `8099/health` = 200、core `8000/health` = 200、nginx `3000/` = 200、`3000/health` = 200 | PASS |
| G7 登录 | 用 §10 建的口令拿到 `access_token`，带 token `users/me` = 200 | PASS |
| G8 安装物 | `bin` 可执行 **31**、`index.html` 存在、前端 **2285** 个文件、env **29** 份 | PASS |
| G9 业务冒烟 | `smoke-prod.sh` 层1 A/B/C/D：**20 通过 / 0 失败，整体 PASS**（含 14 域 health 全 200、BI 两条 SQL 路由可达、插件 health 200） | PASS |
| G10 nginx 口径 | `NGINX_T_OK`（`nginx -t` 真跑）+ `UPSTREAM_OK`（`server_service → 127.0.0.1:8099`，无遗留 map）+ `SMOKE 6/6 200` → `结果: PASS`（`RELOAD_SKIP` 属预期：没传 `--target`，只做本地校验） | PASS |
| G11 TLS 入口 | `https://127.0.0.1/health` = **200**、`http://127.0.0.1/` = **301**、`ss -ltn` 显示 `0.0.0.0:80`/`0.0.0.0:443` 而 **3000 只在 `127.0.0.1`**、SAN 含 `IP Address:192.168.110.127` | PASS |
| G11 补充（2026-11-18 收敛后） | `http//health` 也从 `200` 变成 **301**（`Location: https://192.168.110.127/health`），`curl -L` 跟随到 200；80 上任意路径一律 301 | PASS |
| 汇总 | `PASS=27 FAIL=0`，`verify_rc=0` | **全绿** |

跨机侧（从 WS10，§11.7 已记）：`https/health` 200、`http/` 301、`https/` 200（6,333 B）、80/443 open、3000 closed。**G11 的跨机项与本地项都中**。

**§12.6 基线备份（已做）**：

| 项 | 值 |
|---|---|
| 文件 | 目标机 `/opt/topems-backup/topems-baseline-20261117.dump`（`600`，`pg_dump -Fc -Z6`）+ WS10 `deploy\topems-baseline-20261117.dump` |
| 大小 | **3,793,670 B**（3.6 MB —— 首装库只有 schema + 参考数据，`iam.users` 1 行，所以远小于离线包里的 322 MB） |
| sha256 | `e2fdfba98116cd5f001e245d9b0438b1a1a4668aebc66d8408e629a59f74b983`（**两侧一致**） |
| 定时备份 | **已做**（2026-11-18）：Windows 任务 `TOPEMS-DB-Backup`（S4U、每日 02:00），跑 `/opt/topems-pkg/tools/backup-db.sh`，日备留 7 份 + 月备留 12 份 + 第二副本落 `C:\ProgramData\topems\backups`；日志 `C:\ProgramData\topems\backup.log`。详见 §12.6 第 2 条 |

**§12.7 重启存活验证：已做（2026-11-17 19:12 与 19:22 连做两次，明细见 §12.7.1）**

- 第 1 次：S4U 任务自动拉起 WSL 成功，但 `max_connections=100` 被 29 服务 + BFF 29 个模块池打爆 → `health` 长期 502、BFF 卡在 8099 不 bind；
- 处置：`alter system set max_connections=300`（持久化）+ 重启 `topems-server`；
- 第 2 次：干净重启全自动恢复，`29/29` 单元、`units_failed=0`、`health` 200、`conn 127/300`，门禁 G1–G11 全部复跑通过，跨机 200/301/200（6,333 B）。
- 结论：**① 保险（S4U + BootTrigger）单独就够，② 自动登录确认不需要**（`AutoAdminLogon`/`DefaultUserName` 均未设置，也没有写口令进注册表）。

### 12.9 验收口径（技术验收当日闭环 / 业务验收延后交接）

| 层 | 谁做 | 做什么 | 判据 |
|---|---|---|---|
| **技术验收（当日必过）** | 部署人 | G1–G11、`smoke-prod.sh` 层1、跨机 HTTPS、首页渲染、证书 SAN | 全 PASS / 退出码 0；**没有"大致可用"这种结论** |
| **业务验收（延后）** | 业务方 | 登录后逐模块点验（见下表），数据由业务方导入 | 逐项签字；发现问题按 §13 分层回滚或走修正 |

业务验收清单（部署当天交给业务方，后续填完签回）：

| # | 项目 | 期望 | 结果 |
|---|---|---|---|
| 1 | 登录 `https://192.168.110.127` | 用 admin 登录成功，进入工作台 | — |
| 2 | 菜单与权限 | 左侧菜单齐全；`core_roles` 的 admin 权限生效（1156 条绑定） | — |
| 3 | 各业务域首页 | 财务 / 人力 / 采购 / 生产 / 质量 / 设备 等域首页可打开、不报 500 | — |
| 4 | 新增/编辑一条主数据 | 保存成功、刷新后仍在（验证写库链路） | — |
| 5 | 附件上传/下载 | 100 MB 内文件可传可下（验证 `client_max_body_size`） | — |
| 6 | 导出/报表 | 导出 Excel/PDF 不 502（长任务超时） | — |
| 7 | 移动端/H5 | 手机浏览器可打开并登录 | — |

> 层2 专项冒烟（财务凭证借贷平衡、工单下达、质量链事件、WS 推送）必须等业务数据导入后再跑，命令与前置条件见 §12.5 表格的层2 行与 `tools/smoke-prod.sh` 的 E/F/G/H 段。

### 12.10 交付清单（两个人工动作 + 两项确认，其余已自动化）

技术验收通过、机器跑起来之后，**交付前只剩两件事必须人做**——都是"时机依赖"的，做早了会打断验收，做晚了等于没做。清单如下，逐项打勾：

| # | 动作 | 命令 / 做法 | 判据 |
|---|---|---|---|
| 1 | 导入证书 | 把 `deploy\topems-ws04.crt` 交给使用者，双击 → 安装到**受信任的根证书颁发机构**（本机） | 浏览器打开 `https://192.168.110.127` 无证书告警 |
| 2 | 置强制改密 | `su postgres -c "psql -d topems -X -c \"update iam.users set must_change_password=true where username='admin'\""` | 使用者首登后提示改密；改完该字段自动落 `false`（§10.5） |
| 3 | 交接口令并签收 | 在 `/opt/topems-backup/交付签收单.txt` 填交付人/接收人/日期/临时口令编号 | 三方信息齐全，"接收人"栏有签字或邮件回复 |
| 4 | 交接后复核 | `bash tools/verify-deploy.sh …`（此时 G7 会因强制改密**预期失败**，属正常） | 改密完成后再跑一次，`PASS=27` |

> **顺序不能反**：先交出临时口令、再置 `true`，使用者才知道自己该改什么。反过来（先置 `true` 再回头找人要口令）会卡在"进不去也改不了"。
> 若交接周期还长、暂时不想置 `true`，就保持 `false`，但**第 3 项必须做**——口令躺在台账里无人认领，才是真正的风险。

签收单模板（脚本已写入目标机 `/opt/topems-backup/交付签收单.txt`）：

```
交付人：            接收人：            日期：
临时口令编号：ADMIN_PW（见 变更台账-口令.txt 末行，由接收人现场核对，本单不记明文）
已置 must_change_password=true： [ ] 是   [ ] 否（原因：                     ）
证书已导入受信任根：            [ ] 是   [ ] 否
交接后复核 verify-deploy：      PASS=___  FAIL=___   时间：__________
```


---

## 13. 回滚

首装没有"上一版"，回滚 = 分层退回到可交付状态或退回"未部署态"。

| 层 | 对象 | 命令 | 适用 |
|---|---|---|---|
| **L1** | 业务服务（最小中断） | `systemctl stop topems.target`（后端停，nginx 仍在，页面白屏但 443 仍可访问）<br>`systemctl stop nginx`（连入口一起停） | 门禁 FAIL 且 10 分钟定位不到 |
| **L2** | 前端 | 覆盖式重铺（只解 web 子树）：`rm -rf /opt/topems/web && tar -xzf /opt/topems-pkg/topems-wsl-offline-20261116.tar.gz -C / ./opt/topems/web && chown -R topems:topems /opt/topems/web`，再 `nginx -s reload` | 页面白屏/报错，后端 8099 正常 |
| **L3** | 数据库 | `systemctl stop topems.target` → `su postgres -c "psql -c 'DROP DATABASE IF EXISTS topems'"` → `su postgres -c "psql -c 'CREATE DATABASE topems OWNER topems'"` → 重跑 `load-db.sh`（三件制品在手，**必然可重建**） | 门禁 G4 数字不符 / 库层异常 |
| **L4** | 整机退回未部署态 | 停服 → `systemctl disable --now` 全部单元 → 删 `/etc/systemd/system/topems*` → `daemon-reload` → `rm -rf /opt/topems /opt/topems-pkg` → `DROP DATABASE topems` + `DROP ROLE topems, topems_app` → `apt-get purge` PG/Redis/nginx → Windows 侧删 portproxy/防火墙/计划任务 | 彻底放弃本次部署 |

**必须回滚、不要"再调调看"的红线：**

1. G4 数字对不上（表数/账本/策略任一偏差）→ L3，库不对一切白搭。
2. 29 个单元里 ≥3 个起不来或反复重启 → L1。
3. WSL Running、8099 已监听，但跨机 3000 仍不通 → 先查 §附录B 第 6 行，10 分钟未定位 → L1。

> 唯一不可逆的是库内容——但本方案里库是**从三件静态制品重建**的，所以"重灌"永远可行，这也是首装比升级风险低的原因。

---

## 14. 时间表与分工

| 时点 | 阶段 | 交付物 / 判据 | 责任 |
|---|---|---|---|
| T-1 d | 制品准备 | §4 两个 sha256 核对通过 | 部署人 |
| T+0 | P0–P2 前置 | §3 全部期望输出命中（尤其 `wsl --shutdown` 后 `vmIdleTimeout` 生效） | 部署人 |
| T+15 m | §5 传包 | `sha256sum -c` 11 项全 OK | 部署人 |
| T+25 m | §6 依赖 | 八包安装完成，`pg_lsclusters` `online`（实测下载仅需补 4 个包，实际 3–6 min，时间预留作缓冲） | 部署人 |
| T+35 m | §7 建库 | `RESULT db-load status=ok` + 7 行 PASS | 部署人 |
| T+45 m | §8 铺装起服（含 443 入口 + 自签证书） | 29 单元 active；80/443 监听、3000 仅回环；`nginx -t` ok | 部署人 |
| T+55 m | §9 四项修复 | `NRestarts=0`、`ReadWritePaths` 三段 | 部署人 |
| T+65 m | §10 建号 + §11 暴露 | 4 条核验全中；`portproxy show all` 正好 80/443 两条、无 3000 | 部署人 |
| T+75 m | §12 门禁 G1–G8 | `PASS=27 FAIL=0`、跨机 https 200、`http` 301、登录 token | 复核人 |
| T+85 m | §12.5 业务冒烟 G9/G10/G11 | `smoke-prod` 无 FAIL、`verify-nginx-prod` 退出码 0、G11 四项全中 | 复核人 |
| T+95 m | §12.6 备份 + 记录 | 基线 dump 已拉回 WS10；变更台账（制品 sha、库数字、门禁结果、口令台账、遗留项） | 复核人 |
| T+105 m | §12.7 重启存活（**必做**） | 重启后不登录桌面，跨机 `https://…/health` 仍 200 | 复核人 |

---

## 15. 风险登记与未验证项

### 15.1 风险

| # | 风险 | 影响 | 处置 |
|---|---|---|---|
| R1 | WSL 空闲回收 | 29 个服务全消失，表现为"局域网突然打不开" | §11.2 KeepAlive + `vmIdleTimeout=-1`，且巡检先看 `wsl -l -v` |
| R2 | WSL IP 变化 | portproxy 指向旧 IP，3000 不通 | `TOPEMS-PortProxy-Refresh` 任务（开机/登录后自动改指） |
| R3 | `topems-ai` 看门狗循环 | AI 功能不可用、门禁不放行 | §9.1 注释 `WatchdogSec`（P1，必做） |
| R4 | 参考数据 FK 装载中断 | 绑定只剩 564 → 登录后菜单/权限异常 | §7.2 规则 2，同一会话关触发；`load-db.sh` 内置 |
| R5 | 误用 `pg_restore --role` | 丢 26 条 RLS、缺列 | §7.2 规则 1；校验 `pg_policies=1009` |
| R6 | 密钥与开发环境同值 | 令牌可跨环境互签 | §8.4 轮换，29 份同值 |
| R7 | 22 口被 portproxy 劫持 | `wsl -d Ubuntu` 全部 command not found | §9.3：本次**不建** 22 规则 |
| R8 | Windows 侧提权不足 | portproxy/计划任务建不起来 | §11.3 路径 2（S4U 最高权限任务） |
| R9 | 远程 PowerShell 编码 | 中文乱码 / 引号吃掉 / 语法错 | Windows 侧一律 `-EncodedCommand`；Linux 侧脚本用 `tr -d '\r'` 去 CR 再跑 |
| R10 | `monitor.env` 差异 | 升级时被静默覆盖 | §9.4，升级前 `diff` |
| R11 | 库名不含 `_prod`，契约冒烟按 dev 处理 | 若误在目标机跑 mobile 契约冒烟，`prepare_data()` 会直写 `iam.users`/`hrm.employees` | §12.5.3：跑前必须 `TOPEMS_INSTANCE=prod`；首装建议不跑 |
| R12 | 监控 grafana 与入口同抢 3000 | 后加监控时 nginx 起不来或 grafana 起不来 | §11.5：grafana 改 3001 / web 改 8080 |
| R13 | `verify-nginx-prod.sh` 拿仓库生产 conf 当基线 | 报 `UPSTREAM_DIFF`（`ip_hash`/`keepalive` 文本不同），被误判成故障 | §12.5.2：`--repo-conf` 传同一份文件，只保留两项实质检查 |
| R14 | Windows 重启后无人登录，WSL 不被拉起 | 全站不可用，且看起来"昨晚还好好的" | §3.0 第 2 项 + §12.7 重启存活验证；脚本已给 KeepAlive 加 AtStartup 触发，但未实测 |
| R15 | `admin` 非内置 Administrator，远程令牌被 UAC 过滤 | `netsh`/`schtasks` 返回 exit=5，portproxy 建不起来 | **已实测排除**：在 Administrators 组且 `LocalAccountTokenFilterPolicy=0x1`；若仍报 exit=5，属命令写法问题（§3.0.1） |
| R16 | 目标机 IP 曾是 DHCP 且租期仅 30 分钟 | 地址被别的设备拿走 → 全站失联 | **已关闭**：网管已设保留（2026-11-17），地址固定 `192.168.110.127` |
| R17 | Windows 侧 PG 18 占着 5432 | Windows 的 `localhost:5432` 打到 Windows 库，排障误判"库是空的" | **已关闭**：Windows 版 PG 已于 11-17 卸载；纪律保留——库操作只在 WSL 内 |
| R18 | 3000 若被改回 `0.0.0.0:3000`，明文口子复活 | 局域网可绕过 TLS 直接走 3000，口令/token 明文传输 | §8.6 第 1 步的 sed 不可漏；G11 明确检查 `ss -ltn` 里 3000 必须是 `127.0.0.1` |
| R19 | 自签 TLS + 前端若有绝对 `http://` 地址 | 混合内容被浏览器拦（白屏或接口 403），表现为"登录转圈" | **已实测降级**（2026-11-18）：从 WS10 打 `https://192.168.110.127`，首页 200（6,333 B）、`/health` 200、登录链路 G7 通过，**未出现 Mixed Content**。因此不再作为待决项，只留作应急路径：真触发时**先改前端基址重打包**，A 案（明文 3000）只在无法改包时临时用（§11.5） |
| R20 | 自动登录把 admin 口令写进 Winlogon 注册表 | 能物理接触机器的人可直接进桌面；本地管理员可读该键 | 机箱上锁 / BIOS 开机口令；离职或转手前执行 `AutoAdminLogon=0` 并删 `DefaultPassword`（§12.7） |

### 15.2 仍未验证（如实说明，不作为承诺）

| # | 项 | 状态 |
|---|---|---|
| U1 | **真实部署未执行** | 本方案只做到"目标机只读探测 + 本机库重建演练"；所有步骤均为首次在目标机落地 |
| U2 | 目标机 `pg_restore` 是否 100% 无 warning | 本机同为 Ubuntu 26.04 + PG 18.6 演练通过；版本一致，风险低但未在目标机复现 |
| U3 | 目标机 apt 下载速度 | **已实测**：691 kB/5 s、6 MB/7 s（143–861 kB/s）；镜像已预缓存 584 个 deb / 300 MB，只需补 4 个包。§6 预计 3–6 min |
| U4 | ai 修复后的实际稳定性 | v1 在旧部署上验过"注释 WatchdogSec 后 45 秒稳定"；本次将在门禁 G3 上验证 |
| U5 | 前端 2285 文件与后端接口版本匹配 | 制品同批（11-16 12:59），但页面功能未逐页点检 |
| U6 | 22 口/防火墙的提权路径 | 上一轮实测"经 ssh 执行 netsh 成功"，本轮未再复测；已备 S4U 兜底 |
| U7 | `web_contract_smoke.py` 实际能否在目标栈上全通 | 它用固定 `sub=TEST_UID` + `username=test_admin` 自签 token；BFF 是否校验该用户存在未在本机验证过。macOS 生产跑通过，但那是 `topems_prod` + 既有用户表 |
| U8 | G9 层1B 的 14 域健康是否首装就全 200 | 健康端点通常不查业务数据，按设计应全 200；本次未在目标机复现 |
| U9 | 重启后 WSL 能否被 AtStartup 自动拉起 | 计划任务的 AtStartup 在 session 0 里跑 `wsl.exe` 是否可行，本轮未实测；只能在 §12.7 现场验 |
| U10 | 目标机 `admin` 的远程令牌是否完整 | 已实测**排除** UAC 过滤（在 Administrators 组、`LocalAccountTokenFilterPolicy=0x1`）；上一轮 `netsh exit=5` 的根因仍在命令写法/会话层面，未复现 |
| U11 | 前端 2285 个文件在 HTTPS 下是否无混合内容 | **已初验通过**（2026-11-18）：首页/health/登录三项在 https 下均正常，Console 无 Mixed Content。完整结论仍需在前端主要业务页走一遍（登录后的菜单、报表页各点一处），属"未逐页审"的残余 |
| U12 | 自签证书在客户端浏览器/移动端的表现 | 未在真实客户端上点过；已知 Chrome 会告警一次，导入根证书后消除（§11.6） |

---

## 附录 A｜命令速查

```powershell
# ── WS10（PowerShell）──
$key = "$env:USERPROFILE\.ssh\id_ed25519_topems"; $t = "admin@192.168.110.127"

# 进 Ubuntu root
ssh -i $key $t "wsl -d Ubuntu -u root"

# 单条远端 Ubuntu 命令
ssh -i $key $t "wsl -d Ubuntu -u root -- bash -lc '<命令>'"

# 传文件
scp -i $key "<本地路径>" "$($t):C:/topems-pkg/"

# 远端 PowerShell 长命令（避开引号/编码）
$b64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes((Get-Content -Raw <ps1>)))
ssh -i $key $t "powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand $b64"
```

```bash
# ── 目标机 Ubuntu（root）──
systemctl start topems.target; systemctl stop topems.target
systemctl list-units 'topems*.service' --all --no-legend | awk '{print $1,$3,$4}'
systemctl show -p NRestarts --value topems-ai.service
journalctl -u topems-server -n 50 --no-pager
ss -ltn | grep -E ':(80|443|3000|8000|8099|5432|6379)'
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8099/api/server/health
curl -sk -o /dev/null -w '%{http_code}\n' https://127.0.0.1/health
bash /opt/topems-pkg/tools/verify-deploy.sh --user admin --pass '<口令>'
```

## 附录 B｜故障排查表

| 现象 | 首查 | 处置 |
|---|---|---|
| 单元 `failed` 且日志 `status=217/USER` | `id topems` | 用户/组没建 → §8.1 |
| 单元 `Failed to set up mount namespacing: … No such file or directory`、`status=226/NAMESPACE`、每 5 秒重启 | `ReadWritePaths` 里列的路径是否存在 | 建目录 + `chown topems` + `restart`（本轮实测就是 `/opt/topems/offline_tiles`）→ §9.5 |
| 全部服务 `active`，但一断 ssh 就"全没了"，再看又都好了 | `journalctl` 是否有 `Stopped target multi-user.target`；断开会话 3 分钟再连 | 发行版被回收，不是服务崩溃 → `TOPEMS-WSL-KeepAlive`（§9.6、§11.2） |
| 改了 unit 却不生效（`grep` 显示已改、服务行为照旧） | 是否 `daemon-reload`；文件是否 CRLF 让 `sed $` 锚点失效 | `systemctl daemon-reload`；sed 带 `\r`（§8.5、§9.2） |
| `nginx` 已 `active` 但 443 不通 / 3000 仍 `0.0.0.0` | `ss -ltn` 三项实际状态 | `enable --now` 不重载、`reload` 不换 3000 绑定 → `systemctl restart nginx`（§8.6） |
| 单元 `failed` 且 `WorkingDirectory` 报错 | `ls /opt/topems/svc/<svc>` | 目录没建 → §8.1 |
| 单元 `failed` 且 `EnvironmentFile not found` | `ls /opt/topems/config/*.env` | 解包不完整或路径不对 → §8.2 |
| 服务起来但连不上库（`connection refused/密码错`） | `pg_lsclusters`、env 里 `DATABASE_URL` | PG 未起 / 角色口令与 env 不一致 → §6、§7.3 |
| `pg_restore` 报 `role "topems_app" does not exist` | `psql -tAc "select rolname from pg_roles where rolname like 'topems%'"` | 角色未建 → §7.4 第 0 步 |
| 参考数据装载报外键错（`core_role_permissions_permission_id_fkey`） | 是否同会话 SET | 按 §7.2 规则 2 重装 |
| `nginx -t` 报 3000 冲突 | `grep -rn "listen 3000" /etc/nginx/` | 停掉冲突 server 块 |
| 本机 200、跨机不通 | `netsh interface portproxy show all` | portproxy 指向旧 WSL IP → 跑 `windows-expose.ps1` |
| ssh 里执行 `netsh`/`schtasks` 报 `拒绝访问`（但 `whoami` 显示 High + Administrators） | 是否用 PowerShell 直接 `& netsh` | 改 `cmd /c "netsh …"`；或交给最高权限计划任务跑（§11.3.1） |
| portproxy 指向主机名（如 `WS04`）而不是 `172.31.x.x` | 取 IP 的命令是否带引号 | `bash -lc "hostname -I"`（漏引号会只剩 `hostname`），改完 `show all` 复核 |
| `scp` 毫无反应、连目标文件都不创建，像"卡住" | 目标串是否重复了 `admin@`（`"admin@$t:..."` 而 `$t` 本身已含 `admin@`） | 加 `-v` 看最后一行；`Permission denied (publickey…)` 就是它。正确写法 `"$($t):C:/path"` |
| 多次 `ssh`/`scp` 调用都"挂住"，新连接也慢 | 本地是否堆了一批僵尸 `ssh.exe`/`scp.exe` | `Get-Process ssh,scp \| Select Id,StartTime`，把几分钟前那批 `Stop-Process -Id … -Force` 再重试 |
| 重启后 `443` 通、`29/29 active`，但 `health` 一直 502、`8099` 不 listen、BFF 日志 `pool timed out` | `pg_stat_activity` 是否顶到 `max_connections` | `alter system set max_connections=300` + 重启 PG + 重启 `topems-server`（§9.7） |
| `http://ip/` 是 301，但 `http://ip/health` 返回 200 | 80 段里 `location = /health` 是否写在 `return 301` 前 | 删掉该 location（只留 `return 301`），`nginx -t && reload`（§11.5） |
| 局域网突然全不通、WSL `Stopped` | `wsl -l -v`、`schtasks /query /tn TOPEMS-WSL-KeepAlive` | KeepAlive 任务没跑 → §11.2 |
| `wsl -d Ubuntu` 报 `command not found` | `netsh ... show all` 是否有 22 规则 | 删 22 规则（§9.3），恢复 Windows sshd 为唯一入口 |
| 远端 `.ps1` 报"字符串缺少终止符"/中文乱码 | 文件是否无 BOM 且含中文 | 改 ASCII，或存 UTF-8 **带 BOM**，或 `-EncodedCommand` |
| 远端 `bash` 报 `$'\r': command not found` | 脚本是否 CRLF | `tr -d '\r' < x.sh > /tmp/x.sh && bash /tmp/x.sh` |
| 登录 401/令牌立刻失效 | `date`、`timedatectl`、29 份 `JWT_SECRET` 是否同值 | 校时 / 统一密钥 → §3 P5、§8.4 |
| `smoke-prod.sh` 报 `jq: command not found` | `dpkg -l jq` | 补装 `jq` → §6.1（脚本用 jq 解析 token） |
| `smoke-prod.sh` 层1B 半数域 502、`ss` 有 8099 | `systemctl status topems-<域>` | 单域未起：`journalctl -u topems-<域> -n 50`，按附录 B 前四行逐条排 |
| 日志把磁盘吃掉（`journalctl --disk-usage` 数百 MB 且只增不减） | 是否只做过一次 `vacuum`、没设上限 | 落 `/etc/systemd/journald.conf.d/00-size.conf` 的 `SystemMaxUse=200M` 再 `restart systemd-journald`（§12.6 第 4 条） |
| 在 WSL 里删了上百 MB，Windows 磁盘可用空间没变 | WSL2 vhdx 不会自动缩 | 关机后 `wsl --manage Ubuntu --set-sparse true` 或 `diskpart compact`（§12.6 第 4 条） |
| 运维账号能登录但所有页面/接口 403，提示"首次登录须先修改初始密码" | `must_change_password=true` | 属预期行为：改密即解；验收期不要置 `true`，否则 G7 失败（§10.5） |
| `verify-nginx-prod.sh` 报 `UPSTREAM_DIFF` | `--repo-conf` 传了什么 | 传同一份 conf（§12.5.2）；拿仓库 TLS 版当基线必报此项，属预期 |
| `verify-nginx-prod.sh` 报 `NGINX_T_SKIP_WARN` | 是否真在 Linux 上跑 | 在 macOS 才会 skip；WSL 里出现说明跑错机器 |
| `pg_dump` 产物 0 字节或异常小 | 是否 `-Fc`、库名是否为 `topems` | `pg_dump -Fc -d topems`；空业务库压缩后约 10–20 MB（库本体约 65–80 MB），若只有几百 KB 说明连错库 |
| `nginx -t` 报 `duplicate upstream "server_service"` / `unknown directive "use"` | `ls /etc/nginx/conf.d/` 里是否混进了仓库 TLS 版 conf | 只保留 `topems-local.conf` + `topems-tls.conf`，删掉其它 topems 相关 conf |
| `nginx -t` 报 `duplicate listen 80 default server` | `/etc/nginx/sites-enabled/default` 是否还在 | `rm -f /etc/nginx/sites-enabled/default` 后重跑 `nginx -t` |
| 浏览器报 `NET::ERR_CERT_AUTHORITY_INVALID` | 是否自签证书 | 属预期：点"继续前往"或导入 `topems.crt` 到受信任根（§11.6） |
| 浏览器报 `ERR_TOO_MANY_REDIRECTS` | `topems-tls.conf` 的 80 段是否也写了 `return 301` 到自身，或 `X-Forwarded-Proto` 丢失 | 确认 80 段只 `return 301 https://$host$request_uri`；443 段必须有 `X-Forwarded-Proto https` |
| 页面能开、接口报 `Mixed Content` | 前端是否写死了 `http://<ip>:3000` | DevTools → Console 查具体 URL；临时回退 A 案（§11.5），或改前端基址重新打包 |
| `curl https://127.0.0.1/health` 报 `SSL_ERROR` | 证书文件权限/路径 | `chmod 600 /etc/nginx/ssl/topems.key`；`nginx -t` 会指出具体行 |
| 重启后浏览器能开、但登录 502 | 服务未起（8099 未监听） | `systemctl status topems-server`；`journalctl -u topems-server -n 50` |

## 附录 C｜目标机文件清单（部署完成后应在位）

| 路径 | 期望 |
|---|---|
| `/opt/topems/bin/` | 30 个 `<svc>-service`，`0755`，属主 `topems` |
| `/opt/topems/config/` | 29 份 `.env` + 3 个模板/监控文件，目录 `0700` |
| `/opt/topems/web/` | 2285 文件，含 `index.html`、`assets/`、`offline_tiles/` |
| `/opt/topems/svc/` | 29 个空目录（unit 的 WorkingDirectory） |
| `/opt/topems/logs`、`/opt/topems/data` | 存在且 `topems` 可写 |
| `/opt/topems/bin/ai-docs`、`/opt/topems/offline_tiles` | 存在且 `topems` 可写（unit 白名单里写死，缺一个对应服务就 `226/NAMESPACE`） |
| `/opt/topems-pkg/` | 主包 + stage 制品（留档，可删） |
| `/etc/systemd/system/topems*.service` | 29 个 + `topems.target` |
| `/etc/nginx/conf.d/topems-local.conf` | 一个文件，`listen 127.0.0.1:3000`（回环） |
| `/etc/nginx/conf.d/topems-tls.conf` | 公网入口：80 跳转 + 443 TLS |
| `/etc/nginx/ssl/topems.crt`、`topems.key` | 自签证书（SAN 含 `192.168.110.127`），key `0600` |
| 库 `topems` | 1271 表 / 724 账本 / 1009 RLS / 1 个 admin 用户 |

## 附录 D｜与 v1.0 的差异总结

| 维度 | v1.0 | v2.0（本方案） |
|---|---|---|
| 适用前提 | 已有部署在跑 | 目标机已清空 |
| 数据库制品来源 | 旧机 dump（已删） | 本机开发库新导出（含演练记录） |
| 安装方式 | `deploy-local-from-pkg.sh` + 重打包 | 离线包整树落盘 + 目录骨架 |
| 建管理员 | `topems-admin-pass`（预编译，已随清空丢失） | `python3-bcrypt`（目标机已预装） |
| 22 端口处置 | 建议删除既有规则 | 当前无规则，明确"不要建" |
| 门禁 | 引用旧部署实测 | 引用同一脚本，给出本次首装的预期结果 |
| 已实测范围 | 旧部署全链路 | 目标机只读基线 + 本机库重建演练（U1 明示未执行真实部署） |

## 附录 E｜与 macOS 生产部署文档（`docs/deploy/macos-deployment.md`）的差异比对

macOS 生产机 xingzhai（2026-10-26 上线）走的是"方案 B：原生 macOS + brew + launchd"。它不是 WSL 的模板，但**它的验收层和运维口径比本方案原有的 G1–G8 更完整**，本次已按可复用性逐项吸收或明确排除。

### E.1 平台形态差异（不可照搬的部分）

| 维度 | macOS（xingzhai） | 本方案（WS04 / WSL2） | 结论 |
|---|---|---|---|
| 进程托管 | launchd：`com.topems.server`、`com.topems.nginx`（`KeepAlive=true`、`RunAtLoad=true`），plist 在 `~/Library/LaunchAgents` | systemd：29 个 `topems-*.service` + `topems.target`（`Requires=` 全拉） | 互不通用；本方案用 `WorkingDirectory/EnvironmentFile/ProtectSystem` 三件套，等价于 plist 的环境注入 |
| 常驻保活 | 靠 launchd `KeepAlive` | 靠 `.wslconfig vmIdleTimeout=-1` + Windows 计划任务 KeepAlive（WSL 本身不保活） | **WSL 多一层风险**：进程管理器活着，WSL 也可能被回收（R1） |
| 对外端口 | 80 → 301 → 443，TLS 证书 | **已对齐**：80 → 301 → 443（自签），3000 仅回环；差异只剩证书来源（自签 vs 企业 CA） | 见 §11.5（已定 B 案） |
| nginx | brew nginx，conf 剥离 `use epoll`/`www-data`/brotli，80/443 直连 `127.0.0.1:8099`，无 upstream 块 | apt nginx 1.28.3，`topems-local.conf` 有 `upstream server_service { ip_hash; server 127.0.0.1:8099 }` + `listen 3000` | 本方案是 Linux 原生 conf，**不需要** macOS 那套剥离；照抄 macOS drill conf 反而会丢 upstream |
| 数据库 | Homebrew PostgreSQL（版本在文档内自相矛盾：§3 写 `postgresql@16`、go-live-checklist 写 17.11）；生产库 `topems_prod` 与开发库隔离 | apt PostgreSQL 18.6；库名 `topems` | 版本以本方案实测 18.6 为准；库名差异带来 R11 |
| 构建位置 | 生产机上 `cargo build`（macOS 文档 §2.3/§3 第 2 步） | **生产机不编译**，只吃预制 ELF 包 | 本方案更严；这也是 §1.5 第 7 条 `install.sh` 不可用的原因 |
| 用户/权限 | 本机用户 `xingzhai` | 专用 `topems` 系统用户 + `ProtectSystem=strict` | 本方案权限模型比 macOS 强，但多两个必踩的坑（`WorkingDirectory` 与 `ReadWritePaths`） |

### E.2 被本方案吸收的四件事（本次已落进正文）

| 吸收点 | macOS 原文位置 | 本方案落点 |
|---|---|---|
| 业务冒烟 `smoke-prod.sh` 层1（A/B/C/D）+ 层2 人工清单（E/F/G/H） | macOS §2.6 | **§12.5 / G9**，脚本随 stage 包；层2 明示"首装无业务数据，不做门禁" |
| nginx 口径复核 `verify-nginx-prod.sh`（`nginx -t` + upstream→8099 + 无遗留 map + 域冒烟） | macOS §2.6 第 2 条 | **§12.5 / G10**，并修正 macOS 上"跳过 nginx -t"的宽松：WSL 是 Linux，这条真跑 |
| 备份保留 ≥7 天 + 更新/回滚成对 | §4 运维要点 | **§12.6**（基线备份 + Windows 任务日备 7 份/月备 12 份）、§13 L1–L4 |
| 迁移校验口径 `0 errors / 0 checksum errors` | macOS §2.5 | §12.5.4：`validate.sh` 依赖仓库文件，目标机不跑；G4 用 724/`20261115142500` 等价把住 |

### E.3 被明确排除的三件事（理由）

| 排除项 | 理由 |
|---|---|
| 契约冒烟 `web_contract_smoke.py` | 从 `apps/web/src/api/**/*.ts` 提取契约，目标机无仓库；且其 prod 拒绝层按 `*_prod` 库名识别，本机库名 `topems` 会漏判成 dev（R11）。要跑只能在 WS10 侧 + 五项授权 + `WEB_SMOKE_ALLOW_REMOTE=1` |
| `migration/validate.sh` | 需要 `database/migrations`（756 文件）与 `checksums.txt`；目标机没有。且跑出来必报 32 条 warn（历史被取代项），徒增误判 |
| `install.sh / update.sh / rollback.sh` | 三者都以 `target/release` 与 `apps/web/dist` 为取件源；本机这两个目录没有 Linux 产物（只有 28 个 Windows `.exe`）。升级通道应改用 `scripts/deploy-wsl2.sh`（部署机编译、生产机只接包），见 `docs/deploy-wsl2-remote-from-windows.md` |

### E.4 两份既有文档之间的关系

| 文档 | 场景 | 与本方案的关系 |
|---|---|---|
| `docs/deploy/macos-deployment.md` | macOS 生产（xingzhai），方案 A Linux VM / 方案 B launchd | 验收层与运维口径的来源；平台步骤不适用 |
| `docs/deploy-wsl2-remote-from-windows.md` | 另一台 WSL2 生产机（`WIN-4C5NJEE7NLV`，4 核 11G，慢链路） | **同型异构**：那台的 SSH 11 秒、上传 52 KB/s、`/root/topems` 源码部署、`--upload-mode manual`；本机是千兆直连 + 预制包，故本方案不需要那些降级开关。**可复用的是它的两个坑**：① 手工进程与 systemd 单元抢 8099 造成 crash-loop（本方案 §3 P6 先查端口为空）；② 迁移台账漂移的"补登 24 条"处置法（§12.5.3） |
| 本方案 | WS04 整机首装 | 只覆盖"从零到可登录"，不覆盖日常发版 |

### E.5 一句话结论

macOS 文档的价值不在"怎么部署"，而在**"部署完怎么算通过"**：它把验收从"服务 active"提到"业务域路由 + nginx 口径 + 备份留档"。这三条本次已补进 §12.5/§12.6；同时把入口形态也拉齐到它那套 80 → 301 → 443（§11.5 定 B 案，自签证书），平台相关的 launchd、brew、`www-data`、证书路径一概没有照搬。差异只剩一处：证书来源（自签 vs 企业 CA），换企业证书时只替换两个文件，端口与 portproxy 不动。

---

## 附录 F｜部署脚本与文件清单（按机器分区，含大小与去向）

> "进 git" 一列是 2026-11-18 定的口径：**仓库只收文本与校验清单，二进制制品与含凭据的文件一律不进**（§12.6 第 5 条）。

### F.1 部署机 WS10（`C:\tywork\topems0929\topems`）

| 文件 | 大小 | 用途 | 进 git |
|---|---|---|---|
| `deploy/topems-wsl-offline-20261116.tar.gz` | 338,552,118 B | 主包：29 个服务二进制 + 前端 2285 文件 + 29 份 env 模板 + unit + nginx | 否 |
| `deploy/stage-20261117.tar.gz` | 541,948 B | 制品包：校验清单 + 验收脚本 + 库快照 | 否 |
| `deploy/stage-20261117/MANIFEST.txt` | 4,937 B | 制品清单（含主包 sha256、演练结论） | **是** |
| `deploy/stage-20261117/SHA256SUMS.txt` | 979 B | 11 条校验和，目标机 `sha256sum -c` 用 | **是** |
| `deploy/stage-20261117/db/topems-schema.dump` | 3,105,349 B | 结构快照（1271 表 / 1009 RLS） | 否 |
| `deploy/stage-20261117/db/topems-ledger.dump` | 63,608 B | 迁移账本 724 条 | 否 |
| `deploy/stage-20261117/db/topems-refdata.sql.gz` | 147,015 B | 参考数据 26/1157/2257/452 | 否 |
| `deploy/stage-20261117/scripts/load-db.sh` | 6,296 B | 一键建库+恢复+核对（§7.3） | **是** |
| `deploy/stage-20261117/scripts/rehearsal-local.sh` | 2,106 B | 本机演练（留档，目标机不跑） | **是** |
| `deploy/stage-20261117/tools/verify-deploy.sh` | 8,029 B | 门禁 G1–G8（27 项） | **是** |
| `deploy/stage-20261117/tools/verify-nginx-prod.sh` | 5,360 B | 门禁 G10（nginx 口径） | **是** |
| `deploy/stage-20261117/tools/smoke-prod.sh` | 8,590 B | 门禁 G9（业务冒烟 20 项） | **是** |
| `deploy/stage-20261117/nginx/topems-tls.conf` | 3,181 B | 80→301 / 443 TLS 入口模板（**包内是旧版**，落盘后按 §8.6 第 4 步删明文例外） | **是** |
| `deploy/stage-20261117/windows/windows-expose.ps1` | 5,986 B | portproxy + 防火墙 + 两个常驻任务（§11.2） | **是** |
| `deploy/stage-20261117/windows/.wslconfig` | 49 B | `vmIdleTimeout=-1`（§3 P2） | **是** |
| `deploy/win-helpers/fix-expose.cmd` | 1,087 B | 提权修复的一次性入口（§11.3） | **是** |
| `deploy/win-helpers/run-expose-once.ps1` | 1,001 B | 以最高权限跑暴露脚本 | **是** |
| `deploy/win-helpers/run-fix-once.ps1` | 743 B | 以最高权限跑 `fix-expose.cmd` | **是** |
| `deploy/win-helpers/refresh-portproxy.ps1` | 1,466 B | portproxy 刷新（改版；**目标机现役仍是 597 B 原版**） | **是** |
| `deploy/win-helpers/probe-refresh.ps1` | 282 B | 探测刷新任务是否生效 | **是** |
| `deploy/topems-ws04.crt` | 1,241 B | 自签公钥证书（交付给使用者导入） | **是** |
| `deploy/topems-baseline-20261117.dump` | 3,793,670 B | 基线备份（**含 admin bcrypt 哈希**） | 否 |
| `TOPEMS-SSH部署方案-整机首装-20261117.md` | 本文件 | 方案正文 | **是** |

### F.2 目标机 Windows 侧（WS04）

| 路径 | 大小 | 用途 |
|---|---|---|
| `C:\topems-pkg\topems-wsl-offline-20261116.tar.gz` | 338.6 MB | 主包落地副本（§5.3） |
| `C:\topems-pkg\stage-20261117.tar.gz` | 542 KB | 制品包落地副本（§5.2） |
| `C:\topems-pkg\windows-expose.ps1` | 5,986 B | 暴露脚本副本 |
| `C:\topems-pkg\topems.crt` | 1,241 B | 证书副本 |
| `C:\topems-pkg\fix-expose.cmd` | 1,087 B | 提权入口副本 |
| `C:\ProgramData\topems\refresh-portproxy.ps1` | 597 B | **现役**刷新脚本（`TOPEMS-PortProxy-Refresh` 调它） |
| `C:\ProgramData\topems\backup-db.ps1` | 444 B | 每日备份包装：调 WSL 跑 `backup-db.sh`，写日志、按退出码报成败 |
| `C:\ProgramData\topems\backup.log` | 追加 | 备份日志（命中 `backup_ok=` 才算成功） |
| `C:\ProgramData\topems\backups\*.dump` | 3.79 MB/份 | 备份第二副本（与库不同盘） |
| `C:\Users\admin\.wslconfig` | 49 B | `[wsl2] localhostForwarding=true` / `vmIdleTimeout=-1` |
| 计划任务 `TOPEMS-WSL-KeepAlive` | — | S4U / Highest / BootTrigger+30s + LogonTrigger（常驻 `sleep 300` 保活 WSL） |
| 计划任务 `TOPEMS-PortProxy-Refresh` | — | S4U / Highest / LogonTrigger+20s + BootTrigger+30s（刷 portproxy 到新 WSL IP） |
| 计划任务 `TOPEMS-DB-Backup` | — | S4U / Highest / 每日 02:00 / StartWhenAvailable（每日备份） |
| 防火墙规则 `TOPEMS-WSL-80` / `TOPEMS-WSL-443` | — | Inbound TCP Allow；**无 3000 规则** |
| portproxy `0.0.0.0:80` / `0.0.0.0:443` | — | 指向 WSL IP；**无 3000** |

### F.3 目标机 WSL（Ubuntu 26.04，root）

| 路径 | 内容 |
|---|---|
| `/opt/topems-pkg/` | 解包后的 stage（`MANIFEST.txt`、`SHA256SUMS.txt`、`db/`、`scripts/`、`tools/`、`nginx/`、`windows/`）+ 两个 tar.gz |
| `/opt/topems-pkg/tools/verify-deploy.sh` | 门禁 G1–G8（随 stage 包） |
| `/opt/topems-pkg/tools/verify-nginx-prod.sh` | 门禁 G10 |
| `/opt/topems-pkg/tools/smoke-prod.sh` | 门禁 G9 |
| `/opt/topems-pkg/tools/backup-db.sh` | **本轮新增**：pg_dump → `/tmp` → `mv` 到备份目录 → TOC 自检 → 7 日备/12 月备 → 复制到 `/mnt/c`（§12.6 第 2 条） |
| `/opt/topems-pkg/tools/show-admin-pw.sh` | **本轮新增**：只打印台账最后一条 `ADMIN_PW`（`700`，免去手写管道引号） |
| `/opt/topems/{bin,config,web,svc,logs,data,offline_tiles,bin/ai-docs}` | `bin` 31 个可执行、`config` 29 份 env、`web` 2285 文件、`svc` 29、日志与数据目录 |
| `/etc/systemd/system/topems-*.service`（29 个）+ `topems.target` | **CRLF 行尾**，任何 `sed` 必须带 `\r` |
| `/etc/nginx/conf.d/topems-local.conf` | `listen 127.0.0.1:3000`（回环） |
| `/etc/nginx/conf.d/topems-tls.conf` | 80 段只有 `return 301`；443 TLSv1.2/1.3、`ssl_session_tickets off` |
| `/etc/nginx/conf.d/topems-tls.conf.bak-20261118` | 删明文例外前的备份 |
| `/etc/nginx/ssl/topems.crt` / `topems.key` | 644 公钥 / 600 私钥（SAN：`IP 192.168.110.127`、`DNS topems.local`） |
| `/etc/systemd/journald.conf.d/00-size.conf` | `SystemMaxUse=200M` / `SystemMaxFileSize=50M` / `MaxRetentionSec=30day` |
| `/opt/topems-backup/变更台账-口令.txt` | `300`，8 行：`DB_PASS`、`JWT_SECRET`、`JWT_REFRESH_SECRET`、两条 `ADMIN_PW`（**末行为现用值**）+ 注释 |
| `/opt/topems-backup/交付签收单.txt` | `600`，交付人/接收人/日期/是否置 `must_change_password`/证书导入/复核结果 |
| `/opt/topems-backup/topems-baseline-20261117.dump` | `600`，基线备份（3,793,670 B） |
| `/opt/topems-backup/topems-20261118-*.dump` + `monthly/topems-202611.dump` | 日备与月备（任务产物） |
| `/opt/topems-backup/config-before-unpack-163717/` | 解包前备份的 29 份已换口令 env |
| `/root/adminhash.txt` | `600`，admin 的 bcrypt 哈希（建号用，可删） |
| `/tmp/*.sh`（`b1..b6`、`j1..j7`、`r0..r9` 等） | 执行时的临时脚本体，`/tmp` 是 tmpfs，重启即清，无需手动删 |

### F.4 执行过程中的脚本模式（不在清单里逐个列）

本轮没有在目标机留下几十个"步骤脚本"，用的是一种统一的传递方式，复现时照这个模式写即可：

1. **多行 bash**：本地生成文本 → UTF-8 Base64（`-replace '=',''` 去 padding）→ `ssh … bash -lc 'echo <b64> | base64 -d > /tmp/x.sh; bash /tmp/x.sh'`；
2. **多行 PowerShell**：`[Text.Encoding]::Unicode.GetBytes($script)` → `ssh … powershell -EncodedCommand <b64>`；
3. **Windows 侧交互**（`netsh`/`schtasks`/`dir`）：一律 `cmd /c "…"`，不经 PowerShell 直调；
4. **禁止**：在 PowerShell 双引号里嵌套 `grep -E`、`awk '{print $3}'` 这类带引号/反斜杠的表达式——本轮多次被吞（§附录 B 有记录）。

## 附录 G｜增量更新（发版）流程（2026-11-22 补，实测版）

> 本文 §1–§15 覆盖"从零到可登录"的首装。日常发版（已有现役位、只换代码与库）走本附录。完整证据链见 `TOPEMS-增量更新-20261120.md`；本节只给可直接照做的顺序与红线。

### G.1 发版七步

| 步 | 动作 | 关键命令 / 校验 |
|---|---|---|
| 1 打包 | 构建机产出离线包 + `MANIFEST.txt` | 记 sha256、`binaries/web_files/env_files/units` 四项计数 |
| 2 传包 | 构建机 → Windows `C:\topems-pkg\upload\` → WSL `/opt/topems-update/<日期>/` | 传完两端 `sha256sum` 比对，不一致不往下走 |
| 3 比对 | 与现役逐维比对：bin 名单、`config/*.env` **键集合**、unit diff、nginx diff | env 键集合一致则**只换二进制不换 env**（保留轮换口令 / `JWT_SECRET` / `DATABASE_URL`） |
| 4 备库 | `pg_dump -Fc` + 旧 bin/web/unit 打包 | 落到 `/opt/topems-backup/<日期>-proupdate/` |
| 5 停服 | **逐单元**停：`for u in topems-*.service; do systemctl stop $u; done`，再 `systemctl is-active` 校验全 0 | **不要用 `systemctl stop topems.target`**：`Requires=` 只传播启动，不停服务，随后 `cp` 会 `Text file busy` |
| 6 替换 | 覆盖 `bin`（保留 `ai-docs` 目录）/ `web` / 30 个 unit → `daemon-reload` / `topems-local.conf` → `nginx -t` → `reload` | 覆盖前把旧 `web`、旧 conf 备份成 `web-old`、`*.old` |
| 7 起服+收口 | `systemctl start topems.target`；库改名切换；属主/授权/成员关系收口；门禁+冒烟 | 见 G.2、G.3 |

### G.2 换库时的三条收口（漏一条就 500 或 400）

1. **schema 属主**：从基线灌入的新库，schema 属主是 `postgres`，应用角色无 USAGE → 登录报 `permission denied for schema iam|finance|core`。收口：`ALTER SCHEMA <s> OWNER TO topems`（62 个非系统 schema，含 `public`）。
2. **对象属主与授权**：对象属主批量 `topems`（约 1,348 个）、17 个对象归 `topems_app`；复刻 151 条表级授权；schema USAGE 全量给 `topems_app`。
3. **租户成员关系**：新版成员关系在 `public.core_tenant_users`（`status='active'`），**不在** `iam.user_roles`/`iam.tenant_users`（这两个表已被迁移删除），`iam.users` 也没有 `tenant_id` 列（只有 `roles`/`permissions` 数组）。新库该表为空时，BFF 只打 `WARN 用户无 active membership，回落默认租户`，接口随后仍报 400。

```sql
INSERT INTO public.core_tenant_users (id, tenant_id, user_id, email, role, status, created_at)
SELECT gen_random_uuid(), '00000000-0000-0000-0000-000000000001'::uuid, u.id, u.email, 'admin', 'active', now()
FROM iam.users u WHERE u.username='admin'
ON CONFLICT DO NOTHING;
```

### G.3 接口调用约定：受保护接口要带 `X-Tenant-ID`

2026-11-20 版起，除 `Authorization: Bearer <token>` 外，还需请求头 `X-Tenant-ID: <tenant uuid>`（默认租户 `00000000-0000-0000-0000-000000000001`）。前端 bundle 已内置；**脚本、curl、第三方对接必须自己补**，否则返回 **400「缺少租户上下文」**（不是 401，很容易误判成 token 失效）。头名大小写不敏感（`X-Tenant-Id` 也行），但 `Tenant-Id` 无效。

代价：`verify-deploy.sh` 与 `smoke-prod.sh` 原版都会在 `users/me` 一项误报，已在 2026-11-22 打补丁（备份 `.bak-20261122`、`.bak2-20261122`）。新环境复用旧脚本时，先确认脚本里有这个头。

### G.4 门禁阈值随基线走（不要硬信任旧数字）

`verify-deploy.sh` 顶部常量必须与**当前库基线**一致，否则切换后必误报：

| 常量 | 2026-11-17 首装基线 | 2026-11-20 发版基线（当前） |
|---|---|---|
| `EXPECT_LEDGER` | 724（max `20261115142500`） | **749（max `20261120140000`）** |
| `MIN_POLICIES` | 1000 | **780**（实测 810；历史表归档后策略数下降） |
| 参考数据期望 | 26 / 1157 / 452 | **17 / 1162 / 452** |

### G.5 迁移执行器的边界（换库时才会踩）

- 布局必须同时满足 `<root>/database/migrations`、`<root>/scripts/migration/apply-forward.sh`、`<root>/scripts/ci/check-destructive-sql.mjs`。
- `--defer` **只在同时给 `--only` 时生效**，否则静默按全量跑。
- `--anchor` 必须等于目标库账本 max，否则报错。
- `--drill-gate-guc-auto` 会注入 `app.rls_system='on'`，**只能用于隔离库**；生产验收要用真实角色复核 RLS。
- 账本列口径：上游用 `execution_time`（`public._sqlx_migrations`）；`sqlx-cli 0.8` 新建的库只有 `execution_time_ms`，在这类库上跑执行器要先补列。
- 以 `su postgres -c` 运行时会写 `/tmp/topems_forward_last.log`；该文件若曾被 root 建过会 `Permission denied`，随后 tail 出的是旧内容，别据此判断成败。

### G.6 回滚（发版专用）

逐单元停（不是停 target）→ 库改名：`topems`→`topems_head_<日期>`、`topems_old_<旧日期>`→`topems` → 还原 `web-old` 与 `topems-local.conf.old` → `daemon-reload` → `systemctl start topems.target`。前提是 §G.1 第 4 步的备份在，且旧库没被改名覆盖。

### G.7 已踩过的坑（复现清单）

1. 用 `systemctl stop topems.target` 停服 → 文件忙，切换半途而废。
2. 在"血缘不一致"的库上直接跑新迁移 → 4 类硬阻塞（账本列名、语料断言、RLS 前置断言、缺表），`--defer` 只会造出半新半旧的库。
3. 换库后只改库名不收口属主 → 登录 500。
4. 新库不补 `core_tenant_users` → 登录能用，`users/me` 永远 400。
5. 脚本不带 `X-Tenant-ID` → 门禁/冒烟误报"token 未生效"。

### G.8 2026-11-22 发版补记（`3dd037faa`，38 条迁移）

| 项 | 值 |
|---|---|
| 包 | `pkgbuild-offline-20261122.tar.gz` 379,346,179 B，sha256 `50326996…954d` |
| 迁移 | 38 条，账本 749/`20261120140000` → **787/`20261122160000`** |
| 停服 | 约 3 分钟（bin/web/unit 替换 + 生产库前向迁移） |
| 验收 | 门禁 27/27、冒烟 20/20 |

本轮新增两条必查项：

1. **`topems_app` 属主表要授权给主角色**。新版「公司上下文」中间件读 `public.core_user_company_scopes`，该表属主是 `topems_app`，ACL 只有 `topems_app`，而应用连的是 `topems` → `users/me` 直接 500（`permission denied for table`）。同类表共 17 张，全部对 `topems` 无权限。收口命令：

```sql
DO $$
DECLARE r record;
BEGIN
  FOR r IN SELECT c.oid FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace
           WHERE pg_get_userbyid(c.relowner)='topems_app' AND c.relkind IN ('r','p')
             AND n.nspname NOT IN ('pg_catalog','information_schema')
  LOOP EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE %s TO topems', r.oid::regclass); END LOOP;
  FOR r IN SELECT c.oid FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace
           WHERE pg_get_userbyid(c.relowner)='topems_app' AND c.relkind='S'
             AND n.nspname NOT IN ('pg_catalog','information_schema')
  LOOP EXECUTE format('GRANT USAGE, SELECT ON SEQUENCE %s TO topems', r.oid::regclass); END LOOP;
END $$;
```

2. **`EXPECT_LEDGER` 必须跟着基线走**：2026-11-22 起改为 `787` / `20261122160000`。忘了改会在切换后误报"账本不一致"，而真实服务其实是好的。

> 详细执行记录（差异、演练、切换、验收、回滚）见 `TOPEMS-增量更新-20261122.md`。

