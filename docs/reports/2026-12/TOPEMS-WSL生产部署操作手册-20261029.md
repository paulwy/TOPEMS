# TOPEMS WSL Ubuntu 生产部署操作手册（完整步骤版）

> 依据：`TOPEMS-WSL生产部署文档-20261027.md`（2026-10-27 本机部署记录，已 29 服务验证通过）
> 本文档把该记录的「部署执行摘要」扩展为**从零到验证、可逐条照抄**的操作步骤，并内嵌文档第五节 9 个修复点。
> 适用范围：Windows 本机 WSL Ubuntu 26.04 生产部署；同样适用于局域网目标机（SSH 登录后把每条 WSL 命令包成 `wsl -d Ubuntu -u root -- bash -c "..."` 执行）。

---

## 0. 整体流程与前置条件

**整体流程（10 步）**

| # | 阶段 | 命令入口 | 预期结果 |
|---|---|---|---|
| 1 | WSL 环境准备 | Windows PowerShell | `wsl -l -v` 见 Ubuntu / VERSION 2 |
| 2 | 系统依赖安装 | WSL root | PG 18.6 / Redis 8 / nginx 1.28 / Node 22 |
| 3 | 源码获取 | Windows + WSL | `/root/topems` HEAD == origin/main |
| 4 | Rust 工具链 | WSL root | rustc 1.98.0-nightly（nightly-2026-07-01） |
| 5 | Rust 编译 | WSL root | `target/release/topems-*` 29 个 |
| 6 | 前端构建 | WSL root | `apps/web/dist/index.html` |
| 7 | 数据库准备 | WSL root | topems 库 + 扩展 + iam/ticket schema |
| 8 | 部署产物落位 | WSL root | `/opt/topems` + systemd units + nginx |
| 9 | 启动与验证 | WSL root | 29 服务 / 3000 / health / 登录 OK |
| 10 | 收尾 | Windows + WSL | keeper 保活、admin 改密 |
| 脚本 | 脚本化部署（可选捷径） | WSL root / Windows | 见第 12 节：`build-deploy.sh` 一条命令完成 2~9 |

**前置条件**

- Windows 10 2004+ / 11，BIOS 开启 CPU 虚拟化；
- 内存 ≥ 16 GB（29 服务 + PG + 编译期 Rust）；
- 磁盘 ≥ 40 GB 空闲（仓库 + target + 部署产物）；
- WSL2 + Ubuntu 26.04 LTS 可进入（`wsl -l -v`）；
- WSL 发行版 systemd 已启用（见步骤 1）。

---

## 1. WSL 环境准备

**[Windows] PowerShell（管理员）**

```powershell
# 若尚未安装 WSL2 + Ubuntu 26.04
wsl --install -d Ubuntu-26.04
# 或已有旧版 WSL1 发行版则升级
wsl --set-version Ubuntu 2
wsl --set-default Ubuntu
wsl -l -v
```

**确认 systemd 已启用（关键，否则 systemctl 不可用）**

```powershell
wsl -d Ubuntu -u root -- cat /etc/wsl.conf
# 应包含：
# [boot]
# systemd=true
```

若没有，在 WSL 内创建/修改：

```bash
cat > /etc/wsl.conf <<'EOF'
[boot]
systemd=true
EOF
```

然后 **Windows PowerShell 执行** `wsl --shutdown` 重启发行版，再验证：

```powershell
wsl -d Ubuntu -u root -- systemctl --version
```

> 后续命令默认「已进入 WSL root 交互 shell」执行（`wsl -d Ubuntu -u root`）；标注 **[Windows]** 的在 Windows PowerShell 执行。

---

## 2. 系统依赖安装（apt 直装基线）

```bash
apt-get update -y
apt-get install -y ca-certificates curl openssl build-essential git pkg-config libssl-dev protobuf-compiler
apt-get install -y postgresql postgresql-18-pgvector redis-server nginx nodejs npm
```

**版本核对（对照部署记录「二、环境与版本」）**

```bash
psql --version            # PostgreSQL 18.6
redis-server --version    # Redis 8.0.5
nginx -v                  # nginx 1.28.3
node --version            # v22.22.1（若 apt 版本不符，用 nvm 装 22.22.1）
npm --version             # 9.2.0
```

> 若 `postgresql-18-pgvector` 找不到：确认 Ubuntu 为 26.04；否则 `apt-get install -y postgresql redis-server nginx` 后单独装与 PG 版本匹配的 pgvector。

---

