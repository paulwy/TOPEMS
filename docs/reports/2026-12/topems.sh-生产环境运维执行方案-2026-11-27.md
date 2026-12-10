# topems.sh 生产环境运维执行方案

日期：2026-11-27

范围：在生产机执行 `reset-password` 等写操作类运维命令（同理适用于 `stop/start/restart`、迁移、备份）

前提：脚本改动尚未提交，本方案描述的 "待补能力" 均指在现有改动基础上继续追加



***

## 一、结论

生产上可以用 `topems.sh`，但**不能照搬测试环境的用法**。需要按下面三层收紧：



1. **入口层**：脚本按版本发布到 `/opt/topems/scripts`（root 只读），不在生产机就地编辑；所有执行经 SSH + sudo，带工单号。

2. **参数层**：口令一律走 stdin，不进命令行（否则进 bash history、`ps`、审计日志）；写命令必须显式声明环境与目的。

3. **收尾层**：改密后**必须吊销该用户会话**，否则旧 token 最长还能用 7 天。



***

## 二、生产机现状核查（3 个必须先处理的问题）



| 项    | 实测结果                                                                            | 风险                                      |
| ---- | ------------------------------------------------------------------------------- | --------------------------------------- |
| 配置权限 | `/opt/topems/config/*.env` 为 `-rwxr-xr-x topems:topems`，30 个文件均含 `DATABASE_URL` | 本机任意用户可读生产库口令，属高危                       |
| 服务归属 | 29 个 `topems-*.service` + `topems.target`（enabled），二进制在 `/opt/topems/bin`       | 脚本的 "仓库归属守卫" 会把生产进程判为外部进程，`stop` 会被拒    |
| 会话吊销 | `iam/auth.rs` 的 JWT 不含密码版本；`public.core_sessions` / `core_refresh_tokens` 独立于密码 | 改密后旧会话仍有效，refresh token 最长 7 倍 token 周期 |

前两项建议在首次生产运维前处理：`chmod 600` 全部 env 文件（或 640 并归入专用组），并决定脚本与 systemd 的归属边界（`TOPEMS_MODE=production` 时归属基线指向 `/opt/topems/bin`）。



***

## 三、六条执行原则



1. **口令不落命令行**：只从 stdin 或 TTY 交互输入，禁止 `reset-password admin 'P@ss'` 这种写法进生产。

2. **先只读后写入**：任何写操作前先跑 `doctor` + `db status`，并确认 DSN 指向生产库而非测试库。

3. **变更前留痕**：导出目标用户当前行（至少 `password_hash`、`status`、`locked_until`），失败可回滚。

4. **单事务、失败即止**：`ON_ERROR_STOP=1`，任一 SQL 失败不继续后续步骤。

5. **必须吊销会话**：改密后清理 `core_sessions` + `core_refresh_tokens`。

6. **口令交付留证**：临时口令 + 强制首登改密（`must_change_password=true`），交付渠道与时间进工单。



***

## 四、脚本需要补的 6 个能力



| # | 缺口          | 改法                                                                                                                       | 优先级 |
| - | ----------- | ------------------------------------------------------------------------------------------------------------------------ | --- |
| 1 | 新口令只能作为位置参数 | 支持 `--password-stdin`（从 stdin 读，不回显）；无第二参数时进 TTY 安全输入（两次确认）                                                              | P0  |
| 2 | 无法区分测试 / 生产 | 新增 `--env production`（或 `TOPEMS_ENV=production`）：要求 TTY、要求 `--reason <工单号>`、启动时打印 `host/db` 并要求输入库名确认                    | P0  |
| 3 | 改密后会话仍有效    | 新增 `--revoke-sessions`（默认在生产模式开启）：删除该用户在 `core_sessions`、`core_refresh_tokens` 的记录                                       | P0  |
| 4 | 无审计         | 写 `/var/log/topems/ops-audit.jsonl`（root:adm 0640）：时间、操作人（`SUDO_USER`）、主机、库、用户、结果、工单号；同时 `logger -t topems-ops` 进 syslog | P1  |
| 5 | 无预演         | `--dry-run`：打印将执行的 SQL、目标库、影响行数，不写库                                                                                      | P1  |
| 6 | 不能强制改密      | `--require-change`：把 `must_change_password` 置 true，配合临时口令下发                                                              | P1  |

另需补：脚本中 `service_owner` 的归属基线要随 `TOPEMS_MODE` 切换（测试 = repo `target/release`，生产 =`/opt/topems/bin`），否则生产上 `stop` 全部被拒。



***

## 五、生产执行 SOP

### Step 0 登录与预检（只读）



