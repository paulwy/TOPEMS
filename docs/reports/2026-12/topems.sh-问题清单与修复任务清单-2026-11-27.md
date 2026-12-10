# topems.sh 问题清单与修复任务清单

> 依据《topems.sh 功能测试报告》（2026-11-25）整理。
> 代码基线：`/root/topems`，HEAD `715526c4f`。
> 状态字段含义：`待修` / `待确认`（需业务或运维决策）/ `已修复`。

---

## 第一部分 问题清单

### 1.1 汇总

| 级别 | 数量 | 说明 |
|---|---|---|
| P0 阻断 | 2（已修复 2） | 会导致命令挂死或静默失效，直接影响日常运维 |
| P1 严重 | 5（已修复 4） | 影响特定服务或环境判定，存在误操作风险 |
| P2 一般 | 11（已修复 9） | 提示不准确、默认值危险、体验问题 |
| 合计 | 18 | 已修复 15，待确认 3 |

### 1.2 明细

| ID | 级别 | 摘要 | 位置 | 触发条件 | 影响 | 状态 |
|---|---|---|---|---|---|---|
| ISS-01 | P0 | `db status` 永久挂起 | `scripts/lib/db.sh` `parse_database_url`、`db_status` | `config/standalone.env` 使用 `postgresql://` scheme | 命令不可用，自动化流程卡死，需 `kill -9` | 已修复 |
| ISS-02 | P0 | `restart <服务>` 静默退出 | `scripts/topems.sh` `_parse_force_flag` | 不带 `--force` 调用 restart | 退出码 1，服务既未停也未起 | 已修复 |
| ISS-03 | P1 | `stop-all --help` 真实停机 | `scripts/topems.sh` stop-all 分发分支 | 传任意非 `--with-db` 参数 | 误停全部服务 | 已修复 |
| ISS-04 | P1 | `restart mes` 被遮蔽表阻断 | `scripts/lib/build.sh` mes 编译守卫 | public 存在 4 张同名表 | mes/APS 无法重启 | 待确认 |
| ISS-05 | P1 | 服务名别名不统一 | `config/services.yaml`、`build.sh`、`db.sh` | 使用 `analytics`/`unified-core` | `status`、`build` 报错或映射失败 | 已修复 |
| ISS-06 | P1 | 缺 cargo，doctor 仍报“环境就绪” | `scripts/lib/common.sh` doctor | root 环境无 rustup | 构建类命令全断，使用者误判 | 已修复 |
| ISS-07 | P1 | 脚本未识别服务归属 | `scripts/lib/service.sh` `status`/`stop` | systemd 与脚本托管并存 | 状态真实但控制失真（杀进程被重启） | 已修复 |
| ISS-08 | P2 | `ws check` 判定与文案矛盾 | `scripts/lib/run.sh` ws check | 端点返回 200 | 显示“0/4 可访问”误报 | 已修复 |
| ISS-09 | P2 | 空子命令提示残缺 | `scripts/topems.sh` `db`、`redis` 分支 | 只敲 `db` 或 `redis` | 输出“未知命令: ”，无法自助排查 | 已修复 |
| ISS-10 | P2 | `sqlx` 无子命令默认执行 prepare | `scripts/topems.sh` `case "${2:-prepare}"` | 只敲 `sqlx` | 直接连库刷新缓存，危险默认值 | 已修复 |
| ISS-11 | P2 | `status` PID 展示错乱 | `scripts/lib/service.sh` `get_service_pid` | 同一端口存在客户端连接 | 出现 `PID: 21612 21795 ...` 数十个 PID | 已修复 |
| ISS-12 | P2 | `ai` 裸命令退出码 1 | `scripts/topems.sh` ai 分支 | `bash topems.sh ai` | 打印了帮助却返回失败 | 已修复 |
| ISS-13 | P2 | `logs` 无服务名校验 | `scripts/lib/service.sh` `logs_service` | 传入不存在服务 | 与“日志缺失”共用提示，误导排查 | 已修复 |
| ISS-14 | P2 | 前端归属误判 | `scripts/lib/service.sh` web 相关分支 | 3000 端口为 nginx | `start/stop web` 可能误操作 nginx | 待确认 |
| ISS-15 | P2 | 密码重置脚本路径与表名过期 | `scripts/dev/update-admin-password.sh`、`scripts/topems.sh` reset-password | 口令缺失或表已迁移 | `reset-password` 直接失败；旧表 `public.core_users` 已迁至 `iam.users` | 已修复 |
| ISS-16 | P2 | `search` 缺 `ERP_URL` | 服务配置 | 启动 search | 日志持续告警“跳过投影回填” | 待确认 |
| ISS-18 | P2 | macOS 下归属守卫失效、brew 路径缺失 | `scripts/lib/common.sh` `get_pid_exe`、`scripts/lib/db.sh` 查找函数、`scripts/topems.sh` logs 提示 | 在 macOS 上运行 status/stop/db/logs | `get_pid_exe` 只认 `/proc`，macOS 返回空 → 归属一律 unknown；brew 前缀不在 PATH 时找不到 psql/redis-cli | 已修复 |
| ISS-17 | P2 | 辅助函数返回 1 触发 `set -e` 静默退出 | `scripts/lib/db.sh` `redis_auth_arg`/`find_redis_cli`/`find_psql_bin` | `REDIS_URL` 为空时调用 `db status` | 修复 ISS-01 后暴露：`db status` 停在 Redis 段并以 1 退出 | 已修复 |