## 3. 源码获取（从 GitHub 拉取）

> 部署策略：**直接在 WSL 内从 GitHub 拉取**（`git clone` / `git pull`），不依赖本地 Windows 拷贝。
> 已知风险：部署记录明确「WSL 内 git 直连 GitHub 失败（TLS / Connection reset）」，因此本节提供 **直连 → 代理 → SSH-443 → 离线兜底** 四级路径，按顺序尝试。

### 3.1 前置：配置 Git 凭据（hbtykj 账号）

```bash
# 统一使用 hbtykj 账号操作 TOPEMS 的 Git 上传/下载
git config --global user.name hbtykj
git config --global user.email <hbtykj 邮箱>
git config --global credential.helper store
# 首次 clone/pull 提示输入时：用户名填 hbtykj，密码填 Personal Access Token（HTTPS 方式）
```

### 3.2 首选：WSL 内直连 GitHub

```bash
# 首次部署：克隆
git clone https://github.com/paulwy/TOPEMS.git /root/topems

# 后续更新：拉取
cd /root/topems
git fetch origin
git checkout main
git pull --ff-only origin main

# 验证
git status -sb && git log -1 --oneline    # HEAD 与 origin/main 一致
```

### 3.3 GitHub 直连不通时：配置代理（推荐）

WSL2 走 NAT 访问 Windows 主机，把 Git 流量指向 Windows 侧代理：

```bash
# 1. 取 Windows 主机 IP（默认网关）
WIN_HOST=$(ip route | awk '/default/ {print $3}')

# 2. 全局给 git 配代理（<代理端口> 为 Windows 上代理软件端口，如 7890/10809）
git config --global http.proxy http://$WIN_HOST:<代理端口>
git config --global https.proxy http://$WIN_HOST:<代理端口>

# 3. 测试后重试 3.2 的 clone/pull
curl -I https://github.com 2>&1 | head -3
```

> 若 Windows 侧没有现成代理，可临时在 Windows PowerShell 跑本地 HTTP 代理转发（如使用 Clash/Shadowsocks 的 HTTP 端口），WSL 内只填 `http://$WIN_HOST:<端口>`。

### 3.4 或用 SSH 方式连 GitHub（443/22）

```bash
# 1. 生成密钥并添加到 GitHub 账号 hbtykj（Settings → SSH and GPG keys）
ssh-keygen -t ed25519 -C "hbtykj@topems"
cat ~/.ssh/id_ed25519.pub    # 复制到 GitHub

# 2. 若 22 端口不通，改用 SSH over 443（ssh.github.com）
cat >> ~/.ssh/config <<'EOF'
Host github.com
    HostName ssh.github.com
    Port 443
    User git
EOF

# 3. 测试并拉取
ssh -T git@github.com        # 应返回 Hi hbtykj!
git clone git@github.com:paulwy/TOPEMS.git /root/topems
```

### 3.5 兜底：离线 tar 拷贝（仅当以上均不通时）

```powershell
# [Windows] 打源码包（含 .git，排除 target/node_modules）
cd C:\tywork\topems0929\topems
git pull --ff-only origin main
tar -czf C:\topems-src.tar.gz -C C:\tywork\topems0929\topems --exclude='*/target' --exclude='*/node_modules' .
```

```bash
# WSL root：解压
mkdir -p /root/topems
tar -xzf /mnt/c/topems-src.tar.gz -C /root/topems
chown -R root:root /root/topems
```

> 失败排查：`git clone/pull` 报 `Connection was reset` / TLS → 按 3.3 配代理或 3.4 走 SSH-443；凭据错误（401/403）→ 确认 hbtykj 账号 + PAT；源码包偏大 → 确认 `--exclude` 生效（`tar -tzf C:\topems-src.tar.gz | wc -l`）。

---

## 4. Rust 工具链（rsproxy 镜像 + nightly-2026-07-01）

```bash
# 1. 安装 rustup（国内镜像）
export RUSTUP_DIST_SERVER=https://rsproxy.cn/dist
export RUSTUP_UPDATE_ROOT=https://rsproxy.cn/rustup
curl --proto '=https' --tlsv1.2 -sSf https://rsproxy.cn/rustup-init.sh | sh -s -- -y --default-toolchain stable
source /root/.cargo/env

# 2. 配置 crates 稀疏镜像
cat > /root/.cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "rsproxy-sparse"

[source.rsproxy-sparse]
registry = "sparse+https://rsproxy.cn/index/"

[net]
git-fetch-with-cli = true
EOF

# 3. 安装仓库要求的 nightly 工具链（rust-toolchain.toml：nightly-2026-07-01）
rustup toolchain install nightly-2026-07-01 --profile minimal
rustup component add rustfmt clippy --toolchain nightly-2026-07-01

# 4. 核对（进入 /root/topems 后自动激活 nightly）
cd /root/topems
rustc --version    # rustc 1.98.0-nightly (f46ec5218 2026-06-30)
cargo --version    # cargo 1.98.0-nightly
```