```
ssh ops@<生产机> && sudo -i
cd /opt/topems
export TOPEMS_ENV_FILE=/opt/topems/config/server.env
export TOPEMS_ENV=production

bash scripts/topems.sh doctor          # 环境自检，缺依赖立即中止
bash scripts/topems.sh db status       # 确认 host/db 是生产库
```

判据：`配置来源` 必须是 `/opt/topems/config/server.env`，`数据库` 必须是生产实例。任何一项不符，停止。

### Step 1 工单与通知

记录工单号、影响账号、变更窗口、回滚联系人；提前通知该账号的实际使用人（改密会使他下次登录失败）。

### Step 2 备份目标用户行



```
mkdir -p /var/backups/topems && chmod 700 /var/backups/topems
psql "$DSN" -c "\copy (select id,username,password_hash,status,must_change_password,failed_login_attempts,locked_until,updated_at from iam.users where username='admin') to '/var/backups/topems/admin_users_$(date +%F_%H%M%S).csv' csv header"
```

### Step 3 执行（口令走 stdin）



```
read -rsp '新口令: ' NEWPW; echo
printf '%s\n' "$NEWPW" | bash scripts/topems.sh reset-password admin \
  --password-stdin --require-change --revoke-sessions --reason OPS-20261127-01
unset NEWPW
```

过渡期（脚本未补 `--password-stdin` 前）可临时用 `HISTIGNORE` + 前置空格，但**仍会出现在&#x20;**`ps`**&#x20;中**，只作为最后手段。

### Step 4 验证



```
psql "$DSN" -c "select username,length(password_hash) as hash_len,must_change_password,failed_login_attempts,locked_until,updated_at from iam.users where username='admin'"
# 期望: hash_len=60, must_change_password=t, failed_login_attempts=0, locked_until=NULL
```

再用 bcrypt 回验一次（哈希与明文比对），确认有效。

### Step 5 吊销会话



```
psql "$DSN" -c "delete from public.core_refresh_tokens where user_id=(select id from iam.users where username='admin')"
psql "$DSN" -c "delete from public.core_sessions   where user_id=(select id from iam.users where username='admin')"
```

### Step 6 审计与交付



```
logger -p local0.notice -t topems-ops \
  "reset-password user=admin db=topems result=ok operator=${SUDO_USER} ticket=OPS-20261127-01 revoked_sessions=yes"
```

临时口令通过密码管理器或加密渠道交给使用人，要求首次登录立即改密；交付时间写入工单。



***

## 六、三种落地方式对比



| 方式        | 做法                                                      | 优点                | 代价                 |
| --------- | ------------------------------------------------------- | ----------------- | ------------------ |
| **A（推荐）** | 在现有 `topems.sh` + `update-admin-password.sh` 上加上述 6 个能力 | 一处入口、行为一致、可纳入现有测试 | 需改脚本并补验收用例         |
| B         | 独立运维脚本 `scripts/ops/prod-reset.sh`，只调用 psql，不动业务脚本      | 与业务脚本解耦，审计集中      | 两套入口，易漏吊销会话        |
| C         | 手工执行 SQL                                                | 零改动               | 易漏字段、无审计、口令易泄漏，不建议 |



***

## 七、回滚



| 场景          | 回滚动作                                          |
| ----------- | --------------------------------------------- |
| 密码已改但用户无法登录 | 从 Step 2 的 CSV 恢复 `password_hash`，同时清零失败计数、解锁 |
| 误改生产库       | 立即停用该账号（`is_active=false`），走备份恢复流程，不进二次改密     |
| 会话未吊销       | 补跑 Step 5 的 delete                            |



***

## 八、待确认



1. 生产库是部署在本机 PostgreSQL，还是独立实例 / RDS？决定备份与 psql 客户端位置。

2. 生产机是否有 `python3 + bcrypt`、`psql` 客户端？（脚本强依赖）

3. 是否存在多台应用节点共用一个库？决定会话吊销是否需要按节点重复。

4. 生产机是否允许把 `config/*.env` 收紧到 600？会影响哪些服务的启动身份。

5. 口令交付渠道由谁负责（密码管理器 / 加密邮件 / 纸质封存）。

6. 脚本与 systemd 的归属边界：生产上是否彻底切换为脚本托管，还是保留 systemd 并让脚本只做只读诊断。



***

## 九、实施顺序建议



1. 先收紧 `config/*.env` 权限（独立变更，可先做）。

2. 补脚本 6 个能力，在测试环境用 74 项验收集回归（新增 `--password-stdin`、`--dry-run`、`--revoke-sessions` 用例）。

3. 在生产做一次只读演练：`doctor` + `db status` + `--dry-run` 全链路。

4. 正式变更走 Step 0–6，首次只针对一个非关键账号验证。