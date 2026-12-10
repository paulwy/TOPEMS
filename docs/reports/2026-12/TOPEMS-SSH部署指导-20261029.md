# TOPEMS 局域网 Windows 主机部署指导（SSH 版）

> 依据：`TOPEMS-WSL生产部署文档-20261027.md`（本机 WSL Ubuntu 26.04 部署，29 服务验证通过）
> 方式：SSH 远程操作 + 已编译产物离线传输（**目标机无需 Rust 编译 / pnpm 构建**，省 20~40 分钟）
> 目标：局域网内另一台 Windows 主机（已装 WSL2 + Ubuntu），部署后**局域网其他电脑浏览器可访问**
> 配套脚本：`deploy/ssh-install.sh`（WSL 内安装）、`deploy/setup-windows.ps1`（Windows 网络适配）、`deploy/update.sh`（更新部署）、`deploy/setup-build-env.sh`（在线编译前置环境）

---

## 0. 与本机部署文档的差异（必读）

本机文档的 Ubuntu 侧步骤基本全部适用，但换到「SSH + 局域网新主机」后需调整 4 点：

| 差异点 | 本机文档做法 | 本次 SSH 部署做法 |
|---|---|---|
| 产物获取 | WSL 内 git 同步 + cargo 编译 + pnpm 构建 | 从本机 `/opt/topems`（29 个 release 二进制 + 前端 dist）打离线包，scp 传输 |
| 传输通道 | 无 | SSH / scp（目标机需先开启 OpenSSH Server） |
| 访问范围 | 仅 localhost | portproxy（Windows 3000 → WSL2 3000）+ 防火墙放行 + CORS 追加局域网 IP |
| 执行方式 | 本机直接操作 | 从本机 `ssh` 到目标机后逐条执行（脚本已内置文档第五节的 9 个修复） |

> 文档第五节的 9 个坑（pnpm lockfile、max_connections=600、monitor 8095、ticket/iam schema、iam.users 缺列、unified-core ExecStart、offline_tiles、nginx 127.0.0.1、WSL 保活）**已全部内置到本套脚本**，新主机部署不会再踩。

---

## 1. 前置核对表

| 检查项 | 要求 | 确认方法（目标机） |
|---|---|---|
| Windows 版本 | Windows 10 2004+ / Windows 11 | `winver` |
| CPU 虚拟化 | BIOS 已开启 | `wsl --status` 正常即可 |
| WSL2 + Ubuntu | 已装且可进入 | `wsl -l -v`（应显示 Ubuntu / VERSION 2） |
| 内存 | ≥ 16 GB 建议 | `wmic OS get TotalVisibleMemorySize`（÷1024² 得 GB） |
| 管理员权限 | SSH 部署期间需要 | 目标机用户属于 Administrators |
| 网络 | 与你在同一局域网 | `ipconfig` 看 IP 段是否一致 |
| 端口 | 3000 未被占用 | `netstat -ano | findstr :3000` |

---

## 2. Step 0 — 目标机开启 OpenSSH Server（一次性，需在目标机本机操作）

在目标 Windows 主机上，用**管理员 PowerShell** 执行：

```powershell
# 1. 安装 OpenSSH Server（Windows 自带功能）
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0

# 2. 启动并设为自动启动
Start-Service sshd
Set-Service -Name sshd -StartupType Automatic

# 3. 防火墙放行 22 端口
New-NetFirewallRule -Name sshd -DisplayName 'OpenSSH Server (sshd)' -Enabled True -Direction Inbound -Protocol TCP -Action Allow -LocalPort 22

# 4. 确认监听
netstat -ano | findstr :22
```

> 若你的 Windows 账号可被 SSH 登录（密码/密钥均可），即可从本机连接。密钥方式可选：
> `ssh-keygen -t ed25519`（本机）→ 把 `~\.ssh\id_ed25519.pub` 内容追加到目标机 `C:\Users\<用户>\.ssh\authorized_keys`。

---

## 3. Step 1 — 本机打离线部署包