> protoc 已在步骤 2 安装（`protoc --version` → 3.21.x，etcd-client 构建依赖）。若缺：`apt-get install -y protobuf-compiler`。

---

## 5. Rust 编译（全 workspace）

```bash
cd /root/topems
cargo build --release --workspace 2>&1 | tee /root/build.log
```

- 预期：`Finished \`release\` profile [optimized] target(s) in 5m~18m`；日志无 error。
- 产物核对（**命名是 `topems-<svc>`，部署时需重命名，见步骤 8**）：

```bash
ls target/release/topems-* | wc -l    # 29
ls target/release/topems-server       # BFF 主程序（约 200 MB）
```

> 失败排查：
> - 依赖下载慢/失败 → 确认步骤 4 镜像配置已生效（`/root/.cargo/config.toml`）；
> - `rustc: unknown toolchain nightly-2026-07-01` → 重跑步骤 4-3；
> - 编译中断可续跑（增量编译，重复执行同一命令即可）。

---

## 6. 前端构建（pnpm 9.15.9）

```bash
# 1. 固定 pnpm 9.15.9（勿升 pnpm 10，见修复点 #1）
npm install -g pnpm@9.15.9 --registry=https://registry.npmmirror.com
pnpm --version    # 9.15.9

# 2. 安装依赖（frozen-lockfile 严格按 lockfile）
cd /root/topems
pnpm install --frozen-lockfile

# 3. 构建前端
cd apps/web
pnpm build
ls dist/index.html    # 产物
```

> 失败排查（修复点 #1）：`ERR_PNPM_BROKEN_LOCKFILE`（body-parser 1.20.9 重复键）→
> ```bash
> sed -i '55d' /root/topems/pnpm-lock.yaml    # 删除重复键行后重试
> pnpm install --frozen-lockfile
> ```

---

## 7. 数据库准备

```bash
# 1. 启动 PG 并调大连接数（修复点 #2：29 服务 × 20 池逼近 100 上限）
systemctl enable --now postgresql
PGVER=$(ls /etc/postgresql)    # 18
sed -i 's/^max_connections.*/max_connections = 600/' /etc/postgresql/$PGVER/main/postgresql.conf
systemctl restart postgresql
grep '^max_connections' /etc/postgresql/$PGVER/main/postgresql.conf   # 600

# 2. 建角色 / 库 / 扩展
sudo -u postgres psql -c "CREATE ROLE topems LOGIN SUPERUSER PASSWORD 'topems_secret';"
sudo -u postgres createdb -O topems topems
sudo -u postgres psql -d topems -c "CREATE EXTENSION IF NOT EXISTS vector; CREATE EXTENSION IF NOT EXISTS \"uuid-ossp\";"

# 3. 补建 iam / ticket schema（修复点 #6/#8：init-db 不覆盖这两个 schema）
sudo -u postgres psql -d topems -c "CREATE SCHEMA IF NOT EXISTS iam; CREATE SCHEMA IF NOT EXISTS ticket;"
```

**验证**

```bash
sudo -u postgres psql -d topems -tAc "SELECT count(*) FROM information_schema.schemata"    # ≥ 2（iam/ticket 已建）
sudo -u postgres psql -d topems -tAc "SELECT extname FROM pg_extension"                       # vector、uuid-ossp
```

---

## 8. 部署产物落位

