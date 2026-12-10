# topems.sh 功能测试报告

| 项目 | 内容 |
|---|---|
| 测试对象 | `/root/topems/scripts/topems.sh`（含 `scripts/lib/{common,build,service,db,run,maintain}.sh`） |
| 代码版本 | HEAD `715526c4f`（2026-11-25 14:35:42 +0800） |
| 运行环境 | WSL2 Ubuntu，PostgreSQL 18.6，WSL 3.0.1.0，MSRDC 1.2.7214，root 用户执行 |
| 服务规模 | 29 个后端服务（8000–8099）+ 前端（3000，nginx） |
| 测试时间 | 2026-11-25 |
| 测试方式 | 两轮：① systemd 部署在跑时；② 切换为 topems.sh 托管后。共执行 40 余次命令调用，含错误路径与两类 dry-run |
| 总体结论 | 核心生命周期可用（启动、停止、全量启停、状态、日志、注册），存在 2 个 P0 级缺陷与 4 个 P1 级缺陷，构建类命令因缺少 cargo 全部不可用 |

---

## 一、测试结论摘要

1. **可用**：`help`、`status`、`logs`、`start`、`stop`、`stop-all`、`start-all`、`check`、`register-all`、`sqlx merge`、`redis start`、`db boundary-check`、`clean/clean-all --dry-run`。
2. **不可用（阻断级）**：
   - `db status` 会永久挂起，只能 `kill -9` 终止；
   - `restart <服务>` 不带 `--force` 时静默退出，未执行任何重启动作；
   - `db`、`redis`、`sqlx` 三类命令的子命令缺省行为不安全或提示残缺。
3. **受环境阻断**：`build*`、`sqlx prepare`、`db defense-check*`、`test*` 依赖 cargo，而 root 环境未安装 rustup，全部失败；`doctor` 仍输出“环境就绪”。
4. **架构一致性**：服务改由 topems.sh 托管后，`logs` 由不可用转为可用；但脚本与 systemd 部署并存时存在“状态真实、控制失真”的隐患（详见 4.2）。

---

## 二、测试范围与方法

### 2.1 覆盖范围

| 类别 | 命令 |
|---|---|
| 帮助与入口 | `help`、无参数、未知命令透传 |
| 状态与日志 | `status`（全量 / 单服务 / 不存在服务）、`logs`（单服务 / 不存在服务 / 行数参数） |
| 单服务生命周期 | `start`、`start`（重复启动）、`stop`、`restart`、`start/stop/restart` 不存在服务 |
| 全量生命周期 | `start-all`、`stop-all`、`stop-all --help` |
| 构建与校验 | `build`、`build-all`、`build-backend`、`build-frontend`、`sqlx prepare/check-offline/merge`、`mes-guard` |
| 数据库 | `db status`、`db boundary-check`、`db defense-check <svc>`、`db`（空子命令）、`db` 未知子命令 |
| 缓存与运维 | `redis start`、`redis`（空子命令）、`check`、`register-all`、`doctor`、`clean --dry-run`、`clean-all --dry-run` |
| WebSocket | `ws check`、`ws bad` |
| AI 与模型 | `ai`（裸命令）、`ai status` |

### 2.2 未执行的命令及原因

| 命令 | 原因 |
|---|---|
| `deploy` | 会覆盖 `/opt/topems` 生产布局，属破坏性操作 |
| `push` | 会向远端推送代码 |
| `clean` / `clean-all`（非 dry-run） | 会实际删除 28G target 与前端产物 |
| `db migrate` / `backup` / `restore` / `reset` | 迁移与恢复影响库结构与数据 |
| `redis stop` | 会中断队列/缓存链路 |
| `run` / `run-stop` | `run-stop` 连数据库一起停 |
| `install-deps`、`build*`、`test*` | 耗时（构建全量 30+ 分钟）或依赖缺失 |
| `dev` | macOS 专属流程，Linux 下不适用 |
| `start web` / `stop web` | 3000 端口为 nginx，误操作会停掉现有前端 |