在**当前这台已部署好的机器**上执行（本机 PowerShell 调 WSL 完成打包）：

```powershell
wsl -d Ubuntu -u root -- bash -c "mkdir -p /root/topems-package/opt/topems /root/topems-package/etc/systemd/system /root/topems-package/etc/nginx/conf.d && cp -a /opt/topems/bin /opt/topems/web /opt/topems/config /root/topems-package/opt/topems/ && cp -a /etc/systemd/system/topems-*.service /etc/systemd/system/topems.target /root/topems-package/etc/systemd/system/ && cp -a /etc/nginx/conf.d/topems-local.conf /root/topems-package/etc/nginx/conf.d/ && cp /mnt/c/tywork/topems0929/topems/deploy/ssh-install.sh /mnt/c/tywork/topems0929/topems/deploy/setup-windows.ps1 /root/topems-package/ && mkdir -p /mnt/c/tywork/topems0929/topems/deploy && tar -czf /mnt/c/tywork/topems0929/topems/deploy/topems-wsl-offline.tar.gz -C /root/topems-package ."
```

打包完成后，本机项目目录下出现：

```
C:\tywork\topems0929\topems\deploy\topems-wsl-offline.tar.gz   （约 800 MB）
```

> 重复打包时建议先在 WSL 里清空 staging（在 WSL 内执行 `rm -rf /root/topems-package` 再跑上面命令），避免残留旧文件进包。首次打包无需任何删除。

包内结构（可用 `tar -tzf` 查看验证）：

```
opt/topems/bin/…      29 个 <svc>-service 二进制（release，与文档 HEAD 3f7b6dbdc 一致）
opt/topems/web/…      前端 dist（apps/web）
opt/topems/config/…   29 个 <svc>.env（已含 monitor 8095、随机密钥）
etc/systemd/system/…  29 个 topems-*.service + topems.target（ExecStart 已修正）
etc/nginx/conf.d/…    topems-local.conf（listen 3000 → 127.0.0.1:8099）
ssh-install.sh        WSL 内安装脚本（本次新增）
setup-windows.ps1     Windows 网络适配脚本（本次新增）
```

---

## 4. Step 2 — scp 传输到目标机

在本机 PowerShell 执行（把路径/用户名换成目标机实际值）：

```powershell
# 先确保目标机有 C:\deploy 目录；scp 目标路径用盘符冒号写法
ssh <目标机用户>@<目标机IP> "mkdir C:\deploy"

scp "C:\tywork\topems0929\topems\deploy\topems-wsl-offline.tar.gz" <目标机用户>@<目标机IP>:"C:/deploy/"
```

传完后确认（可选）：

```powershell
ssh <目标机用户>@<目标机IP> "dir C:\deploy"
```

---

## 5. Step 3 — 目标机 WSL 内解压并安装

### 5.1 SSH 登录目标机

```powershell
ssh <目标机用户>@<目标机IP>
```

登录后默认进入 Windows 的 PowerShell（或 cmd），可以直接调 WSL 命令。

### 5.2 解压进 WSL 并执行安装（核心步骤）

把 `<目标机局域网IP>` 换成目标机实际的局域网 IP（`ipconfig` 里与你在同一网段那个）：

```powershell
wsl -d Ubuntu -u root -- bash -c "mkdir -p /root/topems-deploy && tar -xzf /mnt/c/deploy/topems-wsl-offline.tar.gz -C /root/topems-deploy && bash /root/topems-deploy/ssh-install.sh --lan-ip <目标机局域网IP>"
```

脚本会自动完成（约 5~15 分钟，视 apt 下载速度）：

