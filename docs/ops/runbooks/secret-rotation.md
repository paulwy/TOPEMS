# 生产密钥轮换 Runbook（JWT / 数据库口令 / 加密主密钥）

> 状态：**轮换操作（JWT / DB 口令 / 加密主密钥）仍为草案，尚未在生产执行**；
> 唯一已执行的是 §6.1 的 `INTERNAL_API_TOKEN`「同值迁入 Keychain + 去内联」（2026-12-15 生产变更，含回滚备份）。
> JWT/DB 口令轮换需在低峰窗口并重启 `com.topems.server`；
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
- 当前 `TOPEMS_KEYCHAIN_KEYS`（仅变量名，非密值；2026-12-15 起为 8 键）：
  `DATABASE_URL`、`MIGRATE_URL`、`JWT_SECRET`、`JWT_REFRESH_SECRET`、
  `ENCRYPTION_KEY`、`ENCRYPTION_MASTER_KEY`、`SMTP_PASSWORD`、`INTERNAL_API_TOKEN`。
- **plist 里的值必须用空白分隔**（例如 `DATABASE_URL MIGRATE_URL JWT_SECRET ...`），**不要用逗号**：`launch-with-keychain.sh` 按空白切词，逗号会让整串被当成一个非法键、所有密钥都不注入。脚本已兼容把逗号归一化为空格，但规范写法仍是空格；本文正文用「、」枚举仅为阅读，不是 plist 取值格式。
- 已逐一实测存在、且 account=`topems` 的 Keychain 项（共 5 个）：`topems-jwt-secret`、`topems-jwt-refresh-secret`、`topems-database-url`、`topems-migrate-url`、`topems-internal-api-token`。
- **上述 5 个 Keychain 项的 account 均为 `topems`**（2026-12-15 用 `security find-generic-password -s <svc>` 实测；`topems-internal-api-token` 为 §6.1 迁移时写入）。更新时必须带同一个 `-a topems`，否则会新增一条同 service、不同 account 的条目，而读取端只按 service 匹配，可能读到旧值（见 §2.1）。
- 其余 3 个注入键 `ENCRYPTION_KEY`、`ENCRYPTION_MASTER_KEY`、`SMTP_PASSWORD` 在 §6.1 重载后经“进程环境值与 Keychain 一致”确认可用，但当时未逐一记录其 account；更新前先按 §2.1 的 `keychain_account` 读出实际 account，不要假设一定是 `topems`。
- 服务工作目录为 `/Users/xingzhai`，未发现额外 `.env` 覆盖；密钥事实来源是 Keychain。
- 数据库连接（脱敏）：
  - `DATABASE_URL = postgres://topems_app:***@127.0.0.1:5432/topems_prod`
  - `MIGRATE_URL = postgres://topems_owner:***@127.0.0.1:5432/topems_prod`
  - 应用模块经本地 socket/回环以 `topems_app` 连接；**未运行 pgbouncer**，轮换无需改 pgbouncer userlist。

> 轮换后必须重启服务才会重新读取 Keychain；仅改 Keychain 不重启，运行中的进程仍用旧值。

### 2.1 Keychain 写入规范（account 对齐 + 读回校验）

`security add-generic-password -U -s <svc> -w` 若不带 `-a`，会按“service+account”建键：
当现有条目带 account（本机为 `topems`）时，`-U` 更新不到它，只会**新增一条同 service、无 account 的第二条**。
而 `scripts/deploy/launch-with-keychain.sh` 读取只用 `security find-generic-password -s "$svc" -w`（只按 service），
两条并存时返回哪条不由我们决定——DB 口令场景会表现为“`ALTER ROLE` 已生效、服务重启后仍拿旧 URL → password authentication failed → 服务起不来”。

因此每次写入都按下面两步：

```bash
# 1) 读出该 service 现有 account（读不到时回退 topems）
keychain_account() {
  local svc="$1" acct
  acct="$(security find-generic-password -s "$svc" 2>/dev/null \
    | sed -n 's/.*"acct"<blob>="\([^"]*\)".*/\1/p')"
  printf '%s' "${acct:-topems}"
}

# 2) 用同一 account 覆盖写入（交互粘贴，口令不进 argv/历史），随后读回比对
#    （命令替换会去掉首尾换行；不要用 cmp，Keychain 输出带结尾换行）
update_keychain_verify() {
  local svc="$1" expected_file="$2" acct got
  acct="$(keychain_account "$svc")"
  security add-generic-password -U -s "$svc" -a "$acct" -w
  got="$(security find-generic-password -s "$svc" -w)"
  if [ -n "$expected_file" ]; then
    [ "$got" = "$(cat "$expected_file")" ] || { echo "❌ $svc 读回值与文件不一致，停止重启"; return 1; }
  fi
  echo "✅ $svc 已更新并读回一致（account=$acct）"
}
```