```bash
# 1. 服务用户与目录
id -u topems >/dev/null 2>&1 || useradd -r -m -s /usr/sbin/nologin topems
mkdir -p /opt/topems/{bin,web,config,svc,logs,data,lib,offline_tiles}

# 2. 二进制：target/release/topems-<svc> → /opt/topems/bin/<svc>-service（重命名规范）
#    以 systemd units 名单驱动，确保 29 个一一对应（unified-core → unified-core-service）
cd /root/topems
for u in deploy/systemd/topems-*.service; do
  svc=$(basename "$u" .service); svc=${svc#topems-}
  if [[ -f "target/release/topems-$svc" ]]; then
    cp -a "target/release/topems-$svc" "/opt/topems/bin/$svc-service"
  elif [[ -f "target/release/$svc" ]]; then
    cp -a "target/release/$svc" "/opt/topems/bin/$svc-service"
  else
    echo "MISSING: $svc"
  fi
done
chmod 0755 /opt/topems/bin/*-service
ls /opt/topems/bin/*-service | wc -l    # 29

# 3. 前端 dist
cp -a /root/topems/apps/web/dist/. /opt/topems/web/

# 4. 每服务工作目录（systemd WorkingDirectory 依赖）
for f in /opt/topems/bin/*-service; do
  name=$(basename "$f" -service)
  mkdir -p "/opt/topems/svc/$name"
done

# 5. 29 个 <svc>.env（模板生成 + 关键值替换 + 密钥 + 修复点 #5 monitor 端口）
cp /root/topems/config/env/_template.env.example /opt/topems/config/.env.template
for u in deploy/systemd/topems-*.service; do
  svc=$(basename "$u" .service); svc=${svc#topems-}
  [[ -f "/opt/topems/config/$svc.env" ]] || cp /opt/topems/config/.env.template "/opt/topems/config/$svc.env"
done

# 关键值统一替换（数据库连接 / CORS）
sed -i "s|^DATABASE_URL=.*|DATABASE_URL=postgresql://topems:topems_secret@localhost:5432/topems|" /opt/topems/config/*.env
sed -i "s|^CORS_ALLOWED_ORIGINS=.*|CORS_ALLOWED_ORIGINS=http://localhost:3000,http://localhost:8000|" /opt/topems/config/*.env

# 生成一次强随机密钥，写入全部 env（JWT/SESSION/插件令牌）
JWT=$(openssl rand -hex 32); JWT_R=$(openssl rand -hex 32); SESS=$(openssl rand -hex 32); PLUG=$(openssl rand -hex 32)
sed -i "s|^JWT_SECRET=.*|JWT_SECRET=$JWT|"                 /opt/topems/config/*.env
sed -i "s|^JWT_REFRESH_SECRET=.*|JWT_REFRESH_SECRET=$JWT_R|" /opt/topems/config/*.env
sed -i "s|^SESSION_SECRET=.*|SESSION_SECRET=$SESS|"        /opt/topems/config/*.env
sed -i "s|^PLUGIN_REGISTRATION_TOKEN=.*|PLUGIN_REGISTRATION_TOKEN=$PLUG|" /opt/topems/config/*.env

# 修复点 #5：monitor.env 端口 8000 → 8095（与 unified-core 抢端口）
sed -i 's/^MONITOR_PORT=8000/MONITOR_PORT=8095/' /opt/topems/config/monitor.env

# 修复点 #9 预防：LF 行尾（从 Windows 拷贝的模板可能有 CRLF）
sed -i 's/\r$//' /opt/topems/config/*.env

# 6. systemd units + topems.target（修复点 #4：修正 unified-core ExecStart）
cp /root/topems/deploy/systemd/topems-*.service /etc/systemd/system/
cp /root/topems/deploy/systemd/topems.target    /etc/systemd/system/
sed -i 's#/opt/topems/bin/topems-unified-core#/opt/topems/bin/unified-core-service#' \
  /etc/systemd/system/topems-unified-core.service
grep '^ExecStart' /etc/systemd/system/topems-unified-core.service   # /opt/topems/bin/unified-core-service

# 7. nginx：自写 3000 版 conf（仓库 topems.conf 是 443/80 对外版，见附录 B）
cp /etc/nginx/conf.d/topems-local.conf /etc/nginx/conf.d/topems-local.conf.bak.$(date +%s) 2>/dev/null || true
cat > /etc/nginx/conf.d/topems-local.conf <<'NGINX_EOF'
# TOPEMS 本机生产验证配置（WSL Ubuntu）：3000 → BFF 8099 + 静态前端
limit_req_zone $binary_remote_addr zone=api_per_ip:10m rate=10r/s;
limit_conn_zone $binary_remote_addr zone=conn_per_ip:10m;
limit_req_status 429;
limit_conn_status 429;

upstream server_service {
    ip_hash;
    server 127.0.0.1:8099 max_fails=3 fail_timeout=30s;
    keepalive 64;
}

server {
    listen 3000;
    server_name _;
    root /opt/topems/web;
    index index.html;

    client_max_body_size 100M;
    client_body_timeout 60s;
    keepalive_timeout 75s;
    server_tokens off;

    gzip on;
    gzip_vary on;
    gzip_static on;
    gzip_min_length 1024;
    gzip_types text/plain text/css application/json application/javascript text/xml application/xml image/svg+xml image/x-icon;

    location / {
        try_files $uri $uri/ /index.html;
        expires 1y;
        add_header Cache-Control "public, immutable";
    }

    location /assets/ {
        root /opt/topems/web;
        expires 1y;
        add_header Cache-Control "public, immutable";
    }

    location /api/ {
        limit_req zone=api_per_ip burst=20 nodelay;
        limit_conn conn_per_ip 20;
        proxy_pass http://server_service;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_redirect off;
        proxy_connect_timeout 10s;
        proxy_send_timeout 60s;
        proxy_read_timeout 60s;
    }

    location ~ ^/api/(erp|finance|ai|hrm|pm|crm|mes|pdm|scm|wms|srm|qms|lims|ehs|rd|bi|analytics|portal|mobile|gis|integration|tms|search|communication|ticket|master-data)/v1/(.*)$ {
        rewrite ^/api/([^/]+)/v1/(.*)$ /api/$1/$2 last;
    }
    location ~ ^/api/core/(iam|flow|file|mail|im|notification|master|migration|comm|help)/v1/(.*)$ {
        rewrite ^/api/core/([^/]+)/v1/(.*)$ /api/core/$1/$2 last;
    }

    location /health {
        proxy_pass http://server_service/health;
        access_log off;
    }
}
NGINX_EOF
nginx -t    # 必须输出 syntax is ok + test is successful

# 8. 修复点 #3：GIS unit 的 ReadWritePaths 依赖 offline_tiles 目录（已建）；归属修正
chown -R topems:topems /opt/topems
```

