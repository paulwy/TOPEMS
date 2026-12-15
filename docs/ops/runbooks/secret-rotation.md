# 生产密钥轮换 Runbook（JWT / 数据库口令 / 加密主密钥）

> 状态：**草案，尚未在生产执行**。JWT/DB 口令轮换需在低峰窗口并重启 `com.topems.server`；
> **ENCRYPTION_KEY / ENCRYPTION_MASTER_KEY 禁止在无重加密方案时直接轮换**（见第 5 节）。
> 关联：架构闭环方案 P0-3（凭据收敛）、P1-2（密钥轮换）。

## 1. 密钥注入架构（2026-12-15 实测）

生产服务 `com.topems.server` 的启动链：

```
launchd plist (EnvironmentVariables 只放非密配置与 TOPEMS_KEYCHAIN_KEYS)
  └─ scripts/deploy/launch-with-keychain.sh
       └─ 按 TOPEMS_KEYCHAIN_KEYS 从 macOS Keychain 取密钥并 export
            └─ bin/topems-server
```

- Keychain service 命名：`topems-<变量名小写、下划线转连字符>`。
  例：`JWT_SECRET` → `topems-jwt-secret`；`DATABASE_URL` → `topems-database-url`。
- 优先 System Keychain（开机即解锁），回退登录钥匙串；环境中已存在的值优先（dotenv/手动导出不被覆盖）。
- 当前 `TOPEMS_KEYCHAIN_KEYS`（仅变量名，非密值）：
  `DATABASE_URL`、`MIGRATE_URL`、`JWT_SECRET`、`JWT_REFRESH_SECRET`、
  `ENCRYPTION_KEY`、`ENCRYPTION_MASTER_KEY`、`SMTP_PASSWORD`。
- 已确认存在的 Keychain 项：`topems-jwt-secret`、`topems-jwt-refresh-secret`、`topems-database-url`。
- 服务工作目录为 `/Users/xingzhai`，未发现额外 `.env` 覆盖；密钥事实来源是 Keychain。
- 数据库连接（脱敏）：
  - `DATABASE_URL = postgres://topems_app:***@127.0.0.1:5432/topems_prod`
  - `MIGRATE_URL = postgres://topems_owner:***@127.0.0.1:5432/topems_prod`
  - 应用模块经本地 socket/回环以 `topems_app` 连接；**未运行 pgbouncer**，轮换无需改 pgbouncer userlist。

> 轮换后必须重启服务才会重新读取 Keychain；仅改 Keychain 不重启，运行中的进程仍用旧值。

## 2. 轮换前：备份旧值（用于回滚）

```bash
ROT_DIR="$HOME/.topems-secrets/rotation-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$ROT_DIR" && chmod 700 "$ROT_DIR"
for s in topems-jwt-secret topems-jwt-refresh-secret \
         topems-database-url topems-migrate-url; do
  security find-generic-password -s "$s" -w > "$ROT_DIR/$s.txt" 2>/dev/null || true
done
chmod 600 "$ROT_DIR"/*.txt
echo "旧值已备份到 $ROT_DIR（明文，建议轮换验证后加密归档或安全删除）"
```

## 3. JWT / Refresh 密钥轮换（会使全部会话失效）

应用使用 HS256 双密钥：`JWT_SECRET`（访问令牌）与 `JWT_REFRESH_SECRET`（刷新令牌），
见 `lib/shared-auth/src/auth.rs`（`AuthState::from_env`，生产环境缺失或使用默认弱密钥会 panic）。

**影响**：当前实现为单密钥、无 `kid`/多密钥重叠，轮换后所有已签发的 access/refresh token 验签失败，
**所有用户需重新登录**。access token 本身无状态，`logout`/撤销会话只删 `core_sessions` 行，
在 `exp` 前仍可能通过验签；轮换 JWT 密钥是“立即让全部令牌失效”的最直接手段。