- 对已生成在 shell 变量里的密钥（如 JWT），把 `expected_file` 换成“变量内容”比对：
  `[ "$(security find-generic-password -s "$svc" -w)" = "$JWT_NEW" ]`。
- 若确需非交互从文件写入（会短暂出现在 `ps`/argv），用
  `security add-generic-password -U -s "$svc" -a "$acct" -w "$(cat "$file")"`，
  写完同样必须读回比对；优先交互粘贴。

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

# 2) 写入 Keychain（带同一 account，交互粘贴；写完读回比对）
JWT_ACCT="$(keychain_account topems-jwt-secret)"
security add-generic-password -U -s topems-jwt-secret -a "$JWT_ACCT" -w
#   粘贴 $JWT_NEW 后回车
[ "$(security find-generic-password -s topems-jwt-secret -w)" = "$JWT_NEW" ] \
  || { echo "❌ JWT_SECRET 读回不一致，停止"; exit 1; }

REF_ACCT="$(keychain_account topems-jwt-refresh-secret)"
security add-generic-password -U -s topems-jwt-refresh-secret -a "$REF_ACCT" -w
#   粘贴 $REF_NEW 后回车
[ "$(security find-generic-password -s topems-jwt-refresh-secret -w)" = "$REF_NEW" ] \
  || { echo "❌ JWT_REFRESH_SECRET 读回不一致，停止"; exit 1; }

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
# 1) 生成新口令（URL-safe，避免在连接串里做转义；仅含字母数字，避免 SQL 引号问题）
APP_PW="$(openssl rand -base64 24 | tr -d '/+=')"

# 2) 在 PG 中改口令（SQL 经 stdin，不进 argv/ps 历史；本地 peer 超管 xingzhai）
psql -h /tmp -U xingzhai -d postgres -v ON_ERROR_STOP=1 <<SQL
ALTER ROLE topems_app PASSWORD '${APP_PW}';
SQL

# 3) 用旧 URL 解析出主机/端口/库名，仅替换口令，生成新 URL 到 600 临时文件（不回显）。
#    口令通过环境变量传给 python，不放在命令行参数里（避免 ps 可见）。
APP_PW="$APP_PW" python3 - "$ROT_DIR/topems-database-url.txt" > "$ROT_DIR/new-database-url.txt" <<'PY'
import os, sys, urllib.parse
old = open(sys.argv[1]).read().strip()
pw = os.environ["APP_PW"]
p = urllib.parse.urlsplit(old)
user = urllib.parse.quote(p.username or "", safe="")
host = p.hostname or ""
port = f":{p.port}" if p.port else ""
print(f"{p.scheme}://{user}:{urllib.parse.quote(pw, safe='')}@{host}{port}{p.path}"
      + (f"?{p.query}" if p.query else ""))
PY
chmod 600 "$ROT_DIR/new-database-url.txt"

# 4) 更新 Keychain（带同一 account；推荐交互粘贴文件内容，避免口令进 argv）
DB_ACCT="$(keychain_account topems-database-url)"
security add-generic-password -U -s topems-database-url -a "$DB_ACCT" -w
#   粘贴 "$ROT_DIR/new-database-url.txt" 的内容
# 读回校验：必须与文件完全一致，否则不重启
[ "$(security find-generic-password -s topems-database-url -w)" = "$(cat "$ROT_DIR/new-database-url.txt")" ] \
  || { echo "❌ DATABASE_URL 读回不一致，停止重启"; exit 1; }

# 5) 重启并验证连接
launchctl kickstart -k "gui/$(id -u)/com.topems.server"
psql -h /tmp -U xingzhai -d postgres -Atc \
  "select usename, count(*) from pg_stat_activity where usename='topems_app' group by 1;"