**初始化数据库（19 schemas / 568 表）**

```bash
# 用 unified-core 二进制 + 其 env 执行 --init-db
set -a; source /opt/topems/config/unified-core.env; set +a
runuser -u topems -- env DATABASE_URL="$DATABASE_URL" /opt/topems/bin/unified-core-service --init-db

# 修复点 #8：iam.users 补 4 列（源码建表 SQL 缺列，auth 查询会 500）
sudo -u postgres psql -d topems <<'SQL'
ALTER TABLE iam.users ADD COLUMN IF NOT EXISTS must_change_password boolean DEFAULT false;
ALTER TABLE iam.users ADD COLUMN IF NOT EXISTS roles text[] DEFAULT '{}';
ALTER TABLE iam.users ADD COLUMN IF NOT EXISTS permissions text[] DEFAULT '{}';
ALTER TABLE iam.users ADD COLUMN IF NOT EXISTS full_name_en text;
SQL

# 验证
sudo -u postgres psql -d topems -tAc "SELECT count(*) FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog','information_schema')"   # 568
```

---

## 9. 启动与验证

```bash
# 1. 注册并启动
systemctl daemon-reload
systemctl enable --now postgresql redis-server nginx
systemctl enable topems.target
systemctl restart topems.target

# 2. 服务状态（修复点 #7：BFF 冷启动约 2 分钟，期间 /api 502 属正常）
systemctl list-units 'topems-*' --no-legend --no-pager | wc -l                     # 29
systemctl list-units 'topems-*' --state=failed --no-legend --no-pager              # 空
systemctl status topems-server -n 10

# 3. 端口
ss -ltn | grep -E ':(3000|8000|8010|8020|8040|8071|8095|8099)'

# 4. HTTP 验证（对照部署记录第六节）
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:3000/                   # 200
curl -s http://localhost:3000/api/server/health                                   # {"status":"ok","modules":30,...}
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:3000/health             # 200

# 5. 登录接口
curl -s -X POST http://localhost:3000/api/core/iam/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"admin","password":"admin123"}'                                  # {"success":true,"access_token":...}

# 6. 数据库终验
sudo -u postgres psql -d topems -tAc "SELECT count(*) FROM information_schema.schemata"   # 19
sudo -u postgres psql -d topems -tAc "SELECT count(*) FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog','information_schema')"  # 568
```

**浏览器验收**：打开 `http://localhost:3000` → 登录 admin/admin123 → 进入工作台首页（系统管理员 · 技术部）→ **首登后立即改密**。

---

## 10. 收尾（保活 / 安全 / 已知项）

**[Windows] PowerShell：WSL 保活（修复点 #7 / 运维指南：防止 WSL2 自动关闭）**