1. apt 安装 PostgreSQL 18 + pgvector、Redis、nginx
2. 创建 topems 用户、`/opt/topems` 目录并拷贝产物（bin/web/config）
3. 为 29 个服务创建 `svc/<name>` 工作目录
4. PG：`max_connections=600`、建库建角色、vector/uuid-ossp 扩展
5. **补建 iam / ticket schema**（文档问题 #6/#8）
6. `unified-core-service --init-db` 建 19 schemas / 568 表
7. **iam.users 四列补丁**（must_change_password / roles / permissions / full_name_en，幂等 ALTER）
8. 安装 29 个 systemd units + topems.target，enable 并启动
9. CORS 白名单追加 `http://<局域网IP>:3000`（全部 env）
10. 轮询等待 BFF 就绪（冷启动最长约 2~3 分钟，期间 /api 502 属正常）并打印验证结果

> 脚本幂等，可重复执行；重复执行不会破坏已有数据库数据。
> 若 apt 报 `Unable to locate package postgresql-18-pgvector`：说明目标机 Ubuntu 不是 26.04，请先 `lsb_release -a` 确认，并按文档「二、环境与版本」调整包名后重跑。

### 5.3 失败排查（若脚本末尾提示 BFF 未就绪）

```powershell
# 在目标机 SSH 会话里（或 wsl -d Ubuntu -u root 进入）：
wsl -d Ubuntu -u root -- systemctl list-units 'topems-*' --state=failed --no-legend --no-pager
wsl -d Ubuntu -u root -- journalctl -u topems-server -n 50 --no-pager
```

常见三种情况对照文档第五节：数据库连接（DATABASE_URL 5432）、端口冲突（monitor 8095）、日志静默（topems-server 无 journal 输出属已知遗留问题，不阻塞部署）。

---

## 6. Step 4 — 局域网访问适配（目标机 Windows 侧）

回到目标机的 **SSH 会话**（Windows 侧），以**管理员**运行配套脚本：

```powershell
powershell -ExecutionPolicy Bypass -File C:\deploy\setup-windows.ps1
```

脚本自动完成：

1. 动态获取 WSL2 IP（`wsl hostname -I` 第一个 IPv4）
2. `netsh interface portproxy`：Windows `0.0.0.0:3000` → WSL2 `:3000`
3. 防火墙新建入站规则 `TOPEMS-3000`（TCP 3000 放行）
4. 启动 WSL keeper 保活（`sleep 86400` 隐藏会话，防止 WSL2 自动关闭）
5. 打印局域网访问地址 `http://<目标机局域网IP>:3000`

> 若不想用脚本，手动等价命令见文末附录 A。
> 目标机本机访问仍可用 `http://localhost:3000`（WSL2 localhost 自动转发）。

---

## 7. Step 5 — 验证清单（对照本机文档第六节）

在目标机 SSH 会话（Windows 侧）执行：

```powershell
# 服务状态：应为 29 个 unit，28 running + 1 完成，failed=0
wsl -d Ubuntu -u root -- systemctl list-units 'topems-*' --no-legend --no-pager

# 前端页面
wsl -d Ubuntu -u root -- curl -s -o /dev/null -w "%{http_code}" http://localhost:3000/
# BFF health：应返回 {"status":"ok","modules":30,...}
wsl -d Ubuntu -u root -- curl -s http://localhost:3000/api/server/health

# 关键端口
wsl -d Ubuntu -u root -- ss -ltn | findstr ":3000 :8000 :8010 :8020 :8040 :8071 :8095 :8099"

# 数据库
wsl -d Ubuntu -u root -- sudo -u postgres psql -d topems -tAc "SELECT count(*) FROM information_schema.schemata"   # 应 ≥19
```

**最终验收**：

1. 在**局域网内另一台电脑**（非目标机、非本机）浏览器打开 `http://<目标机局域网IP>:3000`
2. 应正常渲染 TOPEMS 前端（页面 200）
3. 登录 admin / admin123 → 进入工作台首页
4. **首登后立即改密**（该账号 `must_change_password=true`）

---

## 8. 运维指南（目标机）

### 启停 / 状态 / 日志（全部经 SSH 或目标机本机）

```powershell
wsl -d Ubuntu -u root -- systemctl status topems.target
wsl -d Ubuntu -u root -- systemctl restart topems.target        # 重启全部
wsl -d Ubuntu -u root -- systemctl restart topems-server        # 仅 BFF :8099
wsl -d Ubuntu -u root -- journalctl -u topems-server -n 50 -f
```