### 2.3 判定口径

- **通过**：退出码 0，输出与预期一致，且无副作用残留。
- **失败**：退出码非 0 且错误信息指向功能本身；或退出码 0 但结果与描述不一致。
- **挂起**：进程在超时后仍未返回，需人工终止。

---

## 三、逐命令实测结果

### 3.1 通过项

| 命令 | 实测表现 |
|---|---|
| `help` / 无参数 | 完整输出用法，退出 0 |
| `status` | 30/30 服务识别正确，含 `server`（8099） |
| `status <单服务>` | 端口 + `/health` 双判，健康显示正常 |
| `logs <服务> N` | 正常读取 `/tmp/topems-<svc>.log`，行数参数生效 |
| `start <服务> --skip-sqlx-check` | 启动成功，约 2s 就绪，自动注册到 plugin-registry |
| `start <服务>`（已运行） | 提示“已在运行 (PID, 端口)”，退出 0 |
| `stop <服务>` | 停止成功，端口释放，日志显示优雅停机 |
| `stop-all` | 全部停止，监听端口归零，无残留进程 |
| `start-all --skip-sqlx-check` | 30 成功 / 0 失败，状态 30/30 |
| `check` | 输出“所有服务运行正常 (29/29)”，无误杀 |
| `register-all` | 27 个服务逐个注册成功 |
| `sqlx merge` | 纯合并模式可用，合并 0 条、根缓存 219 queries |
| `db boundary-check` | 24 个服务 schema 边界全部 PASS |
| `clean --dry-run` | 预估删除 `target/debug/incremental` 566M，未实际删除 |
| `clean-all --dry-run` | 预估删除 target 28G，构建锁正常释放 |
| `redis start` | 启动成功，`redis-cli ping` 返回 PONG |
| `doctor` | 6 项检查全部执行完毕（结论有误，见 P1-4） |

### 3.2 失败项

| 命令 | 退出码 | 现象 |
|---|---|---|
| `db status` | 挂起 | 输出到 `[SUCCESS] PostgreSQL 运行中并接受连接` 后不返回，两次分别挂 23 分钟、19 分钟 |
| `restart search --skip-sqlx-check` | 1 | 只打印“已跳过 SQLx 缓存新鲜度校验”后直接退出，未停止也未启动 |
| `restart search --force` | 1 | 卡在 SQLx 门禁，提示“缓存缺失或与代码不一致” |
| `restart mes --skip-sqlx-check` | 1 | mes 编译守卫判定 4 张 public 遮蔽表，中止重启 |
| `mes-guard --skip-compile` | 1 | 同上，输出遮蔽表清单后返回 1 |
| `sqlx prepare` | 2 | “未安装 cargo，请先安装 Rust” |
| `sqlx check-offline` | 2 | 同上 |
| `db defense-check ai` | 2 | `build=FAIL`，tables=0 cols=0 |
| `build / build-all / build-backend / build-frontend` | 2 | 门禁阶段即失败（cargo 缺失） |
| `ai status` | 1 | “Ollama 未安装” |
| `status analytics` | 1 | “无法获取端口”（配置中名为 `bi`） |
| `status unified-core` | 1 | 同上（配置中名为 `iam`） |
| `ws check` | 0 | 4 个端点均返回 200，却汇总“0/4 可访问”并打警告 |
| `stop-all --help` | 0 | **忽略 `--help`，直接执行全部停止**（本次实测触发了真实停机） |
| `db`（空子命令） | 1 | 输出“未知 db 命令: ”，命令名为空 |
| `redis`（空子命令） | 1 | 输出“未知 redis 命令: ”，同上 |
| `stop nosuchsvc` | 1 | “无法获取服务 nosuchsvc 的端口”（未提示服务不存在） |
| `logs nosuchsvc` | 1 | “日志文件不存在”（未做服务名校验） |