```powershell
Start-Process wsl.exe -ArgumentList "-d","Ubuntu","-u","root","--","sleep","86400" -WindowStyle Hidden `
  -RedirectStandardOutput "$env:TEMP\wslk.out" -RedirectStandardError "$env:TEMP\wslk.err"
```

**安全**

- admin/admin123 为代码回退弱口令，首登后必须改密；
- 生产建议：建库前在 `/opt/topems/config/unified-core.env` 显式设 `ADMIN_INITIAL_PASSWORD=<强口令>`。

**已知项（部署记录第八节）**

- Ollama 未装 → AI 推理接口不可用（服务本身运行正常），如需启用另装 Ollama（qwen2.5:7b / nomic-embed-text，11434）；
- `topems-unified-core` / `topems-server` 应用日志不进入 journal（记录在案，待主开发者排查日志初始化）。

---

## 11. 失败排查速查（对照部署记录第五节 9 个修复点）

| # | 现象 | 根因 | 修复命令（WSL root） |
|---|---|---|---|
| 1 | pnpm10 `ERR_PNPM_BROKEN_LOCKFILE` | lockfile body-parser 重复键 | 用 pnpm 9.15.9；`sed -i '55d' /root/topems/pnpm-lock.yaml` 后重跑 |
| 2 | PG `too many clients` | 29 服务 × 20 池逼近 100 | `sed -i 's/^max_connections.*/max_connections = 600/' /etc/postgresql/18/main/postgresql.conf` + 重启 PG |
| 3 | GIS exit 226 / NAMESPACE | unit ReadWritePaths 引用 offline_tiles 不存在 | `mkdir -p /opt/topems/offline_tiles && chown topems:topems /opt/topems/offline_tiles` |
| 4 | unified-core 203/EXEC | unit ExecStart 写死 topems-unified-core | `sed -i 's#/opt/topems/bin/topems-unified-core#/opt/topems/bin/unified-core-service#' /etc/systemd/system/topems-unified-core.service` + daemon-reload |
| 5 | monitor 抢占 8000 | monitor.env MONITOR_PORT=8000 | `sed -i 's/^MONITOR_PORT=8000/MONITOR_PORT=8095/' /opt/topems/config/monitor.env` + 重启 topems-monitor |
| 6 | topems-ticket fail-fast `schema "ticket" does not exist` | 全新库未建 ticket schema | `sudo -u postgres psql -d topems -c "CREATE SCHEMA IF NOT EXISTS ticket;"` + 重启服务 |
| 7 | nginx /api/* 502 | ①upstream 解析 IPv6 ②WSL 会话退出 VM 关闭 | ①upstream 用 `127.0.0.1:8099` ②keeper 保活（见步骤 10） |
| 8 | 登录 500（admin 无法登录） | iam.users 缺 4 列 + iam schema 缺失 | `CREATE SCHEMA iam;` + 四条 `ALTER TABLE iam.users ADD COLUMN IF NOT EXISTS ...` + 重启 unified-core |
| 9 | unified-core/server 日志静默 | tracing 未进 journal | 记录在案，待源码侧修复；用 journalctl 查其余服务定位 |
| G | `git clone/pull` 失败（`Connection was reset` / TLS） | GitHub 直连被断 | ①配代理：`WIN_HOST=$(ip route \| awk '/default/ {print $3}'); git config --global http.proxy http://$WIN_HOST:<端口>` ②SSH-443（手册 3.4）③离线兜底 `--src-tar` |

---

## 12. 脚本化部署（deploy/ 脚本用法）

> 手册第 2~9 步的手工命令已全部脚本化，位于 `deploy/` 目录。以下为各脚本用法与典型场景；脚本内容与手册命令一一对应，均已内嵌文档第五节 9 个修复点，幂等可重跑。

### 12.1 脚本体系总览

| 脚本 | 职责 | 对应手册步骤 | 运行位置 |
|---|---|---|---|
| `build-deploy.sh` | 源码版一键部署：编译 → 前端构建 → 组装 → 安装验证 | 3~9（一键） | WSL root（本机或目标机） |
| `setup-build-env.sh` | 编译前置环境：Rust(nightly-2026-07-01)+rsproxy、protoc、pnpm 9.15.9 | 4、6 前置 | WSL root（一次性） |
| `ssh-install.sh` | 离线包安装：apt 依赖 / 建库 / schema+iam 补丁 / 落位 / systemd / 验证 | 2、7、8、9 | WSL root |
| `update.sh` | 更新部署：`--package` 离线增量 / `--build` 在线编译 / `--rollback` 回滚 | 日常更新 | WSL root |
| `setup-windows.ps1` | 局域网访问：portproxy + 防火墙放行 + WSL keeper 保活 | 10（局域网版） | Windows（管理员 PowerShell） |
| `repack.sh` | 代码更新编译后重新打离线包（覆盖 deploy/topems-wsl-offline.tar.gz） | 附录 C | WSL root |
| `verify-pkg.sh` | 离线包完整性校验（29 bin / units / env / nginx / 脚本 / web） | 附录 C | WSL root |
| `topems-local.conf` | nginx 3000 版配置（独立配置文件，由脚本自动携带） | 8-7 | 配置文件 |