---

## 第二部分 修复任务清单

### 2.1 执行总览

| 批次 | 任务 | 目标 | 预估 | 依赖 |
|---|---|---|---|---|
| 第 1 批（立即） | TASK-01、TASK-02 | 恢复 `db status` 与 `restart` | 0.5 人日 | 无 |
| 第 2 批（本周） | TASK-03、TASK-06、TASK-07 | 消除误停机、环境误判、控制失真 | 1 人日 | 无 |
| 第 3 批（本周） | TASK-05、TASK-08 ~ TASK-13 | 别名统一与体验类修正 | 0.5 人日 | 第 1 批完成 |
| 第 4 批（需确认） | TASK-04、TASK-14、TASK-15、TASK-16 | 业务与配置决策项 | 按确认结果 | 业务确认 |
| 第 5 批（已完成） | TASK-18 | macOS 归属识别、brew 路径、日志提示 | 0.3 人日 | 无 |

合计约 2.3 人日（不含第 4 批的清理与配置变更）。

### 2.2 任务详情

#### TASK-01 修复 `db status` 挂死

- **关联**：ISS-01　**优先级**：P0　**预估**：2h　**状态**：已完成（2026-11-27）
- **修改点**：
  1. `scripts/lib/db.sh` → `parse_database_url`：兼容 `postgresql://` 与 `postgres://`
  2. `scripts/lib/db.sh` → 所有 `psql` 调用：追加 `-w` 并导出 `PGCONNECT_TIMEOUT=5`
- **参考改动**：

```bash
parse_database_url() {
  local url=${1:-}
  url=${url/postgresql:\/\//postgres://}      # scheme 归一
  # 原解析逻辑不变
}

psql_q() {   # 统一入口，避免遗漏
  PGCONNECT_TIMEOUT=5 psql -w -h "$DB_HOST" -p "$DB_PORT" -U "$DB_USER" -d "$DB_NAME" "$@"
}
```

- **验证**：
  1. `timeout 30 bash scripts/topems.sh db status` 在 30 秒内返回 0；
  2. 故意写入错误口令，确认 5 秒内失败并提示“认证失败”，而非挂起；
  3. `grep -n "psql " scripts/lib/db.sh` 确认无裸 `psql` 调用。
- **完成标准**：`db status` 稳定返回、无 T 状态进程残留；`db boundary-check` 结果不变。

#### TASK-02 修复 `restart` 静默退出

- **关联**：ISS-02　**优先级**：P0　**预估**：1h　**状态**：已完成（2026-11-27）
- **修改点**：`scripts/topems.sh` → `_parse_force_flag`
- **参考改动**：

```bash
_parse_force_flag() {
  _topems_force_flag=false
  for _a in "$@"; do
    [ "$_a" = "--force" ] && _topems_force_flag=true
  done
  return 0
}
```

- **附带**：将 `--force` 计入门禁跳过的判断集合，允许 `restart <svc> --force` 单独使用。
- **验证**：
  1. `bash scripts/topems.sh restart search --force` 返回 0，PID 变化；
  2. `bash scripts/topems.sh restart search --skip-sqlx-check` 返回 0；
  3. `bash -n scripts/topems.sh` 语法检查通过；
  4. 无 `--force` 时行为与修复前一致（走门禁）。
- **完成标准**：三种写法均可用，不再出现“只打印一行门禁提示就退出”。

#### TASK-03 为写操作命令增加参数校验