---

## 四、缺陷清单

### 4.1 P0-1 `db status` 永久挂起

**复现**：

```bash
cd /root/topems && bash scripts/topems.sh db status
```

**现象**：执行后停在 `[SUCCESS] PostgreSQL 运行中并接受连接`，不返回；`timeout 25` 也无效，必须 `kill -9`。

**证据**（`ps -eo pid,stat,wchan,cmd`）：

```text
25668  T  timeout -k 5 25 bash scripts/topems.sh db status
25669  T  bash scripts/topems.sh db status
25721  T  do_signal_stop  /usr/lib/postgresql/18/bin/psql -h localhost -p 5432 -U topems -d topems -t -c SELECT version();
```

**根因链**：

1. `config/standalone.env` 使用 `DATABASE_URL=postgresql://topems:***@localhost:5432/topems`；
2. `scripts/lib/db.sh` 的 `parse_database_url` 正则只匹配 `postgres://`，不识别 `postgresql://`，导致 `DB_USER`、`DB_PASSWORD`、`DB_HOST` 全部解析为空并回落默认值，口令为空；
3. `db_status` 调用 `psql` 时未加 `-w`，psql 试图从 `/dev/tty` 读取口令；
4. 后台进程读控制终端触发 **SIGTTIN**，进程进入 `T`（stopped）状态；
5. `timeout` 默认发送 SIGTERM，被挂起进程排队处理但不生效，最终无限等待。

**影响**：`db status` 完全不可用；在 CI 或脚本自动化中会耗尽执行窗口。

**修复建议**：

```bash
# 1) scheme 兼容
local db_url=${DATABASE_URL:-"postgres:///topems"}
db_url=${db_url/postgresql:\/\//postgres://}

# 2) psql 全量加 -w 与连接超时
export PGCONNECT_TIMEOUT=5
psql -w -h "$DB_HOST" -p "$DB_PORT" -U "$DB_USER" -d "$DB_NAME" ...
```

### 4.2 P0-2 `restart <服务>` 静默退出

**复现**：

```bash
bash scripts/topems.sh restart search --skip-sqlx-check; echo "rc=$?"
```

输出仅一行门禁跳过提示，`rc=1`，服务未停止也未启动。

**根因**：`scripts/topems.sh` 中

```bash
_parse_force_flag() {
  _topems_force_flag=false
  [ "$1" = "--force" ] && _topems_force_flag=true   # 不匹配时返回 1
}
```

脚本开头 `set -e`，该函数作为普通命令调用，返回 1 即触发整脚本退出。同一文件中 `_require_service` 已用 `return 0` 修补同类问题，但 `_parse_force_flag` 漏改。

**次生问题**：门禁只看 `${@:3}`，`--force` 不被识别为可跳过参数，导致“强制重启”与“跳过缓存门禁”互斥。实测唯一可行写法：

```bash
SQLX_CHECK_SKIP=1 bash scripts/topems.sh restart search --force   # rc=0，重启成功
```

**修复建议**：

```bash
_parse_force_flag() {
  _topems_force_flag=false
  for a in "$@"; do [ "$a" = "--force" ] && _topems_force_flag=true; done
  return 0
}
```

### 4.3 P1-1 `stop-all --help` 会真实停机

**现象**：`bash scripts/topems.sh stop-all --help` 未输出帮助，直接执行“停止所有服务”，把 29 个后端服务全部停掉（本次已通过 `start-all` 恢复）。

**根因**：分发逻辑仅判断 `"${2:-}" = "--with-db"`，未识别 `--help` 及其他未知参数，也未做参数白名单。

**建议**：未知参数直接报错退出；`--help` 输出用法。

### 4.4 P1-2 `restart mes` 被遮蔽表阻断

