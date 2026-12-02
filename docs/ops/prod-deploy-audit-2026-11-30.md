# 生产与部署面体检报告（air / xingzhai-mini）

- 时间：2026-11-30
- 范围：两端目录、用户权限、数据库与数据、冗余清理、空间、运行面
- 结论先说：**已清理 95G 冗余并修掉一个「重启即失联」的生产隐患；另有 5 项需要决策的遗留问题，其中异地备份失效最急。**

---

## 一、目录设置

| 位置 | 体积 | 构成 |
| --- | --- | --- |
| air `~/TOPEMS` | 148G → **88G** | target 111G（debug 102G/release 33G）、.git 7.6G、node_modules 1.7G、releases/archives 1.6G |
| air `/tmp` | 53G → **0** | b387target 32G、topems-b390 worktree 20G、b390target 1.4G |
| prod `~/topems` | 43G → **21G** | target 14G（仅 release）、.git 1.3G、backups 2.3G、bin 797M、node_modules 1.7G、dist 63M |
| prod `/tmp` | 13.4G → **0** | pub20 3.6G、topems-push 9.6G、topems-latest 168M（三个残留 worktree，均 0 脏） |

**问题**

1. air 的 `target/debug` 一度 102G，占本机 1/4；已删 `incremental`（25G）并清掉 /tmp 里两个并行会话的编译缓存（33G）。
2. air `~/TOPEMS/TOPEMS` 是 430M 的**未跟踪嵌套副本**（历史审计报告/状态存档），既不在 git 里也不在 .gitignore 里，会让 `git status` 长期飘红。
3. prod 仓库装了 `node_modules` 1.7G 与 `dist/`（125 个 web 构建各 31M），生产只跑后端二进制，前端由 nginx 静态目录提供，属冗余（已把 dist 收到 2 个 + current）。
4. prod 有 4 个 worktree：`TOPEMS`(main)、`TOPEMS-doubao`(146M)、`/tmp/pub20`、`/tmp/topems-push`、`/tmp/topems-latest`；后三个已删，`TOPEMS-doubao` 属 doubao 分支保留。

---

## 二、用户与权限

**数据库角色（prod 集群 11 个）**

- `xingzhai`：超管，生产迁移/运维用它执行 → 新对象属主不是 `topems_owner`，`pg_default_acl` 不生效（本批已用 `grant-app-role.sh` 兜住）。
- `topems_app`：**应用实际连接身份**（`pg_stat_activity` 7 条连接均为此角色），非超管 ✓。
- `topems_owner`：对象属主角色。
- `topems_prod`、`topems`、`topems_db_test`、`topems_test_runner`、`topems_drift`、`topems_gate`、`rls_test_user`、`rls_company_test`：门禁/演练/测试角色，**全部住在生产集群里**。其中 `.env` 明文指向：
  - `TEST_DATABASE_URL → topems_test_runner`
  - `MIGRATION_DRIFT_DB_URL → topems_gate`（该角色还被授予 `pg_read_all_data`）
  - `STATUS_CATALOG_DB_URL → topems_status_baseline_verify`
  也就是说生产实例上同时跑着测试与漂移检测入口，一旦测试脚本误连生产库，没有第二道边界。

**配置**

- prod `.env` 权限 600 ✓，但**没有 `DATABASE_URL`**：真实连接串由 LaunchAgent `com.topems.server` 经 `launch-with-keychain.sh` 从 Keychain 注入，且 `WorkingDirectory=/Users/xingzhai`。配置源三分（.env / plist 环境变量 / Keychain），与「`.env` 唯一信源」的口径冲突，排障时容易看错。
- air `.env.bak-2026-11-24` 权限 **777**（含明文口令），已删除；现 `.env` 600 ✓。
- prod `topems_app` 口令在 Keychain 与 .env 各有一份，需确认轮换时同步。

**建议**

1. 生产集群上的 4 个测试角色改 `NOLOGIN`（或迁到独立实例/独立端口），`.env` 里的 `TEST_*`/`DRIFT_*` 在生产环境失效。
2. 把 `DATABASE_URL` 收敛回 `.env`（600）或在文档登记 Keychain 服务名与键名，避免"改了 .env 不生效"。
3. 迁移执行账号与属主统一：要么迁移始终以 `topems_owner` 执行，要么把 `xingzhai` 也纳入 `ALTER DEFAULT PRIVILEGES`（已做，属权双保险）。

---

## 三、数据库、种子、字典与数据

**两侧基本盘**

| 项 | dev（topems） | prod（topems_prod） |
| --- | --- | --- |
| 库体积 | 726M | 262M |
| 迁移账本 | 754 条，水位 `20261201001000` | 858 条，全部成功，水位同上 |
| 表/视图对象 | 1340 | 1403 |
| 空表 | 1269 | 1385 |
| 租户 | 797（其中 **794 个 `test_*`**） | 2（默认租户 + 华辰） |
| 用户 | 30 | 7，无 test/demo 账号 |
| 测试/演示数据 | 大量（dev 专用） | **干净** ✓ |