### WSL 保活（关键，文档「运维指南」）

WSL2 在最后一个 wsl.exe 会话退出后会自动关闭发行版 → 服务全停。`setup-windows.ps1` 已内置保活会话（`sleep 86400`）。**Windows 重启后**需重新运行 `setup-windows.ps1`（或手动执行附录 A 的 keeper 命令，或保持一个 WSL 终端窗口开启）。

### 生产建议（文档第八节）

- 新库部署建议先在 `/opt/topems/config/unified-core.env` 设 `ADMIN_INITIAL_PASSWORD=<强口令>` 再建库；
- 本次部署沿用 admin/admin123（代码回退值），**首登后必须改密**；
- AI 服务依赖本机 Ollama（qwen2.5:7b / nomic-embed-text，11434）——目标机未装 Ollama 时 **AI 推理接口不可用**（服务本身运行正常），如需启用请参考文档第八节第 5 条。

---

## 9. 已知问题与注意（SSH 版特有 + 文档遗留）

1. **SSH 引号转义**：Windows OpenSSH 默认登录 shell 是 cmd/PowerShell，`wsl ... -- bash -c "..."` 里的 `$` 会被外层展开。本方案所有带 `$` 的逻辑都在脚本文件里，命令行只传固定参数，规避了转义问题；请勿把脚本内容改成一行命令行执行。
2. **scp 路径语法**：Windows OpenSSH 的远程目标路径用 `C:/deploy/` 写法最稳；不要写 `C:\deploy\`（反斜杠会被当转义）。
3. **portproxy 与 WSL2 IP**：WSL2 IP 在每次 WSL 重启后可能变化，`setup-windows.ps1` 动态获取，**Windows 重启后请重跑**；若手工配过 portproxy，先删再建（脚本已幂等处理）。
4. **CORS**：局域网访问依赖 install.sh 的 `--lan-ip` 参数把 `http://<IP>:3000` 写入全部 env；漏传则浏览器控制台会出现 CORS 报错，此时在 WSL 里重跑 install.sh 即可（幂等）。
5. **文档遗留问题**（不影响部署，主开发者侧跟踪）：unified-core/topems-server 应用日志不进 journal（问题 9）；iam 建表 SQL 缺列（问题 8，脚本已用 ALTER 对齐）；pnpm-lock.yaml 重复键（问题 1/3）；topems.target 周期停启（问题 4）。
6. **安全提示**：JWT/SESSION/SECRET 从本机原样带出。若该包会传往不可信网络，建议部署后在目标机重新生成：`openssl rand -hex 32` 并替换各 env 中 `JWT_SECRET / JWT_REFRESH_SECRET / SESSION_SECRET / PLUGIN_REGISTRATION_TOKEN`。

---

## 10. 在线更新：代码同步 → 编译 → 重新部署

日常运维不只有「一次性部署」，还有「代码更新后重新部署」。提供两种模式，配套脚本 `deploy/update.sh`（更新部署）与 `deploy/setup-build-env.sh`（编译前置环境）：

| 模式 | 流程 | 适用场景 | 耗时 |
|---|---|---|---|
| **A. 离线增量（推荐）** | 本机 `git pull` 更新源码 → 本机 WSL 编译 → 重打离线包 → scp → 目标机 `update.sh --package` | 目标机无法访问 GitHub（本机 WSL 曾遇 GitHub TLS 失败）、求稳求快 | 本机编译 20 分钟左右 + 传输 |
| **B. 目标机在线编译** | 目标机 WSL：`git pull` → `cargo build` → `pnpm build` → `update.sh --build` | 目标机网络可达 GitHub（或已配代理） | 20~30 分钟（在目标机） |

两种模式**都不重建数据库**（不跑 `--init-db`），已有数据保留；若新版本涉及数据库结构变更，需按项目迁移流程处理（超出本文档范围，需主开发者确认）。

### 10.1 更新脚本行为（三种子命令）