### 12.2 场景一：本机从零脚本化部署（替代手工 2~9 步）

前置：源码**从 GitHub 拉取**（手册第 3 节）；`/root/topems` 不存在时脚本自动 `git clone`，已存在时自动 `git pull`。

```bash
# 全新机一条龙：GitHub 拉源码 + 装编译环境 + 编译 + 部署 + 验证
bash /mnt/c/tywork/topems0929/topems/deploy/build-deploy.sh \
  --install-env --lan-ip 192.168.x.x

# 指定仓库地址/分支（默认 https://github.com/paulwy/TOPEMS.git / main）：
bash /mnt/c/tywork/topems0929/topems/deploy/build-deploy.sh \
  --git-url https://github.com/paulwy/TOPEMS.git --git-branch main

# 已装过编译环境：
bash /mnt/c/tywork/topems0929/topems/deploy/build-deploy.sh

# GitHub 直连不通时的离线兜底（--src-tar 仅此时用）：
bash /mnt/c/tywork/topems0929/topems/deploy/build-deploy.sh --src-tar /mnt/c/topems-src.tar.gz

# 只重装不重编译（staging 仍在 /root/topems-package 时）：
bash /mnt/c/tywork/topems0929/topems/deploy/build-deploy.sh --skip-build
```

> Git 拉取失败时脚本会打印对策提示（配代理 / SSH-443 / --src-tar），详见手册第 3 节。

执行链（对应手册步骤）：检查/解压源码(3) → 工具链检查(4) → `cargo build --release`(5) → pnpm 构建(6) → 组装 staging（二进制重命名 `<svc>-service`、env 生成+密钥、monitor 8095、systemd units、nginx conf）(8) → 调 `ssh-install.sh` 完成建库/schema/iam 补丁/启动验证(7/8/9)。报错修好后重跑即可（幂等）。

### 12.3 场景二：局域网目标机（SSH + 离线包）

**① 脚本与离线包传输（本机 PowerShell）**

> 目标机前置（新机器必做）：①确认发行版名 `wsl -l -v`，非 `Ubuntu` 则替换下文所有 `-d Ubuntu`；②确认 systemd 已启用：`wsl -d Ubuntu -u root -- systemctl is-system-running`，报 "System has not been booted with systemd" 时执行 `printf '[boot]\nsystemd=true\n' > /etc/wsl.conf` 并在目标机 `wsl --shutdown` 后重进。

```powershell
# 方式一（推荐）：一次传整个 deploy 目录，含全部脚本 + 离线包
scp -r "C:\tywork\topems0929\topems\deploy" "<用户>@<目标机IP>:C:/deploy"

# 方式二：按最小集逐文件传（离线包已内含 ssh-install.sh/update.sh/setup-build-env.sh/
#        setup-windows.ps1/topems-local.conf，只需补 build-deploy.sh；repack/verify 目标机可选）
scp "C:\tywork\topems0929\topems\deploy\build-deploy.sh" "<用户>@<目标机IP>:C:/deploy/"
scp "C:\tywork\topems0929\topems\deploy\topems-wsl-offline.tar.gz" "<用户>@<目标机IP>:C:/deploy/"

# 验证已到位（登录目标机）
ssh "<用户>@<目标机IP>" "dir C:\deploy"
```

> 说明：scp 目标路径用正斜杠 `C:/deploy`；OpenSSH 只能写 Windows 盘，脚本经 `/mnt/c/deploy/` 供 WSL 访问，无需进 WSL 内部文件系统。目标机 WSL 内确认：`ls /mnt/c/deploy/`。

**② 安装（目标机 ssh 登录后）**