- **关联**：ISS-03　**优先级**：P1　**预估**：2h　**状态**：已完成（2026-11-27）
- **修改点**：`scripts/topems.sh` 命令分发层
- **要求**：
  1. 为 `stop-all`、`start-all`、`clean`、`clean-all`、`deploy`、`restart` 建立允许参数白名单；
  2. 出现未知参数时输出用法并 `exit 2`，不执行任何动作；
  3. `--help` 统一走帮助分支并 `exit 0`。
- **验证**：`bash scripts/topems.sh stop-all --help` 只输出帮助，`status` 仍为 30/30；对 `--bogus` 参数返回 2。
- **完成标准**：误参数零副作用；`help` 覆盖全部子命令参数说明。

#### TASK-04 mes 遮蔽表治理

- **关联**：ISS-04　**优先级**：P1　**预估**：4h（含评估）　**状态**：待确认
- **前置**：业务确认 4 张 public 表（`production_lines`、`shifts`、`work_calendars`、`workshops`）是否有数据在用。
- **可选路径**：
  | 方案 | 操作 | 风险 |
  |---|---|---|
  | A 清理 | 备份后 `mes-guard --clean` | 中，可能丢历史数据 |
  | B 白名单 | 加入 `PUBLIC_ALLOWLIST` 并写明原因 | 低，但保留隐患 |
  | C 跳过 | 部署时 `MES_GUARD_SKIP=1` | 低，仅临时 |
- **验证**：`bash scripts/topems.sh restart mes` 返回 0；`status mes` 健康。
- **完成标准**：选定方案落地并在文档中留痕。

#### TASK-05 服务名别名统一

- **关联**：ISS-05　**优先级**：P1　**预估**：2h　**状态**：已完成（2026-11-27）
- **修改点**：
  1. `config/services.yaml` 增加 `aliases` 字段（如 `bi: [analytics]`、`iam: [unified-core]`）；
  2. `scripts/lib/service.sh` 增加 `resolve_service_name()`，在 `get_service_port`、`status`、`start/stop/restart`、`logs` 入口统一归一。
- **验证**：`status analytics`、`status unified-core`、`start analytics --skip-sqlx-check` 全部返回 0，输出中使用主名并标注别名。
- **完成标准**：文档、配置、脚本三处命名一致，别名仅兼容旧写法。

#### TASK-06 修正 doctor 环境判定

- **关联**：ISS-06　**优先级**：P1　**预估**：1h　**状态**：已完成（2026-11-27）
- **修改点**：`scripts/lib/common.sh` doctor
- **要求**：
  1. `rustup`/`cargo` 缺失由 WARN 升级为 FAIL，结尾不再输出“环境就绪”，改输出“运行环境就绪，构建环境缺失”；
  2. `sccache` 提示按平台分支（Linux 用 `apt` 或 `cargo install`，macOS 用 `brew`）；
  3. 返回码区分：仅运行可用返回 0，构建必需项缺失返回 1。
- **验证**：当前机器 `doctor` 返回非 0 且明确列出 4 类不可用命令；安装 rustup 后返回 0。
- **完成标准**：doctor 结论与命令实际可用性一致。

#### TASK-07 增加服务归属识别

- **关联**：ISS-07　**优先级**：P1　**预估**：4h　**状态**：已完成（2026-11-27）
- **要求**：
  1. `get_service_pid` 返回进程路径（`/proc/<pid>/exe`）；
  2. `status` 增加“归属”列：`repo`（`/root/topems/target/release`）/ `systemd`（`/opt/topems/bin`）/ `unknown`；
  3. `stop` 遇到非 repo 归属进程时警告并拒绝，除非 `--force`。
- **验证**：用 systemd 启动一个服务模拟，`status` 能标注 `systemd`，`stop` 给出拒绝提示且进程未被杀。
- **完成标准**：两套部署并存时不再出现“停不掉/杀错”的情况。

#### TASK-08 修正 `ws check` 判定

- **关联**：ISS-08　**优先级**：P2　**预估**：1h　**状态**：已完成（2026-11-27）
- **要求**：HTTP 200/101/400/426 均视为“端口连通”；仅连接失败或 5xx 计为不可达；文案随判定同步。
- **验证**：`ws check` 输出 4/4 可访问；人为关闭一个服务后显示 3/4。

#### TASK-09 补全空子命令提示

- **关联**：ISS-09　**优先级**：P2　**预估**：0.5h　**状态**：已完成（2026-11-27）
- **要求**：`db`、`redis`、`sqlx`、`ws`、`ai` 无子命令时打印该命令的子命令用法并 `exit 2`。
- **验证**：`bash scripts/topems.sh db` 输出用法，无空命令名。