```

应用各模块为本地连接池，重启后会用新口令建立连接；若日志出现 `password authentication failed`，
先核对 Keychain 中的 URL（含 account 是否唯一、读回值是否等于新文件）与 PG 角色口令是否一致。

### 4.2 topems_owner（迁移/DDL 账号，MIGRATE_URL）

流程相同，角色与 Keychain 项替换为 `topems_owner` / `topems-migrate-url`，同样必须带 `-a topems` 并读回校验：

```bash
OWNER_PW="$(openssl rand -base64 24 | tr -d '/+=')"
psql -h /tmp -U xingzhai -d postgres -v ON_ERROR_STOP=1 <<SQL
ALTER ROLE topems_owner PASSWORD '${OWNER_PW}';
SQL
# 生成新 MIGRATE_URL（同样用环境变量传口令）并更新 topems-migrate-url：
#   - 重启服务（若服务启动时也跑迁移）
#   - 按迁移流程做一次只读/演练验证（勿在生产直接跑未评审迁移）
```

> 已知独立问题：`topems_owner` 对 114 张表缺 `LOCK` 权限（见生产库权限基线）。
> 口令轮换**不改变权限**，不要把两者混为一谈；LOCK 权限修复走单独的授权/基线变更。

### 4.3 回滚

若新口令导致应用无法连接：

1. 从 `$ROT_DIR/topems-database-url.txt`（或 `topems-migrate-url.txt`）取回旧 URL；
2. 用其中的旧口令执行 `ALTER ROLE topems_app PASSWORD '<旧口令>';`；
3. 把旧 URL 写回 Keychain（同样 `security add-generic-password -U -s ... -a topems -w` 并读回校验）；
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

**迁移前状态（2026-12-15 实测，已由 §6.1 变更）**：`INTERNAL_API_TOKEN` 曾以明文内联在生产
`~/Library/LaunchAgents/com.topems.server.plist` 的 `EnvironmentVariables`（值长度 65），
且**不在** `TOPEMS_KEYCHAIN_KEYS`（迁移前为 7 个键；§6.1 迁移后为 §1 的 8 个键）。
它被多个模块/服务共享，**值轮换**（非“同值迁移”）需要：

1. 生成新 token（或先做“同值迁移到 Keychain”，不轮换）；
2. 同步更新所有调用方与被调方的配置（plist / 部署配置 / 密钥管理）；
3. 按依赖顺序滚动重启，避免新旧 token 混用导致 401；
4. 验证服务间调用（如 registry、内部接口）。

### 6.1 已执行变更：INTERNAL_API_TOKEN 同值迁入 Keychain（2026-12-15，含回滚）

> 本节是**已在生产执行**的变更记录（不是待执行草案）。迁移只做“同值搬家 + 去 plist 内联”，**未轮换 token**；真正的值轮换仍需按 §6 开头的依赖顺序滚动执行。

- 已把**同一个值**（未轮换，避免服务间 401）迁入 login Keychain：`topems-internal-api-token`（account=`topems`），写入后读回一致；
- 已从 `~/Library/LaunchAgents/com.topems.server.plist` 删除内联 `INTERNAL_API_TOKEN`，并把该键加入 `TOPEMS_KEYCHAIN_KEYS`（由 7 键变 8 键）；
- 已 `bootout`/`bootstrap` 重载并重启 `com.topems.server`：HTTP 200、8 个键均由 `launch-with-keychain.sh` 注入、进程环境值与 Keychain 一致、最近日志无 `password authentication failed`；
- `scripts/ci/check-launchd-secrets.sh` 已把 `INTERNAL_API_TOKEN` 纳入敏感键正则并补 `--selftest` 回归用例；迁移后真实门禁通过（27 个 topems 单元）。
- dev 单元 `com.topems.server.dev`（`ENVIRONMENT=development`、端口 8101，迁移时未运行）使用 `scripts/deploy/launch-dev-with-keychain.sh`（已入库；dev plist 与生产一致直接引用该路径，旧 `~/topems/bin` 副本保留为备份）：共享密钥循环含 `INTERNAL_API_TOKEN`（与生产同值，共用 `topems-internal-api-token`），dev plist 已去内联；下次启动即从 Keychain 注入。
- 回滚明文备份（含旧内联值与旧 7 键列表）：生产 `~/Library/LaunchAgents/com.topems.server.plist.bak-20261215-194730`、dev `com.topems.server.dev.plist.bak-20261215-194730`，以及 `~/.topems-secrets/internal-token-20261215-194730.txt`（600）。稳定观察 1–2 周后再安全删除这些备份。

**回滚步骤（仅当迁移后服务异常且确认要恢复内联方式时）**：

```bash
UID_N="$(id -u)"
# 1) 停服务并还原迁移前 plist（内含内联 token 与旧 7 键 TOPEMS_KEYCHAIN_KEYS）
launchctl bootout "gui/$UID_N/com.topems.server" 2>/dev/null || true
cp ~/Library/LaunchAgents/com.topems.server.plist.bak-20261215-194730 \
   ~/Library/LaunchAgents/com.topems.server.plist