```text
[mes_guard] 发现 public schema 遮蔽对象（与 mes 表同名）:
    public.production_lines (r)
    public.shifts (r)
    public.work_calendars (r)
    public.workshops (r)
[ERROR] mes 编译守卫失败，已中止重启（MES_GUARD_SKIP=1 可跳过）
```

**影响**：mes 及其附带的 APS 模块无法通过脚本重启。

**处理选项**（涉及数据层，需业务确认后执行）：

1. `bash scripts/topems.sh mes-guard --clean` 清理 public 遮蔽对象；
2. 将 4 张表加入 `PUBLIC_ALLOWLIST`；
3. 临时 `MES_GUARD_SKIP=1` 跳过守卫。

### 4.5 P1-3 服务名别名不统一

- `config/services.yaml` 使用 `bi`、`iam`；
- `db boundary-check` 输出使用 `analytics`，`build.sh` 内部映射 `bi → topems-analytics`；
- `status analytics`、`status unified-core` 均失败。

**建议**：在 `get_service_port` 层建立别名映射表，帮助文本与配置保持同一套主名。

### 4.6 P1-4 缺 cargo 导致构建链路全断，但 doctor 判定“环境就绪”

实测 root 环境无 rustup（`command -v cargo` 为空），而 `doctor` 仅将 rustup 缺失降级为 WARN，结尾仍输出：

```text
[INFO] ✅ 环境就绪。
```

同时 Linux 下建议 `brew install sccache`，指令平台错误。

**影响**：`build`、`build-all`、`sqlx prepare`、`db defense-check` 全部不可用，使用者按 doctor 结论会误判环境正常。

**建议**：rustup 缺失时 doctor 返回非 0 并明确“构建类命令不可用”；sccache 提示按平台分支。

### 4.7 P2 级问题

| 编号 | 问题 | 说明与建议 |
|---|---|---|
| P2-1 | `ws check` 判定与文案矛盾 | 端点返回 200 却统计“0/4 可访问”；应识别 101/426/400，或把 200 视为连通 |
| P2-2 | `db`/`redis` 空子命令提示残缺 | 输出“未知 xxx 命令: ”（命令名为空）；应打印子命令用法 |
| P2-3 | `sqlx` 无子命令默认执行 `prepare` | `case "${2:-prepare}"` 会直接连库刷缓存，属危险默认值 |
| P2-4 | `status` 的 PID 展示错乱 | `get_service_pid` 兜底 `ps aux | grep <二进制名>` 返回多行，出现 `PID: 21612 21795 ...` 共 22 个 PID |
| P2-5 | `ai` 裸命令退出码 1 | 打印帮助却返回失败，且 `ai status` 在 Ollama 缺失时直接报错 |
| P2-6 | `logs` 无服务名校验 | 不存在服务与“日志缺失”共用同一提示，误导排查 |
| P2-7 | 前端归属误判 | 3000 端口由 nginx 提供，脚本视为“前端运行中”，`start web`/`stop web` 会误操作 nginx |

---

## 五、架构一致性问题（历史遗留，已部分缓解）

首轮测试时，机器上 29 个服务由 **systemd 从 `/opt/topems/bin` 启动**，而脚本管理的是 **仓库 `target/release` 二进制 + `/tmp` 日志**，造成：

| 表现 | 原因 |
|---|---|
| `status` 显示全绿 | 端口 + `/health` 探测，与进程归属无关 |
| `logs mes` 报“日志文件不存在” | systemd 服务日志在 journal，脚本只读 `/tmp` |
| `stop` 表面成功实际反复拉起 | 杀掉 systemd 托管进程后被自动重启 |
| `start` 可能触发编译 | 依赖 `target/release` 二进制，缺失时调用 build |

切换为 topems.sh 托管后，`logs`、`stop`、`start` 恢复正常；但脚本仍**未识别服务归属**，建议在 `status`/`stop` 中校验进程所属（systemd 单元 vs 仓库二进制），避免两套部署交叉操作。