#### TASK-10 移除 `sqlx` 危险默认值

- **关联**：ISS-10　**优先级**：P2　**预估**：0.5h　**状态**：已完成（2026-11-27）
- **要求**：`sqlx` 裸调用改为输出用法并退出，`prepare` 必须显式指定。
- **验证**：`bash scripts/topems.sh sqlx` 退出 2，不连接数据库、不写 `.sqlx`。

#### TASK-11 修正 PID 显示

- **关联**：ISS-11　**优先级**：P2　**预估**：1h　**状态**：已完成（2026-11-27）
- **要求**：`get_service_pid` 优先按端口（`ss -lntp`）取 PID；兜底 `pgrep -f -x` 精确匹配可执行路径；多命中时取最新启动者并在输出中标注“多实例”。
- **验证**：`status` 每个服务仅显示单个 PID；人为起两个实例时显示“多实例 (2)”。

#### TASK-12 修正 `ai` 退出码

- **关联**：ISS-12　**优先级**：P2　**预估**：0.5h　**状态**：已完成（2026-11-27）
- **要求**：帮助输出返回 0；`ai status` 在 Ollama 缺失时返回 0 并提示“未安装，相关能力不可用”。

#### TASK-13 `logs` 增加服务名校验

- **关联**：ISS-13　**优先级**：P2　**预估**：0.5h　**状态**：已完成（2026-11-27）
- **要求**：先 `resolve_service_name` 校验，不存在时报“服务不存在，可用 list 查看”；仅校验通过才检查日志文件。
- **验证**：`logs nosuchsvc` 提示服务不存在；`logs mes` 正常。

#### TASK-14 前端归属与端口修正

- **关联**：ISS-14　**优先级**：P2　**预估**：1h　**状态**：待确认
- **要求**：识别 3000 端口进程归属（nginx / 脚本构建产物），`start/stop web` 对 nginx 场景提示“由系统服务提供，请使用 systemctl”，并拒绝操作。

#### TASK-15 修复密码重置链路

- **关联**：ISS-15　**优先级**：P2　**预估**：2h　**状态**：已完成（2026-11-27）
- **修改点**：
  1. `scripts/topems.sh` reset-password：口令来源优先级调整为 `DB_PASSWORD` → `config/env/*.env` 的 `DATABASE_URL` → 交互输入，不再读取已废弃的 `config/standalone.env`；
  2. `scripts/dev/update-admin-password.sh`：目标表由 `public.core_users` 改为 `iam.users`，写入 `password_hash`、`password_changed_at`、`must_change_password=false`，并清零失败次数/解锁；
  3. 传递哈希时改用 `psql -f` 或 stdin，避免 `su -c` 二次展开破坏 bcrypt 串。
- **验证**：`bash scripts/topems.sh reset-password admin 'Test@1234'` 返回 0；用新口令登录成功；日志无口令明文。
- **完成标准**：不依赖手写 SQL 即可完成重置。

#### TASK-16 配置补齐（DB_PASSWORD 与 ERP_URL）

- **关联**：ISS-15、ISS-16　**优先级**：P2　**预估**：1h　**状态**：待确认
- **要求**：
  1. 在 `config/env/` 下新建/补全 standalone 配置，`DATABASE_URL` 使用 `postgres://` scheme 且口令与库一致；
  2. 设置并持久化 `DB_PASSWORD`（写入 systemd EnvironmentFile 或 shell profile，权限 600）；
  3. 为 `search` 配置 `ERP_URL`，消除“跳过投影回填”告警。
- **验证**：`db status` 正常；`search` 日志无该告警；`env | grep DB_PASSWORD` 有值且不落明文到仓库。

---

## 第三部分 验证与回归

### 3.1 修复后必跑清单

| 序号 | 命令 | 期望 |
|---|---|---|
| 1 | `bash -n scripts/topems.sh scripts/lib/*.sh` | 语法 0 错误 |
| 2 | `bash scripts/topems.sh help` | 完整用法，退出 0 |
| 3 | `bash scripts/topems.sh doctor` | 结论与环境一致 |
| 4 | `bash scripts/topems.sh db status` | 30 秒内返回 0 |
| 5 | `bash scripts/topems.sh db boundary-check` | 24 服务 PASS |
| 6 | `bash scripts/topems.sh status` | 30/30，单 PID |
| 7 | `bash scripts/topems.sh restart search --force` | 返回 0，PID 变化 |
| 8 | `bash scripts/topems.sh stop-all --help` | 仅输出帮助，服务不受影响 |
| 9 | `bash scripts/topems.sh start-all --skip-sqlx-check` | 30/0 |
| 10 | `bash scripts/topems.sh logs mes 50` | 正常输出 |
| 11 | `bash scripts/topems.sh ws check` | 4/4 可访问 |
| 12 | `bash scripts/topems.sh sqlx` | 输出用法，退出 2 |