```bash
# 1) 生成新密钥（hex 32 字节 = 64 字符，满足 >=32 字符）
JWT_NEW="$(openssl rand -hex 32)"
REF_NEW="$(openssl rand -hex 32)"

# 2) 写入 Keychain（推荐交互粘贴，避免出现在进程参数/历史中）
security add-generic-password -U -s topems-jwt-secret -w
#   粘贴 $JWT_NEW 后回车
security add-generic-password -U -s topems-jwt-refresh-secret -w
#   粘贴 $REF_NEW 后回车

# 3) 重启服务
launchctl kickstart -k "gui/$(id -u)/com.topems.server"

# 4) 验证
launchctl print "gui/$(id -u)/com.topems.server" | grep -E 'state =|pid ='
curl -sS -o /dev/null -w 'http=%{http_code}\n' http://127.0.0.1:8099/
```

功能验证：

- 浏览器/前端重新登录成功；
- 用轮换前签发的旧 access token 访问受保护接口应返回 401；
- 刷新令牌流程正常（新 refresh token 可换取新 access token）；
- 服务日志无 `JWT_SECRET`/签名错误。

**零停机轮换（可选增强，非本次必须）**：若未来需要不踢用户下线，需先改代码支持
“新旧双密钥验签 + `kid` 标识 + 过渡期后移除旧密钥”，再按“先加新密钥→滚动重启→观察→删旧密钥”执行。
当前不具备该能力，因此轮换窗口需接受短暂全员重登。

## 4. 数据库口令轮换（topems_app / topems_owner）

### 4.1 topems_app（应用运行账号）

```bash
# 1) 生成新口令（URL-safe，避免在连接串里做转义）
APP_PW="$(openssl rand -base64 24 | tr -d '/+=')"

# 2) 在 PG 中改口令（SQL 经 stdin，不进 argv/ps 历史；本地 peer 超管 xingzhai）
psql -h /tmp -U xingzhai -d postgres -v ON_ERROR_STOP=1 <<SQL
ALTER ROLE topems_app PASSWORD '${APP_PW}';
SQL

# 3) 用旧 URL 解析出主机/端口/库名，仅替换口令，生成新 URL 到 600 临时文件（不回显）
python3 - "$ROT_DIR/topems-database-url.txt" "$APP_PW" > "$ROT_DIR/new-database-url.txt" <<'PY'
import sys, urllib.parse
old, pw = open(sys.argv[1]).read().strip(), sys.argv[2]
p = urllib.parse.urlsplit(old)
user = urllib.parse.quote(p.username or "", safe="")
host = p.hostname or ""
port = f":{p.port}" if p.port else ""
print(f"{p.scheme}://{user}:{urllib.parse.quote(pw, safe='')}@{host}{port}{p.path}"
      + (f"?{p.query}" if p.query else ""))
PY
chmod 600 "$ROT_DIR/new-database-url.txt"

# 4) 更新 Keychain（交互粘贴文件内容最稳妥；或用 -w "$(cat ...)"，注意短暂出现在 ps）
security add-generic-password -U -s topems-database-url -w
#   粘贴 "$ROT_DIR/new-database-url.txt" 的内容

# 5) 重启并验证连接
launchctl kickstart -k "gui/$(id -u)/com.topems.server"
psql -h /tmp -U xingzhai -d postgres -Atc \
  "select usename, count(*) from pg_stat_activity where usename='topems_app' group by 1;"
```

应用各模块为本地连接池，重启后会用新口令建立连接；若日志出现 `password authentication failed`，
先核对 Keychain 中的 URL 与 PG 角色口令是否一致。

### 4.2 topems_owner（迁移/DDL 账号，MIGRATE_URL）

流程相同，角色与 Keychain 项替换为 `topems_owner` / `topems-migrate-url`：

```bash
OWNER_PW="$(openssl rand -base64 24 | tr -d '/+=')"
psql -h /tmp -U xingzhai -d postgres -v ON_ERROR_STOP=1 <<SQL
ALTER ROLE topems_owner PASSWORD '${OWNER_PW}';
SQL
# 生成新 MIGRATE_URL 并更新 topems-migrate-url，然后：
#   - 重启服务（若服务启动时也跑迁移）
#   - 按迁移流程做一次只读/演练验证（勿在生产直接跑未评审迁移）
```