# 2) 重新加载并重启（bootout 后立即 bootstrap 偶发 5: I/O error，等 2–3 秒重试）
launchctl bootstrap "gui/$UID_N" ~/Library/LaunchAgents/com.topems.server.plist
launchctl kickstart -k "gui/$UID_N/com.topems.server"
# 3) 验证
sleep 3
launchctl print "gui/$UID_N/com.topems.server" | grep -E 'state =|pid ='
curl -sS -o /dev/null -w 'http=%{http_code}\n' http://127.0.0.1:8099/
# 注：Keychain 中的 topems-internal-api-token 可保留（不影响回滚）；确认稳定后再决定是否删除。
```

> 运维经验：`launchctl bootout` 后立刻 `bootstrap` 偶发 `Bootstrap failed: 5: Input/output error`，等待 2–3 秒重试即可，不要反复 `kickstart`；重载后用 `launchctl print ... | grep -E 'state|pid'` 与健康检查确认。

### 6.2 标准迁移步骤（供其它环境 / 未来轮换复用）

```bash
TOKEN_DIR="$HOME/.topems-secrets"
mkdir -p "$TOKEN_DIR" && chmod 700 "$TOKEN_DIR"
TOKEN_FILE="$TOKEN_DIR/internal-token-$(date +%Y%m%d-%H%M%S).txt"
/usr/libexec/PlistBuddy -c 'Print :EnvironmentVariables:INTERNAL_API_TOKEN' \
  ~/Library/LaunchAgents/com.topems.server.plist > "$TOKEN_FILE"
chmod 600 "$TOKEN_FILE"

# 写入 Keychain（account=topems），读回校验
security add-generic-password -U -s topems-internal-api-token -a topems -w "$(cat "$TOKEN_FILE")"
[ "$(security find-generic-password -s topems-internal-api-token -w)" = "$(cat "$TOKEN_FILE")" ] \
  || { echo "读回不一致，停止"; exit 1; }

# 把 INTERNAL_API_TOKEN 加入 TOPEMS_KEYCHAIN_KEYS（保留原有键；生产迁移前为 7 键、加入后为 8 键），并删除内联值。
# 键之间用【空格】分隔，不要写逗号（launch-with-keychain.sh 虽会把逗号兼容为空格，规范仍用空格）：
#   /usr/libexec/PlistBuddy -c 'Set :EnvironmentVariables:TOPEMS_KEYCHAIN_KEYS "<原7键> INTERNAL_API_TOKEN"' <plist>
#   /usr/libexec/PlistBuddy -c 'Delete :EnvironmentVariables:INTERNAL_API_TOKEN' <plist>
# 然后 launchctl bootout/bootstrap 重载并重启服务，验证 registry 等内部调用。
```

> 上述 plist 修改与服务重启是生产变更，需在维护窗口执行并先备份 plist；本 PR 只记录流程，不自动改线上。
> 长期建议改为按服务签发的短期凭证，而非全局共享静态 token。

## 7. 轮换后验收清单

- [ ] `com.topems.server` 正常运行，健康检查 200，启动日志无认证/解密错误。
- [ ] 前端登录、刷新令牌、登出均正常；旧 JWT 被拒绝。
- [ ] `pg_stat_activity` 中 `topems_app` 有正常连接，无 `authentication failed`。
- [ ] 迁移账号 `topems_owner` 的只读连接/迁移预检通过。
- [ ] 每个被更新的 Keychain 项都已“读回值 = 预期新值”，且 account 唯一（无重复 service 条目）。
- [ ] 备份目录 `$ROT_DIR` 已按要求加密归档或安全删除（不要长期明文留存）。
- [ ] 轮换时间、操作人、影响窗口记录到 `releases/RELEASES.md` 或运维变更记录。

## 8. 窗口与影响汇总

| 轮换项 | 是否需重启 | 业务影响 | 可否零停机 |
|---|---|---|---|
| JWT_SECRET / REFRESH_SECRET | 是（重启服务） | 全部用户需重新登录 | 否（需先做双密钥/kid 改造） |
| topems_app 口令 | 是（重启服务） | 重启瞬间连接中断，连接池自动重连 | 可滚动/双口令过渡（需应用支持） |
| topems_owner 口令 | 迁移/发布时 | 仅影响迁移与发布流程 | 视迁移执行方式 |
| ENCRYPTION_KEY / MASTER_KEY | — | **直接轮换会导致密文不可解** | 需重加密项目，禁止直接换 |
| INTERNAL_API_TOKEN | 滚动重启 | 服务间调用短暂失败 | 需双 token 过渡；同值迁 Keychain 可先做 |