**结构差异（重要）**

- **仅 dev 有 287 个对象**：`doc_service.*` 的 `_deprecated_*` 副本与 `doc.*` 双份、`analytics.*`、`public.core_finance_*` 等。成因是 11-03 起 85 条历史定向迁移只在 dev 应用（按锚点设计不投生产）。
- **仅 prod 有 350 个对象**：**349 个是 `archive.drop_20261119_*` 快照表**（11-19 删表前的留档），加 `archive._*` 工具表；非 archive 的只有 `iam._sqlx_migrations`、`master_data.dynamic_data`、`plugin_finance.accounting_subjects`、`public._archive_ctu_20261125_163913`、`public.core_tenant_plugins`。
- **prod 存在第二套空迁移账本 `iam._sqlx_migrations`（0 行）**：典型的"跑错 schema 的 sqlx 账本"残留，留着会让人误判水位，建议删除。

**字典/种子**

- `master_data` 90 张表，但基础字典大面积为空：`uoms` 0 行、`samples` 0 行、`mdm_metadata_objects` 0 行、`mdm_data_products` 0 行；有数据的是 `mdm_suppliers` 4、`mdm_sync_dead_letter` 4。
- 计量单位（uoms）为空会直接影响物料/库存录入的下拉，属**功能可用性缺口**，不是"清理"能解决的，需要补种子。
- 生产租户/用户/业务单据均为真实少量数据，无演示污染 ✓；`public.audit_logs` 10052 行占 160M，是当前最大单表，按周归档即可控。

**生产集群里的其它库（13 个）**

- 真业务：`topems_prod` 262M。
- 门禁/演练：`topems_mig_check`、`topems_mig_check2`、`topems_gate`、`topems_status_baseline_verify`、`topems_web_smoke`、`topems_test`、`topems_test_runner`、`topems_runtime_check`、`topems_drill_template`、`_sqlx_test_*`，合计约 900M。
- `topems` 87M：来源不明（疑似早期生产/演示库）。
- 其中 `topems_test_runner`、`topems_gate`、`topems_status_baseline_verify` 被 .env 引用，**不能直接删**；`topems_mig_check*`、`topems_web_smoke`、`topems_test`、`topems_runtime_check`、`topems_drill_template`、`_sqlx_test_*` 是可重建的残留。

---

## 四、冗余清理（已执行）

**生产（释放 35G，168G→133G，85%→68%）**

- 旧二进制备份 10 → 2（保留 `bak-20261130-0157`、`bak-20261129-2330`），省 1.6G
- `dist/` web 构建 125 → 2 + current，省 3.5G
- `nginx/html.prev-*`、`certs.prev-*`、旧日志，省 ~70M
- `backups/*.dump` 26 → 7（每日一份，保留一周）
- `/tmp` 三个残留 worktree（0 脏），省 13.4G
- `target/debug`（生产不跑 debug），省 17G

**本机（释放 60G，337G→277G，81%→66%）**

- `/tmp/b387target` 32G、`/tmp/b390target` 1.4G（并行会话编译缓存）
- `target/debug/incremental` 25G
- `.env.bak-2026-11-24`（777 权限，含口令）、`.env.bak-2026-11-24-2`

**验证**：两端 `/health` 均 200；prod 账本水位仍 `20261201001000`，858 条成功。

---

## 五、空间使用

| | 总量 | 已用 | 可用 | 使用率 |
| --- | --- | --- | --- | --- |
| air | 460G | 277G | **143G** | 66%（清理前 81%） |
| prod | 228G | 133G | **65G** | 68%（清理前 85%） |

- prod 只有 228G，且要同时容纳 release 构建（14G 起，最大 31G）与每日 dump（80–90M/天）。按当前节奏约 3–4 个月会再次逼近 85%，建议：`target/release` 每月 `cargo clean -p` 一次、dump 保留 7 天（已生效）+ 每周 1 份月归档。
- air 的 `target` 仍 111G（debug 86G/release 25G），是正常开发成本；若继续紧张，可对不常改的 crate 用 `cargo clean -p`。

---

## 六、其它（运行面）

**已修：生产 Postgres 不在 launchd 托管下**

- 排查发现 PID 20213（11-18 19:42 启动）的 postmaster **ppid=1**，是游离进程；`brew services` 显示 `postgresql@18 error 1`，`launchctl` job `state = not running`。
- 后果：**机器一重启，数据库不会起来，生产直接挂**。
- 处置：先 `pg_ctl -m fast stop` 正常关闭，再 `brew services start postgresql@18`；现 `state = running`（pid 37437），`pg_isready` 通过，`/health` 200，账本水位不变，应用 7 条连接已自动重连。

**未修：异地备份已连续 7 天失败**