> 已知独立问题：`topems_owner` 对 114 张表缺 `LOCK` 权限（见生产库权限基线）。
> 口令轮换**不改变权限**，不要把两者混为一谈；LOCK 权限修复走单独的授权/基线变更。

### 4.3 回滚

若新口令导致应用无法连接：

1. 从 `$ROT_DIR/topems-database-url.txt`（或 `topems-migrate-url.txt`）取回旧 URL；
2. 用其中的旧口令执行 `ALTER ROLE topems_app PASSWORD '<旧口令>';`；
3. 把旧 URL 写回 Keychain（`security add-generic-password -U -s ... -w`）；
4. `launchctl kickstart -k gui/$(id -u)/com.topems.server` 并确认连接恢复。

## 5. ENCRYPTION_KEY / ENCRYPTION_MASTER_KEY：禁止直接轮换

这两个密钥用于解密**已落库的密文**（如集成凭据、SMTP 口令、敏感字段等）。
在没有“按密钥版本重加密存量数据”的工具与迁移之前，直接 `ALTER`/更换会导致历史密文无法解密，
属于不可逆的数据可用性事故。

- 若仅怀疑泄露：先评估影响面、轮换**外围**口令（DB/JWT/SMTP/集成 token），并制定重加密项目。
- 真正轮换主密钥需要：
  1. 盘点所有加密字段/表与密钥版本（`kid`/版本号）；
  2. 实现“旧密钥解密 → 新密钥加密”的离线/在线重加密迁移（可分批、可续跑、可校验）；
  3. 双密钥并存的解密过渡期；
  4. 全量校验后再移除旧密钥。
- 该项作为独立工程任务，不在本次轮换窗口内执行。

## 6. INTERNAL_API_TOKEN（服务间调用）

`INTERNAL_API_TOKEN` 不在 `TOPEMS_KEYCHAIN_KEYS` 中，当前以明文内联在
`com.topems.server.plist` 的 `EnvironmentVariables`。它被多个模块/服务共享，轮换需要：

1. 生成新 token；
2. 同步更新所有调用方与被调方的配置（plist / 部署配置 / 密钥管理）；
3. 按依赖顺序滚动重启，避免新旧 token 混用导致 401；
4. 验证服务间调用（如 registry、内部接口）。

建议后续把它也迁入 Keychain（加入 `TOPEMS_KEYCHAIN_KEYS`），并改为按服务签发的短期凭证，
而非全局共享静态 token。本次仅记录，不自动修改 plist。

## 7. 轮换后验收清单

- [ ] `com.topems.server` 正常运行，健康检查 200，启动日志无认证/解密错误。
- [ ] 前端登录、刷新令牌、登出均正常；旧 JWT 被拒绝。
- [ ] `pg_stat_activity` 中 `topems_app` 有正常连接，无 `authentication failed`。
- [ ] 迁移账号 `topems_owner` 的只读连接/迁移预检通过。
- [ ] 备份目录 `$ROT_DIR` 已按要求加密归档或安全删除（不要长期明文留存）。
- [ ] 轮换时间、操作人、影响窗口记录到 `releases/RELEASES.md` 或运维变更记录。

## 8. 窗口与影响汇总

| 轮换项 | 是否需重启 | 业务影响 | 可否零停机 |
|---|---|---|---|
| JWT_SECRET / REFRESH_SECRET | 是（重启服务） | 全部用户需重新登录 | 否（需先做双密钥/kid 改造） |
| topems_app 口令 | 是（重启服务） | 重启瞬间连接中断，连接池自动重连 | 可滚动/双口令过渡（需应用支持） |
| topems_owner 口令 | 迁移/发布时 | 仅影响迁移与发布流程 | 视迁移执行方式 |
| ENCRYPTION_KEY / MASTER_KEY | — | **直接轮换会导致密文不可解** | 需重加密项目，禁止直接换 |
| INTERNAL_API_TOKEN | 滚动重启 | 服务间调用短暂失败 | 需双 token 过渡 |