```text
bash update.sh --package <离线包.tar.gz> [--with-config]   # 模式 A：覆盖 bin/web（config 默认不动）
bash update.sh --build --branch main                        # 模式 B：git pull + 编译 + 覆盖
bash update.sh --rollback                                   # 回滚到最近一次更新前备份
```

- 每次更新前自动备份当前 `bin/`、`web/` 到 `/opt/topems/backup/<时间戳>/`；
- `--package` 默认**不动 config**（CORS、密钥等保持部署时配置），需同时更新配置才加 `--with-config`；
- 更新后自动 `systemctl restart topems.target` 并轮询 BFF health（冷启动约 2~3 分钟，期间 502 正常）。

### 10.2 模式 A：本机在线更新 → 增量部署（推荐）

**步骤 1 — 本机更新源码并编译**（在当前这台机器上）：

```powershell
# 1a. Windows 侧拉取最新代码（含 .git）
cd C:\tywork\topems0929\topems
git pull --ff-only origin main

# 1b. 同步源码到本机 WSL（文档原做法：tar 拷贝，排除 target/node_modules）
wsl -d Ubuntu -u root -- bash -c "mkdir -p /root/topems && tar -xzf /mnt/c/topems-src.tar.gz -C /root/topems"
#   （先在本机 Windows 侧打源码包：tar 排除 target/node_modules，含 .git，参考文档「四-2」）

# 1c. 本机 WSL 编译（工具链已在首次部署时装好；版本基线见文档「二」）
wsl -d Ubuntu -u root -- bash -c "cd /root/topems && cargo build --release --workspace && cd apps/web && pnpm install --frozen-lockfile && pnpm build"
```

**步骤 2 — 重打离线包并传输**（复用第 3 节 Step 1 打包命令，产物已更新）：

```powershell
# 打包命令与 Step 1 完全相同（staging 建议先清空 /root/topems-package 再重打）
# 之后 scp 到目标机 C:\deploy\，与 Step 2 相同
```

**步骤 3 — 目标机增量更新**（ssh 目标机后）：

```powershell
wsl -d Ubuntu -u root -- bash /mnt/c/deploy/update.sh --package /mnt/c/deploy/topems-wsl-offline.tar.gz
```

### 10.3 模式 B：目标机在线编译（git pull + 构建 + 部署）

**步骤 1 — 首次安装编译环境**（目标机 WSL，一次性；对应文档「四-3/4/5」）：

```powershell
# 先把脚本传过去（本机执行）
scp "C:\tywork\topems0929\topems\deploy\setup-build-env.sh" <用户>@<目标机IP>:"C:/deploy/"
scp "C:\tywork\topems0929\topems\deploy\update.sh" <用户>@<目标机IP>:"C:/deploy/"

# ssh 目标机后，在 WSL 里执行
wsl -d Ubuntu -u root -- bash /mnt/c/deploy/setup-build-env.sh
```

脚本自动装：build-essential / git / protoc（etcd-client 依赖）、Rust（rsproxy 镜像，stable + nightly-2026-07-01，含 rustfmt/clippy）、pnpm 9.15.9（npmmirror）。并输出版本核对（对照文档「二」：Node 22 / pnpm 9.15.9 / Rust nightly-2026-07-01）。

**步骤 2 — 确保代码仓库在目标机**：

```powershell
# 方式一（在线）：目标机 WSL 内 git clone 后即可进入「步骤 3」反复 pull
wsl -d Ubuntu -u root -- bash -c "cd /root && git clone <仓库地址> topems"
# 方式二（离线兜底，GitHub TLS 失败时）：从本机 tar 拷贝含 .git 的仓库（文档「四-2」）
```

> **GitHub TLS 问题**（文档部署中踩过）：WSL 内 git 直连 GitHub 曾失败（TLS）。对策按顺序尝试：
> 1. 配置 WSL 走代理：`export https_proxy=http://<Windows主机IP>:<代理端口>`（WSL2 经 NAT 访问 Windows 侧代理）；
> 2. 若目标机网络环境可直接访问 GitHub（不同网络可能可以），跳过此步；
> 3. 都不行 → 回到模式 A（本机中转）。