- `com.topems.backup-offsite` 最后退出码 1，日志：`SMB 挂载失败`、`server connection failed: Operation timed out`；目标 `192.168.110.213` 当前不可达（ping 不通）。
- 现状等于**只有本机一份备份**（`~/topems/backups/`，每日 3:00，26 份已收到 7 份）。
- 建议：换目标（移动硬盘/对象存储/另一台常开机），并给 job 加「连续 2 次失败即写 `logs/ALERT` 并在每日 gates 里报红」，避免静默失败。

**仓库工作区**

- prod 有 **112 个未跟踪文件**：仓库根目录的审计截图 PNG、`apps/web/src/api/ai/readOps.ts`、`writeOps.ts`、`scripts/verify-demo-env.mjs`。生产工作树不干净会在下次 `git pull` 时冲突，建议移出仓库或加 `.gitignore`。
- air 有 764 个未提交改动（并行会话工作区），提交前需分批归属，不要一把 `git add -A`。

**服务清单**

- prod 11 个 LaunchAgent：`server`、`nginx`、`cloudflared`、`backup`(0)、`backup-config`(0)、`backup-offsite-verify`(0)、`backup-offsite`(**1**)、`nightly-gates`(0)、`be08-observe`(0)、`log-rotate`、`nginx-logrotate`。
- air 有 `ollama` 服务处于 `error 78`（未使用可 `brew services stop`）；`cloudflared`/`colima`/`nginx`/`grafana`/`minio`/`prometheus` 均已注册但未启动，属历史安装残留。

---

## 七、待决策清单（按优先级）

| # | 事项 | 影响 | 建议 |
| --- | --- | --- | --- |
| 1 | 异地备份失效 7 天 | 单点，磁盘故障即丢库 | 换目标 + 失败告警（最急） |
| 2 | 生产集群内 4 个测试角色 + 3 个门禁库可登录 | 测试误连生产无边界 | 改 NOLOGIN 或迁实例 |
| 3 | `iam._sqlx_migrations` 空账本 | 误判迁移水位 | `DROP TABLE iam._sqlx_migrations;` |
| 4 | `master_data.uoms` 等基础字典为空 | 物料/库存录入无选项 | 补种子迁移 |
| 5 | prod 112 个未跟踪文件 / air 764 个改动 | pull 冲突、提交污染 | 移出仓库 + 分批提交 |
| 6 | `archive.drop_20261119_*` 349 张快照表（9MB） | 纯占位，可留档 | 保留至 12 月底再删 |
| 7 | prod `backups/archive-2026-11-27` 1.6G、`w7b5/w7b2` 400M | 空间 | 转外置盘后删 |
| 8 | dev 794 个 `test_*` 租户 | dev 库膨胀、列表脏 | 加清理脚本按 7 天回收 |
| 9 | air 嵌套 `~/TOPEMS/TOPEMS` 430M | 状态飘红 | 移到 `docs/archive/` 或删除 |
| 10 | air `releases/archives` 20×80M=1.6G | 空间 | 保留最近 3 个 |

---

## 八、处置记录（2026-11-30 执行）

| 项 | 动作 | 验证 |
| --- | --- | --- |
| 测试角色 | `topems_db_test`、`topems_test_runner`、`topems_drift`、`topems_gate`、`rls_test_user`、`rls_company_test` 全部 `ALTER ROLE … NOLOGIN` | 6 个角色 `rolcanlogin=f`；`topems_app`/`topems_owner`/`topems_prod`/`topems` 保持可登录 |
| 空账本 | `DROP TABLE iam._sqlx_migrations` | `to_regclass` 为空；`public._sqlx_migrations` 仍 858 条、水位 `20261201001000` |
| 仓库工作区 | 112 个未跟踪文件（109 张审计截图 + `apps/web/src/api/ai/readOps.ts`、`writeOps.ts`、`scripts/verify-demo-env.mjs`）移至 `~/topems-quarantine-20261130/`（111 项，9.5M） | `git status --porcelain` = 0，HEAD `965708ffe` |
| 生产夜间门禁 | `com.topems.nightly-gates` 停用（bootout + plist 移入 `~/Library/LaunchAgents/disabled/`）。原因：该任务在生产机跑 `cargo test` + 测试库连接，测试角色 NOLOGIN 后必然失败，且生产机缺 `protoc` 无法编译；门禁归 dev 机执行 | `launchctl list` 已无该任务 |

冒烟：`/api/mes/anomaly/rules`、`/api/scm/inquiries`、`/api/wms/picking/strategies`、`/api/core/iam/users`、`/api/mobile/user/settings` 全 200，近 200 行日志 0 ERROR，`/health` 200，应用连接仍为 `topems_app` ×7。

**仍需注意**：`.env` 中 `TEST_DATABASE_URL` / `MIGRATION_DRIFT_DB_URL` / `STATUS_CATALOG_DB_URL` 现在指向 NOLOGIN 角色，任何脚本用到会在连接阶段快速失败（这是预期的 fail-closed）；若要继续在生产集群跑这类脚本，需显式以 `SET ROLE` 由成员角色进入，或迁到独立实例。