---

## 六、修复优先级建议

| 优先级 | 修复项 | 预期效果 |
|---|---|---|
| 1 | `_parse_force_flag` 增加 `return 0`，参数改为遍历 | `restart <服务>` 恢复可用 |
| 2 | `parse_database_url` 兼容 `postgresql://`，psql 加 `-w` + `PGCONNECT_TIMEOUT` | `db status` 不再挂死 |
| 3 | `stop-all` 及其他命令增加参数白名单校验 | 避免误触发停机 |
| 4 | doctor 对 rustup 缺失返回失败并分平台提示 | 环境判定与能力一致 |
| 5 | 服务名别名统一、`ws check` 判定修正、空子命令提示补全 | 降低误用成本 |
| 6 | mes 遮蔽表治理（需业务确认） | 恢复 mes 重启链路 |

---

## 七、附录：本次测试对系统的影响

| 操作 | 说明 |
|---|---|
| 停止 systemd 部署 | 29 个 `topems-*.service` 已 stop，`topems.target` inactive |
| 启动脚本托管服务 | `start-all --skip-sqlx-check`，30/30 成功 |
| 误触发停机 | `stop-all --help` 导致全部停止，已用 `start-all` 恢复 |
| 挂起进程清理 | 两次 `db status` 挂起的进程组（PID 17381/17382、25668/25669/25721）已 `kill -9` |
| 持久化改动 | `redis_start` 启动 Redis（PONG），保持运行 |
| 未触碰 | 4 张 public 遮蔽表未清理；未执行迁移、备份、恢复、部署、推送 |
| 终态 | 30/30 服务运行中，8000/8030/8063/8096 健康检查均 200 |

---

## 八、修复后复测（2026-11-27）

本报告第三章列出的缺陷已按《topems.sh 问题清单与修复任务清单》分批修复，并在同一环境（`/root/topems`）执行完整验收测试。

**结果：74 项用例全部通过，0 失败。**

| 测试组 | 用例数 | 覆盖内容 |
|---|---|---|
| A 语法检查 | 6 | 6 个改动文件的 `bash -n` |
| B P0 回归 | 9 | `db status`（290ms、rc=0、含 Redis 段）、`restart` 三种写法、无参数门禁阻断 |
| C 参数校验与 doctor | 13 | `stop-all --help`/各类 `--bogus`、doctor 对 rustup 缺失的判定 |
| D 别名/ws/子命令/PID | 26 | `analytics→bi`、`unified-core→iam`、`ws check` 4/4、四类空子命令、logs 校验、ai 退出码、PID 单值 |
| E 归属守卫 | 6 | `/opt/topems/bin` 二进制占端口时 `[systemd]` 标注、非 `--force` 拒绝、`--force` 放行 |
| F 密码重置 | 8 | 无参数/短口令/不存在用户、成功路径、掩码输出、`iam.users` 字段、bcrypt 校验 |
| G 生命周期终验 | 7 | `stop-all` 全停（监听归零）、`start-all` 30/30、4 端口健康 200、Redis PONG |

关键指标对比：

| 指标 | 修复前 | 修复后 |
|---|---|---|
| `db status` | 挂起，需 `kill -9` | 290ms 返回，rc=0 |
| `restart <服务>` | 静默退出 rc=1 | 三种写法均可用 |
| `stop-all --help` | 误停全部服务 | 仅输出帮助 |
| `ws check` | 0/4 | 4/4 |
| `status` PID | 多 PID 刷屏 | 单值 |
| `doctor` | 误报“环境就绪” | rc=1 并列出受影响命令 |
| `reset-password` | 直接失败/明文回显/非交互挂起 | rc=0、掩码、立即报错 |

仍未处理（需业务确认后执行）：mes 的 4 张 public 遮蔽表清理、nginx 托管的 3000 端口归属、`search` 的 `ERP_URL` 配置。