```powershell
# 全新安装（含 --lan-ip 追加 CORS）
wsl -d Ubuntu -u root -- bash -c "mkdir -p /root/topems-deploy && tar -xzf /mnt/c/deploy/topems-wsl-offline.tar.gz -C /root/topems-deploy && bash /root/topems-deploy/ssh-install.sh --lan-ip <目标机局域网IP>"

# 局域网访问适配（管理员 PowerShell）
powershell -ExecutionPolicy Bypass -File C:\deploy\setup-windows.ps1
```

> 与《TOPEMS-SSH部署指导-20261029.md》Step 2~4 一致；目标机也可改用 `build-deploy.sh --git-url ...` 走 GitHub 拉取 + 源码在线编译（需先 `setup-build-env.sh`，GitHub 直连失败按手册第 3 节配代理/SSH-443）。

### 12.4 场景三：日常更新（代码更新后）

```bash
# 离线增量更新（新包已 scp 到目标机；config 默认不动，CORS/密钥保持）
bash /mnt/c/deploy/update.sh --package /mnt/c/deploy/topems-wsl-offline.tar.gz

# 目标机在线编译更新（git pull + cargo + pnpm + 覆盖 + 重启）
bash /mnt/c/deploy/update.sh --build --branch main

# 回滚到最近一次更新前备份
bash /mnt/c/deploy/update.sh --rollback
```

> 更新不重建数据库；每次更新自动备份 bin/web 到 `/opt/topems/backup/<时间戳>/`。

### 12.5 注意事项

1. 所有 `.sh` 脚本以 root 在 WSL 内执行；`setup-windows.ps1` 在目标 Windows 管理员 PowerShell 执行。
2. 脚本幂等可重跑，**不会清库**（`ssh-install.sh` / `update.sh` 重跑不删数据）。
3. 源码统一**从 GitHub 拉取**（手册第 3 节）；直连失败先配代理（`git config --global http.proxy http://$WIN_HOST:<端口>`）或 SSH-443，离线 tar 仅为兜底。
4. 脚本已内嵌 9 个修复点（max_connections=600、monitor 8095、iam/ticket schema、iam.users 4 列、unified-core ExecStart、offline_tiles、nginx 127.0.0.1、keeper 保活、lockfile 重复键提示）。
5. `build-deploy.sh` 依赖同目录的 `ssh-install.sh`、`setup-build-env.sh`、`topems-local.conf`，迁移/拷贝脚本时请整目录拷贝。
6. 新机器首次执行前建议先 `bash -n <脚本>` 校验语法；执行中报错贴输出即可定位（对照第 11 节速查表）。

---

## 附录 A：29 个服务名与端口对照（env 模板权威值）

| 服务 | 端口 | 服务 | 端口 | 服务 | 端口 |
|---|---|---|---|---|---|
| unified-core | 8000 | finance | 8011 | BI | 8060 |
| ERP | 8010 | AI | 8013 | portal | 8063 |
| HRM | 8020 | PM | 8023 | CRM | 8029 |
| MES | 8030 | PDM | 8031 | SCM | 8040 |
| WMS | 8041 | SRM | 8042 | QMS | 8050 |
| LIMS | 8051 | EHS | 8052 | RD | 8053 |
| mobile | 8070 | GIS | 8071 | integration | 8072 |
| master-data | 8090 | **monitor** | **8095**（修复后） | **topems-server(BFF)** | **8099** |
| nginx(前端) | 3000 | | | | |

其余服务（analytics、communication、search、ticket、tms、plugin-registry、ai、pm、portal、mobile 等）随 BFF 经 nginx `/api/*` 反代访问，不直接对外。

## 附录 B：nginx 3000 版 conf 说明

- 已部署机位置：`/etc/nginx/conf.d/topems-local.conf`（内容即步骤 8-7 的 heredoc）；
- 仓库 `deploy/nginx/topems.conf` 是 **443/80 + brotli 对外版**，仅在需要对外/域名暴露时启用（部署记录第八节 #6）；
- 局域网/域名访问需另配：Windows portproxy + 防火墙 + env CORS 追加 `http://<IP>:3000`（见《TOPEMS-SSH部署指导-20261029.md》第 10 节与配套脚本）。

## 附录 C：部署顺序一句话版

> apt 装依赖 → 源码 tar 拷入 WSL → rustup(nightly-2026-07-01)+镜像 → `cargo build --release` → `pnpm install --frozen-lockfile && pnpm build` → PG(max_connections=600)+建库+扩展+iam/ticket schema → 产物落位(bin 重命名/web/config/systemd/nginx) → `--init-db`+iam.users 补列 → `systemctl enable topems.target && restart` → 验证 29 服务/3000/health/登录 → keeper 保活 + admin 改密。