### 3.2 回归风险点

| 风险 | 说明 | 缓解 |
|---|---|---|
| 解析改动影响其他 DSN | `db.sh` 多处复用 `parse_database_url` | 保留 `postgres://` 原路径，新增 case 分支，先跑 `db boundary-check` |
| `set -e` 与新增函数 | 任何返回 1 的辅助函数都会中止脚本 | 辅助函数统一显式 `return 0` |
| 参数校验过严 | 可能拦住现有运维脚本调用 | 先在测试副本验证，再合并 |
| 服务归属判定误报 | `/proc/<pid>/exe` 需权限 | 无权限时降级为 `unknown` 并提示 |

### 3.3 回滚

所有改动集中在 `scripts/topems.sh` 与 `scripts/lib/*.sh`，按文件 `git checkout --` 即可回滚；配置项变更前先备份到 `config/env/*.env.bak`，确认无误后再删除备份。

---

## 第四部分 已实施修复（2026-11-27）

### 4.1 改动清单

基线说明：修复时 `/root/topems` 的 HEAD 已是 `1267b3891`（此前报告的 `715526c4f` 已过期），`scripts/` 目录下仅 `scripts/dev/update-admin-password.sh` 有本地改动，本次未触碰该文件。

| 文件 | 改动 | 关联 |
|---|---|---|
| `scripts/topems.sh` | `_parse_force_flag` 改为遍历参数并显式 `return 0`；两处调用改为 `"${@:3}"` | ISS-02 |
| `scripts/lib/db.sh` | `parse_database_url` 增加 `postgresql://` → `postgres://` 归一、剥离 `?sslmode=`；`db_is_ready` / `db_status` 的 psql 调用加 `-w` 与 `PGCONNECT_TIMEOUT=5`；`redis_auth_arg`/`find_redis_cli`/`find_psql_bin` 增加 `return 0` | ISS-01、ISS-17 |
| `scripts/lib/common.sh` | SQLx 门禁跳过集合增加 `--force`，提示文案同步 | ISS-02 次生问题 |

改动规模：3 文件，+24 / −8 行。备份位于 `/root/topems-patch-backup-20261127/{root_topems,mnt_c_tywork_topems0929_topems}/`。

两个副本（`/root/topems` 与 `/mnt/c/tywork/topems0929/topems`）改动完全一致（行尾归一后 `diff` 为空），均未提交。

### 4.2 验证结果

| 验证项 | 修复前 | 修复后 |
|---|---|---|
| `bash -n` 三个文件 | — | 全部 OK |
| `db status` 耗时 / 返回码 | 挂起 19–23 分钟，需 `kill -9` | 0 秒，rc=0 |
| `db status` 输出 | 无 Redis 段结果 | PG 正常 + Redis 8.0.5 |
| `restart search --skip-sqlx-check` | 静默退出 rc=1 | rc=0，PID 402415 → 403860 |
| `restart search --force` | 被门禁阻断 | rc=0，PID 403860 → 403981 |
| `restart search`（无参数） | 静默退出 | 门禁正常阻断并打印修复指引（预期行为） |
| `status` | 30/30 | 30/30（未受影响） |
| 残留 T 状态进程 | 有（psql 挂起） | 无 |

### 4.3 遗留提示

1. `db status` 已可用，但口令仍依赖 `DATABASE_URL`/`DB_PASSWORD` 注入；`config/standalone.env` 的创建与持久化（TASK-16）尚未做。
2. `--force` 现在等同于跳过 SQLx 门禁，建议在 `help` 文本中补充说明，避免误用（可并入 TASK-09 的文档修正）。
3. 改动未提交，`/root/topems` 与主仓库需分别 `git add` 后提交，避免后续 `pull` 冲突。

### 4.4 第 2 批（2026-11-27）

改动文件 4 个，两个副本一致（行尾归一后 `diff` 为空）。