**步骤 3 — 编译并更新部署**：

```powershell
wsl -d Ubuntu -u root -- bash /mnt/c/deploy/update.sh --build --branch main
```

脚本自动：`git fetch + checkout main + pull --ff-only` → 备份当前版本 → `cargo build --release --workspace`（约 18 分钟）→ `pnpm install --frozen-lockfile` + `pnpm build` → 拷贝 `target/release/*-service` → `/opt/topems/bin`、`apps/web/dist` → `/opt/topems/web` → 重启 `topems.target` → 健康检查。

> 若 `pnpm install` 报 `ERR_PNPM_BROKEN_LOCKFILE`（文档问题 #1，body-parser 1.20.9 重复键）：先 `sed -i '55d' /root/topems/pnpm-lock.yaml` 删重复行再重跑；不要把 pnpm 升到 10。

### 10.4 版本核对与回滚

```powershell
# 核对运行版本（update.sh 会在覆盖时打印 HEAD）
wsl -d Ubuntu -u root -- bash -c "cd /root/topems && git rev-parse --short HEAD"   # 模式 B 可用
# 列出备份
wsl -d Ubuntu -u root -- bash -c "ls -1t /opt/topems/backup"
# 回滚到最近一次备份（bin/web 回退，config/数据库不动）
wsl -d Ubuntu -u root -- bash /mnt/c/deploy/update.sh --rollback
```

### 10.5 更新后必查

1. 前端页面 200 + BFF `/api/server/health` 30 模块 healthy（update.sh 已自动轮询输出）；
2. 29 服务 `failed=0`（`systemctl list-units 'topems-*' --state=failed`）；
3. 局域网访问仍用 `http://<目标机IP>:3000`（portproxy/防火墙不受更新影响；Windows 重启过则重跑 `setup-windows.ps1`）；
4. 若更新涉及登录/权限（IAM），用 admin 登录验证，确认 iam.users 补丁列仍在（幂等，无需重打）；
5. AI 模块更新后仍依赖目标机 Ollama（未装则 AI 推理接口不可用，属文档遗留项）。

---

## 附录 A — 手动等价命令（不跑 setup-windows.ps1 时）

目标机管理员 PowerShell：

```powershell
# WSL2 IP
$wslIp = (wsl -d Ubuntu -u root -- hostname -I).Trim().Split(' ')[0]
# portproxy
netsh interface portproxy delete v4tov4 listenport=3000 listenaddress=0.0.0.0
netsh interface portproxy add v4tov4 listenport=3000 listenaddress=0.0.0.0 connectport=3000 connectaddress=$wslIp
# 防火墙
netsh advfirewall firewall add rule name="TOPEMS-3000" dir=in action=allow protocol=TCP localport=3000
# keeper 保活
Start-Process wsl.exe -ArgumentList "-d","Ubuntu","-u","root","--","sleep","86400" -WindowStyle Hidden
```

## 附录 B — 一页速查（部署时间线）

| 阶段 | 在哪儿操作 | 做什么 |
|---|---|---|
| Step 0 | 目标机本机 | 开 sshd（3 条命令） |
| Step 1 | 本机 | WSL 打 `topems-wsl-offline.tar.gz` 到 `deploy/` |
| Step 2 | 本机 | `scp` 到目标机 `C:\deploy\` |
| Step 3 | ssh 目标机 | `wsl ... bash ssh-install.sh --lan-ip <IP>`（5~15 分钟） |
| Step 4 | ssh 目标机 | 管理员跑 `setup-windows.ps1` |
| Step 5 | 局域网其他电脑 | 浏览器 `http://<IP>:3000` 登录验证，首登改密 |
| 日常更新 | 本机 / 目标机 | 模式 A（推荐）：本机 git pull + 编译 → 打包 → scp → `update.sh --package`；模式 B：目标机 `update.sh --build` |