| 文件 | 改动 | 关联 |
|---|---|---|
| `scripts/topems.sh` | 新增 `_assert_known_args` 参数白名单；全局 `--help`/`-h` 前置拦截；`stop-all`/`start-all`/`restart-all`/`run`/`restart`/`stop` 接入白名单；初始化 `_topems_force_flag=false` | ISS-03 |
| `scripts/lib/common.sh` | 新增 `get_pid_exe`、`service_owner`（按 `/proc/<pid>/exe` 判定 repo / systemd / other / unknown） | ISS-07 |
| `scripts/lib/service.sh` | `stop_service` 增加归属守卫（非 repo 且无 `--force` 时拒绝）；`status_service` 对非 repo 追加 `[systemd]` / `[外部进程]` 标记 | ISS-07 |
| `scripts/lib/maintain.sh` | doctor：rustup 缺失由 WARN 升为 FAIL（`fail=1`）并列出不可用命令、按平台给安装指令；sccache 提示按平台分支；成功文案改为“运行 + 构建” | ISS-06 |

白名单配置：

| 命令 | 允许参数 |
|---|---|
| `stop-all` | `--with-db` |
| `start-all` / `restart-all` / `run` | `--skip-sqlx-check --online --force --only-core --no-frontend --no-register --skip-preflight --skip=*`（`run` 额外 `--auto-build`） |
| `restart` | `--force --skip-sqlx-check --online` |
| `stop` | `--force` |

验证结果：

| 验证项 | 结果 |
|---|---|
| `stop-all --help` | rc=0，仅输出帮助，监听端口 29 → 29（不再停机） |
| `stop-all --bogus` | rc=2，端口 29 → 29 |
| `start-all --bogus` | rc=2，未执行启动 |
| `restart search --bogus` | rc=2，PID 未变化 |
| `restart search --force` / `start search --force` | rc=0，正常重启（PID 418692 → 421180） |
| `doctor` | rc=1，明确 rustup 缺失与受影响命令，给出 Linux 安装指令 |
| `status`（全 repo 托管） | 无归属标记，30/30 |
| `status search`（/opt 二进制占 8082） | `✅ search (端口 8082) 运行中 (PID: 421297) [systemd] [健康]` |
| `stop search`（systemd 托管） | rc=1，被拒绝，端口仍监听 |
| `stop search --force` | rc=0，成功停止 |
| 恢复 | repo 版 search 重新启动，残留 /opt 进程 0，30/30 |

说明：`clean`/`clean-all` 本身已有未知参数拒绝逻辑（`clean_project` 返回 1 并列出可用选项），本次未重复改造；`deploy` 会直接调用 `production-deploy.sh`，其参数语义归部署脚本所有，暂不加白名单以免误拦。

### 4.5 第 3 批（2026-11-27）

改动文件 3 个，两个副本一致。

| 文件 | 改动 | 关联 |
|---|---|---|
| `scripts/topems.sh` | 新增别名归一前置（`set --` 重写位置参数）；`_unknown_subcmd` 支持空子命令并改 rc=2；`sqlx` 裸调用改为提示用法；`logs` 增加服务名校验与前端 nginx 提示；`ai` 裸调用与 `ai status` 改为 rc=0 | ISS-05/09/10/12/13 |
| `scripts/lib/common.sh` | 新增 `_resolve_service_name` 与 `get_service_pid_count`；`get_service_pid` 改为只取 `lsof -sTCP:LISTEN` 的首个 PID | ISS-05/11 |
| `scripts/lib/service.sh` | `ws_check` 代理/后端判定接受 200、426（后端另含 403）；`status_service` 增加 `[多实例: N]` 标记 | ISS-08/11 |

验证结果：

| 验证项 | 结果 |
|---|---|
| `status analytics` | rc=0，自动归一为 `bi`（8060 健康） |
| `status unified-core` | rc=0，归一为 `iam`（8000 健康） |
| `logs analytics` | rc=0 |
| `ws check` | rc=0，`WebSocket 统计: 4/4 可访问`，无 ⚠️/❌ |
| `db`/`redis`/`sqlx`/`ws` 空调用 | 均 rc=2，提示“请指定 X 的子命令”并列出可用命令 |
| `sqlx` 裸调用 | rc=2，未连接数据库、未改 `.sqlx` |
| `logs nosuchsvc` | rc=2，提示“服务不存在” |
| `logs mes` / `logs iam` | rc=0，正常输出 |
| `logs web` | rc=1，提示前端由 nginx 托管及查看方式 |
| 裸 `ai` / `ai status` | 均 rc=0，后者提示“AI 服务未就绪” |
| `status` | 单 PID、无多实例误报（`lsof` 增加 `-sTCP:LISTEN` 后 8000 端口只算 1 个），30/30 |
| 回归 | `stop-all --help` rc=0、`restart --bogus` rc=2、`db status` rc=0 |

补充：`iam (8000)` 曾显示 `[多实例: 7]`，原因是 `lsof -ti:8000` 把**连接到 8000** 的客户端进程也计入。改为只统计 LISTEN 套接字并去重后，恢复为单 PID。

### 4.6 第 4 批（密码重置，2026-11-27）

前置说明：`scripts/dev/update-admin-password.sh` 在工作区已有本地改写（自适应版），本次在该改写基础上继续修正，未回退任何既有内容。

| 文件 | 改动 |
|---|---|
| `scripts/dev/update-admin-password.sh` | 选项位置无关解析（`-y` 可出现在位置参数之后，修复“静默忽略 `-y`”）；非交互环境无 `-y` 时直接报错退出，不再 `read` 阻塞；成功输出改为口令掩码；帮助文案补充 `reset-password` 入口 |

已由既有改写覆盖、无需再改的部分：连接串优先级（`DATABASE_URL` → `config/standalone.env` → `config/env/standalone.env` → `/opt/topems/config/*.env`）、用户表自适应（`iam.users` 优先）、`psql` 走 stdin + `-v` 传参、`password_changed_at` / `must_change_password` / 失败次数 / 解锁的清零写入。

验证结果：

| 验证项 | 结果 |
|---|---|
| `reset-password admin 'Topems@2026' -y` | rc=0，`-y` 在位置参数后仍生效 |
| 输出明文检查 | 0 处，显示为 `****（长度 11）` |
| `iam.users` 字段 | `hash_len=60`、bcrypt 前缀 `$2`、`must_change_password=false`、`failed_login_attempts=0`、`locked_until=NULL`、`password_changed_at` 已更新 |
| bcrypt 校验 | `checkpw('Topems@2026', hash) = True` |
| 短口令 | rc=2，`新密码长度至少 8 位` |
| 不存在用户 | rc=1，明确中止且未做任何修改 |
| 服务状态 | 30/30 未受影响 |

补充：本次验证把 admin 重置为**同一口令**（值不变，仅哈希轮换），未改变可登录凭据。

---

### 4.7 第 5 批（macOS 兼容，2026-11-27）

背景：主开发使用 macOS，脚本需在该平台可用。

| 文件 | 改动 | 原因 |
|---|---|---|
| `scripts/lib/common.sh` | 新增 `_is_darwin()`；`get_pid_exe` 在非 Linux 平台改用 `lsof -p <pid> -a -d txt -F n`，Linux 保留 `/proc` | macOS 无 `/proc`，原实现返回空 → `service_owner` 恒为 `unknown`，归属守卫等于失效 |
| `scripts/lib/db.sh` | `find_psql_bin` 增加 brew 前缀（`/opt/homebrew/opt/postgresql@*/bin`、`/usr/local/opt/...`、Postgres.app）；`find_redis_cli` 增加 `/opt/homebrew/opt/redis/bin` 等 | GUI 启动的终端 PATH 常不含 brew 前缀，导致误报“未找到 psql/redis-cli” |
| `scripts/topems.sh` | `logs web` 的前端提示按平台分支，macOS 指向 `/opt/homebrew/var/log/nginx/error.log` | 原文只有 `journalctl` 与 `/var/log/nginx`，macOS 均不存在 |

验证：

- 语法：6 个文件 `bash -n` 全部通过
- macOS 分支模拟（伪造 `uname -s=Darwin`）：`detect_os=macos`、`_is_darwin=true`、`get_pid_exe` 正确取到 `.../target/release/mes-service` 并判为 `repo`、`status iam` 正常、`db status` rc=0、`doctor` 与 `logs web` 输出 macOS 专属提示
- Linux 全量回归：74/74 通过（无回退）
- 两副本 diff 为空

平台边界（不在 macOS 追求）：`deploy-*`、`backup-db.sh`、`rotate-logs.sh`、`pack-deploy-artifacts.sh` 仍含 GNU 专属写法（`stat -c`、`sed -i`、`sha256sum`、`date -d`），面向 Linux 服务器，macOS 上不保证；`clean` 的目录分析已包含 macOS 路径（`~/Library/Caches`、`/private/tmp`）。

---

## 第五部分 验收测试结果（2026-11-27）

对四批改动执行完整验收，覆盖语法、回归、参数校验、归属守卫、密码重置与全量生命周期。

**结果：74 项用例全部通过，0 失败。**

第 5 批（macOS 兼容）改动后已全量复跑，仍为 **74/74**；另执行 6 项 macOS 分支模拟，结果符合预期。

| 测试组 | 用例数 | 通过 | 覆盖内容 |
|---|---|---|---|
| A 语法检查 | 6 | 6 | 6 个改动文件 `bash -n` |
| B P0 回归 | 9 | 9 | `db status`（290ms、rc=0）、`restart` 三种写法、无参数门禁阻断 |
| C 参数校验与 doctor | 13 | 13 | `--help` 不误执行、各类 `--bogus` rc=2、doctor rc=1 且不误报就绪 |
| D 别名/ws/子命令/PID | 26 | 26 | `analytics→bi`、`unified-core→iam`、`ws check` 4/4、四类空子命令、logs 校验、ai 退出码、PID 单值 |
| E 归属守卫 | 6 | 6 | `/opt` 二进制占端口 → `[systemd]` 标注、非 `--force` 拒绝、`--force` 放行、repo 版恢复 |
| F 密码重置 | 8 | 8 | 参数校验、成功路径、掩码输出、`iam.users` 字段、bcrypt 校验 |
| G 生命周期终验 | 7 | 7 | `stop-all` 全停（监听 0）、`start-all` 30/30、4 端口健康 200、Redis PONG |

关键指标：

| 指标 | 修复前 | 修复后 |
|---|---|---|
| `db status` | 挂起，需 `kill -9` | 290ms，rc=0 |
| `restart <服务>` | 静默退出 rc=1 | 三种写法均可 |
| `stop-all --help` | 误停全部服务 | 仅输出帮助，端口 29→29 |
| `ws check` | 0/4 | 4/4 |
| `status` PID | 多 PID / 多实例误报 | 单值，无多实例标记 |
| `doctor` | 误报“环境就绪” | rc=1 并列出受影响命令 |
| `reset-password` | 失败 / 明文 / 非交互挂起 | rc=0、掩码、立即报错 |

测试后系统状态：30/30 服务运行，8000/8030/8063/8096 健康检查 200，Redis PONG。

未纳入验收的 3 项（均需业务确认，非脚本缺陷）：ISS-04 mes 遮蔽表、ISS-14 nginx 前端归属、ISS-16 `ERP_URL` 配置。

---

## 附录 状态跟踪表

| ID | 任务 | 级别 | 负责人 | 计划完成 | 当前状态 |
|---|---|---|---|---|---|
| ISS-01 | TASK-01 | P0 | — | 第 1 批 | 已修复（2026-11-27） |
| ISS-02 | TASK-02 | P0 | — | 第 1 批 | 已修复（2026-11-27） |
| ISS-03 | TASK-03 | P1 | — | 第 2 批 | 已修复（2026-11-27） |
| ISS-04 | TASK-04 | P1 | — | 第 4 批 | 待确认 |
| ISS-05 | TASK-05 | P1 | — | 第 3 批 | 已修复（2026-11-27） |
| ISS-06 | TASK-06 | P1 | — | 第 2 批 | 已修复（2026-11-27） |
| ISS-07 | TASK-07 | P1 | — | 第 2 批 | 已修复（2026-11-27） |
| ISS-08 | TASK-08 | P2 | — | 第 3 批 | 已修复（2026-11-27） |
| ISS-09 | TASK-09 | P2 | — | 第 3 批 | 已修复（2026-11-27） |
| ISS-10 | TASK-10 | P2 | — | 第 3 批 | 已修复（2026-11-27） |
| ISS-11 | TASK-11 | P2 | — | 第 3 批 | 已修复（2026-11-27） |
| ISS-12 | TASK-12 | P2 | — | 第 3 批 | 已修复（2026-11-27） |
| ISS-13 | TASK-13 | P2 | — | 第 3 批 | 已修复（2026-11-27） |
| ISS-14 | TASK-14 | P2 | — | 第 4 批 | 待确认 |
| ISS-15 | TASK-15 | P2 | — | 第 4 批 | 已修复（2026-11-27） |
| ISS-16 | TASK-16 | P2 | — | 第 4 批 | 待确认 |
| ISS-17 | —（随 TASK-01 一并修复） | P2 | — | 第 1 批 | 已修复（2026-11-27） |
| ISS-18 | TASK-18 | P2 | — | 第 5 批 | 已修复（2026-11-27） |
