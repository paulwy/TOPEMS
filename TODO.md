# TODO — TOPEMS 活文档

## 待办唯一源（2026-11-30 起）

**未处理事项以 [`docs/audit/2026-11/遗留问题总清单-2026-11-30.md`](docs/audit/2026-11/遗留问题总清单-2026-11-30.md) 为准**，本文件仅保留历史批次记录与已完成条目的执行证据。
分四级：A（现在可修，无需拍板）/ B（数据治理窗口）/ C（需业务或架构拍板）/ D（文档卫生）。
审计主报告 P0–P3 共 15 项已于 2026-11-30 全部闭环。

---

> 本文件只保留
>
> **未完成 / 待确认 / 实施中**
>
> 事项；已完成条目核销后删除，判定依据见审计文档，不再复述原文。
> 状态口径：
>
> `未完成`
>
> （有明确剩余动作）/ 
>
> `待确认`
>
> （需业务或用户拍板）/ 
>
> `实施中`
>
> （当前批次已开工）/ 
>
> `受阻`
>
> （依赖未满足）。
> 最近治理：
>
> **2026-11-17 全项目审计后清理**
>
> 。审计基线 
>
> `a82d97512`
>
> （本地与 origin/main 的差距以 
>
> `git rev-list --count origin/main..main`
>
>  为准）。
> 逐条判定、读数与复现命令：
>
> [项目审计与实施方案 - 2026-11-17](docs/audit/2026-11/项目审计与实施方案-2026-11-17.md)
>
> 。
> 该轮只改本文件与新增审计文档；未改代码、未提交、未推送、未触碰生产。
> 2026-11-19 增补：新增 §1.F「前端真实性与交互纠错」F1–F11（依据 
>
> [主模块功能缺陷与前后端补位评估 - 2026-11-19](./docs/audit/2026-11/主模块功能缺陷与前后端补位评估-2026-11-19.md)
>
> ）；
>
> **只登记，未开工**
>
> 。
> 2026-11-19 治理：§0.1 阻断读数按当日实测重写并核销（
>
> `facts:check`
>
>  13 项漂移与 
>
> `check:ledger`
>
>  2 本账本已核销为绿；
>
> `gen-manifest --check`
>
> 、clippy、API 闸门、权限对账亦为绿）；DEC-14 核销；C6 前置由「等 DEC-14」改为「等账号计费恢复」；F 批证据重定位到 HEAD 
>
> `7b1134282`
>
> ，其中 F9 由「3 个 501 入口」修正为「6 个 501 端点、UI 无调用点」；新增 §7 仓库卫生记录。
> **维护约定（2026-11-19 定稿，口径见&#x20;**
>
> [聚合产物与 TODO 入库策略](./docs/audit/2026-11/openapi-aggregated-artifact-policy-2026-11-19.md)
>
> **）**
> **维护者**
>
> ：当批任务的提交者负责更新；跨批只允许新增条目或删除已完成条目，不做批量重排。
> **同批更新**
>
> ：条目状态与实际代码在同一提交内变更；引用的评估 / 设计文档必须先入库，禁止悬空链接。
> **与 facts 同步**
>
> ：改变行数或一级章节数后，同批更新 
>
> `docs/quality/facts-latest.json`
>
>  的 
>
> `docs.todo_lines`
>
>  / 
>
> `docs.todo_h2_sections`
>
> 。
> **归档**
>
> ：已完成条目累计超过 50 行时压缩进 
>
> `docs/archive/TODO-archive-<date>.md`
>
> ，本文件只保留未完成项。

## 0. 治理记录（2026-11-17）



| 项             | 值                                                                                                                                                                |
| ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 判定条目          | 112 条（89 条表格任务 + 23 条正文子项），已完成 14 / 已失效 16 / 需改写 13 / 仍有效 47 / 待拍板与已定案 22                                                                                        |
| 清理后结构         | 3 个执行分类（可立即做 / 需拍板 / 需生产窗口）+ 执行次序（§4）+ 已关闭条目索引 + 执行纪律                                                                                                            |
| 历史备份          | `docs/archive/misc/TODO_backup_20260828.md`、`docs/archive/TODO-archive-2026-10-31.md`、`docs/archive/TODO-archive-2026-11-03.md`、`docs/archive/roadmap-history/*` |
| 说明            | 旧版本引用的 `docs/archive/misc/TODO_backup_20261107.md` 实际不存在，已从本文件移除该死链                                                                                              |
| 2026-11-19 增补 | 新增 §1.F 前端真实性 F1–F11（11 条，**未开工**）；依据 [主模块功能缺陷与前后端补位评估 - 2026-11-19](./docs/audit/2026-11/主模块功能缺陷与前后端补位评估-2026-11-19.md)，无既有条目重复                                         |

### 0.1 当前阻断读数（2026-11-20 复测，HEAD `467a95163`）



| 项                                        | 读数                                                                                                                          | 来源 / 命令                                                                |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| 默认 `cargo check`                         | 绿（2026-11-17 修复：dev `strip="none"` 覆盖全局同级配置）                                                                                | `cargo check --workspace`；见 §3.1                                       |
| `cargo clippy --workspace --all-targets` | 绿（4 crate / 8 处已修，2026-11-17）                                                                                               | 见 §3.2                                                                 |
| `facts:check`                            | **绿：62 项一致**（同日核销：`schema_prefix` 基线 306→287 条、`request-txn` 基线 26 项 erp `bare_txn` 351→350；观测值按当前代码重建）                     | `node scripts/report/facts.mjs --check docs/quality/facts-latest.json` |
| `check:ledger`                           | **绿：4 本全部 OK**（`schema-prefix` / `request-txn` / `tenant-context` / `txn-write-non2xx` 均 stale 0、unregistered 0）            | `node scripts/ci/check-ledger-staleness.mjs`                           |
| `gen-manifest --check`                   | 绿：`registered=197 disk=790 anchor=20261118150000`，`unregistered_pending=0`、`file/checksum mismatch=0`、`checksum_mismatch=0` | `bash scripts/migration/gen-manifest.sh --check`                       |
| API 审计闸门                                 | 绿（2026-11-17：P6 RED=0、p7 `not_legal=0`；`lefthook.yml` 已去 `--dry-run`）                                                       | 见 §3.2                                                                 |
| 权限对账脚本                                   | 绿：`DB 来源：live`、DB=1021、FE 1060 / BE 624 / ∩195、db\_only 0、命名不一致组 0                                                          | `python3 scripts/audit_permission_codes.py`；见 §3.1                     |
| GitHub Actions                           | **红，唯一原因 = 账号计费**（`The job was not started because recent account payments have failed...`，job 未启动，非代码）                     | `gh api repos/paulwy/TOPEMS/actions/runs/<id>/jobs`；见 §7.4             |



***

## 1. 可立即做（无需拍板、无需生产窗口）

### A. 构建与门禁（先做，否则后续验证不可信）



| ID   | 任务                                                                                                            | 验收                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| ---- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| A1   | dev profile 显式 `strip="none"`（`Cargo.toml` `[profile.dev]`、`.cargo/config.toml`；release 保留 strip）（已完成，见 §3.1） | 默认 `cargo check --workspace` 通过                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| A2   | 修 clippy 报错（实为 4 crate / 8 处，含审计清单外的 `svc/search` 2 处）（已完成，见 §3.2）                                            | `cargo clippy --workspace --all-targets -- -D warnings` 绿                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| A3   | 删 2 个 stale baseline key；重审 api allowlist 96→107；登记 `20261116180000`（已完成，见 §3.2）                              | `facts:check`、`check:ledger`、`gen-manifest --check` 三绿                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A4   | API 闸门去 `--dry-run`（`lefthook.yml:325`），修 `check-api.cjs` 的 `--apply` 假绿，P6 解析器补裸简写 / 嵌套对象（已完成，见 §3.2）        | `check-api.cjs` 的 P6 RED=0；闸门真实阻断，剩余红灯仅 p7（转 E1-4）                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| A5   | 修 `audit_permission_codes.py`：DSN 优先级改为 `.env` 优先于进程环境，并在降级时显式告警（已完成，见 §3.1）                                  | `DB 来源：live`、DB=1021，不再 `sql_fallback`                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| A6 ✅ | 清掉文档死链与过期读数                                                                                                   | README:227 已改为实测「35 个一级模块、454 个二级菜单」（按 `module-configs/*/config.ts` 的 `navItems` 计数）；§17.1 的 `max_connections=2` 已在上一轮 TODO 重写中移除；`TODO_backup_20261107.md` 死链已删                                                                                                                                                                                                                                                                                                                                 |
| A7 ✅ | LEG-13 残余核实：`ai_knowledge` 启动告警                                                                               | 代码侧无该告警：模块完整接线（`svc/ai/src/routes.rs:1015-1047` 合并 `ai_knowledge::create_routes`，openapi 全量登记），handlers 中 501/Not Implemented = 0，无启动期 warn；`document_processor` 的两处 warn 是 embedding 重试日志，非 “未实现” 告警                                                                                                                                                                                                                                                                                            |
| A8 ✅ | 生产 `core_permissions` 中 69 条（实测 46 条）不在任何迁移中：查清种入路径并收敛到迁移                                                     | 溯源结论：来源 = 2026-06-18/06-21 初始数据库导入（历史快照 `database/backup/p5_20261106/public_iam_core.sql`），早于「迁移是唯一源」纪律；非运行期插入（`check-no-runtime-permission-insert.mjs` 在守）；旧扁平命名已被 `hrm:attendance:read` 等取代。处置：新迁移 `20261119233000_iam_legacy_permission_convergence.sql` —— 补种 2 条仍被 `svc/erp/src/modules/dict.rs:89/118/147` 校验引用的 `iam:dictionaries_read/update`（干净库缺它们会让非超管字典接口 403）；删除其余 44 条零引用遗留码及其空转授权（先在事务内演练：DELETE 119 授权 + 44 码，无孤儿授权）。回滚件已写并如实声明「授权需从备份重建」；manifest 登记 `to_apply` + checksums 已入账 |

### B. 数据访问收口（按服务分批，行为等价）



| ID | 任务 | 当前读数 | 验收 |
| --- | --- | --- | --- |
| W7-A ✅ | 按「外层 Scope + 内层迁移」继续收口业务裸池，逐服务提交 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W7-A ✅`） | — |
| W7-B ✅ | 平台语料 5 表归一（币种、报表映射、角色模板、同步策略、项目类型），归入 DEC-15 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W7-B ✅`） | — |
| B43-09 ✅ | 非 HTTP 路径（定时任务 / 消息消费 / CLI）中间件与租户上下文评估 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `B43-09 ✅`） | — |
| W2-A1 ✅ | 移除 `SEARCH_PATH` 环境读取 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-A1 ✅`） | — |
| W2-A3 ✅ | 增 CI 规则禁止 `SEARCH_PATH` 环境读写 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-A3 ✅`） | — |
| W2-B1 ✅ | mes：裸表引用归零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-B1 ✅`） | — |
| W2-B2 ✅ | unified-core 裸表引用归零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-B2 ✅`） | — |
| W2-B3 ✅ | finance 裸表引用归零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-B3 ✅`） | — |
| W2-B4 ✅ | lims + analytics 裸表引用归零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-B4 ✅`） | — |
| W2-B5 ✅ | pdm + erp 裸表引用归零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-B5 ✅`） | — |
| W2-B6 ✅ | integration 46 + communication 44 + portal 19 + rd 16 + pm 10 + monitor 5 + 小模块 … | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-B6 ✅`） | — |
| W2-C1..C3 ✅ | finance 停止直连 `erp.opening_balances`（改经 erp 接口 / 共享读视图） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-C1..C3 ✅`） | — |
| W2-D1..D3 | 运行期 DDL 收口：先加 “零运行时 DDL” 断言，再逐服务迁移 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-D1..D3`） | — |
| W2-§12.6 ✅ | WS 消费组默认值按服务区分（机制已有，默认名仍相同） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W2-§12.6 ✅`） | — |

### C. 测试与 CI 可信化



| ID | 任务 | 当前读数 | 验收 |
| --- | --- | --- | --- |
| C1 ✅ | 为裸 `#[ignore]` 补原因或删失效用例 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `C1 ✅`） | — |
| C2 ✅ | “需要 PostgreSQL” 用例改显式 feature/CI 服务 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `C2 ✅`） | — |

\| C3 ✅ | 清理环境缺失即 early-return 的伪绿写法 | 实测 170 处 / 16 文件（旧口径约 60）：`if !ensure_db_available().await { eprintln!("⏭ 跳过…"); return; }` 全部改为 `assert!(ensure_db_available().await, "需要本地 PostgreSQL(localhost:5432) 且已执行迁移；禁止静默跳过")`；16 个测试文件顶部加 `#![cfg(feature = "db-tests")]`，`svc/ehs/src/modules/integration.rs` 内嵌 tests 模块内加 `#![cfg(feature = "db-tests")]`、`test_db()` 由 `Option<Db>` 改为 `Db`（连接失败 panic）；`pdm/srm/analytics/gis/rd/qms/ai/mobile/ehs/lims` 10 个 crate 补 `[features] db-tests = []`（mes/crm/wms/finance/scm 已有）。默认 `cargo test` 该 16 文件 0 用例（编译期门禁，不再伪绿）；`--features db-tests` 下缺库 / 缺表实测 FAILED（瑞士奶酪口已堵）。这批 legacy 套件依赖「已执行迁移且带 vector/postgis 扩展的库」：本机 `provision-env.sh` 在 `topems_app` 非 superuser 下卡在 `CREATE EXTENSION vector`，`CREATE DATABASE … TEMPLATE topems` 又因非库主被拒，故本轮只做红灯验证、未整批实跑，留 C6 以 `pgvector/pgvector:pg16` 供给后并入 CI。同批第二类（HTTP 伪绿）也已清零：`crm/hrm/plugin_integration_test.rs`、`lims/audit_log_tests.rs`、`rd/{api_tests,project_relation_tests}.rs`、`erp/contract_tests.rs`、`unified-core/{sse_endpoint_tests,tenant_isolation_test}.rs` 共 8 文件（原 42 处 `⏭ 跳过: …服务未运行`）统一改为 `assert!(service_available().await, "…；禁止静默跳过")`，整文件加 `#![cfg(feature = "http-tests")]`（6 个 crate 新增该 feature，默认 `cargo test` 0 用例、启用后缺服务即红）；并删除 ERP 无断言的空壳 `test_project_contract_crud`；`pdm/w7_b4_{rls_evidence,superadmin_tenant}.rs` 6 处 `let Some(pool) … else { 跳过 }` 改 `expect`，纳入 `db-tests` 门禁。 供给根因也已打通：本机 TCP 的 `topems_app` 非 superuser，但 socket peer 认证的 `air` 是 superuser，改用 `--dsn "postgresql:///topems_test_full?host=/tmp"` + `apply-forward.sh --drill-gate-guc-auto`（否则 URL `options` 覆盖 `PGOPTIONS`，`app.drop_dead_tables_gate` 丢失）完成基线 + 20 条前向迁移；16 个套件 141 例全绿（pdm 8 /srm 5 /analytics 6 /gis 6 /rd 12 /scm 10 /finance 7 /ai 8 /mobile 5 /ehs 10 /mes 47 /crm 11 /lims 6，qms、wms 为 0；另 ehs `--lib` 238 例绿）。实跑修掉：pdm/gis/rd/finance/mobile 裸表名未带模块 schema（在测试 DSN 统一注入 `options=-csearch_path%3D<schema>%2Cpublic`）、rd `project_phases.tenant_id` 缺失与 `experiments.created_by` uuid/text 错绑、mobile `patrol_records.tenant_id` 缺失与 `checked_by` uuid/text 错绑、finance 6 个用例补 task-local 租户作用域 + 凭证用例补种 `hrm.companies` 单一公司主体；同时移除 64 个早已可运行的 `#[ignore = "requires PostgreSQL"]`。门禁复核：schema-prefix 新增 0（1460 基线内）、ignore-reason 裸 0、mock 0、search-path 0；`cargo check --workspace --all-targets` 绿、`cargo fmt --all` 已跑 | 缺服务时红灯 ✅（默认不执行、启用即断言） |

\| C4 ✅ | 合并 CI 中 `cargo-test` 与 `rust-test` 两套冗余 job | 冗余点：`cargo-test` 的 `cargo test --workspace` 与 `rust-test` 的 nextest 全量重复；但 nextest 不执行 doctest，直接删 job 会丢掉 42 个 crate 的 doctest 覆盖（并撞分支保护 required check）。处置：`cargo-test` 保留 job id/name「Cargo Test (V251 blocking)」以防破坏既有保护，运行步骤收敛为 `cargo test --workspace --doc`；单元 / 集成用例只走 `rust-test`（nextest）单一路径。收敛时实跑暴露真实缺陷：`svc/search/src/lib.rs` 文档示例引用不存在的 `handlers::search_routes`（doctest 编译失败），改为真实存在的 `handlers::search_handler` 并注明路由组装见 `main.rs`；`cargo test --workspace --doc` 全量 **42 个 doctest target 全绿 /exit 0** | 单一路径 ✅（nextest 唯一执行单元 / 集成；cargo-test 仅 doctest） |

\| C5 ✅ | 拆分超慢用例文件 | 根因不是用例体量：`PluginManager.test.ts` 只 mock 了 `@/api/plugin`，未 mock 同链路真实使用的 `@/api/plugin/marketplace.pluginAxios`，每个异步用例都真发 `/api/plugin/navigation-config` 并等网络超时（单个 ≈20s，合计 233.9s）。补 `pluginAxios.get` mock（返回 404 → 复用生产已有「端点不存在则本地 fallback」分支），实测 **0.71s / 29 例全绿**，无需拆文件 | 单文件 <30s ✅（实测 0.71s） |

\| C6 | 首次建立 CI 基线 | CI 从未跑过（job 因**账号计费**未启动，非代码）。另实测确认零链存在**多处**历史断裂，不是单点：① `20260902000002` 已 `DROP TABLE public.qa_lab_tasks CASCADE`，而 `20261005000004` 就给 `lims.qa_lab_records.task_id` 加 FK 指向它，真正重建在 `20261007000009`；② 绕过①后，`20261102220000` 又直接 `ALTER TABLE lims.qa_lab_samples`，该骨架表已在 `20261003000002` 删除。历史迁移不可改（会破坏已应用库 sqlx checksum），补表骨架只能把断裂点不断后移，属掩盖而非修复。结论：**零链不是支持路径**，新环境以 baseline+forward 为准；`migration-test` 的 “Verify top-level migration chain on empty database” 当前结构性必红，处置已落地：`migration-test` 删除零链步骤，改为重建 `topems_test` → 恢复 schema/ledger/data 基线 → `apply-forward.sh` → `validate.sh` + 权限审计 + 菜单门禁；镜像换 `pgvector/pgvector:pg16`（baseline 含 vector）。本地同口径已跑通：baseline `20261117235500` + 前向 41 条、ledger max `20261120100000`、权限 `GATE PASS`（DB 1024）、菜单 341 条 PASS、`validate.sh` errors 0。待账号计费恢复后 CI 实跑确认 | 一次全绿 run（零链步骤已改为 baseline+forward）；空库零链不再作为判据 |

### D. 前端结构与文档



| ID | 任务 | 当前读数 | 验收 |
| --- | --- | --- | --- |
| W5-B（B391 已落地） | Mobile 写门细分：`:8070` 与单体 BFF `require_mobile_write` 共用 `shared-auth::permission::mobile_write_denial` 一套路径映射——审批 `/approvals*`→`mobile:approval:write`、设备/推送 `/devices*|/device*|/push*`→`mobile:device:manage`、个人设置→`mobile:settings:write`、其余业务写→`mobile:write`（`mobile:admin` 仍为伞码）；`MobilePermission` 由误折算 `system:*` 改回 `mobile:*`；迁移 20261201010000 六个码入字典并授 admin/superadmin；71 处 utoipa security 按组重写；棘轮 `mobile_write_permission_ratchet`（7 条）锁死映射与两侧共用。下一批 B392：scm 询价/供应商/数据同步 utoipa 补齐 + 报表订阅投递通道立项（外部通道 + 重试幂等 + runner 推进 next_run_at）；顺带校正 B390 证据文档实测数字（钩子 56 个、request-txn 1674、manifest registered=341） |
| W5-B（B389 已落地） | Finance **事务提交假成功 80 处清零 + 看板/报表/风控失败洗成 0 + 凭证伪造金额**：`svc/finance` 全量 80 处 `let … |
| W5-B（B388 已落地） | ERP **提交失败吞掉（13 处）+ 查询失败洗成空 + 投影读失败变 delete**：`svc/erp/src/modules/customer.rs`（… |
| W5-B（B387 已落地） | Finance **报表订阅假数据清零 + 导出诚实下线**：`svc/finance/src/modules/financial_reports.rs`（`/… |
| W5-B（B386 已落地） | 审计台 **取数失败洗成「没有数据」**：`svc/unified-core/src/modules/audit/audit_query.rs`（`/api/c… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B386 已落地）`） | — | — | — | — | — |
| W5-B（B385 已落地） | unified-core **事务提交假成功 19 处清零**：`settings/api_keys.rs`（5 处：list/create/delete/ge… |
| W5-B（B384 已落地） | finance 报表中心假成功 + 权限口径三套：`svc/finance/src/modules/report_center.rs` 的 `get_enhan… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B384 已落地）`） | — |
| W5-B（B383 已落地） | mobile 状态约束漂移（约束层假成功/500）：`20261121110000_mobile_schema_canonical.sql` 用 `CREATE… |
| W5-B（B382 已落地） | 权限口径错位（`perm-matrix` 长期红）：`svc/finance/src/modules/audit_v52.rs` 与 `risk_v54.rs`… |
| W5-B（B381 已落地） | INTEGRATION **MES↔QMS 事件入口「同步失败却回处理成功」**：`mes_qms_integration::handle_mes_produc… |
| W5-B（B380 已落地） | 全仓 **入参丢弃型桩（收参不做事）清零 13/13**：`check-noop-param-discard` 存量 13 处分布在 ai/communicat… |
| W5-B（B379 已落地） | MES **异常预警阈值「保存成功但永生效不了」**：7 条阈值是 `default_rules()` 内存常量，`GET /anomaly/rules` 与 … |
| W5-B（B378 已落地） | MES **异常检测整组端点「查不到就报无异常」**：`anomaly_detection.rs` 用 8 处 `if let Ok(rows) = sqlx:… |
| W5-B（B377 已落地） | Finance **科目/期初域与报表/期间域的写端点仍挂在读码后面**：`account_routes` 只挂 `finance:account:read`，… |
| W5-B（B376 已落地） | Finance **付款域与应收应付域的写端点全部挂在读权限码后面**：`payment_routes` 只挂 `finance:payment:read`，域内 15 个写端点（建单、改/删、submit/approve/reject/execute、write-off、export、payment-records 全套、ap approve/reject、batch-write-off）对只读角色敞开；`ar_ap_routes` 只挂 `finance:receivable:read`，8 个写端点（建收款单、改/删、核销、批量核销、批量建应收/应付）同样敞开。本批按动作拆子 Router：付款挂 `finance:payment:{read,create,update,delete}`，导出沿用 `finance:admin`（`require_module_write("finance")`）；应收应付挂 `finance:receivable:{read,create,update,delete}`，批量建应付用 `finance:receivable_payable:create`（字典无 payable 码，不臆造）；并修掉 2 处不存在的 `finance:payment:admin` 注解。证据 `./docs/audit/2026-11/finance-payment-arap-write-perm-2026-11-28.md`；`cargo test -p topems-finance --lib` 1175 通过 + 棘轮 7 条 |
| W5-B（B375 已落地） | Finance 三个模块把**写端点挂在读权限码**后面：`reconcile_orders`（建单/自动对账/确认/争议/取消/改明细，真 `INSERT INTO finance.reconcile_orders`）、`audit_v52`（规则 CRUD/run/anomaly detect/预警确认）、`risk_v54`（风险确认/处置/反欺诈评分/合规工作流）各自只挂一个 `finance:*:read` 模块门，注释却靠"网关 require_finance_write 兜底"，独立部署时兜底不存在。本批按 B363 口径拆 read/write Router：reconcile 写块挂字典已有的 `finance:reconcile_orders:write`，audit/risk 写块挂 `require_module_write("finance")`，并修正 4 处不存在或缺失的注解码。证据 `./docs/audit/2026-11/finance-write-endpoints-read-perm-2026-11-28.md`；`cargo test -p topems-finance --lib` 1172 通过 + 棘轮 4 条 |
| W5-B（B374 已落地） | MES 生产成本页按**不存在的后端字段**渲染（假成功）：趋势 tab 读 `trend_data`/`overall_trend`/`avg_change_rate`，后端只返回并列数组；预测 tab 打 503 端点仍标"预测"；工单成本读 `produced_qty`（后端是 `quantity`）；`total_cost=0` 时占比出 `NaN%`；B373 新增的 `data_gaps` 前端不展示。本批：前端类型对齐后端真实契约、趋势改并列数组合成、预测 tab 改显式"未接入"提示、工单成本加缺口警示块与 7 列明细、占比除零保护。证据 `./docs/audit/2026-11/mes-cost-page-contract-2026-11-28.md` |
| W5-B（B373 已落地） | MES 工单成本底层四项在**编数**：材料单价 `10 + 编码长度×2`、人工时薪常量 50、无工时时默认 8 小时、制造费用按人工×1.5；且工时读列写成 `actual_start_time`（表里是 `actual_start_date`）被 `.ok()` 吞掉 → 所有工单工时恒 8 小时。本批：单价改取 `public.inventory.unit_price`（查不到即"有量无价"进 `data_gaps`，金额不计）、用量按 BOM `loss_rate` 放大、删掉时薪与 1.5 倍分摊、工时读正确列并上抛读列错误，结果新增 `data_gaps` 表达"这条成本不完整"。证据 `./docs/audit/2026-11/mes-cost-rate-fabrication-2026-11-28.md`；`cargo test -p topems-mes --lib` 442 通过 + 棘轮 6 条 |
| W5-B（B372 已落地） | MES 生产成本报表在**编数**：`GET /cost/trend` 只取工单条数就 `cnt*500` 当成本、料/工/费按 55/25/20 硬拆、单价 … | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B372 已落地）`） | — |
| W3-B ✅ | 清理 `pages/` 残留 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W3-B ✅`） | — |
| W3-C ✅（生产代码） | `@/pages/*` 引用收敛到路由层 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W3-C ✅（生产代码）`） | — |
| W3-D ✅（口径修正） | 合并 `schema/`、`schemas/`、`types.ts` | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W3-D ✅（口径修正）`） | — |
| W4-A ✅（口径修正） | `DataTable` 去重 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W4-A ✅（口径修正）`） | — |
| W4-B ✅（口径修正） | 表单字段重复实现收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W4-B ✅（口径修正）`） | — |
| W4-C ✅（口径修正） | `StatusBadge` 去重 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W4-C ✅（口径修正）`） | — |
| W4-D ✅ | eslint 限制跨层 import 规则落地 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W4-D ✅`） | — |
| W5-B 🟡（B2 已落地） | 状态枚举单一源（前端 / 后端 / DB CHECK 三处对齐） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B 🟡（B2 已落地）`） | — | — |
| W5-B（B108 已落地） | WMS 库存质量状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B108 已落地）`） | — |
| W5-B（B109 已落地） | WMS 出库单状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B109 已落地）`） | — |
| W5-B（B110 已落地） | WMS 库位状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B110 已落地）`） | — |
| W5-B（B111 已落地） | WMS 仓库状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B111 已落地）`） | — |
| W5-B（B112 已落地） | WMS 调拨单 / 明细状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B112 已落地）`） | — |
| W5-B（B113 已落地） | WMS 盘点单 / 审批状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B113 已落地）`） | — |
| W5-B（B114 已落地） | WMS 波次拣货 / 明细状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B114 已落地）`） | — |
| W5-B（B115 已落地） | WMS 批次主状态 / 质量状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B115 已落地）`） | — |
| W5-B（B116 已落地） | WMS 序列号主状态 / 质量状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B116 已落地）`） | — |
| W5-B（B117 已落地） | WMS 补货订单状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B117 已落地）`） | — |
| W5-B（B118 已落地） | WMS 补货建议状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B118 已落地）`） | — |
| W5-B（B119 已落地） | WMS 补货明细状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B119 已落地）`） | — |
| W5-B（B120 已落地） | WMS 库位优化建议状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B120 已落地）`） | — |
| W5-B（B121 已落地） | WMS 盘点差异调整状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B121 已落地）`） | — |
| W5-B（B122 已落地） | WMS 盘点明细状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B122 已落地）`） | — |
| W5-B（B123 已落地） | WMS 出库执行阶段状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B123 已落地）`） | — |
| W5-B（B124 已落地） | WMS 盘点调整状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B124 已落地）`） | — |
| W5-B（B125 已落地） | WMS 盘点审批状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B125 已落地）`） | — |
| W5-B（B126 已落地） | WMS 盘点明细质量状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B126 已落地）`） | — |
| W5-B（B127 已落地） | CRM 联系人审批状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B127 已落地）`） | — |
| W5-B（B128 已落地） | CRM 客户审批状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B128 已落地）`） | — |
| W5-B（B129 已落地） | CRM 客户生命周期状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B129 已落地）`） | — |
| W5-B（B130 已落地） | CRM 联系人生命周期状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B130 已落地）`） | — |
| W5-B（B131 已落地） | CRM 销售预测状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B131 已落地）`） | — |
| W5-B（B132 已落地） | CRM 交互记录状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B132 已落地）`） | — |
| W5-B（B133 已落地） | CRM 客户财务状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B133 已落地）`） | — |
| W5-B（B134 已落地） | CRM 客户订单台账状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B134 已落地）`） | — |
| W5-B（B135 已落地） | CRM 本地主数据引用状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B135 已落地）`） | — |
| W5-B（B136 已落地） | CRM 本地销售订单状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B136 已落地）`） | — |
| W5-B（B137 已落地） | CRM 事件自动建交互记录状态绑定 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B137 已落地）`） | — |
| W5-B（B138 已落地） | CRM 应收账单状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B138 已落地）`） | — |
| W5-B（候选落地） | CRM B134～B138 状态候选本地应用 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（候选落地）`） | — |
| W5-B（B139 已落地） | ERP 销售订单状态 canonical 收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B139 已落地）`） | — |
| W5-B（B140 已落地） | 财务费用审批状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B140 已落地）`） | — |
| W5-B（B141 已落地） | 对账结算关联状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B141 已落地）`） | — |
| W5-B（B142 已落地） | 财务 0 行小表状态批量收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B142 已落地）`） | — |
| W5-B（B143 已落地） | 财务 v60/v56/v57 五列状态批量收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B143 已落地）`） | — |
| W5-B（B144 已落地） | 财务收款记录状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B144 已落地）`） | — |
| W5-B（B145 已落地，财务域清零） | 财务审计发现 / 智能告警状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B145 已落地，财务域清零）`） | — |
| W5-B（B146 已落地） | MES APS 四列状态约束收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B146 已落地）`） | — |
| W5-B（B147 已落地） | 报表排程 / 异步任务状态收口，6 枚举归档 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B147 已落地）`） | — |
| W5-B（B148 已落地） | RD 三段状态 + PM 项目状态收口，W5-B 枚举清零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B148 已落地）`） | — |
| W5-B（B149 已落地，候选清尾） | 历史状态候选本地实际应用，canonical CHECK 64/64 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B149 已落地，候选清尾）`） | — |
| W5-B（B150 已落地） | DB 状态 CHECK 目录刷新与门禁接线 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B150 已落地）`） | — |
| W5-B（B151 已落地） | 状态盘点与缺口队列重算 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B151 已落地）`） | — |
| W5-B（B152 已落地） | Master Data/ERP/Mobile/SRM 旧候选真正落库 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B152 已落地）`） | — |
| W5-B（B153 已落地） | 余量状态非持久化归因，persisted\_unmapped 清零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B153 已落地）`） | — |
| W5-B（B154 已落地） | TMS 运单状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B154 已落地）`） | — |
| W5-B（B155 已落地） | 已映射状态枚举候选实际落库 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B155 已落地）`） | — |
| W5-B（B156 已落地） | LIMS 样品 / 安全检测任务状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B156 已落地）`） | — |
| W5-B（B157 已落地） | QMS 质检单 / 质量问题状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B157 已落地）`） | — |
| W5-B（B158 已落地） | Mobile 文档 / 巡逻记录状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B158 已落地）`） | — |
| W5-B（B159 已落地） | 13 张审计表状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B159 已落地）`） | — |
| W5-B（B160 已落地） | EHS 培训域状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B160 已落地）`） | — |
| W5-B（B161 已落地） | EHS 旧约束标准化 + SCM 主数据引用状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B161 已落地）`） | — |
| W5-B（B162 已落地） | 外部 ERP 连接与同步日志状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B162 已落地）`） | — |
| W5-B（B163 已落地） | 供应商主数据状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B163 已落地）`） | — |
| W5-B（B164 已落地） | 登录日志与移动推送状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B164 已落地）`） | — |
| W5-B（B165 已落地） | 采购订单状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B165 已落地）`） | — |
| W5-B（B166 已落地） | SCM 同步日志状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B166 已落地）`） | — |
| W5-B（B167 已落地） | 应急预案状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B167 已落地）`） | — |
| W5-B（B168 已落地） | 工作流定义状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B168 已落地）`） | — |
| W5-B（B169 已落地） | 工作流实例状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B169 已落地）`） | — |
| W5-B（B170 已落地） | 工作流任务状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B170 已落地）`） | — |
| W5-B（B171 已落地） | 采购申请状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B171 已落地）`） | — |
| W5-B（B172 已落地） | 采购合同状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B172 已落地）`） | — |
| W5-B（B173 已落地） | 送货预约状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B173 已落地）`） | — |
| W5-B（B174 已落地） | 来料检验状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B174 已落地）`） | — |
| W5-B（B175 已落地） | 供应商评价状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B175 已落地）`） | — |
| W5-B（B176 已落地） | MRP 建议状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B176 已落地）`） | — |
| W5-B（B177 已落地） | 供应商准入状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B177 已落地）`） | — |
| W5-B（B178 已落地） | MES 质量检验状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B178 已落地）`） | — |
| W5-B（B179 已落地） | 物料 BOM 状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B179 已落地）`） | — |
| W5-B（B180 已落地） | 物料退库状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B180 已落地）`） | — |
| W5-B（B181 已落地） | 生产记录状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B181 已落地）`） | — |
| W5-B（B182 已落地） | 生产报工状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B182 已落地）`） | — |
| W5-B（B183 已落地） | 物料需求状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B183 已落地）`） | — |
| W5-B（B184 已落地） | 设备维护记录状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B184 已落地）`） | — |
| W5-B（B185 已落地） | 班组状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B185 已落地）`） | — |
| W5-B（B186 已落地） | 在制品状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B186 已落地）`） | — |
| W5-B（B187 已落地） | 质量巡检状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B187 已落地）`） | — |
| W5-B（B188 已落地） | 质量巡检项目状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B188 已落地）`） | — |
| W5-B（B189 已落地） | 设备主状态收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B189 已落地）`） | — |
| W5-B（B190 已落地） | 设备点检状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B190 已落地）`） | — |
| W5-B（B191 已落地） | 质量记录状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B191 已落地）`） | — |
| W5-B（B192 已落地） | 生产批次状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B192 已落地）`） | — |
| W5-B（B193 已落地） | 设备点检记录双状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B193 已落地）`） | — |
| W5-B（B194 已落地） | 采购单据审批状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B194 已落地）`） | — |
| W5-B（B195 已落地） | 供应商准入审批状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B195 已落地）`） | — |
| W5-B（B196 已落地） | 供应商报价单状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B196 已落地）`） | — |
| W5-B（B197 已落地） | 到货通知单状态 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B197 已落地）`） | — |
| W5-B（B198 已落地） | 安全问题状态（转 EHS） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B198 已落地）`） | — |
| W5-B（B199 已落地） | 请假申请状态（转 ERP） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B199 已落地）`） | — |
| W5-B（B200 已落地） | 请假记录状态（转 HRM，双列） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B200 已落地）`） | — |
| W5-B（B201 已落地） | 车辆与用车申请状态（ERP 行政） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B201 已落地）`） | — |
| W5-B（B202 已落地） | 会议室与会议预约状态（ERP 行政） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B202 已落地）`） | — |
| W5-B（B203 已落地） | 办公用品状态（ERP 行政） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B203 已落地）`） | — |
| W5-B（B204 已落地） | 生产订单状态写入收敛（ERP）+ 去自由串 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B204 已落地）`） | — |
| W5-B（B205 已落地） | 招聘三态列收敛（HRM） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B205 已落地）`） | — |
| W5-B（B206 已落地） | 绩效双列状态收敛（HRM） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B206 已落地）`） | — |
| W5-B（B207 已落地） | 薪资调整状态收敛（HRM） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B207 已落地）`） | — |
| W5-B（B208 已落地） | 考勤状态收敛（HRM） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B208 已落地）`） | — |
| W5-B（B209 已落地） | 薪资周期 / 明细状态收敛（HRM） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B209 已落地）`） | — |
| W5-B（B210 已落地） | 应收 / 应付状态收敛（Finance） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B210 已落地）`） | — |
| W5-B（B211 已落地） | 对账单 / 付款单状态收敛（ERP+Finance） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B211 已落地）`） | — |
| W5-B（B212 已落地） | ERP 应收 / 应付状态收敛：`erp.receivables.status` 建单字面量改绑 `ReceivableStatus::DEFAULT`，新建 … | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B212 已落地）`） | — |
| W5-B（B213 已落地） | Finance 对账 / 结算本地快照状态收敛：新建 `finance_snapshot_status.rs`（`ReconciliationSnapshotS… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B213 已落地）`） | — |
| W5-B（B214 已落地） | HRM 合同续签状态收敛：新建 `contract_renewal_status.rs`（pending/approved/rejected/executed）… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B214 已落地）`） | — |
| W5-B（B215 已落地） | HRM 劳动合同状态收敛：新建 `contract_status.rs`（active/expired/terminated/pending），创建默认、更新写… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B215 已落地）`） | — |
| W5-B（B216 已落地）       | 对账中心关联 / 差异调整状态收敛：`SettlementLinkStatus` / `DifferenceAdjustmentStatus` 补 `DB_VALUES`/`from_db_str`/`normalize`/`parse_filter`，两个列表过滤 `all`/空串归一、非法值 400（原先 `status=all` 直接 400），两处详情 `!= 'cancelled'` 与两处快照审批 `'approved'`/`'pending'` 共 5 处字面量改枚举参数绑定；新增 `ck_difference_adjustments_status_standard`（NOT VALID）并应用本地库，bogus 被拒；映射 262→263；证据 `./docs/audit/2026-11/finance-difference-adjustment-status-guard-2026-11-23.md` | | |
| W5-B（B217 已落地）       | 付款单工作流 / 明细核销状态收敛：新建 `payment_workflow_status.rs`（8 值，镜像 unified-core `WorkflowInstanceStatus`），建关联 `'pending'` 字面量改枚举默认值，审批 / 驳回把外部引擎 `instance.status` 原样入库的两处改为严格解析（未知值 `ValidationFailed` 回滚）且 `== "approved"` 改枚举比较；`core_finance_payment_items.write_off_status` 复用 B9 枚举补约束；新增两条 canonical CHECK（NOT VALID）并应用本地库，两表 0 行存量、bogus 被拒；映射 263→265；证据 `./docs/audit/2026-11/finance-payment-workflow-status-guard-2026-11-23.md` | | |
| W5-B（B218 已落地）       | 财务 v54/v55/v58/v60 状态列 DB 兜底：`ReviewWorkflowStatus` / `PaymentStatus` / `TransferStatus` / `ScheduleExecutionStatus` 四列代码侧已收敛但无 CHECK，本批统一补 canonical 约束（NOT VALID）并应用本地库，四表 0 行存量、bogus 写入被拒；映射 265→269；证据 `./docs/audit/2026-11/finance-v54-v60-status-guard-2026-11-23.md` | | |
| W5-B（B219 已落地）       | 对账订单 / 明细状态收敛：`ReconcileOrderStatus` / `ReconcileItemStatus` 补 `DB_VALUES`/`DEFAULT`/`as_db_str`/`from_db_str`，确认 / 争议 / 取消三条 UPDATE 的 `status` 与起始白名单、明细更新的订单白名单共 4 处字面量改 `ANY($n::text[])` 参数绑定；新增 `ck_reconcile_orders_status_standard`、`ck_reconcile_items_status_standard`（NOT VALID）并应用本地库，两表 0 行存量、bogus 被拒；映射 269→271；证据 `./docs/audit/2026-11/finance-reconcile-status-guard-2026-11-23.md` | | |
| W5-B（B220 已落地）       | 对账明细快照 `match_status` 收敛：`SnapshotMatchStatus` 补 `DB_VALUES`/`DEFAULT`/`as_db_str`/`from_db_str`，手工勾对 / 自动对账 / 统计汇总共 6 处 `'matched'`/`'unmatched'` 字面量改参数绑定；新增 `ck_reconciliation_item_snapshots_match_status_standard`（NOT VALID）并应用本地库，bogus 被拒；映射 271→272；证据 `./docs/audit/2026-11/finance-item-snapshot-match-status-guard-2026-11-23.md` | | |
| W5-B（B221 已落地）       | 费用报销 `finance.expenses.status` 收敛：列表 `status` 从裸绑改 `normalize_expense` 严格校验（非法值 400、`all` 归一）并支持历史 `pending` 别名；补主查询缺失的 `deleted_at IS NULL`（原列表与计数口径不一致的真实缺陷）；`ExpenseStatus` 补 `DB_VALUES`/`DEFAULT`/`from_db_str`；新增 `ck_expenses_status_standard`（NOT VALID），本地 3 行 `pending` 保留、新写 `pending` 被拒；映射 272→273；证据 `./docs/audit/2026-11/finance-expenses-status-guard-2026-11-23.md` | | |
| W5-B（B222 已落地）       | ERP 合并范围状态收敛：新建 `consolidation_scope_status.rs`（draft/active/inactive，默认 draft），更新接口 `status` 从原样 COALESCE 改严格校验（非法值 400）、列表过滤 `all`/空串归一、创建显式绑枚举默认值、消抵前置 `status != "active"` 改 `is_runnable()`；新增 `ck_consolidation_scopes_status_standard`（NOT VALID）并应用本地库，bogus 被拒；映射 273→274；证据 `./docs/audit/2026-11/erp-consolidation-scope-status-guard-2026-11-23.md` | | |
| W5-B（B223 已落地）       | ERP 合并报表审批状态收敛：新建 `consolidation_report_approval_status.rs`（draft/pending/approved/rejected/cancelled），提交 / 审批两条入口补状态机校验（原先不看当前状态、已审批可再提交、草稿可直接审批），两处 `'pending'`/`'approved'` 字面量改参数绑定；新增 `ck_consolidation_reports_approval_status_standard`（NOT VALID）并应用本地库，bogus 被拒；映射 274→275；证据 `./docs/audit/2026-11/erp-consolidation-report-approval-status-guard-2026-11-23.md`，`consolidation_reports.status` 因默认值与生成链路未知暂缓 | | |
| W5-B（B224 已落地）       | Integration MES↔ERP 同步记录状态收敛：新建 `mes_erp_sync_status.rs`（pending/synced/failed，默认 pending，`success` 别名→synced），服务层 `'success'` 与 HTTP 接口 `'synced'` 两个成功值统一为 `synced`，3 处字面量改参数绑定，列表 `?status=` 改 `parse_filter`（非法值 400、`all`/空串归一），重试前置改枚举 + `can_retry()`；新增 `ck_mes_erp_sync_sync_status_standard`（NOT VALID）并应用本地库，bogus 被拒；映射 275→276；catalog 按「基线+迁移可复现」口径（33 CHECK / 683 uncovered），本批约束登记 prod-only 待回迁 391→392；证据 `./docs/audit/2026-11/integration-mes-erp-sync-status-guard-2026-11-23.md`，`mes_erp_sync_logs.status` 宽约束与其他 sync 表暂缓 | | |
| W5-B（B225 已落地）       | PDM 工程变更通知状态收敛：新建 `change_notice_status.rs`（ECN 8 态 draft/pending/approved/rejected/implemented/closed/cancelled/withdrawn，默认 draft，`submitted`/`canceled` 别名），接线既有 `validate_ecn_transition` 堵住 `PUT /change-notices` 由 draft 直改 approved 的审批绕过（非法流转 400、同值放行），创建/提交/审批/驳回四处字面量与三条状态守卫改参数绑定，列表 `?status=` 改 `parse_filter`（非法值 400）并补主查询 `deleted_at IS NULL`，色板补 `implemented`；新增 `ck_pdm_change_notices_status_standard`（NOT VALID）应用本地库；映射 276→277，prod-only 待回迁 392→393；证据 `./docs/audit/2026-11/pdm-change-notice-status-guard-2026-11-23.md` | | |
| W5-B（B226 已落地）       | PM 任务状态收敛：新建 `task_status.rs`（5 态 todo/in_progress/review/done/blocked，默认 todo，`pending`/`completed` 别名），创建 `req.status` 严格归一（未知 400，原可任意落库），更新修掉 `if let Ok(Some(from))` 吞错（查询失败 500、存量未知值 400、非法流转 400），两处列表 `?status=` 改 `parse_filter` 并补齐两处 COUNT 过滤条件（分页 total 不再失真），更新 SQL 的 done/todo 字面量改绑定，色板补 `review`；新增 `ck_pm_tasks_status_standard`（NOT VALID）应用本地库（2 行存量均合法，bogus 被拒）；映射 277→278，prod-only 393→394；证据 `./docs/audit/2026-11/pm-task-status-guard-2026-11-23.md` | | |
| W5-B（B227 已落地）       | PM 项目审批状态收敛：新建 `project_approval_status.rs`（4 态 pending/approved/rejected/cancelled，默认 pending，`canceled`/`pass`/`reject` 别名），提交 INSERT、审批 `FOR UPDATE` 守卫（改 `$2`）、驳回/取消、终审状态与两处审批审计状态对全部改绑枚举；**修掉终审把 `pm.projects.status` 写 `approved` 的非法状态**（不在 7 值 CHECK 内且调用处吞错，项目会卡在 pending_approval）→ 改 `ProjectStatus::Active`，提交/驳回/取消同改 `PendingApproval/Rejected/Draft`；新增 `ck_project_approvals_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒、approved 可写）；映射 278→279，prod-only 394→395；证据 `./docs/audit/2026-11/pm-project-approval-status-guard-2026-11-23.md` | | |
| W5-B（B228 已落地）       | PM 合同状态收敛：新建 `contract_status.rs`（7 态 draft/pending/approved/rejected/active/completed/cancelled，默认 draft，`submitted`/`done`/`signed`/`canceled` 别名），新增 `ensure_contract_transition` 给提交/审批/驳回三个动作接上状态机（此前 draft 可直接 approve 跳过审批，approved 可再 reject），三处 SQL 字面量改参数绑定，更新接口 `req.status` 归一 + 流转校验，前端 `STATUS_OPTIONS` 补 `rejected`（标签 k41 中英同步）；新增 `ck_contracts_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 279→280，prod-only 395→396；证据 `./docs/audit/2026-11/pm-contract-status-guard-2026-11-23.md` | | |
| W5-B（B229 已落地）       | PM 预算状态收敛：新建 `budget_status.rs`（3 态 draft/pending/approved，默认 draft，`submitted`/`pending_approval` 别名，approved 终态），创建 INSERT 的 `'draft'` 改绑定，新增 `ensure_budget_transition` 给提交/审批接上状态机（此前草稿可直接 approve、已通过可再提交），两处 SQL 字面量改参数绑定，更新接口 `req.status` 归一 + 流转校验；新增 `ck_budgets_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 280→281，prod-only 396→397；证据 `./docs/audit/2026-11/pm-budget-status-guard-2026-11-23.md` | | |
| W5-B（B230 已落地）       | PM 里程碑状态收敛：新建 `milestone_status.rs`（4 态 pending/in_progress/completed/overdue，默认 pending，`upcoming`/`in-progress`/`done`/`late` 别名，completed 终态），`milestone_status()` 推导函数返回类型由字符串改为枚举并统一 `upcoming`→pending（此前 create 落库 `pending`、推导却返回 `upcoming`，值集分裂），创建 INSERT 的 `'pending'` 改绑定，新增 `ensure_milestone_transition` 给更新接口接上状态机（此前 completed 可被改回 pending、未知值可落库），更新 SQL 改参数绑定；新增 `ck_project_milestones_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 281→282，prod-only 397→398；证据 `./docs/audit/2026-11/pm-milestone-status-guard-2026-11-23.md` | | |
| W5-B（B231 已落地）       | PM 项目费用状态收敛：新建 `project_expense_status.rs`（3 态 pending/approved/rejected，默认 pending，`submitted`/`passed`/`denied` 别名，approved 终态、rejected 可退回 pending），添加费用 INSERT 的 `'pending'` 改绑定，新增 `ensure_expense_transition` 给更新接口接上状态机（此前 approved 可改回 pending、未知值可落库；`should_approve_expense` 判定从未落库），更新 SQL 改参数绑定；新增 `ck_project_expenses_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 282→283，prod-only 398→399；证据 `./docs/audit/2026-11/pm-project-expense-status-guard-2026-11-23.md` | | |
| W5-B（B232 已落地）       | PM 项目阶段状态收敛：新建 `project_phase_status.rs`（3 态 pending/active/completed，默认 pending，`not_started`/`in_progress`/`done` 别名，completed 终态），创建 INSERT 的 `'pending'` 改绑定，新增 `ensure_phase_transition` 给更新接口接上状态机（此前 completed 可改回 pending、pending 可直改 completed 跳过 active），更新 SQL 改参数绑定；新增 `ck_project_phases_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 283→284，prod-only 399→400；证据 `./docs/audit/2026-11/pm-project-phase-status-guard-2026-11-23.md` | | |
| W5-B（B233 已落地）       | PM 项目报告状态收敛：新建 `project_report_status.rs`（2 态 pending/generated，默认 pending，`in_progress`/`done` 别名，generated 终态），两条创建路径（手工登记 / 自动生成）的 `'pending'`/`'generated'` 字面量改参数绑定并顺延占位符；新增 `ck_project_reports_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 284→285，prod-only 400→401；证据 `./docs/audit/2026-11/pm-project-report-status-guard-2026-11-23.md` | | |
| W5-B（B234 已落地）       | PM 缺陷状态收敛：新建 `defect_status.rs`（4 态 open/in_progress/resolved/closed，默认 open，`new`/`fixing`/`fixed`/`finished` 别名，closed 终态），创建 INSERT 的 `'open'` 改绑定，新增 `ensure_defect_transition` 给更新接口接上状态机（此前 closed 可改回 open、resolved 可退回 in_progress），`resolved_at` 的 `'resolved'` 字面量改布尔参数 `$9`，更新 SQL 占位符顺延；新增 `ck_defects_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 285→286，prod-only 401→402；证据 `./docs/audit/2026-11/pm-defect-status-guard-2026-11-23.md` | | |
| W5-B（B235 已落地）       | PM 项目风险状态收敛：新建 `project_risk_status.rs`（3 态 identified/mitigated/closed，默认 identified，`open`/`controlled`/`resolved` 别名，closed 终态），创建 INSERT 的 `'identified'` 改绑定，新增 `ensure_risk_transition` 给更新接口接上状态机（此前 closed 可改回 identified、可跳过 mitigated），审计 details 改用归一后状态；前端色板补 `mitigated: success`；新增 `ck_project_risks_status_standard`（NOT VALID）应用本地库（事务造父行验证 bogus 被拒）；映射 286→287，prod-only 402→403；证据 `./docs/audit/2026-11/pm-project-risk-status-guard-2026-11-23.md` | | |
| W5-B（B236 已落地）       | RD 缺陷状态收敛：新建 `bug_status.rs`（4 态 open/in_progress/resolved/closed，默认 open，`fixing`/`fixed`/`done` 别名，closed 可 reopen），创建显式绑定默认态，更新接口先解析枚举再校验流转（非法值/非法流转 400），列表过滤解析枚举，并修复列表返回键 `items` 与前端 `bugs` 不一致导致列表恒空；新增 `ck_rd_bugs_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒）；枚举 301→302，映射 287→288，prod-only 403→404；证据 `./docs/audit/2026-11/rd-bug-status-guard-2026-11-23.md` | | |
| W5-B（B237 已落地）       | PM 项目资源状态收敛：新建 `project_resource_status.rs`（4 态 available/in_use/maintenance/retired，默认 available，`allocated`/`active`/`idle` 归一为 available，retired 终态），创建从硬编码 `active` 改绑定默认态，更新先解析枚举再校验流转（非法值/非法流转 400），数据库旧默认 `allocated` 改 `available`；新增 `ck_project_resources_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒）；枚举 302→303，映射 288→289，queue 180→181，prod-only 404→405；证据 `./docs/audit/2026-11/pm-project-resource-status-guard-2026-11-23.md` | | |
| W5-B（B238 已落地）       | QMS 审核发现状态收敛：新建 `audit_finding_status.rs`（4 态 open/in_progress/verified/closed，默认 open，`passed`/`done` 别名，closed 终态，与前端 StatusBadge FSM 对齐），创建 `'open'` 字面量改绑定默认态，verify 增加来源状态约束（仅 open/in_progress 可验证，重复验证/关闭后验证返回 409），列表状态过滤解析枚举（非法 400）；新增 `ck_qa_audit_findings_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒）；枚举 303→304，映射 289→290，queue 181→182，prod-only 405→406；证据 `./docs/audit/2026-11/qms-audit-finding-status-guard-2026-11-23.md` | | |
| W5-B（B239 已落地）       | PM 决算状态收敛：新建 `project_settlement_status.rs`（4 态 draft/pending/approved/rejected，默认 draft，`submitted`/`passed`/`denied` 别名，approved 终态），创建硬编码 `'draft'` 改绑定默认态，真库列默认 `pending` 改 `draft`，更新接口先解析枚举再校验流转（非法值/非法流转 400、已审批禁止修改 409），审批接口补来源状态约束（仅 draft/pending 可审批，重复审批/已拒绝审批 409），事件创建入口校验载荷状态、审批 SQL 来源条件改参数绑定；新增 `ck_settlements_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒、draft 可写）；枚举 304→305，映射 290→291，prod-only 406→407；证据 `./docs/audit/2026-11/pm-settlement-status-guard-2026-11-23.md` | | |
| W5-B（B240 已落地）       | PM 验收记录状态收敛：新建 `acceptance_record_status.rs`（3 态 pending/passed/failed，默认 pending，`approved`/`accepted`/`denied` 别名，passed 终态），创建请求状态严格解析（非法值 400），更新先查当前态再校验流转（非法值/非法流转 400、已 passed 禁止修改 409），字段更新绑定归一值；**修复生产旧约束 `ck_acceptance_records_status_standard`（active/inactive/archived）与代码写入 passed/failed/pending 完全冲突**，改用新名 `ck_acceptance_records_result_status_standard`（NOT VALID）应用本地库，候选 SQL 先 DROP 旧约束；探针 bogus 被拒、passed 可写；枚举 305→306，映射 291→292，queue 182→183，prod-only 407→408；证据 `./docs/audit/2026-11/pm-acceptance-record-status-guard-2026-11-23.md` | | |
| W5-B（B241 已落地）       | QMS 审核计划状态收敛：新建 `audit_plan_status.rs`（5 态 draft/scheduled/in_progress/completed/cancelled，默认 draft，与 `shared::fsm::AUDIT_PLAN` 同源），列表 status 过滤先解析（非法值 400），创建绑定默认态；**补上此前缺失的 `/audit-plans/{id}/schedule` 入口**，`/start` 仅接受 scheduled、`/complete` 仅接受 in_progress，UPDATE 加来源状态谓词，已完成/已取消计划不能再启动；新增 `ck_qa_audit_plans_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒、scheduled 可写）；枚举 306→307，映射 292→293，queue 183→184，prod-only 408→409；证据 `./docs/audit/2026-11/qms-audit-plan-status-guard-2026-11-23.md` | | |
| W5-B（B266 已落地）       | CRM 商机阶段词表收口：`crm.opportunities.stage` 无 CHECK、默认仍为 legacy `prospecting`；后端 `OppStage` 用八态但漏斗/赢输单统计/预测仍查 `closed_won/closed_lost`，前端详情按 legacy 标签匹配。新增 `OppStage::DB_VALUES` 八态、`DEFAULT=draft` 与 `normalize`（prospecting/new→draft、closed_won→won、closed_lost→lost，未知 fail-closed）；创建改绑枚举默认；漏斗/统计/预测改用规范值并排除 won/lost/closed；详情页补齐八态标签颜色与 legacy 映射，新增中英文案；迁移归一别名、默认 draft、NOT NULL、`ck_opportunities_stage_standard` VALIDATE；探针 bogus 被拒；CRM 511 项测试、clippy、前端 typecheck 通过；证据 `./docs/audit/2026-11/crm-opportunity-stage-standard-2026-11-24.md` |  |
| W5-B（B265 已落地）       | RD 试验阶段词表收口：`rs.experiments.phase` 可空、无默认/CHECK，创建直落前端中文或展示名，推进只硬编码下一阶段。新增 `ExperimentPhase` 四态（lab/pilot/scaleup/production）与 `normalize`、单向阶段机（production 终态、禁止回退、同值幂等）；创建空值默认 `lab`、非法 400 并绑枚举，推进按 `next()` 计算目标阶段；通用 schema 与专用创建页选项改英文值、默认 `lab`，详情/项目页 chip 按值映射标签与颜色；迁移归一空值/中文/展示名、默认 `lab`、`phase NOT NULL`、`ck_experiments_phase_standard` VALIDATE；探针 bogus 被拒、表回滚 0 行；rd 171 passed、前端 typecheck 与 2 项组件测试通过，状态台账 318/188/real_gap 0；证据 `./docs/audit/2026-11/rd-experiment-phase-standard-2026-11-24.md` |  |
| W5-B（B264 已落地）       | RD 试验状态词表收口：`rs.experiments.status` 默认 `planning`、后端创建写 `planned`、前端提交中文「进行中/已完成/暂停/失败」，更新与推进阶段接受任意状态。新增 `ExperimentStatus` 五态（planned/in_progress/completed/paused/failed）与 `normalize`、状态机（完成/失败终态、暂停可恢复、同值幂等）；创建请求新增可选 status 并绑默认态，更新/推进先校验流转（非法 400），四个列表状态筛选统一归一；前端选项值改英文五态并补「计划中」标签；迁移归一旧默认/中文/别名、默认 `planned`、`ck_experiments_status_standard` VALIDATE；探针 bogus 被拒、表回滚 0 行；rd 169 passed，盘点 318/队列 real_gap 0；证据 `./docs/audit/2026-11/rd-experiment-status-standard-2026-11-24.md` |  |
| W5-B（B263 已落地）       | RD 变更请求状态落库约束：`rs.change_requests.status` 默认 `submitted` 但无 CHECK，Rust 仅有字符串状态机、流转入口把 `to` 原样落 SQL。新增 `ChangeRequestStatus` 五态（submitted/under_review/approved/rejected/closed）与 `normalize` 别名、`can_transition_to`；创建改绑默认态，流转先解析当前/目标态（库内未知 500、非法值/非法流转 400），列表筛选非法 400，建变更单判断改枚举比较；迁移归一别名、默认 `submitted`、`ck_change_requests_status_standard` VALIDATE；探针 bogus 被 23514 拒绝、表回滚为 0 行；rd 167 passed，盘点 317/队列 real_gap 0；证据 `./docs/audit/2026-11/rd-change-request-status-guard-2026-11-24.md` |  |
| W5-B（B262 已落地）       | RD 配方状态词表收口：`rs.formulas.status` 无 CHECK，创建缺省写中文「草稿」、评审通过写 `released`，前端却是 `draft/testing/approved`；本地 7 行出现 `草稿`4 / `draft`2 / `released`1。新增 `FormulaStatus` 四态（draft/testing/approved/archived）与 `normalize` 兼容历史值；创建/更新/列表筛选统一绑定枚举，更新加状态机（已批准仅可归档、归档终态、非法回退 400），评审通过目标改为 `approved` 并限制归档/回退场景；迁移归一存量、默认 `draft`、`ck_formulas_status_standard` VALIDATE；rd 166 passed；证据 `./docs/audit/2026-11/rd-formula-status-standard-2026-11-24.md` |  |
| W5-B（B261 已落地）       | RD 里程碑/阶段状态流转守卫：`rs.project_milestones` 三态、`rs.project_phases` 四态均已有 VALID CHECK，但更新 handler 直接 `COALESCE($6, status)`，`achieved→pending`、`completed→not_started` 可把已完成工作回退；补 `MilestoneStatus/PhaseStatus::can_transition_to`（里程碑达成只允许转延期、阶段完成为终态，同值幂等）与 `normalize`，更新用单条 `UPDATE ... CASE` 按当前态收口，非法流转不改值并回 400，不新增查询，创建改绑枚举默认值；无新增 DDL；rd 164 passed，clippy/fmt 通过；证据 `./docs/audit/2026-11/rd-milestone-phase-status-guard-2026-11-24.md` |  |
| W5-B（B260 已落地）       | RD 项目成员状态大小写收口：`rs.project_members.status` 无 CHECK、列默认 `ACTIVE`、Rust 写入 `ACTIVE`，但权限查询查 `active`，新建成员后本人权限判定必然落空；`MemberStatus` 补 `DB_VALUES/as_db_str/from_db_str/normalize`（DB 固定 active/inactive，Display 保留大写不破坏 API 枚举），创建/更新改绑小写，权限查询改 `lower(status)='active'`；迁移 `20261124160000` 存量 `lower()` 归一 → 默认值 `active` → ADD `ck_project_members_status_standard` + VALIDATE，fail-closed 拒绝值集外行；本地已应用且幂等复跑通过；rd 162 passed，catalog/queue/enum-contract 门禁 PASS；证据 `./docs/audit/2026-11/rd-project-member-status-guard-2026-11-24.md` |  |
| W5-B（B259 已落地）       | RD 自建项目状态收敛：`rs.projects` 六态 `draft/pending_approval/active/paused/completed/cancelled` 已有 VALID CHECK，但 `update_project` 直接把枚举 `to_string()` 落库，`completed→draft`、`draft→completed`、`cancelled→active` 均可；`ProjectStatus` 增加 `can_transition_to`（草稿可提交/直接启动、审批中可激活或退回、执行中可暂停/完成/取消、暂停可恢复、完成/取消终态、同值幂等）与 `normalize`，更新先解析当前态再校验（非法流转 400），列表非法筛选值 400；手工/批量/导入/repository 的 `"draft"` 全部改绑定 `ProjectStatus::Draft.as_db_str()`；无新增 DDL；rd 161 passed，clippy/fmt 通过；证据 `./docs/audit/2026-11/rd-own-project-status-guard-2026-11-24.md` |  |
| W5-B（B258 已落地）       | RD 关联项目生命周期补全：新增 `PmProjectStatusChanged` 事件（PM 在 active/cancelled/rejected 真实流转时发布，completed 仍走专用事件），RD 新增 `RdProjectStatus::from_pm_status` 映射与订阅处理；SQL 带来源态守卫（active 只允许 pending→in_progress；cancelled 只允许 pending/in_progress→cancelled），终态不可复活、重复投递幂等；补齐 B253 留下的 `in_progress`/`cancelled` 无写入方缺口；rd 160 / pm 540 / shared-event 379 passed；事务探针 pending→in_progress 1、in_progress→cancelled 1、cancelled→in_progress 0；无迁移、无 DDL；证据 `./docs/audit/2026-11/rd-project-lifecycle-event-2026-11-24.md` |  |
| W5-B（B255 已落地）       | 财务报表现存双列合并：`finance.financial_reports.status` 与 `approval_status` 长期同值，仅靠 `ck_financial_reports_status_pair` 维持；迁移 `20261124130000` 删除冗余列（连带 approval 值集约束），Rust 13 处 SQL 单列化，API 仍返回 `approval_status`（由 status 派生）、前端 0 改动；fail-closed 拒绝双列不一致行，破坏性豁免 ticket `B255-FIN-REPORT-20261124`；本地/参考库均删列，NOT VALID 0；finance 1133 passed；证据 `docs/database/not-valid-triage-2026-11-24.md` |  |
| W5-B（B254 已落地）       | NOT VALID 全量收口：A 类 213 条 + C 类 37 条断言式 VALIDATE，本地 NOT VALID **251→0**、参考库 **1→0**；`finance.expenses` 3 行 E2E 脏数据 pending→submitted，列默认值 pending→draft（迁移 `20261124110000`）；`audit_logs.status` 从生命周期+结果 10 值并集收窄为 6 结果态，13 schema DROP+ADD+VALIDATE（迁移 `20261124120000`，fail-closed）；9 个枚举补 `DB_VALUES` 并新增 11 条 `status-enum-db-contract.json` 契约门禁；映射 301→324（320 mappings + 4 non-enum）；shared-db 182 / master-data 467 / finance 1133 passed；证据 `docs/database/not-valid-triage-2026-11-24.md` |  |
| W5-B（B257 已落地）       | 无约束队列口径 v2：`status-db-check-queue` 原先把参考库基线 catalog（35 条）当全集，把“基线未收录”误算成“没有约束”（185 条里 115 条本地其实已有 CONVALIDATED CHECK，如 `ck_projects_status_standard`）。台账 254 条补 `db_constraint`/`db_verified_at`/`db_verified_via`（逐条来自本地 `pg_constraint` 定义匹配）；脚本升 v2 输出 `db_covered_enums`(115)/`real_gap_enums`(0)，`finance_candidate_ready` 降级为值名撞名提示；catalog 语义不动；接入 lefthook `status-queue` 钩子；证据 `docs/database/not-valid-triage-2026-11-24.md` |  |
| W5-B（B256 已落地）       | 台账自检补漏：把 319 条 mappings 逐条与本地 `pg_constraint` 对账（255 条带表列坐标 → 254 条可定位且已 VALIDATE，唯一例外 `mdm_workflows.steps` jsonb 无法列级约束）。发现并修掉 2 处：① B255 删列后 `FinancialReportStatus → approval_status` 陈旧映射（删除，`status` 行补合并说明）；② `crm.customer_finance.risklevel` 只有候选 SQL 没有约束 → 迁移 `20261124140000`（low/medium/high/critical，fail-closed + VALIDATE）本地/参考库均通过，契约增至 12 条；台账基数为 319 mappings + 4 non_enum = 323 |  |
| W5-B（B253 已落地）       | RD 关联项目状态收敛：新建 `rd_project_status.rs`（4 态 pending/in_progress/completed/cancelled，pending 默认，终态不流转）；**修复完成事件按 `name` 更新导致同租户同名项目被一起完成**，改为按 `source_type=pm_project + source_id + tenant_id` 定位并排除 cancelled；创建事件不再硬编码 `'pending'`，统计四态改为绑定枚举；新增 `ck_rs_projects_status_lifecycle_standard`（NOT VALID）应用本地库（17 行 pending 合法，bogus 被拒、in_progress 可写）；`in_progress`/`cancelled` 生命周期缺口由 B258 补齐；映射 300→301，prod-only 418→419；证据 `./docs/audit/2026-11/rd-rs-project-status-guard-2026-11-24.md` |  |
| W5-B（B252 已落地）       | 财务期间状态收敛与列表真实性：`finance.core_finance_periods.status` 原生枚举 `period_status` 锁定 `open/closing/closed`，新增 `as_db_str/from_db_str` 严格拒绝 `locked` 等未知值；**修复 `list_periods` 完全不查库、按月份伪造 `closed/open/locked`**，改为按租户+年度读取真实期间；`open_period_v2` 先读当前态（open 幂等、closed 允许重开并清空关闭痕迹、closing 409），`close_period_v2` 仅允许 open/closing 且 closed 幂等，新建期间 `end_date` 改为月末而非固定 28 日；前端契约去掉 `locked` 并补 `closed_at`；新增 `ck_core_finance_periods_status_standard`（NOT VALID）应用本地库；证据 `./docs/audit/2026-11/finance-period-status-guard-2026-11-24.md` |  |
| W5-B（B277 已落地）       | QMS 8D 报告状态对齐 FSM：`shared/fsm::EIGHT_D` 八态已定义，但 `qms.qa_eightd_reports.status` 可空、无 CHECK、默认 `new`（非法态），创建写 `new`，`update_eightd_report` 直接覆盖任意 status，D1/D3/D4/D5 全部写 in_progress、D6/D7 写 verified、D8 写 closed 且均不校验来源态；新增 `guard_eight_d_status` 统一读当前态 + FSM 校验，创建改 `initiated`，步骤状态推进为 initiated→in_progress→containment→root_cause→permanent_action→verified→closed，所有 UPDATE 带 `AND status=当前态`；迁移 `20261125006000` new/NULL 归 initiated、SET NOT NULL、新增八态 CHECK 并 VALIDATE；QMS 268/230/12/13/13 tests + clippy 通过；证据 `./docs/audit/2026-11/qms-eightd-status-fsm-2026-11-25.md` | | |
| W5-B（B278 已落地）       | QMS 审核任务状态值域与写入口守卫：`qms.qa_audit_tasks.status` 可空、默认 `pending`、无 CHECK，创建写 `'pending'`，`complete_audit_task` 直接 `SET status='completed'` 且不校验来源态、无并发谓词。新增 `AuditTaskStatus` 三态（pending/in_progress/completed，pending 默认，completed 终态，同态幂等）与值域往返/迁移矩阵单测；创建改绑枚举默认值，完成入口先读当前态（404/409/400 分层）并加 `AND status=当前态`；迁移 `20261125007000` NULL 归 pending、SET NOT NULL、新增三态 CHECK 并 VALIDATE；QMS 268/230/12/13/13 tests + clippy 通过；证据 `./docs/audit/2026-11/qms-audit-task-status-guard-2026-11-25.md` | | |
| W5-B（B279 已落地）       | QMS APQP 项目状态收口：`shared/fsm::APQP` 六态已定义，但 `qms.qa_apqp_projects.status` 可空、默认 `planning`、无 CHECK，`PUT /apqp/projects/{id}` 直接覆盖任意 status，`approve/complete/cancel` 先读当前态但 UPDATE 无 `AND status=当前态`，并发可重复推进。`update_apqp_project` 增加值域解析、当前态读取（404/409）、目标不同才走 `apqp_can_transition`（非法 400）并加 `AND status=当前态`；三个生命周期入口 UPDATE 补 `AND status=$3`，空行 409；迁移 `20261125008000` NULL 归 planning、SET NOT NULL、新增六态 CHECK 并 VALIDATE；QMS 268/230/12/13/13 tests + clippy 通过；证据 `./docs/audit/2026-11/qms-apqp-project-status-guard-2026-11-25.md` | | |
| W5-B（B280 已落地）       | QMS APQP 阶段/任务状态收口：两表 status 均为 pending/in_progress/completed（前端 mock 同口径），但可空、默认 pending、无 CHECK，`PUT /apqp/phases/{id}` 与 `/apqp/tasks/{id}` 直接 `COALESCE` 覆盖任意 status，终态可回退、可跳步且无来源态谓词。新增 `ApqpItemStatus` 三态（pending/in_progress/completed，pending 默认，completed 终态，同态幂等）与 2 条单测；两个 update 入口增加值域解析、当前态读取（404/409）、目标不同才走状态机（非法 400）并加 `AND status=当前态`；迁移 `20261125009000` 两表 NULL 归 pending、SET NOT NULL、各新增三态 CHECK 并 VALIDATE；QMS 268/230/12/13/13 tests + clippy 通过；证据 `./docs/audit/2026-11/qms-apqp-item-status-guard-2026-11-25.md` | | |
| W5-B（B321 已落地）       | Finance 对账会话/明细软删隔离：两表本地均 0 行但都有 deleted_at；get/list、明细列表、自动匹配、汇总/报告/账龄/差异统计、匹配标记、状态推进、统计写回、差异更新全部未过滤软删。统一补 `deleted_at IS NULL` 共 28 处，覆盖会话详情/列表/完成/状态与明细读取/匹配/统计/更新。无 DDL；check + reconciliation 14 项单测通过；证据 `./docs/audit/2026-11/finance-reconciliation-softdelete-guard-2026-11-25.md` | | |
| W5-B（B322 已落地）       | Finance 费用报销写路径租户收敛：`finance.expenses` 本地 3 行全 submitted，2 行租户 000…001、1 行租户 NULL；update 当前态/UPDATE、delete 前状态读取/软删 UPDATE 均只按 id 定位，入口 `_claims` 未读取租户，跨租户改删只依赖 RLS。update/delete 改为读取 claims 并走 `resolve_write_tenant`（nil/非法 400），三处 SQL 补显式 `tenant_id` 谓词；状态机、删除集合、并发谓词不变。无 DDL；check + operational 6 项单测通过；证据 `./docs/audit/2026-11/finance-expense-tenant-guard-2026-11-25.md` | | |
| W5-B（B323 已落地）       | Finance 凭证编辑生命周期：`core_finance_vouchers` 本地 22 行（draft 14/approved 1/posted 8）；`update_voucher` 注释限定 draft/submitted/rejected，实现只挡 posted，approved 仍可改金额/分录，分录重建无当前态并发谓词，`company_id` 查询无租户/软删；付款联动重建分录的合计 UPDATE 只按 id。新增 `VoucherStatus::can_edit/validate_edit`，update 改用校验；company 查询补租户+软删；两处主表 UPDATE 补 `status::text=当前态`，0 行返回冲突；联动合计 UPDATE 限定 tenant+draft+软删。无 DDL；check + voucher 124 项单测通过；证据 `./docs/audit/2026-11/finance-voucher-edit-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B324 已落地）       | 菜单状态与软删守卫：`core_menus` 213 行、`core_menu_groups` 62 行全 active，DB CHECK 三值；update 直接 COALESCE 请求 status，非法值触发 DB CHECK 500，archived 仍可编辑，UPDATE 无当前态谓词；delete 软删无 `deleted_at IS NULL`，重复删除假成功。新增 `MenuStatus`（active/inactive/archived，archived 终态）；菜单与分组 update 入口严格解析、写前读当前态、archived 只读、流转校验、UPDATE 补 status+软删谓词、0 行冲突；delete 补软删谓词。无 DDL；check + 2 项单测通过；证据 `./docs/audit/2026-11/core-menu-status-guard-2026-11-25.md` | | |
| W5-B（B325 已落地）       | Finance ERP 应收/应付台账状态对齐（B315 遗留）：`erp_receivables`/`erp_payables` 均 0 行，DB CHECK 为 active/inactive/archived；create 硬编码 `unpaid` 必撞 CHECK，update 直接落任意 status 且无当前态谓词，delete 无状态门/软删谓词。新增 `ErpLedgerStatus`（archived 终态，仅 inactive/archived 可删）；create 改 active；update/delete 写前读当前态、严格解析、流转校验、UPDATE 补 status+软删谓词、0 行冲突。无 DDL；check + 2 项单测通过；证据 `./docs/audit/2026-11/finance-erp-ar-ap-status-guard-2026-11-25.md` | | |
| W5-B（B326 已落地）       | MES 工单状态迁移软删守卫：`work_orders` 本地 56 行全 completed 且全软删；start/complete/cancel/pause/resume 五条 UPDATE 有 tenant+起始态集合，但均无 `deleted_at IS NULL`，已删 pending/in_progress 工单可被重新写活；0 行统一 404 无法区分不存在/状态冲突。五条 WHERE 补软删谓词，0 行改 409；状态集合与事务不变。无 DDL；check + 1 项单测通过；证据 `./docs/audit/2026-11/mes-work-order-transition-softdelete-2026-11-25.md` | | |
| W5-B（B327 已落地）       | Finance 收款核销软删守卫：`erp_collection_records` 本地 553 行全 pending、无软删；`update_collection`/`delete_collection` 已有租户、软删与状态谓词，但 `write_off_collection` 的核销 UPDATE 仍只按租户+id 且只校验 pending/confirmed，已软删记录仍可被写成 `written_off`。核销 UPDATE 补 `deleted_at IS NULL`，0 行文案改为“不存在、已删除或当前状态不可核销”；状态集合与事务不变。无 DDL；check + collection_status 5 项单测通过；证据 `./docs/audit/2026-11/finance-collection-writeoff-softdelete-2026-11-25.md` | | |
| W5-B（B328 已落地）       | Finance 会计期间生命周期软删隔离：`core_finance_periods` 本地 1489 行全 open、无软删；`open_period`/`close_period` 的存在性查询、子期间检查与两条状态 UPDATE 均无 `deleted_at` 谓词，已软删期间仍可被重开/关账，0 行 `fetch_one` 还会抛 RowNotFound。四处查询补软删过滤；查不到有效期间时显式检查软删行并返回“已删除不可重开/关闭”，避免 INSERT 撞唯一索引；两条 UPDATE 补软删并改 `fetch_optional`，0 行返回状态冲突。无 DDL；check + period 83 项单测通过；证据 `./docs/audit/2026-11/finance-period-softdelete-guard-2026-11-26.md` | | |
| W5-B（B329 已落地）       | Finance 凭证编辑/反审核剩余软删路径：`core_finance_vouchers` 本地 22 行（draft 14 含 4 行已软删、approved 1、posted 7）；`update_voucher` 当前态 `fetch_one` 对已软删行抛 RowNotFound（500），两条主表 UPDATE 仅带状态谓词；`unapprove_voucher` 直接按状态集合把 approved/posted 写回 submitted，0 行仅 404。当前态查询改 `fetch_optional` 并返回“不存在或已删除”，两条 UPDATE 补软删，反审核 UPDATE 补软删且 0 行改 409。无 DDL；check + voucher 124 项单测通过；证据 `./docs/audit/2026-11/finance-voucher-edit-softdelete-2026-11-26.md` | | |
| W5-B（B330 已落地）       | Finance 付款单工作流与凭证生成软删守卫：`core_finance_payments` 本地 1 行 completed、无软删；B310 后编辑/删除已有软删，但 submit/approve/reject/execute 四条状态 UPDATE 与凭证生成源查询、voucher_id 回写仍只按租户+id，已删付款单可继续流转/生成凭证，回写失败还被静默吞掉。四条状态 UPDATE、源查询、回写均补 `deleted_at IS NULL`；回写增加 rows_affected 检查，0 行/错误时删除无关联凭证并计入失败与错误列表。无 DDL；check + payment 61 项、voucher_generation 1 项单测通过；证据 `./docs/audit/2026-11/finance-payment-workflow-softdelete-2026-11-26.md` | | |
| W5-B（B331 已落地）       | Finance 预算写路径租户收敛：`budgets` 本地 286 行全 active（262 行 tenant 001、23 行 tenant NULL、1 行全零租户）；`update_budget`/`delete_budget` 的 `_claims` 未读取，当前态查询、主 UPDATE、软删 UPDATE 均只按 id，跨租户改删依赖 RLS。两入口改读 claims 并走 `resolve_write_tenant`（nil/非法 400），当前态查询、主 UPDATE、软删 UPDATE 全部补显式 tenant 谓词。状态机、删除集合与并发谓词不变。无 DDL；check + operational 9 项单测通过；证据 `./docs/audit/2026-11/finance-budget-tenant-guard-2026-11-26.md` | | |
| W5-B（B332 已落地）       | MES 批量调整排产 0 行校验与整批回滚：`production_schedules` 本地 9678 行全 scheduled、无软删；B316 已补状态/租户/软删谓词，但 `adjust_schedule` 不检查每条 rows_affected，不存在/已删/状态不符的 id 静默成功，空 schedule_ids 也成功。改为空列表 400；逐条检查 rows_affected，0 行收集 invalid_ids 并回滚整批返回 409，列出无效 id；查询失败也回滚；全部有效按实际更新条数返回。无 DDL；check + production_schedule 1 项单测通过；证据 `./docs/audit/2026-11/mes-schedule-batch-adjust-zero-row-2026-11-26.md` | | |
| W5-B（B333 已落地）       | MES 生产工序删除生命周期与引用守卫：`production_processes` 本地 10 行全 active、引用全 0；`update` 仅 active、`deactivate` 仅 active→inactive 且无重新启用入口，但 `delete` 允许 active/inactive 直接软删且不检查工艺路线/生产记录/排产/在制品/转移/前后工序引用，0 行仅 404。写前读取状态（租户+软删），仅 inactive 可删，active 409；新增六类未软删引用计数，存在即 409；UPDATE 收敛为 inactive+软删，0 行改 409。无 DDL；check + production_process 2 项单测通过；证据 `./docs/audit/2026-11/mes-process-delete-lifecycle-2026-11-26.md` | | |
| W5-B（B334 已落地）       | Finance 会计期间写入口租户严格化：`core_finance_periods` 本地 1489 行全 open、无软删；B328 已补软删/并发，但 `close_period`、`open_period`、`open_period_v2`、`close_period_v2` 仍用 `get_tenant_id_from_claims`，缺租户时回退平台租户写期间。四入口改用 `try_tenant_id_from_claims`，缺失/非法/nil 租户直接 400，不再回退平台租户；状态机、软删、并发谓词与事务不变。无 DDL；check + period 83 项单测通过；证据 `./docs/audit/2026-11/finance-period-tenant-strict-2026-11-26.md` | | |
| W5-B（B335 已落地）       | MES 生产工单状态迁移参数绑定修复：`production_orders` 本地 134 行（planned 67 / pending 52 / released 10 / in_progress 5）；release/start/complete/cancel 四个入口的 UPDATE 引用 `$4/$5/$6` 目标态与来源集合，却只绑定 id/时间/租户，执行期参数数量不匹配导致下达/开工/完工/取消全部 500，`cargo check` 无法发现（运行期 SQL 字符串）。四入口统一参数序号并显式绑定 `ProductionOrderStatus` 目标态与 `*_from()` 集合，保留租户、软删与并发语义；新增单测断言来源集合到目标态与状态机一致。无 DDL；check + production_order 22 项单测通过；证据 `./docs/audit/2026-11/mes-order-transition-binds-2026-11-26.md` | | |
| W5-B（B336 已落地）       | Finance 收付款核销/付款单写入口租户严格化：`erp_collection_records` 553 行全 pending、`erp_payment_records` 281 行全 active；收款单条/批量核销、付款记录审批通过/驳回/编辑/删除、付款单条/批量核销 8 个写入口仍用 `get_tenant_id_from_claims`，缺租户时回退平台租户。统一改为 `try_tenant_id_from_claims`（缺失/非法/nil 直接 400），与 B330/B334 同口径；只读入口保留不动，状态机/软删/并发谓词/批量部分成功契约不变。无 DDL；check + finance lib 1154 项单测通过；证据 `./docs/audit/2026-11/finance-ar-ap-tenant-strict-2026-11-26.md` | | |
| W5-B（B337 已落地）       | Finance 写入口租户来源清零：B336 后全文件复查，仍有 61 个写入口用 `get_tenant_id_from_claims`（缺租户回退平台租户），覆盖凭证 CRUD/提交/审核/记账/反记账/反审核/冲销/批量、账户 CRUD、付款工作流、凭证模板与生成规则、U8 导入、应收应付 CRUD、收款编辑/删除、费用审批 update/delete/transition。按路由方法映射 + 函数体扫描逐域切换为 `try_tenant_id_from_claims`（缺失/非法/nil 直接 400）；46 处只读/报表入口保持 lenient 待分域评审。无 DDL；check + finance lib 1154 项单测通过；证据 `./docs/audit/2026-11/finance-write-tenant-sweep-2026-11-26.md` | | |
| W5-B（B338 已落地）       | Finance 只读入口租户分域收敛：B337 后剩余 46 处 `get_tenant_id_from_claims` 集中在只读/报表链路；逐入口分为租户读 43 个、平台跨租户聚合 1 个（`get_dashboard_handler` 超管显式 `None`）、已 fail-closed 辅助函数 1 个。43 个租户读（列表/详情/账簿/报表/账龄/期间/导入状态/模板规则/导出模板）统一改 `try_tenant_id_from_claims`（缺失/非法/nil 直接 400）；`export_template_handler` 因返回 `axum::response::Response` 使用 turbofish + `into_response()`。dashboard 与已 fail-closed 的 `transition_expense_approval` 保持原样。无 DDL；check + finance lib 1154 项单测通过；证据 `./docs/audit/2026-11/finance-read-tenant-triage-2026-11-26.md` | | |
| W5-B（B339 已落地）       | Finance 会计期间唯一索引 partial 化（定向迁移）：`core_finance_periods` 本地 1489 行全 open、0 软删；`unique_period(tenant_id,year,month)` 是非 partial UNIQUE 约束，软删行仍计入唯一性，`open_period_handler` 在 `current=None` 分支 INSERT 同租户同年月会唯一冲突 500。迁移 `20261126090000`：`DROP CONSTRAINT IF EXISTS unique_period` + 重建 `CREATE UNIQUE INDEX ... WHERE deleted_at IS NULL`（约束不能 partial，DROP INDEX 会被 PG 拒绝）；有效行仍唯一，软删后允许重建。checksums 重生成、manifest 登记 to_apply。本地事务内实际应用并写 `_sqlx_migrations`；事务内冒烟：软删后重建 INSERT 1 行成功、重复有效行仍被唯一拒绝，均回滚。无 Rust 改动；证据 `./docs/audit/2026-11/finance-period-unique-partial-2026-11-26.md` | | |
| W5-B（B352 已落地）       | MES 基础资料租户收敛：`mes.workshops / production_lines / shifts / work_calendars` 四组资源 16 个 handler（list/get/create 之外的 update/delete/get/list）此前写读全只靠 RLS，`UPDATE ... WHERE id AND deleted_at` 无租户谓词，系统通道或策略误配即可跨租户改删。本批统一 `require_write_tenant`（缺租户 400、不回退平台租户）+ 显式 `tenant_id = $n::uuid`（update/delete/get 行级，list 的行查询与 COUNT 动态占位符同步）；删除仍按 `rows_affected` 0 行 404。DDL `20261126190000`：preflight 零 NULL 断言（fail-closed 23502，不猜测回填）→ 四列 `SET NOT NULL` → 后置断言 NO，本机四表 0 行。证据 `./docs/audit/2026-11/mes-basics-tenant-2026-11-26.md` |
| W5-B（B351 已落地）       | Finance 费用报销支付动作/租户收敛：`approved → paid` 此前只能借道通用 PUT，`status=paid` 可夹带金额/申请人等字段改写已审批记录。本批新增 `POST /expenses/{id}/pay`（固定 approved→paid、严格租户、当前态谓词、0 行 409，只写 status/reimbursed_at/updated_at），挂 `finance:expense:update` 组；`update_expense` 增 `editing_fields` 判定，终态（approved/paid）携带字段改写一律 409；`list_expenses`/`get_expense` 从“只靠 RLS”改为严格租户 + 显式 `tenant_id` 谓词（行查询与 COUNT 同步，跨租户 404）；`expense_status` 补测试锁死 paid 仅从 approved 进入且不可回退/编辑/删除。无 DDL；check 通过、lib 测试见日志；证据 `./docs/audit/2026-11/finance-expense-pay-action-2026-11-26.md` |
| W5-B（B350 已落地）       | Finance 费用审批报销动作/终态封闭：`approved → reimbursed` 此前只能借道通用 PUT，`status=reimbursed` 可夹带金额/员工等字段改写已审批记录。本批新增 `POST /expense-approvals/{id}/reimburse`（固定 approved→reimbursed、严格租户、当前态谓词、0 行 409），挂 update 组（外层仍要 read）；`update_expense_approval` 增 `editing_fields` 判定，终态（approved/reimbursed）携带字段改写一律 409，只允许纯状态流转；`expense_status` 补测试锁死 reimbursed 起始态仅 approved。无 DDL；check 通过、lib 测试 1157 passed。随批解阻：`main` 的 openapi-gate 被抽取器误判 14 条 unified-core 嵌套路由，刷新 `docs/api/openapi-baseline-gaps.json` 白名单（17 增 16 删）。前端报销行操作暂缓（worktree 内 `web-contract-smoke` 需 TCP createdb，本地仅 socket 认证）。证据 `./docs/audit/2026-11/finance-expense-reimburse-2026-11-26.md` |
| W5-B（B349 已落地）       | Finance 审批域权限/租户收敛：审批配置+费用审批整域此前只挂 `finance:expense_approval:read`（只读角色可建改删配置、建费用审批、提交/审批/驳回、删记录）。按方法拆读/建/改/删子 Router 挂 `finance:approval_config:{read,create,update,delete}` 与 `finance:expense_approval:{read,create,update,delete}`，写组再统一套 read；`create_expense_approval`、`transition_expense_approval` 改 `try_tenant_id_from_claims`（缺租户 400，不再写 NULL/回退平台租户）；list/get 补显式 `tenant_id` 谓词（行查询与 COUNT 同步）；3 处幽灵码 `finance:approval:admin` 注解改真实码；新增 `approval_routes_merge_without_panic`。无 DDL；check + lib 测试全绿；证据 `./docs/audit/2026-11/finance-approval-perms-tenant-2026-11-26.md` |
| W5-B（B348 已落地）       | MES 工单 status 标准态（定向迁移）：`work_orders` 56 行全 completed 且全软删、`is_nullable=YES`、默认 pending、旧约束 `work_orders_status_check` 五态已 VALIDATE。迁移 `20261126150000`：`SET DEFAULT 'pending'` + `UPDATE ... WHERE status IS NULL`（max-rows=0、pg_dump 备份，本机 0 行）+ `SET NOT NULL` + 重建 `ck_mes_work_orders_status_standard` 五态 NOT VALID→VALIDATE + DO 断言；存量软删行值不改，新建入口本就 bind `WorkOrderStatus::DEFAULT`，无 Rust 改动。本地事务内实际应用并写账本（SHA-384）；冒烟 NULL 23502、bogus 23514 均回滚。checksums 重生成、manifest 登记 to_apply；validate 连跑两次 Errors 0、破坏性/定向/gen-manifest 全 PASS；证据 `./docs/audit/2026-11/mes-work-order-status-standard-2026-11-26.md` |
| W5-B（B347 已落地）       | MES 排产单 status 标准态（定向迁移）：`production_schedules` 9678 行全 scheduled、`is_nullable=YES`、默认 pending、旧约束 `production_schedules_status_check` 六态已 VALIDATE。迁移 `20261126140000`：`SET DEFAULT 'pending'` + `UPDATE ... WHERE status IS NULL`（max-rows=0 标记、备份 pg_dump，本机 0 行）+ `SET NOT NULL` + `DROP CONSTRAINT IF EXISTS` 重建 `ck_mes_production_schedules_status_standard` 六态 NOT VALID→VALIDATE + DO 断言；六态与 `ProductionScheduleStatus::DB_VALUES` 一致。本地事务内实际应用并写账本（SHA-384）；冒烟 NULL 23502、bogus 23514 均回滚。checksums 重生成、manifest 登记 to_apply；validate 连跑两次 Errors 0、破坏性/定向/gen-manifest 全 PASS；证据 `./docs/audit/2026-11/mes-schedule-status-standard-2026-11-26.md` |
| W5-B（B345 已落地）       | MES 排产单状态并发/空状态口径：`production_schedules` 9678 行全 scheduled、status 可空；transition 读当前态用 `(String,)`，NULL 直接解码 500；UPDATE 0 行返回 404（并发/软删误报不存在），且已提交空事务；update 0 行同样先 commit 再 409。改为 `Option<String>` 解码，NULL 409「状态为空」；两处 0 行统一 409「状态已变化或已删除」；update 仅在命中行时 commit。租户/软删/并发谓词不变；check + 状态单测通过；证据 `./docs/audit/2026-11/mes-schedule-state-conflict-2026-11-26.md` | |
| W5-B（B344 已落地）       | 凭证域权限码注解/映射对齐：B343 运行时已用 read/create/update/delete 四码，但 utoipa 注解（vouchers/export、u8-import/import、vouchers/batch、vouchers/import、CQRS create-voucher）与 `perm-code-mapping.json` 仍引用未 seed 的 `finance:voucher:write`。注解改为 read（导出）/create（其余）；mapping 增加 `{action}` 占位解析（POST→create），voucher 规则改 `finance:voucher:{action}` 并注明导出/预览人工指定 read。未新增权限码、未改运行时。check + dry-run 无幽灵码；证据 `./docs/audit/2026-11/voucher-perm-code-align-2026-11-26.md` | |
| W5-B（B343 已落地）       | Finance 凭证域写权限收敛：整个凭证/模板/生成/U8 域只挂 `finance:voucher:read`，只读角色（erp_manager 仅 read）可删凭证、记账、审批、导入、改模板；DB 已有 create/update/delete 四码且 finance_manager 全持。拆成读/创建/更新/删除四个子 Router 各挂对应码，写子 Router 合并后再统一套 read（能读才能改），同路径不同方法由 axum merge。新增 `voucher_routes_merge_without_panic` 构建完整路由表；check + lib 1155 测试通过；证据 `./docs/audit/2026-11/finance-voucher-route-perms-2026-11-26.md` | |
| W5-B（B342 已落地）       | Finance 批量创建下级科目假成功修复：`batch_create_account_children` 原样回显请求体并返回“批量创建成功”，不取租户、不校验父科目、不写库；前端 `batchCreateChildren` 因此显示成功但科目不存在。改为强类型 `{accounts:[...]}` 请求体，租户严格解析、父科目 `id+tenant+deleted_at IS NULL+is_enabled` 校验、子科目强制 parent_id/level=父级+1、account_type 继承、currency 缺省 CNY、单批≤500；23505 编码冲突 409 并标注整批未写入；成功后更新父科目 haschildren/is_leaf 并校验 rows_affected=1 再提交。check + lib 1154 测试通过；SQL 事务冒烟 2 子科目 + 父行 UPDATE 1 后回滚；证据 `./docs/audit/2026-11/finance-batch-account-children-2026-11-26.md` | |
| W5-B（B341 已落地）       | MES 在制品状态标准态收口：`mes.wips.status` 可空、默认 in_progress，CHECK 只允许四态但 NULL 通过；B340 已在 handler fail-closed，数据库层仍可被直写绕过。定向迁移 `20261126100000`：默认固定 in_progress、NULL 回填（本地 0 行）、SET NOT NULL、CHECK 重建并 VALIDATE；回滚文件同步。本地应用后 `is_nullable=NO`、CHECK validated；负向冒烟 NULL/越界均拒绝、省略 status 走默认；destroy-sql、directed-migration、validate.sh、status-catalog 全绿；证据 `./docs/audit/2026-11/mes-wips-status-standard-2026-11-26.md` | |
| W5-B（B340 已落地）       | MES 在制品当前态严格化：`mes.wips` 本地 2 行 status=in_progress 但 tenant_id/工序/工位全 NULL，status 列可空且默认 in_progress；`update_wip` 与 `transfer_wip` 均把 NULL/未知 status 回落为 `WipStatus::DEFAULT`（in_progress）参与状态机，脏值可被当作活跃态更新/转移；`update_wip` 还因同态幂等允许 completed 行修改字段。新增 `WipStatus::is_terminal`；两入口当前态改为严格解析（NULL/非法 409 并记日志），update 提前拦截终态，明确非法迁移文案；租户/软删/并发谓词、转移子表租户与 rows_affected 检查不变。无 DDL；check + mes lib wip 15 项单测通过；证据 `./docs/audit/2026-11/mes-wip-current-state-strict-2026-11-26.md` | | |
| W5-B（B320 已落地）       | Finance 销售发票软删与租户隔离：`sales_invoices` 本地 0 行；fetch 忽略 tenant 且无软删过滤，GET 可读已删；update/issue/cancel/red-flush 无软删谓词；delete 为硬删；回款写回也未过滤已删。fetch 加 tenant+软删，五个发票 UPDATE 加软删，delete 改软删，回款 FOR UPDATE/回写加软删，六写入口 nil 租户 400。无 DDL；check + sales_invoice 2 项单测通过；证据 `./docs/audit/2026-11/finance-sales-invoice-softdelete-guard-2026-11-25.md` | | |
| W5-B（B319 已落地）       | Finance 费用审批租户收敛：`expense_approvals` 本地 178 行全 pending、租户均为 000…001；update 当前态/UPDATE、submit/approve/reject 迁移、delete 均只依赖 RLS，无显式租户，delete 0 行 404。四入口统一从 claims 取租户、nil 400；update 加租户、transition 增加 claims 并加租户、delete 加租户且 0 行 409。无 DDL；check + expense_status 6 项单测通过；证据 `./docs/audit/2026-11/finance-expense-approval-tenant-guard-2026-11-25.md` | | |
| W5-B（B318 已落地）       | MES 在制品转移来源校验与删除隔离：`wips` 本地 2 行全 in_progress，租户/当前工序/工位为空；update 在 0 行时仍 commit；transfer 父行无租户过滤且不校验来源工序/工位；delete 无租户且 0 行 404。update 改为仅 Some 提交；transfer 父行加租户并校验 from 工序/工位（不一致 409）；delete 加 tenant+枚举删除集合，0 行 409。无 DDL；check + wip_status 4 项单测通过；证据 `./docs/audit/2026-11/mes-wip-transfer-delete-guard-2026-11-25.md` | | |
| W5-B（B317 已落地）       | MES 报工生命周期与并发守卫：`work_reports` 本地 0 行；update 接受任意状态、无当前态/软删谓词；approve/reject 不校验 submitted，重复审批覆盖审批人；delete 任意状态可删且重复删除假成功。新增 `editable_from`（draft/rejected/reworking）、`deletable_from`（draft/rejected/cancelled）与迁移矩阵；update 预读当前态并校验迁移，approve/reject 加 submitted+软删谓词、0 行 409；delete 加状态集合+软删谓词、0 行 409。无 DDL；check + work_report_status 3 项单测通过；证据 `./docs/audit/2026-11/mes-work-report-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B316 已落地）       | MES 生产排产软删隔离：`production_schedules` 9678 行全 scheduled；delete 有状态集合但无 `deleted_at` 过滤，重复删除假成功；批量调整也未过滤已删排产。单条 delete 加软删谓词、0 行 404 改 409；批量调整 UPDATE 加 `deleted_at IS NULL`。无 DDL；check + production_schedule 1 项单测通过；证据 `./docs/audit/2026-11/mes-schedule-softdelete-guard-2026-11-25.md` | | |
W5-B（B315 已落地）       | Finance 应收/应付生命周期守卫：`receivables/payables` 本地 0 行；实际 operational 路由 update 接受任意状态且无当前态谓词，delete 无状态/软删限制，posted 可回退或直删，重复删除假成功。`ReceivablePayableStatus` 新增迁移矩阵（draft→approved/cancelled、approved→posted/cancelled）与 `can_delete`（draft/cancelled）；update 预读当前态、非法迁移 409、加 `COALESCE(status,'pending')=$12 AND deleted_at IS NULL`，delete 仅 draft/cancelled 可删并加当前态谓词。无 DDL；check + 6 项单测通过；证据 `./docs/audit/2026-11/finance-ar-ap-lifecycle-guard-2026-11-25.md` | | |
W5-B（B314 已落地）       | Finance 凭证删除生命周期守卫：`core_finance_vouchers` 18 行（draft 10/posted 7/approved 1）；delete 注释称仅 4 态可删，实际只拦 posted，approved 可直删；删除先删行再软删主表，主表无状态/软删谓词，并发过账会被删且重复删除假成功。新增 `VoucherStatus::can_delete`；delete 先校验可删态、行删除补 tenant、主表加 `status::text=$3 AND deleted_at IS NULL` 并检查 rows，0 行整事务回滚。无 DDL；check + 1 项单测通过；证据 `./docs/audit/2026-11/finance-voucher-delete-lifecycle-guard-2026-11-25.md` | | |
W5-B（B313 已落地）       | Finance 付款记录删除生命周期守卫：`erp_payment_records` 281 行全 active；update 已有矩阵与并发谓词，delete 仅 `tenant+id`，启用/归档/核销记录均可删除且重复删除假成功。新增 `deletable_from=["inactive"]`；delete 预读当前态（缺失 404、非 inactive 拒绝），UPDATE 加 `status=ANY($3) AND deleted_at IS NULL`，0 行报并发失败。无 DDL；Finance check + payment_record 3 项单测通过；证据 `./docs/audit/2026-11/finance-payment-record-delete-guard-2026-11-25.md` | | |
W5-B（B312 已落地）       | MES 生产记录完成软删守卫：`production_records` 本地 3 行全 in_progress；update/delete/start 已有谓词，仅 `complete` 的 UPDATE 缺 `deleted_at IS NULL`，已软删记录仍可完成并刷新时间。补软删谓词，0 行由 404 改 409。无 DDL；check 通过；证据 `./docs/audit/2026-11/mes-production-record-complete-guard-2026-11-25.md` | | |
W5-B（B311 已落地）       | MES 设备删除状态守卫：`mes.equipment` 本地 10 行全 idle；update 已有状态谓词与报废终态，delete 仅 `id=$1 + tenant`，运行/保养/故障设备可直删且重复删除假成功。新增 `EquipmentStatus::DELETABLE=["idle"]`；delete 加 `status=ANY($3) AND deleted_at IS NULL`，0 行 409。无 DDL；check + equipment_status 3 项单测通过；证据 `./docs/audit/2026-11/mes-equipment-delete-guard-2026-11-25.md` | | |
W5-B（B310 已落地）       | Finance 付款单草稿并发守卫：`core_finance_payments` 本地 1 行 completed；update 预读 draft 但 UPDATE 无状态/软删谓词，并发提交后仍可改金额并重写凭证行；delete 仅 `WHERE id=$1`，无 tenant/status/软删谓词。新增 `PaymentStatus::DRAFT_ONLY=["draft"]`；update 加 `status=ANY($11) AND deleted_at IS NULL` 并检查 rows，delete 加 `tenant_id=$2 AND status=ANY($3) AND deleted_at IS NULL`，0 行报状态变化并回滚。无 DDL；Finance check + ap_payment_status 4 项单测通过；证据 `./docs/audit/2026-11/finance-payment-draft-race-guard-2026-11-25.md` | | |
W5-B（B309 已落地）       | MES 工位生命周期守卫：`work_stations` 79 行（active 69/available 10/inactive 0）；update 的 status 可任意跨启停族，delete 无状态限制可直删启用工位。新增 `can_update_status_to`（active/available 同族互转，inactive 仅保持）与 `deletable_from=["inactive"]`；update 预读当前态、跨族 409；delete 加 `status=ANY($3)` 与软删谓词，0 行 409。无 DDL；check + work_station 7 项单测通过；证据 `./docs/audit/2026-11/mes-workstation-lifecycle-guard-2026-11-25.md` | | |
W5-B（B308 已落地）       | Finance 收款记录终态与软删守卫：`erp_collection_records` 553 行全 pending；update/delete 均不过滤 `deleted_at`，update 无当前态谓词且没有预读，confirmed/written_off 仍可改金额、核销终态可回退 pending。`CollectionStatus` 新增 `EDITABLE/DELETABLE`（仅 pending）；update 预读未删除当前态（缺失 404、confirmed/written_off 拒绝），UPDATE 加 `deleted_at IS NULL AND COALESCE(status,'pending')=$6`；delete 预读并只允许 pending，UPDATE 加软删与状态谓词、0 行报状态变化。核销接口原谓词不动。无 DDL；Finance check + collection 7 项单测通过；证据 `./docs/audit/2026-11/finance-collection-terminal-guard-2026-11-25.md` | | |
| W5-B（B307 已落地）       | Finance 会计科目更新/删除落库守卫：`core_finance_accounts` 22320 行全 active/启用；`PUT/DELETE /accounts/{id}` 原为占位实现，直接返回成功但不读写库。update 接入 RLS 事务与租户，状态收敛 active/inactive/archived（archived 终态，active↔inactive 可互调），`is_enabled` 与状态联动，实际 UPDATE 加软删与当前态并发谓词；delete 拒绝 active，检查下级科目/凭证分录/总账/辅助余额引用，UPDATE 加 `status=$3` 并发谓词与 rows 检查。无 DDL；Finance check + account_lifecycle 2 项单测 + 本地事务探针通过；证据 `./docs/audit/2026-11/finance-account-write-guard-2026-11-25.md` | | |
| W5-B（B306 已落地）       | Finance 会计期间结账/重开并发守卫：`core_finance_periods` 1489 行全 open；HTTP `/periods/open` 重开分支与 `/periods/close` 均预读当前态，但 UPDATE 无来源态谓词，并发 `closed→closing` 仍可被无条件重开、关闭会互相覆盖且 0 行误报 404。open 重开 UPDATE 加 `AND status = $5`（closed），0 行 409；close 保留当前态并加 `AND status = $6`（精确 open/closing），0 行由 404 改 409；重复关闭仍幂等。服务层原有来源态谓词不动。无 DDL；Finance check + period 83 项单测通过；证据 `./docs/audit/2026-11/finance-period-close-reopen-concurrency-2026-11-25.md` | | |
| W5-B（B305 已落地）       | Finance 费用报销终态与删除守卫：`finance.expenses` 3 行全 submitted；update 无目标状态时直接放行字段编辑，approved/paid 仍可改金额；delete 只按 id 软删，已审批/已支付可重复删除，get 不过滤软删。`ExpenseStatus` 新增 `EDITABLE/DELETABLE`（draft/submitted/rejected）；update 同态/无目标态要求当前态可编辑（approved/paid 409），跨态继续走迁移矩阵，保留 `status = $14` 并发谓词；delete 预读未删除当前态（缺失 404、approved/paid 409），UPDATE 加 `deleted_at IS NULL AND status = ANY(DELETABLE)`，0 行 409；get 加软删过滤。无 DDL；Finance check + expense 10 项单测通过；证据 `./docs/audit/2026-11/finance-expense-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B304 已落地）       | MES 质量巡检生命周期守卫：`quality_patrols`/`quality_patrol_items` 本地均 0 行；父巡检 update/delete、子项 update/delete 均无终态封闭与软删过滤，父巡检 completed 后仍可改字段/回退，子项 pass/fail 后仍可改值，且父巡检已完成后仍可增删项目。状态机收敛为 pending→in_progress→completed、pending→pass/fail，终态封闭、禁止回退 pending；父/子 update 加当前态并发谓词与 `deleted_at IS NULL`，delete 仅允许 pending 并检查 rows_affected（0 行 409）；子项新增/编辑/删除 JOIN 父巡检，completed 父巡检一律 409。无 DDL；MES check + patrol 6 项单测通过；证据 `./docs/audit/2026-11/mes-quality-patrol-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B303 已落地）       | Finance 预算删除状态集合：`finance.budgets` 286 行全 active；delete 只判 `deleted_at IS NULL`，active/frozen 预算可直接软删。新增 `BudgetStatus::DELETABLE`（inactive/archived/exhausted）；delete 预读未删除当前态（缺失 404），active/frozen 409，UPDATE 加 `AND status = $3` 并发谓词。无 DDL；Finance check + budget_status 8 项单测通过；证据 `./docs/audit/2026-11/finance-budget-delete-status-guard-2026-11-25.md` | | |
| W5-B（B302 已落地）       | Finance 预算更新并发与金额保全：`finance.budgets` 286 行全 active；update 已读当前 status/used_amount，但 UPDATE 无当前态谓词，并发冻结/归档会被覆盖；且未传 total_budget/used_amount 时按 0 处理，只改 status 会把额度/占用清零。改为三项预读（status/used/total），未传金额时沿用库内现值；UPDATE 加 `AND status = $11`，0 行 409。无 DDL；Finance check + budget_status 7 项单测通过；证据 `./docs/audit/2026-11/finance-budget-update-concurrency-2026-11-25.md` | | |
| W5-B（B301 已落地）       | MES 生产订单软删隔离：`mes.production_orders` 134 行（planned 67 / pending 52 / released 10 / in_progress 5）；通用 update、release、start、complete、cancel 五条写路径均有 `status = ANY(起始态)` 但缺 `deleted_at IS NULL`，已软删订单仍可被编辑/发布/开工/完工/取消；delete 已有软删过滤。五条 WHERE 统一补 `AND deleted_at IS NULL`，动作状态集合不变。无 DDL；MES check 通过；证据 `./docs/audit/2026-11/mes-production-order-softdelete-guard-2026-11-25.md` | | |
| W5-B（B300 已落地）       | Finance 费用审批终态守卫：`finance.expense_approvals` 178 行全部 pending；update 在无 status 时把 `allowed_from` 放开为全部五态，已 approved/reimbursed 记录仍可改金额、员工、部门等字段；delete 只判 `deleted_at IS NULL`，已审批/已报销记录可被软删。新增 `ExpenseApprovalStatus::EDITABLE/DELETABLE`（draft/pending/rejected）；update 预读未删除当前态（缺失 404、非法 409），无目标态或同态时要求当前态可编辑（approved/reimbursed 409），指定目标态时校验 `allowed_from`，UPDATE 加 `AND status = $15` 并发谓词；delete 加 `status = ANY(DELETABLE)`。无 DDL；Finance check + 常量单测通过；证据 `./docs/audit/2026-11/finance-expense-approval-terminal-guard-2026-11-25.md` | | |
| W5-B（B299 已落地）       | MES 工单通用编辑/删除守卫：`mes.work_orders` 56 行全部 completed；通用 `PUT /work-orders/{id}` 无 `deleted_at IS NULL`、无当前态谓词，可改已完工工单的产量/日期/备注并覆盖并发状态；delete 已有 `DELETABLE` 状态谓词但缺软删过滤。新增 `WorkOrderStatus::EDITABLE`（pending/in_progress/paused）；update 预读未删除当前态（缺失 404、completed/cancelled 409），UPDATE 加 `AND wo.status = $18 AND wo.deleted_at IS NULL`；delete 加 `wo.deleted_at IS NULL`。无 DDL；MES check + work_order_status 单测通过；证据 `./docs/audit/2026-11/mes-work-order-update-guard-2026-11-25.md` | | |
| W5-B（B298 已落地）       | MES 质量检验生命周期守卫：`mes.quality_inspections` 2 行 pending、status 可空默认 pending；update 已做 status 白名单但无当前态谓词/无 `deleted_at IS NULL`，终态（passed/scrapped/concession_received）仍可改字段或回退；delete 无软删过滤且不检查 rows_affected，可重复软删/假成功。新增 `InspectionStatus::editable_from` 与 `can_update_from`（pending→inspecting，inspecting→passed/failed/rework/scrapped/concession_received，failed/rework→inspecting，回退 pending 拒绝，终态封闭）；update 先读未删除当前态（缺失 404、非法 409），UPDATE 加 `AND status IS NOT DISTINCT FROM $10 AND deleted_at IS NULL`，0 行 409；delete 加 `status = ANY(editable_from) AND deleted_at IS NULL` 并检查 rows_affected，0 行 409。无 DDL；MES check + update_lifecycle_is_strict 单测通过；证据 `./docs/audit/2026-11/mes-quality-inspection-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B297 已落地）       | MES 质量标准生命周期守卫：`mes.quality_standards` 1 行 active、`status` 可空默认 active、三态 CHECK 已存在，但 create/update 直接透传任意 status（非法值落 DB 23514 返回 500）、update 无 `deleted_at IS NULL`/无当前态并发谓词，archived 仍可编辑；delete 无软删过滤且不检查 rows_affected，可重复软删/假成功。新增 `QUALITY_STANDARD_STATUSES` 严格解析（大小写归一，非法 400，create 默认 active）；update 先读未删除当前态（缺失 404、archived 409），UPDATE 加 `AND status IS NOT DISTINCT FROM $12 AND deleted_at IS NULL`；delete 加 `deleted_at IS NULL` 并检查 rows_affected，0 行 404。无 DDL；MES check + status_is_strict 单测通过；证据 `./docs/audit/2026-11/mes-quality-standard-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B296 已落地）       | MES 工艺流程生命周期守卫：`mes.process_flows` 1 行 active、三态 CHECK 已存在，但 update 直接透传任意 status（非法值落 DB 23514 返回 500）、无 `deleted_at IS NULL`、无当前态并发谓词，archived 仍可编辑；delete 无软删过滤且 `Ok(_)` 一律成功，可重复软删/假成功。新增 `PROCESS_FLOW_STATUSES` 严格解析（大小写归一，非法 400）；update 先读未删除当前态（缺失 404、archived 409），UPDATE 加 `AND status IS NOT DISTINCT FROM $11 AND deleted_at IS NULL`；delete 加 `deleted_at IS NULL` 并检查 rows_affected，0 行 404。无 DDL；MES check + 1 项 process_flow_status 单测通过；证据 `./docs/audit/2026-11/mes-process-flow-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B295 已落地）       | MES 生产工序生命周期守卫：`mes.production_processes` 10 行 active、三态 CHECK 已存在，但 update/停用只带 `status='active'`、不带 `deleted_at IS NULL`，软删后仍可改字段或停用；delete 对任意状态（含已软删/archived）都可重复软删。三处 WHERE 统一补 `deleted_at IS NULL`，delete 额外限定 `status IN ('active','inactive')`，防止删除已归档工艺；0 行仍按原语义返回“不存在或状态不允许”。无 DDL；`cargo check -p topems-mes` 通过；证据 `./docs/audit/2026-11/mes-production-process-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B294 已落地）       | MES 在制品状态守卫：`mes.wips` 2 行 in_progress、四态 CHECK 已存在，但 update 只按 id（无 tenant/无删除过滤/无来源态）即可把 completed/transferred 回退或重复完成，`fetch_optional` 分不清缺失与并发；transfer 预读只过滤 deleted、不拦 completed/transferred，插入转移单后对 WIP 的 UPDATE 被 `let _` 吞掉且无 tenant/status/删除谓词，可对终态 WIP 落一条孤立转移单。`WipStatus` 补 `can_transition_to`（pending→in_progress、in_progress→completed/transferred、终态封闭、同态幂等）与 `transferable_from()`；update 先按 id+tenant+未删除读当前态（缺失 404、终态/非法流转 409），UPDATE 加 `tenant_id=$7 AND status IS NOT DISTINCT FROM $8 AND deleted_at IS NULL`，0 行 409；transfer 预检状态，WIP 回写改 `tenant_id+status=ANY(transferable_from)+deleted_at` 并检查 rows_affected，0 行回滚 409；delete 补 `deleted_at IS NULL`。无 DDL；MES check + 3 项 wip_status 单测通过；证据 `./docs/audit/2026-11/mes-wip-status-guard-2026-11-25.md` | | |
| W5-B（B293 已落地）       | MES 工位状态守卫：`mes.work_stations` 79 行（69 active / 10 available）、三态 CHECK 已存在，但 update/activate/deactivate/delete 四个入口都没有软删过滤与并发谓词：已软删工位仍可更新/激活/停用/重复软删，update 无 `AND status=当前态`，activate 可从 available 直接改成 active 且无来源态。update 先读 `deleted_at IS NULL` 当前态（缺失 404），UPDATE 加 `AND status=$12 AND deleted_at IS NULL`，0 行 409；activate 增加 `status = ANY(activate_from)`（inactive/active）与 `deleted_at IS NULL`，0 行 409；deactivate 增加 `deleted_at IS NULL`；delete 增加 `deleted_at IS NULL`。`WorkStationStatus` 补 `activate_from()` 与单测。无 DDL；MES check + 1 项 work_station_status 单测通过；证据 `./docs/audit/2026-11/mes-workstation-status-guard-2026-11-25.md` | | |
| W5-B（B292 已落地）       | MES 设备状态守卫：`mes.equipment` 11 行 idle、五态 CHECK 已存在，但 `PUT /equipment/{id}` 直接 `COALESCE` 写任意合法状态、不读来源态：已 scrapped 设备可被恢复为 idle/running，且 UPDATE 无 `AND status=当前态`、无 `deleted_at IS NULL`；`POST /equipment/{id}/maintain` 也无条件把任意状态（含 scrapped/已删）改成 maintenance。`EquipmentStatus` 补 `can_transition_to`（scrapped 终态，其余四态互转、同态幂等）与单测；update 先读 `deleted_at IS NULL` 当前态（404/409），状态变更走终态校验，UPDATE 加 `AND status=$15 AND deleted_at IS NULL`，0 行 409；maintain 增加 `status <> 'scrapped' AND deleted_at IS NULL`，0 行 409。无 DDL；MES check + 3 项 equipment_status 单测通过；证据 `./docs/audit/2026-11/mes-equipment-status-guard-2026-11-25.md` | | |
| W5-B（B291 已落地）       | MES 生产记录状态守卫：`mes.production_records` 三行 in_progress、四态 CHECK 已存在，但 `PUT /records/{id}` 只看 `end_time` 就写 completed/in_progress，不校验来源态：completed/cancelled 可被复活成 in_progress，pending 可直接 completed，预读/写入无并发谓词且不过滤软删；`DELETE /records/{id}` 可软删 completed/cancelled。`ProductionRecordStatus` 补 `can_transition_to`（pending→in_progress/cancelled、in_progress→completed/cancelled、终态封闭、同态幂等）与 `editable_from()`；update 先读 `deleted_at IS NULL` 当前态（404/409），仅 pending/in_progress 可编辑，目标态走状态机，UPDATE 加 `AND status=$11 AND deleted_at IS NULL`，0 行 409；delete 加 `status = ANY(editable_from) AND deleted_at IS NULL`，0 行 409。无 DDL；MES check + 3 项 production_record_status 单测通过；证据 `./docs/audit/2026-11/mes-production-record-status-guard-2026-11-25.md` | | |
| W5-B（B290 已落地）       | MES 生产排产更新守卫：`mes.production_schedules` 有 9678 行（status 全 scheduled），六态 CHECK 已存在，但 `PUT /schedules/{id}` 只有“请求带 status 时”才预读当前态，且 UPDATE 无 `AND status=当前态`、无 `deleted_at IS NULL`：并发状态下可覆盖、已软删记录仍可编辑、completed/cancelled 也能改字段。改为无论是否改状态都预读 `(status)` 并限定 `deleted_at IS NULL`（缺失 404、空/非法态 409），当前态必须属于 `adjustable_from()`（pending/scheduled/released/running），目标态走状态机；UPDATE 增加 `AND status=$13 AND deleted_at IS NULL`，0 行 409 并发冲突。无 DDL；MES check + 1 项生产排产状态单测通过；证据 `./docs/audit/2026-11/mes-production-schedule-update-guard-2026-11-25.md` | | |
| W5-B（B289 已落地）       | Finance V52 审计发现状态守卫：`finance.finance_audit_findings_v52.status` 已有 open/resolved/ignored 三态 CHECK 且 NOT NULL 默认 open，但 `resolve_finding` 无条件写 resolved：已 resolved/ignored 的发现可被反复“解决”并覆写 resolved_at/evidence，记录不存在时 `fetch_one` 直接 500。`FindingStatus` 补 `can_transition_to`（open→resolved/ignored，resolved/ignored 终态，同态幂等）；resolve 先按 id+tenant 读整条记录（缺失 404、非法态 400），已 resolved 幂等直接返回不重写，ignored 拒绝，UPDATE 加 `AND status='open'` 且 `fetch_optional` 0 行 400，返回类型收敛 TopemsError。无 DDL，本地表 0 行；finance check + 4 项 finding_status 单测通过；证据 `./docs/audit/2026-11/finance-audit-finding-status-guard-2026-11-25.md` | | |
| W5-B（B288 已落地）       | Finance 销售发票状态守卫：`finance.sales_invoices.status` 已有五态 CHECK（draft/issued/paid/overdue/cancelled）且 NOT NULL 默认 draft，但模块只用裸字符串：cancel 允许 draft/issued 却漏 overdue；red_flush 先读 issued 后，取消原票的 UPDATE 无来源态谓词，并发可重复红冲或在已 paid/cancelled 后覆盖；单条/批量回款确认回写发票也不带状态谓词，draft/cancelled 发票可被回款。新增 `SalesInvoiceStatus` 五态（draft→issued→paid，issued/overdue→cancelled，issued→overdue，终态封闭、同态幂等）与 2 项单测；cancel 增加 overdue；red_flush 用状态机校验并以 `AND status IN ('issued','overdue') RETURNING` 原子认领，0 行 409；两处回款回写增加 `AND status IN ('issued','overdue')`，0 行返回冲突。无 DDL（约束已存在），本地表 0 行；finance check + 2 项 sales_invoice 单测通过；证据 `./docs/audit/2026-11/finance-sales-invoice-status-guard-2026-11-25.md` | | |
| W5-B（B287 已落地） | Finance 付款记录状态守卫：`finance.erp_payment_records.status` 为可空 text（281 行全 NULL，旧 CHE… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B287 已落地）`） | — |
| W5-B（B286 已落地）       | Finance V60 预警状态守卫：`finance.finance_v60_alerts.status` 已有 active/acknowledged/resolved/suppressed 四态 CHECK，但 `AlertStatus` 只定义前三态，acknowledge/resolve 无来源态条件，resolved/suppressed 可被改回 acknowledged、resolved 可重复“解决”，且缺失预警返回 500。枚举补 `Suppressed/from_db_str/can_transition_to`（active→acknowledged→resolved，active/acknowledged→suppressed，终态封闭），确认/解决先读整条记录（404/非法态 400），同态直接返回不重写时间，UPDATE 分别加 `status='active'` 与 `status IN ('active','acknowledged')`，0 行 400；返回类型收敛 TopemsError。无 DDL，表 0 行；`EXPLAIN` 两条 + finance check + 3 项 alert_status 单测通过；证据 `./docs/audit/2026-11/finance-v60-alert-status-guard-2026-11-25.md` | | |
| W5-B（B285 已落地）       | Finance 凭证审核生命周期守卫：`core_finance_vouchers` 的 submit/approve/reject/post 四个入口已带来源态，但前置读取 `fetch_one` 在状态不符时返回 500，且最终 UPDATE 未带 `deleted_at IS NULL`，读写之间凭证被软删仍可推进。四个前置读取改 `fetch_optional` + 400；四条状态 UPDATE 补 `AND deleted_at IS NULL`，0 行均 400；post 的 ledger/aux 仍同事务，认领失败整体回滚。无 DDL，枚举 322 不变；`EXPLAIN` 两条谓词 + finance check + 20 项 voucher status 单测通过；证据 `./docs/audit/2026-11/finance-voucher-lifecycle-guard-2026-11-25.md` | | |
| W5-B（B284 已落地）       | Finance 凭证反过账并发守卫：`finance.core_finance_vouchers.status` 为原生 `voucher_status` 七态，`unpost_voucher` 已用 `validate_unpost` 限制 posted，但先软删 `core_finance_ledger`、最后才无来源态条件地 `UPDATE status=approved`；并发可重复软删账簿，或在凭证已被取消/红冲后仍改回 approved。调整为先原子认领 `UPDATE ... WHERE status='posted' AND deleted_at IS NULL RETURNING *`，0 行返回 400，认领成功后才软删 ledger 并回滚 aux_balances，最终直接返回认领记录；保留前置读取用于 404/明确 400。无 DDL，枚举 322 不变；`EXPLAIN` 谓词 + finance check + `test_voucher_status_can_unpost` 通过；证据 `./docs/audit/2026-11/finance-voucher-unpost-guard-2026-11-25.md` | | |
| W5-B（B283 已落地） | Finance 对账会话状态守卫：`finance.core_finance_reconciliation_sessions.status` 为原生 `reco… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B283 已落地）`） | — |
| W5-B（B282 已落地）       | MES 物料需求状态写入口守卫：`mes.material_requirements.status` 已有五态 CHECK 与 `MaterialRequirementStatus`，但 update/confirm/release 三个入口只校验目标值，completed/cancelled 可回退、draft 可跳步直达 released/completed。枚举补 `can_transition_to`（draft→confirmed→released→completed，各阶段可 cancelled，终态封闭，同态幂等）与单测；新增 `load_requirement_status` 统一预读当前态（404/409/500 分层），update 目标不同才走状态机、非法 400，confirm/release 固定目标并校验；三处 UPDATE 均加 `AND status=当前态 AND deleted_at IS NULL`，`fetch_optional` 空行 409；迁移 `20261125011000` NULL 归 draft、SET NOT NULL、沿用既有五态 CHECK；MES 3 项状态单测 + `cargo check -p topems-mes` 通过；证据 `./docs/audit/2026-11/mes-material-requirement-status-guard-2026-11-25.md` | | |
| W5-B（B281 已落地）       | QMS APQP 审批状态收口：`qms.qa_apqp_approvals.status` 可空、默认 pending、无 CHECK，创建硬编码 `pending`，`POST /apqp/approvals/{id}/process` 直接写 approved/rejected 且无来源态条件，已处理记录可反复覆盖，拒绝时还错误写 approved_at。新增 `ApqpApprovalStatus` 三态（pending/approved/rejected，pending 默认，结果终态，同态幂等）与 2 条单测；创建绑定默认态，process 目标态由枚举产生、UPDATE 加 `AND status='pending'`、空行 409，approved_at 改为仅 approved 时写 NOW、否则 NULL；迁移 `20261125010000` NULL 归 pending、SET NOT NULL、新增三态 CHECK 并 VALIDATE；QMS 268/230/12/13/13 tests + clippy 通过；证据 `./docs/audit/2026-11/qms-apqp-approval-status-guard-2026-11-25.md` | | |
| W5-B（B276 已落地）       | QMS 整改措施状态值域与写入口守卫：`shared/fsm::ACTION` 已定义 pending/in_progress/completed/verified/cancelled 五态，但 `qms.qa_corrective_actions.status` 可空无 CHECK，`PUT /actions/{id}` 直接写任意字符串、终态可回退，`POST /actions/{id}/complete` 仅排除 completed（pending 可跳步、verified 可回退），且无并发来源态守卫；`update_action` 增加五态解析、当前态读取、`action_can_transition` 校验、completed_at 联动与 `AND status=当前态`，`complete_action` 复用 FSM 并分层 404/409/400；迁移 `20261125005000` NULL 归 pending、SET NOT NULL、新增五态 CHECK 并 VALIDATE；QMS 268/230/12/13/13 tests + clippy 通过；证据 `./docs/audit/2026-11/qms-corrective-action-status-guard-2026-11-25.md` | | |
| W5-B（B275 已落地）       | MES 设备维护状态写入口守卫：`mes.equipment_maintenance_records.status` 已有四态 CHECK，但 `PUT /maintenances/{id}/status` 仅解析目标值即直接 UPDATE，`pending` 可跳 `completed`、`completed/cancelled` 可回退，且无并发来源态守卫；`EquipmentMaintenanceStatus` 新增 `can_transition_to`（pending→in_progress/cancelled、in_progress→completed/cancelled、终态不可回退、同态幂等），handler 先按 id+tenant 读当前态，404/409/400 分层，UPDATE 增加 `AND status=当前态`；DB 约束已存在无需迁移；MES 283 模块测试 + clippy 通过；证据 `./docs/audit/2026-11/mes-maintenance-status-guard-2026-11-25.md` | | |
| W5-B（B274 已落地）       | 费用报销状态值域与写入口守卫：`ExpenseStatus` 五态已存在，但 `finance.expenses.status` 可空、CHECK 带 NULL 豁免，`update_expense` 直接覆盖 status 且省略字段会写 NULL（含 NOT NULL 的 applicant_name，触发 500）、不存在 ID 走 `fetch_one` 返 500；新增 `can_transition_to`（draft→submitted→approved→paid、submitted 可驳回/撤回、rejected 可退回 draft、paid 终态），创建仅允许 draft/submitted，更新先读当前态再校验并加 `AND status=当前态`，全字段 COALESCE、404/409 正确返回，审批/付款时间由服务端补写与清理；迁移 `20261125004000` NULL 归 draft、SET NOT NULL、重建五态 CHECK 并 VALIDATE；finance 1135 passed、clippy 通过；证据 `./docs/audit/2026-11/finance-expense-status-guard-2026-11-25.md` | | |
| W5-B（B273 已落地）       | Mobile OA 表 tenant_id 类型漂移收口：真实库与 Rust 实体均为 `uuid`，但 `20260917000001_mobile_oa_tables.sql` 在空库重建时把 4 张 OA 表建成 `text`，导致 schedule 6 个端点 500（`Uuid` 与 `TEXT` 不兼容、`text = uuid`）；新增迁移 `20261125003000`，仅在 text 时转 uuid 并重建 `rls_tenant_isolation` 为 uuid 比较，后置断言 fail-closed；本地/测试库应用、回滚重放、空库前向均通过，mobile smoke 114/114；证据 `./docs/audit/2026-11/mobile-oa-tenant-id-uuid-2026-11-25.md` | | |
| W5-B（B272 已落地）       | Mobile 任务状态写入口守卫：`is_valid_task_status/transition` 与 DB 五态 CHECK 已存在，但 `update_task`、单人 `update_task_status`、`batch_update_status` 三个入口都未调用，可跳步、回退或写域外值；新增 `ensure_task_status_change` 统一值域+来源态校验，三个入口全部复用，UPDATE 增加 `AND status = 当前态` 防并发交错；批量先读全部当前态，任一非法整批 400 不产生部分成功；完成态统一补 `completed_at`、离开 completed 清空；mobile 256 测试 + OpenAPI 通过；证据 `./docs/audit/2026-11/mobile-task-status-guard-2026-11-25.md` | | |
| W5-B（B271 已落地）       | 工单状态批量守卫：`TicketStatus` 六态与单条状态机已存在，但 `POST /tickets/batch-update` 直接写 `status/severity`，可绕过值域与来源态校验，且 `ticket.core_tickets.status` 无 CHECK；批量入口补 `ALL_STATUSES` + `is_valid_priority` 前置校验、事务内逐单读当前态并调用 `is_valid_ticket_transition`（任一非法整批回滚 400）；迁移 `20261125002000` 增加 `ck_core_tickets_status_standard` 六态 CHECK 并本地 VALIDATE（探针 bogus 被 23514 拒绝、in_progress 可写，回滚后仍 open）；ticket 226 测试通过；证据 `./docs/audit/2026-11/ticket-status-batch-guard-2026-11-25.md` | | |
| W5-B（B270 已落地）       | 工作流状态约束回迁：`WorkflowStatus` 五态代码已存在，但 `ck_core_workflows_status_standard` 只有 B168 候选、无迁移，旧迁移 `20260920000081` 还会 DROP，重建库不可复现且 `status` 可空；新增迁移 `20261125001000`，NULL 归 `draft`、默认 `draft`、`SET NOT NULL`、DO 幂等重建 CHECK 并本地 VALIDATE（探针 bogus 被 23514 拒绝、draft 可写，回滚后仍 published）；生产独有清单 414→413、B168 条目移除；枚举 319 / 前端 251 / 队列 188/192 不变；证据 `./docs/audit/2026-11/core-workflow-status-backfill-2026-11-25.md` | | |
| W5-B（B269 已落地）       | PM 项目风险状态约束回迁：`ProjectRiskStatus` 代码/守卫已存在，但 `ck_project_risks_status_standard` 只有 B235 候选、无迁移，重建库不可复现且 `status` 可空；新增迁移 `20261124235500`，历史别名与 NULL 归一、默认 `identified`、`SET NOT NULL`、DO 幂等 ADD CHECK 并本地 VALIDATE（探针 bogus 被 23514 拒绝、mitigated 可写，回滚后表 0 行）；生产独有清单 415→414、B235 条目移除；枚举 319 / 前端 251 / 队列 188/192 / enum contract 12/12 不变；证据 `./docs/audit/2026-11/pm-project-risk-status-backfill-2026-11-24.md` | | |
| W5-B（B268 已落地）       | RD 变更单状态收口：`rs.change_orders.status` 原先无 CHECK、创建硬编码 `planned`、无流转入口，状态永久冻结；新增 `ChangeOrderStatus` 四态 planned/in_progress/completed/cancelled（默认 planned，completed/cancelled 终态，执行别名归一），创建改绑定默认态，新增 `POST /change-orders/{id}/transition`（非法值/非法流转 400、不存在 404，完成时补 `executed_at`）；迁移 `20261124234500` 新增 `ck_change_orders_status_standard` 并本地 VALIDATE（探针 bogus 被 23514 拒绝、planned 可写，回滚后表 0 行）；枚举 318→319，前端 251，队列 188/192，enum contract 12/12；证据 `./docs/audit/2026-11/rd-change-order-status-standard-2026-11-24.md` | | |
| W5-B（B371 已落地） | MES APS 约束检查与优化报告在**伪造结论**：`check_schedule_constraints` 的物料齐套性直接写 `available_qua… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B371 已落地）`） | — | — |
| W5-B（B370 已落地）       | MES↔QMS 联动整条链路在**伪造对端数据**：7 个「对端调用」辅助函数全是 `Ok(json!())` / 随机 UUID / 空实现（MES 生产记录、QMS 质检任务号、质检结果、MES 回写、追溯链、返工单、报废单），上层据此把 `integration.mes_qms_sync` 写成 `synced=true` 且统计「成功率 100%」；改为 7 处 `ServiceUnavailable` 显形（消息带 mes_url/qms_url 与业务 id），4 个端点改 `ApiResponse::from(e)` 让 503 不被压成 500；`get_mes_qms_sync_stats` 5 段聚合查询原 `Err(_)=>(0,0,0)` 吞错改为上抛；新增棘轮 `mes_qms_no_fabrication_ratchet`（3 条）。门禁 13 处→9 处（integration 清零）。证据 `./docs/audit/2026-11/mes-qms-fabricated-partner-data-2026-11-27.md` | | |
| W5-B（B369 已落地）       | portal / erp「吃掉入参还回成功」15 处清零（全仓门禁 28→13）：erp 主数据退役执行/回滚把 `executed_by`/`rollback_by`/`reason` 丢弃只改状态 → `RetirementPlan` 补 4 个审计字段并落库、`execute` 限 Confirmed/Executing、verb 别名缺 plan_id 时不再对「计划列表第一条」动手（400）；portal 回滚状态查询 `trigger`/`enabled_only` 恒被忽略 → 真正过滤 + 非法 trigger 400、自愈汇总补 `total_services`、流式分片补 `session_id`、背压补 `current_queue_depth`、实时聚合去掉空转加锁并校验配置存在；新增 erp 棘轮 `retirement_audit_ratchet`（3 条）+ portal 过滤回归测试。证据 `./docs/audit/2026-11/portal-erp-discarded-inputs-2026-11-27.md` | | |
| W5-B（B368 已落地） | Finance「假通过」三连（丢掉入参还回成功）：① `risk_v54::evaluate_rule` 恒 `true` → 每条合规规则都判通过并写进 `f… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B368 已落地）`） | — |
| W5-B（B367 已落地）       | Finance 模块域查询吞错 + 凭证导入假成功：`modules/mod.rs` 10 处统计/存在性查询 `.await.unwrap_or(0/None)`——模板存在性检查失败变 404、`MAX(sort_order)` 失败变撞序、**`get_next_voucher_no` 失败直接返回 `000001`（必然撞号）**、两个列表 COUNT 失败给出 items 非空但 total=0。两处 multipart 用 `while let Ok(Some(f))=...await` + `bytes().await.unwrap_or_default()` 把上传中断吞成空文件。`import_vouchers_general` 一条不写却回「导入完成」，改 501 + 指向 `/vouchers/import/u8`。新增棘轮（`.await` 后仅剩空白即取默认值即失败，排除测试模块；首跑多抓出上述 3 个计划外问题）。证据 `./docs/audit/2026-11/finance-module-query-errors-2026-11-27.md` | | |
| W5-B（B366 已落地）       | Finance 分析报表「查询失败即归零」：`financial_reports.rs` V321 十个分析 handler 的 16 处聚合查询全部 `.unwrap_or(0)` / `.unwrap_or_default()` / `.unwrap_or(Decimal::ZERO)`，DB 出错时返回 200 + 全 0 报表（财报数字被人直接拿去用，比 500 更危险）。16 处改为 `match ... Err(e) => tracing::error! + err_resp(e)`，新增结构棘轮（V321 段内 `.unwrap_or` 前 60 字节不得出现 `.await`，按字节切片避免中文边界 panic）。证据 `./docs/audit/2026-11/finance-analysis-report-error-visibility-2026-11-27.md` | | |
| W5-B（B365 已落地）       | 租户列表软删泄漏 + 软删谓词优先级门禁：`list_tenants` 的「仅搜索」分支写 `deleted_at IS NULL AND name ILIKE $1 OR code ILIKE $1`，AND 优先于 OR → code 命中即返回软删租户（COUNT 同错）；「无过滤」分支干脆没有软删谓词；另有 8 处 `unwrap_or_default()` + 2 处 `unwrap_or(0)` 把查询失败吞成「成功空列表」，`scope_with_system` 失败也伪装成功。`gis::search_locations` 同款 OR 写法。修：OR 加括号、补软删谓词、错误上抛。新增门禁 `scripts/ci/check-soft-delete-precedence.cjs`（按括号深度找同层 OR，接 lefthook `soft-delete-precedence`），全仓首跑恰好命中这 3 处。证据 `./docs/audit/2026-11/tenant-list-soft-delete-leak-2026-11-27.md` | | |
| W5-B（B364 已落地）       | Analytics 报表订阅/调度域软删与写入命中收口：`bi.report_subscriptions` / `bi.report_schedules` 均有 `deleted_at`，但 `report/{subscription,schedule,scheduler}.rs` 只按 id/status/user 过滤——软删行仍可见、update/delete/toggle 命中 0 行也返回 200、后台调度继续跑已删调度并给已删订阅发信、4 处 `unwrap_or_default()` 把查询失败变成成功空列表。逐 handler 补 `deleted_at IS NULL`、写路径加 `rows_affected()==0 → 404`、错误上抛 500；新增结构棘轮（SQL 必带软删谓词、禁 unwrap_or_default、mutation 守卫计数），首跑即抓到 scheduler 两条漏网回写。证据 `./docs/audit/2026-11/analytics-report-soft-delete-2026-11-27.md` | | |
| W5-B（B363 已落地）       | Finance 报表写端点权限下沉：`financial_reports::create_routes()` 把 47 条路由统一挂在 `finance:report:read`，写端点只靠网关 `require_finance_write`（`finance:admin`）兜底——独立部署 `svc/finance` 下只读角色可生成/提交审批/审批/驳回/锁账/解锁/批量导出/维护合并与订阅。因 `finance:report:{create,update,delete}` 已被 `batch25` 迁移当无用码删除（重启用需迁移+授权），改走既有的 `require_module_write("finance")`：读 Router 29 条 GET 挂 `finance:report:read`，写 Router 18 条挂 `finance:admin`（码不变，与网关一致），`merge` 合流；6 条已有注解改 `finance:admin`，补 5 条缺失注解并登记；新增结构棘轮测试（只读侧不得出现非 GET、method+path 不得双挂）。顺手清点出 6 个假成功端点（报表订阅 5 条 + 批量导出，返回 200/合成数据但不落库、不发信），已列为下一批候选。证据 `./docs/audit/2026-11/finance-report-write-permission-split-2026-11-27.md` | | |
| W5-B（B362 已落地） | Finance 费用/审批域 OpenAPI 契约棘轮：`docs/api/openapi.json` 里费用域 15 个端点只出现 4 个，且 `GET/DE… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-B（B362 已落地）`） | — |
| W5-B（B361 已落地）       | Finance 费用审批历史状态别名 `pending_approval` 只在解析层归一，SQL 侧仍按规范值精确匹配：列表（含 `total`）列不出旧行、`PUT` 与 `submit/approve/reject/reimburse` 因 `AND status = 'pending'` 命中不了旧行而 409、软删同样被拒——旧数据在 UI 里等于消失且无法推进。新增 `ExpenseApprovalStatus::legacy_aliases()` 与 `raw_values_for()`（规范值+别名展开去重），列表/更新/流转/软删四处改为 `status = ANY($n::text[])` 绑定展开集合；新增单测覆盖别名展开与终态不受影响（`--lib` 9 条状态测试通过）。本机 178 行全 `pending`、无 `pending_approval` 行，属生产遗留口径。证据 `./docs/audit/2026-11/finance-expense-approval-legacy-status-2026-11-27.md` | | |
| W5-B（B360 已落地）       | Mobile 资料/头像写路径三缺：`update_profile` / `upload_avatar` 只按 JWT 里的 `id` 更新 `mobile.mobile_users`，无 `tenant_id` 谓词、无 `deleted_at IS NULL`，超管/系统上下文下 RLS 分支全放行；`upload_avatar` 更是 `Ok(_)` 无条件 200，用户行不存在也报成功并留下孤儿头像文件；手写 base64 解码对入参无上限。改为解析 claims 租户（缺失 400），两条 UPDATE 补显式租户谓词 + 软删过滤，头像更新改判 `rows_affected() > 0` 否则 404，新增 2 MiB 体积闸门（`413`）与边界单测。`cargo check`/`clippy -D warnings` 绿、`--lib` 测试见日志；本机 `mobile.mobile_users` 0 行。遗留：`username` 仍全局唯一（未按租户唯一）、头像未校验 MIME。证据 `./docs/audit/2026-11/mobile-profile-avatar-write-path-2026-11-27.md` | | |
| W5-B（B359 已落地）       | Finance 期初余额写路径租户谓词缺位：`update_opening_balance` / `delete_opening_balance` 只靠 RLS scope 隐式过滤，SQL 里没有 `tenant_id` 谓词，也没有解析 claims 租户——一旦请求落在系统上下文（`app.rls_system=on`）或 scope 配置漂移，就能按裸 id 改/删别的租户期初余额。两个入口改为先 `try_tenant_id_from_claims` 取租户（缺失 400），SQL 补 `tenant_id = $N::uuid` 显式谓词，跨租户/不存在统一 404；`set_opening_balance` 经核对已带租户谓词不动。首次提交被 `boundary-gate-py` 的 `mobile→iam.users` 存量违规挡住，rebase 后确认上游 `f7c2aaf4e` 已把该三条 SQL 改走 IAM API，本批不保留 allowlist 变更；两套边界门禁复跑 PASS。证据 `./docs/audit/2026-11/finance-opening-balance-tenant-predicate-2026-11-27.md` | | |
| W5-B（B358 已落地）       | Finance 费用页数据源错绑：菜单 `finance-expense` 的 `FinanceExpensePage` 适配器绑的是 `financeApi.account`（会计科目表），schema 却是 `financeExpense`——列表实际查科目、增删改全部落在科目表上，费用记录在 UI 不可见，B351 的 `POST /expenses/{id}/pay` 也无处可挂。改为 `financeApi.expense`（`/api/finance/expenses`），并用 `customRowActions` 注入「支付」行操作（`show: status=approved`、二次确认、按 `financeExpense` 失效 query、失败透出 message），中英 i18n 5 键；`FinanceExpensePage.test.tsx` mock 改到 expense 并新增支付行操作行为锁（5 passed）。tsc/eslint/i18n 全绿，本机冒烟 `[finance] 273/273`、4568/4568 PASS；本机 expenses 3 行全 submitted，故 UI 暂无 approved 行可支付。证据 `./docs/audit/2026-11/finance-expense-page-binding-2026-11-27.md` | | |
| W5-B（B357 已落地）       | Finance 报销专用动作缺前端入口：B350 已落地 `POST /expense-approvals/{id}/reimburse`（approved→reimbursed、只改状态），但 `expenseApprovalApi` 没有 `reimburse`、`FinanceExpenseApprovalPage` 只有纯 CRUD 行操作，用户只能打接口或走被 B350 封掉的通用 PUT 改状态。补 `expenseApprovalApi.reimburse` + `expenseApi.pay`，页面用 `CrudPage.customRowActions` 注入「报销」行操作（`show: status=approved`、二次确认、成功后按 `financeExpenseApproval` 失效 query、失败透出服务端 message），中英 i18n 5 键同批补齐。`tsc` 0 err、eslint 0、i18n 7-in-1 PASS；重建 `topems-server` 后本机冒烟 `[finance] 273/273`、全量 4568/4568 PASS。顺带记录：`FinanceExpensePage` 适配器错绑 `financeApi.account`（科目表），支付入口待页面归位；证据 `./docs/audit/2026-11/finance-expense-reimburse-ui-2026-11-27.md` | | |
| W5-B（B356 已落地）       | MES 产线写路径车间同租户校验：`mes.production_lines` 已有 `(workshop_id, tenant_id) → workshops(id, tenant_id)` 复合外键，但 `create/update_production_line` 仍裸绑定请求体 `workshop_id`，跨租户/不存在的车间靠 `23503` 吐 500「产线创建/更新失败」，错误里没有跨租户语义（B354 修了工位/工单，漏了产线）。接入 `shared::workshop_ref::workshop_exists_in_tenant`：跨租户/不存在/已软删统一 400「车间不存在或不属于当前租户」，`workshop_id` 为空时跳过校验；本机产线 0 行，零行为变更。`cargo test -p topems-mes --lib` 432 passed、clippy 0 warning；证据 `./docs/audit/2026-11/mes-production-line-workshop-ref-2026-11-27.md` | | |
| W5-B（B355 已落地）       | 本地 web-contract-smoke 长期不可用：`scripts/dev/web_smoke_precommit.sh` 把 `createdb/dropdb` 硬编码到 TCP 5432（本机 PG 只开 socket 认证），且基线快照 `20261117235500` 缺 `archive` schema、死表批次迁移的 `app.drop_dead_tables_gate` 闸门未注入，三层叠加使本机必失败（B350 前端报销按钮因此回退）。改为 socket 自动回落 + `PG_ARGS` 统一 + `IS_LOCAL_DB` 判定修正，基线恢复后补跑 `database/scripts/bootstrap_schemas.sql`，隔离库前向迁移传 `--drill-gate-guc-auto`（prod 模式执行器硬拒）。实测 `WEB_SMOKE_REFRESH_DB=1` 全量重建：145 条前向迁移 OK、契约冒烟 4566/4566 PASS、退出码 0；证据 `./docs/audit/2026-11/web-smoke-local-provisioning-2026-11-27.md` | | |
| W5-B（B354 已落地）       | MES 写路径车间同租户校验：产线/工位/工单的车间外键已由并行批次换成 `(workshop_id, tenant_id) → workshops(id, tenant_id)` 复合外键，但写路径仍把跨租户/不存在的 `workshop_id` 直接落库，靠 `23503` 外键违例吐 500「创建失败」，错误里没有“跨租户”语义。新增 `shared/workshop_ref.rs::workshop_exists_in_tenant`（`id + tenant_id + deleted_at IS NULL`），接入 `create/update_work_station`、`create_production_order`、`create_order_from_erp`、`update_production_order`：跨租户/不存在统一 400「车间不存在或不属于当前租户」；服务身份无租户上下文且带 `workshop_id` 直接 400「缺少租户上下文，无法绑定车间」。本机工位 79 行、工单 134 行 `workshop_id` 全 NULL，零行为变更；证据 `./docs/audit/2026-11/mes-workshop-ref-validation-2026-11-27.md` | | |
| W5-B（B267 已落地）       | PM 项目状态流转守卫：`pm.projects.status` 值域约束已存在，但通用更新入口只校验值、不校验来源态，已完成/已取消可回退、draft 可跳过审批直接 active；新增 `ProjectStatus::can_transition_to/is_terminal`（draft→pending_approval/cancelled、pending_approval→active/rejected/draft、rejected→draft/pending_approval、active/paused 互转及 completed/cancelled、终态封闭），更新先读当前态再校验，非法流转回滚 400，创建默认改绑定 `ProjectStatus::DEFAULT`；修复列表待审批统计误用 `pending`（真实值 `pending_approval`）导致恒 0；无新增 DDL，沿用 `ck_projects_status_standard`；PM 541 测试、clippy、前端 typecheck、状态台账 318/251 + 188/192 + 12/12 均通过；证据 `./docs/audit/2026-11/pm-project-status-transition-guard-2026-11-24.md` | | |
| W5-B（B251 已落地）       | 财务预算状态收敛：新建 `budget_status.rs`（5 态 active/inactive/frozen/exhausted/archived，默认 active，运营态可互调），**消除 DB（active/inactive/archived）与前端（active/frozen/exhausted）值集分裂**；创建不再写死 `'active'`、更新不再缺失即重置 active（先读当前态保留），均严格解析非法 400；前端标签/色板/选项补齐 inactive、archived，全局色板补 exhausted；改用 `ck_budgets_status_lifecycle_standard` 替换旧约束，候选 SQL 先 DROP 旧约束再 ADD 新约束（NOT VALID）应用本地库（286 行 active 合法，探针 bogus 被拒、frozen 可写）；枚举 314 / 映射 300 / queue 187/195，prod-only 416→417；证据 `./docs/audit/2026-11/finance-budget-status-guard-2026-11-24.md` | | |
| W5-B（B250 已落地）       | SCM 供应商创建状态补齐：`CreateSupplierRequest` 原先没有 `status` 字段，前端选 inactive/pending 被 serde 静默丢弃、创建恒为 active；现补字段并用 `SupplierStatus::normalize` 严格解析（未传默认 active、合法归一、未知 400），handler 不再固定绑定 DEFAULT；前端创建类型补 `status`；沿用既有 `ck_suppliers_status_standard`，无新增 DDL；枚举 313 / 映射 299 / queue 186 / prod-only 416 均不变；证据 `./docs/audit/2026-11/scm-supplier-status-create-guard-2026-11-24.md` | | |
| W5-B（B249 已落地）       | WMS 仓库状态收敛：`WarehouseStatus` 扩为 4 态 active/inactive/maintenance/archived，**消除 DB（active/inactive/archived）与代码/前端（active/inactive/maintenance）值集分裂**；`CreateWarehouseRequest` 补 `status` 并严格解析（原先 serde 静默丢弃、创建恒为 active），前端创建类型与表单选项补 archived；改用 `ck_warehouses_status_lifecycle_standard` 替换旧约束，候选 SQL 先 DROP 旧约束再 ADD 新约束（NOT VALID）应用本地库（探针 bogus 被拒、archived 可写）；枚举 313 / 映射 299 / queue 186，prod-only 415→416；证据 `./docs/audit/2026-11/wms-warehouse-status-guard-2026-11-24.md` | | |
| W5-B（B248 已落地）       | SCM 供应商状态更新守卫：`update_supplier` 原先把 `req.status` 任意字符串绑定到 `status=$10`，非法值只在 DB 层 23514 后变成 500；现用 `SupplierStatus::normalize` 严格解析（未传保留原值、合法值归一、未知 400），枚举补 `normalize` 与单测；既有 `ck_suppliers_status_standard` 覆盖 active/inactive/pending，本批无新增 DDL；枚举 313 / 映射 299 / queue 186 / prod-only 415 均不变；证据 `./docs/audit/2026-11/scm-supplier-status-update-guard-2026-11-23.md` | | |
| W5-B（B247 已落地）       | EHS 环境监测点状态收敛：新建 `environment_monitor_status.rs`（4 态 active/inactive/maintenance/archived，默认 active，运营态可互调），**消除 DB（active/inactive/archived）与前端（active/inactive/maintenance）值集分裂**；改用 `ck_qa_ehs_environment_monitors_status_lifecycle_standard` 替换旧约束，创建默认值改绑定、显式状态严格解析（非法 400），更新状态非法 400 且响应未传状态时回显库内真实值（修固定回 active）；前端三处类型补 archived；候选 SQL 先 DROP 旧约束再 ADD 新约束（NOT VALID）应用本地库（416 行 active 合法，探针 bogus 被拒、maintenance 可写）；枚举 312→313，映射 298→299，queue 186，prod-only 414→415；证据 `./docs/audit/2026-11/ehs-environment-monitor-status-guard-2026-11-23.md` | | |
| W5-B（B246 已落地）       | EHS 危险品状态收敛：新建 `hazardous_material_status.rs`（4 态 active/inactive/restricted/archived，默认 active，运营态可互调），**消除 DB（active/inactive/archived）、前端（active/inactive/restricted）、统计（查询 expired）三方值集分裂**；改用 `ck_qa_ehs_hazardous_materials_status_lifecycle_standard` 替换旧约束，创建默认值改绑定，更新先解析枚举（非法值 400）；`expired_count` 因主表无有效期字段固定为 0 并注明；前端类型补 archived、色板补 restricted；候选 SQL 先 DROP 旧约束再 ADD 新约束（NOT VALID）应用本地库（39 行 active 合法，探针 bogus 被拒、restricted 可写）；枚举 311→312，映射 297→298，queue 185→186，prod-only 413→414；证据 `./docs/audit/2026-11/ehs-hazardous-material-status-guard-2026-11-23.md` | | |
| W5-B（B245 已落地）       | HRM 培训计划状态收敛：新建 `training_plan_status.rs`（4 态 active/inactive/completed/archived，默认 active，completed/archived 终态），**发现既有 `ck_training_plans_status_standard` 只允许 active/inactive/archived 与模型 completed 冲突**，改用 `ck_training_plans_status_lifecycle_standard` 替换；创建硬编码改绑定默认态，更新先查当前态校验流转（终态回退 400），`activate/deactivate` 统一走 `set_plan_status` 并校验来源态，列表 status 过滤先解析枚举；候选 SQL 先 DROP 旧约束再 ADD 新约束（NOT VALID）应用本地库（探针 bogus 被拒、completed 可写）；枚举 310→311，映射 296→297，queue 185，prod-only 412→413；证据 `./docs/audit/2026-11/hrm-training-plan-status-guard-2026-11-23.md` | | |
| W5-B（B244 已落地）       | HRM 培训出勤状态收敛：新建 `training_attendance_status.rs`（2 态 registered/attended，默认 registered，`pending`/`present` 别名，attended 终态），创建与报名硬编码改绑定默认态；更新与完成状态共用一次预读，出勤回退 400；**完成接口同步写 `attendance_status='attended'`，修复“已完成但未出勤”**；`absent` 当前无业务入口，暂不纳入；前端色板补 `attended: success`；新增 `ck_training_records_attendance_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒、attended 可写）；枚举 309→310，映射 295→296，queue 184→185，prod-only 411→412；证据 `./docs/audit/2026-11/hrm-training-record-attendance-status-guard-2026-11-23.md` | | |
| W5-B（B243 已落地）       | HRM 培训完成状态收敛：新建 `training_completion_status.rs`（3 态 in_progress/completed/failed，默认 in_progress，`pending`/`done` 别名，completed 终态），创建与报名两处硬编码改绑定默认态；**修复列表 `status` 参数声明但从未参与 SQL 的缺陷**，现先解析枚举再过滤 `completion_status`；更新先查当前态校验流转（非法值/非法流转 400）；`/training-records/{id}/complete` 仅允许 in_progress，failed/completed 返回 409，SQL 加来源谓词兜底；新增 `ck_training_records_completion_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒、in_progress 可写）；枚举 308→309，映射 294→295，queue 184（枚举已映射），prod-only 410→411；证据 `./docs/audit/2026-11/hrm-training-record-completion-status-guard-2026-11-23.md` | | |
| W5-B（B242 已落地）       | PM 验收计划状态收敛：新建 `acceptance_plan_status.rs`（4 态 pending/in_progress/completed/cancelled，默认 pending，`running`/`done`/`canceled` 别名，completed/cancelled 终态），创建硬编码 `'pending'` 改绑定默认态，更新先查当前态再校验流转（非法值/非法流转 400、终态禁止修改 409），字段绑定归一值；新增 `ck_acceptance_plans_status_standard`（NOT VALID）应用本地库（探针 bogus 被拒、in_progress 可写）；枚举 307→308，映射 293→294，prod-only 409→410；证据 `./docs/audit/2026-11/pm-acceptance-plan-status-guard-2026-11-23.md` | | |
| W5-C 🟡（三批已收口） | 组织字段口径收敛 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W5-C 🟡（三批已收口）`） | — |
| W6-A | 文档盘点与目录说明补齐 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W6-A`） | — |
| W6-B | `docs/modules/` 补到 28 篇 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W6-B`） | — |
| W6-C | 重建 `openapi-aggregated.yaml` 并纳入 DDL | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W6-C`） | — |
| W6-D | a11y 与 design-tokens 之外，补 i18n/decode 接线 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W6-D`） | — |
| W1-2a ✅ | 修脚本后重出权限快照 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-2a ✅`） | — |
| W1-2b | 仅后端存在的权限码分流（补录 / 白名单） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-2b`） | — |
| W1-2c ✅ | 菜单权限码与后端 `security` 对齐（口径已澄清） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-2c ✅`） | — |
| W1-2d ✅ | 仅 DB 存在的权限码分流 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-2d ✅`） | — |
| W1-3a ✅ | erp/scm/srm/wms/mes 路由级权限验收（原 “17 服务零权限” 已不成立，29/29 服务已有声明） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-3a ✅`） | — |
| W1-3b ✅ | hrm/crm/pdm/pm/rd/tms/gis/mobile | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-3b ✅`） | — |
| W1-3c ✅ | integration/monitor/ticket/master-data | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-3c ✅`） | — |
| W1-3 ✅（运行期验收完成） | 全模块非超管矩阵 + 写门根因修复 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-3 ✅（运行期验收完成）`） | — |
| W1-4a ✅（口径修正） | DB 菜单分组被前端消费 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `W1-4a ✅（口径修正）`） | — |
| §14.1 | 财务期初余额 4 项遗留（f64 路径、币种符号、签名等） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `§14.1`） | — |
| §14.2 | 单一率校验 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `§14.2`） | — |
| §17.3 | `200 + success:false` 分批改语义（先加响应头 / 错误码映射） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `§17.3`） | — |

### E. 数据库漂移登记（待确认，不改契约）



| ID | 现象 | 证据 / 复现（只读） | 状态 |
| --- | --- | --- | --- |
| DRIFT-01 ✅ | `mes.production_records.completed_quantity` 曾出现 `numeric`（无 typmod），契约要求 `numeri… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DRIFT-01 ✅`） | — |
| DRIFT-02 ⏸ | 本机 dev 库 `topems` 的 `mobile.documents.file_size` 为 `integer`，账本 `20261007140000`… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DRIFT-02 ⏸`） | — |
| DRIFT-03 ✅ | 本机 `topems_web_smoke` 的 `mes.production_orders.completed_quantity` 为 `numeric(12… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DRIFT-03 ✅`） | — |

### F. 前端真实性与交互纠错（2026-11-19 评估增补；批次 1 + 批次 2 全部完工：F1–F12 均 ✅）

> 依据：
>
> [主模块功能缺陷与前后端补位评估 - 2026-11-19](./docs/audit/2026-11/主模块功能缺陷与前后端补位评估-2026-11-19.md)
>
>  §2.1/§2.2/§2.3。
> 冲突核查：与 W3-B/W3-C（结构去重）、W4-*（组件去重）、§17.3（后端 
>
> `200+success:false`
>
>  语义）均无重叠；本条只做前端数据源与提示语义纠偏，不动接口契约、不加服务。
> 批次：1 = 去 mock + 提示纠错（零后端改动）；2 = 接线 / 隐藏既有能力（依赖后端现状）。
> 纪律：每条独立验收；不得以 “优化” 合并。



| ID  | 批次  | 任务                              | 当前证据（2026-11-19 复核，HEAD `7b1134282`）                                                                                                                                                                                                                                                                                                                          | 验收                                                                                                        |
| --- | --- | ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| F1  | 2 ✅ | 银行账户管理页接真实 API（去掉纯 mock CRUD）   | 页面 `pages/admin/BankAccountManagementPage.tsx` 改为 schema 驱动直连 `bankAccountApi`：list 带 `keyword/status/page/page_size`，按后端字段映射（`branch_name↔bank_branch`、`is_default↔is_primary`），create/update/delete 走 `/api/erp/bank-accounts`，失败抛错（不回退假数据）；`account_type` 字段从 schema 移除（后端 `bank_accounts` 无此列，原 mock 才有）；`mockBankAccounts`/`nextId` 归零                   | 新增 `pages/__tests__/BankAccountManagementPage.test.tsx` 5 用例：字段映射、列表参数、失败抛错、写操作映射全绿；web typecheck 0 error |
| F2  | 1 ✅ | CRM 三个 Redesign 页去 mock 兜底      | `CrmCustomerRedesignPage.tsx:146/311`、`CrmContractRedesignPage.tsx:121`、`CrmOpportunityRedesignPage.tsx:130/292/295`（`setIsMockData(true)` 后返回 `mock*`）                                                                                                                                                                                                       | 三页 mock 常量归零；API 失败显示错误与重试，不再回退假数据                                                                        |
| F3  | 1 ✅ | WMS 盘点页去 mock 兜底                | `WmsStocktakePage.tsx:175`（`mockStocktakes`）、`:314`（`let filtered = mockStocktakes`）、`:379/411`（落库失败仍提示「已降级为本地模拟数据」）                                                                                                                                                                                                                                          | `mockStocktakes` 归零；失败态显式报错                                                                               |
| F4  | 1 ✅ | MES 工单页：去 mock + 修正删除失败提示       | `MesWorkOrderPage.tsx:151`（`mockOrders`）、`:268`（失败返回 mock）、`:284`（\`data                                                                                                                                                                                                                                                                                      |                                                                                                           |
| F5  | 1 ✅ | ERP 采购单页：去 mock + 修正删除失败提示      | `PurchaseOrderPage.tsx:171`（`mockOrders`）、`:301`、`:317`；`:309` 成功与 `:313` `onError`**&#x20;内仍是&#x20;**`toast.deleted`                                                                                                                                                                                                                                         | 同上                                                                                                        |
| F6  | 1 ✅ | 监控告警规则页去 mock 适配器               | `MonitorAlertRulesPage.tsx:251`（`mockApiAdapter` 定义）、`:606`（`apiAdapter={mockApiAdapter}`）                                                                                                                                                                                                                                                                    | 改真实 API 适配器；`mockApiAdapter` 归零                                                                           |
| F7  | 1 ✅ | OA 公告页失败提示纠错                    | `AnnouncementPage.tsx:190/194-197`、`:207/209-211`（`onError` 内仍 `pushToast('success', k45/k46)`）                                                                                                                                                                                                                                                               | 失败提示错误；更新 / 删除失败不出现成功文案                                                                                   |
| F8  | 1 ✅ | 工作流审批页失败提示纠错                    | `WorkflowApprovalsPage.tsx:240/244-247`、`:258/264-267`（同上，k5 /k19）                                                                                                                                                                                                                                                                                            | 同上                                                                                                        |
| F9  | 2 ✅ | 文件中心 501 端点回收（**范围已修正**）        | 后端 `manage.rs` 6 个 handler 仍固定 501（`set_file_permissions:1167`、`get_file_permissions:1186`、`get_shared_files:1203`、`get_file_stats:1222`、`export_files:1247`、`search_files:1265`）；前端按验收口径收口：`api/file/index.ts` 删除 `getPermissions`/`revokePermission`/`getSharedFiles`/`getStats`/`export` 五个 501 封装及关联类型，文件头加契约说明（检索走 `list({search})`，禁止调 `/files/search`） | 全仓 `fileApi.*` 调用点 = 0（仍为 0）；不导出即不可误用；后端补齐后单批放开                                                           |
| F10 | 1 ✅ | IAM 权限定义写入口隐藏（权限为迁移种子，后端固定 501） | 前端 `api/iam/permission.ts:13/20/24`（create/update/delete）；后端 `svc/unified-core/src/modules/iam/permission.rs:183-210`（`PUT/DELETE /permissions/{id}` 明确 501，注释「权限定义为系统种子数据」）                                                                                                                                                                                  | 权限页只读；新增 / 编辑 / 删除按钮与调用点归零                                                                                |
| F11 | 1 ✅ | 增加前端 mock 回归门禁                  | 现无规则（`scripts/ci/` 下无 `*mock*` 脚本）；8 页 mock 可复发                                                                                                                                                                                                                                                                                                               | 生产构建路径禁止 mock 兜底（仅允许 `import.meta.env.DEV`）；CI 扫描违规即红，并用一条构造用例验证能拦住                                       |
| F12 | 2 ✅ | 存量 mock 兜底清理                    | 18 处 / 12 文件全部清除：AI 提示词库接 `listPromptTemplates`+`togglePromptFavorite`+`deletePromptTemplate`+`usePromptTemplate`；BI 报表接 `fetchReports`；ERP 销售订单、HRM 考勤 / 员工 / 绩效、QMS 审核 / 8D / 质检 / 不合格、移动质量、报表中心均改为失败抛错；`testGenerator` 局部变量改名消除误报                                                                                                                          | `node scripts/ci/check-frontend-mock-fallback.mjs` = 0 违规（基线 0 条），仅保留 “新违规阻断” 能力                          |

> 本批刻意不包含：EHS 职业健康域（需业务拍板，见评估 §2.5）、AI 用量计量 / MES 成本 / GIS 轨迹 / SRM 条款（后端半成品，见 §2.4）、文件中心与合并报表的后端实现。
> 门禁影响：
>
> `facts:check`
>
>  已于 2026-11-19 核销为绿（62 项一致）；本批新增 F12 与状态标记只改变 
>
> `todo_lines`
>
> ，提交前重新生成 
>
> `docs/quality/facts-latest.json`
>
>  即可保持一致。



***

## 2. 决策建议（用户已授权：一步到位 + 通用，每条只给一个结论）

> 授权口径：不再逐条回问，按「一次改到终态、不新增分叉 / 例外、其他服务可照抄」给唯一方案并实施。
> DEC-04 按原注明方式（不阻塞步骤）一并定案。DEC-14（对外推送）已于 2026-11-19 完成，移入 §5。



| ID | 推荐结论 | 一步到位 + 通用 | 影响面 | 验证判据 | 解除阻塞 | 风险 / 时机 |
| --- | --- | --- | --- | --- | --- | --- |
| DEC-01 | 全面改为「每请求一个作用域事务」，删除请求级 / 作用域双轨，业务只允许 `Db::scope*` | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-01`） | — | — | — | — |
| DEC-02 | `rs` 等 24 表一次性 `SET SCHEMA archive`，不留兼容视图 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-02`） | — | — | — | — |
| DEC-03 | 拆为 `finance:<domain>:write/read`，`finance:admin` 只留给超管角色 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-03`） | — | — | — | — |
| DEC-04 | 缺租户 / 缺关联一律显式失败，禁止 graceful fallback，失败写死信并告警 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-04`） | — | — | — | — |
| DEC-05 | DB 层一次性改名（31 组同名菜单），不保留前端别名 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-05`） | — | — | — | — |
| DEC-06 | 删除 35 个 dashboard 幽灵菜单（无路由 / 权限码消费即删） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-06`） | — | — | — | — |
| DEC-07 | 存量数据统一按「权威源 + 租户归属」修：能定位的 UPDATE，不能定位的软删并留证 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-07`） | — | — | — | — |
| DEC-08 | 关闭 LEG-05/07/08（已被 mdm 权威源等专项覆盖）；LEG-04 并入 W5-B；LEG-09 时间列独立小批 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-08`） | — | — | — | — |
| DEC-09 | 以 DB CHECK 为唯一源，后端枚举 / 前端常量由 OpenAPI 生成并比对 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-09`） | — | — | — | — |
| DEC-10 | 执行文档目录 34→6 重组，不建转发文件，靠 git 历史与根 INDEX | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-10`） | — | — | — | — |
| DEC-11 | lims 那 1 行软删，登记为测试残留（取证无业务外键引用） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-11`） | — | — | — | — |
| DEC-12 | 三项一次收紧：`core_tenants` 仅系统通道读；`iam.core_permissions` 删表（public 唯一源）；`membership.i… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-12`） | — | — | — | — |
| DEC-13 | 不删 QMS 3 表（`svc/qms` 2 个文件引用），补严格 RLS + FORCE，纳入 P1 首批 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-13`） | — | — | — | — |
| DEC-15 | 平台语料 5 表归一为哨兵租户 + 平台通道读，不保留 `rls_global_read` | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `DEC-15`） | — | — | — | — |



***

## 3. 需要生产窗口



| ID | 任务                                                                                                                                                                                                                             | 前置                                                                                                | 窗口内动作                        | 回滚 / 验证                                                 |
| -- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- | ---------------------------- | ------------------------------------------------------- |
| P1 | 剩余宽松 RLS 分 8 批收紧（克隆口径 226 宽松 / 12 allow\_all / 81 无策略）                                                                                                                                                                         | DEC-01/12/13/15（已定案）、W7-A                                                                         | 每批单事务 apply，短事务提交            | 每批 A/B 对抗查询；异常即回滚                                       |
| P2 | 44 条待上生产迁移（版本 > `20261115130000`）                                                                                                                                                                                              | A3                                                                                                | 按依赖顺序分批 apply                | 比对 `_sqlx_migrations` 与 DDL 指纹                          |
| P3 | 零租户写入口收口（`access_log`/`login_log`）                                                                                                                                                                                             | W7-A、DEC-11                                                                                       | 代码先上、策略后上                    | 写入量监控                                                   |
| P4 | 生产只读复核（权限三源、RLS 计数、零租户）                                                                                                                                                                                                        | 无（可最先做）                                                                                           | 只读查询                         | 输出报告，不改数据                                               |
| P5 | 财务网关切换（按 DEC-03 推荐：拆域码）                                                                                                                                                                                                        | DEC-03（已定案）                                                                                       | 先加码，双写观察一个版本                 | 保留旧网关开关                                                 |
| P6 | wms B 路线（DEC-WMS-B-01/02/03）                                                                                                                                                                                                   | 独立上线窗口 + 20 线程同 SKU 压测 + 业务方书面 p99 / 锁等待阈值，三项均未就绪（`repo-wide-rls-pool-closure-2026-11-18.md:253`） | 按既定 B 路线改造并压测                | 压测读数达书面阈值；可回退旧路径                                        |
| P7 | 线下收紧的 RLS 策略回迁为正式迁移：按 [生产 vs 仓库全量差分普查](docs/database/rls-prod-vs-repo-census-2026-11-18.md) §3.2 的 318 张表逐表生成前向迁移（`DROP/ALTER POLICY tenant_isolation_*` → 严格 `rls_tenant_isolation`），不保留 `tenant_id IS NULL`、全零租户与空串 GUC 放行分支 | P7 只登记；实施需先完成 P1 口径对齐、55 张「生产 RLS 关闭」表访问路径确认；8 张 `erp` 合并报表族需业务定性（集团可见 vs 单租户）                    | 单独开窗，分批单事务 apply，每批 A/B 对抗查询 | 重建库策略集与线上严格口径一致；`bi.audit_logs` 的 allow\_all 同步收紧；异常即回滚 |

#### P7 归属结论（2026-11-19，只出草案）



* **权限表权威归&#x20;**`iam`：`public.tool_permissions` 生产不存在；`public.tenant_permissions` 与 `iam` 副本均 0 行；代码已显式 `iam.` 前缀。

* **批 0/1 复用既有迁移**：批 0 由 `20261118090000/093000/100000/103000/112000/113000/123000/124000` 覆盖 12/14；批 1 由 `20261102220000` 覆盖 11/11，不重写。

* **新增仅两条**，版本接在仓库最大值之后：`20261119000001`（`iam` 两表 `id` 补 IDENTITY）、`20261119000002`（`public.core_file_permissions` / `public.monitor_thresholds` 严格 RLS 幂等兜底）。

* **历史迁移受控修改**：`20261007000012_align_rebuild_selfheal.sql` 的 iam DROP 改为幂等建表，已登记 `database/migration-exemptions.json`；理由与改前事实见 [草案与演练文档](docs/database/iam-permission-ownership-drafts-2026-11-19.md)。

* **窗口顺序**：`20261118160000` → `20261119000001` → `20261119000002`，单事务 apply；隔离库 `topems_scratch_20261119` 已演练 apply + rollback 并 drop。

* 状态：**未应用生产、未开窗、未换二进制**。

#### P7-RLS-EMPTY-GUC 实证（2026-11-19，只读）



* **76 张是重放中间态，不是终态**：本地 `topems_web_smoke`（720 条迁移，`max=20261118160000`）中，普查列的 76 张表**均已收紧为严格 B 范式**，含 `= ''` 分支的计数为 0；全库 958 张策略表含该分支的也为 0。差异来源是 `2026111x` 起的 fail-closed 系列（如 `20261114202000_erp_crm_portal_rls_fail_closed_8.sql`）。

* **318 张同理，修正为 0**：普查的仓库侧（1181 条 / 1031 表）取自 `20261115142500` 前后快照，未含此后 21 个策略收紧迁移；用终态（1051 条 / 958 表）对生产镜像 `topems_prod` 重算，仓库更宽松 = **0 张**，318 张中 317 张已严格、`bi.audit_logs` 两侧同为 `USING (true)`。中间态对照 `m2_dryrun_20261116` = 290 张，可复现。

* **代码侧无显式空串**：所有设置点 bind `Uuid` 字符串；唯一空串来源 `rls_tenant_value`（superuser）被转成 `RESET app.tenant_id`（`svc/unified-core/src/middleware/tenant_rls.rs:217`、`:319`），不是 `SET ''`。

* **真实风险在策略侧**：PG18 实测 `SET` / `SET LOCAL`（含 COMMIT/ROLLBACK）/ `RESET` 之后，`current_setting('app.tenant_id', true)` 返回 `''` 而非 NULL；池化连接复用后多数读到 `''`，宽松策略即可在正常路径整表放行。

* **代码触达**：76 张中 A=67（有 SQL 引用）、B=1（`erp.voucher_items` 仅 i18n）、C=8 无任何代码路径（`iam` 6 张 `*_dashboard_snapshots`、`master_data.mdm_critical_functions`、`public._archive_core_workflow_versions`）。

* **风险等级**：当前仓库终态 / 生产快照 **低**；历史或回退态 **高**。

* **后续（未动手）**：策略侧删除 `= ''` / `tenant_id IS NULL` / 全零分支并加 CI 形态门禁；不建议只在 GUC 设置侧拒绝空串（覆盖不了池化隐式 `''` 与第三方客户端）。

* 文档：[RLS 空串 GUC 可达性实证](docs/database/rls-empty-guc-reachability-2026-11-19.md)。

#### OpenAPI 聚合产物入库策略（2026-11-19，待评估）



* **现状**：`docs/api/openapi-aggregated.yaml` 仓库版 12216 行（聚合 3 个服务 / 116 个端点）；本轮重新生成后为 98525 行（27 个服务 / 3003 个端点、1018 个 Schema），单文件增量约 +97049 行。

* **问题**：产物随覆盖服务数线性膨胀，评审不可读、合并冲突高发，任何服务 `api-docs` 变动都会产生巨量 diff。

* **待评估**：停止把聚合产物纳入版本库，改由 CI 在发布流水线中生成并作为构建产物发布；仓库只保留生成脚本（`scripts/openapi/generate.sh`、`scripts/openapi/aggregate.py`）与基线。

* **状态**：本轮未提交该 yaml（工作区已回退到 HEAD），仅登记待办。

### 3.1 第 0 波执行读数（2026-11-17，已完成）

只读口径：本地 `topems_prod`（无远程生产凭据），全程 SELECT，无 DDL / 写入。



| 项         | 读数                                                                            | 判据                                                                                                           |
| --------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| A1 构建止血   | 默认 `cargo check --workspace` 通过，2m48s（全新 `CARGO_TARGET_DIR`）                  | `Cargo.toml`/`.cargo/config.toml` 的 dev `strip="none"` 生效；根因是全局 `~/.cargo/config.toml` 也设了 dev strip，仓库内显式覆盖 |
| A5 权限脚本   | `DSN 来源：.env:DATABASE_URL`、`DB 来源：live`、FE 445 / BE 619 / **DB 1021** / ∩ 138 | 原 DB=12 是进程环境 `DATABASE_URL`（test\_runner 库）抢占；已改为 `.env` 优先并显式标注降级                                          |
| P4 迁移账本   | `max(version)=20261117235500`、`count=704`、`failed=0`                          | 本地 prod 账本无失败记录                                                                                              |
| P4 RLS 普查 | 目标表 992：严格 874 / 宽松 8 /allow\_all 16 / 他类 7 / 无策略且未开 RLS 87                   | 与 `repo-wide-rls-pool-closure-2026-11-18.md:13`（573/290/13/92）不一致，差异源于该文快照库不同，以本轮读数重建基线                      |
| P4 零租户    | `core_users/core_roles/core_menus/core_tenant_users` 零租户均 0 行                 | `lims` 1 行仍按 DEC-11 待处理                                                                                      |

### 3.2 第 1 波执行读数（2026-11-17）



| 项               | 读数                                                                                                                      | 判据                                                                                                                                                                                          |
| --------------- | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A2 clippy       | `cargo clippy --workspace --all-targets -- -D warnings` 通过（2m47s）                                                       | 4 crate / 8 处：`ai`、`master-data`（2 处）、`search`（2 处，审计漏记）、`crm`（转化率改 SQL 内 `::float8`）；全部 `try_from(...).unwrap_or(MAX)` 或显式 `f64`，无 `#[allow]`、无 lint 降级                                    |
| A4 假绿根因         | `check-api.cjs` 的 `runScriptForAudit` 未传 `--apply` → P6/P7 生成器只打印不落盘；\`readJson (p6-red.json)                           |                                                                                                                                                                                             |
| A4 P6 RED       | 8 → 0（GREEN 1002→1010，AMBER 1，YELLOW 0）                                                                                 | 8 条均非前端 / 后端缺陷：后端端点在 `svc/monitor/.../settings.rs`、`svc/tms/.../analytics.rs` 齐全；前端函数在 `api/monitor/index.ts`、`api/tms/analytics.ts` 齐全；根因是 `p6-api-audit-v5.cjs` 不识别裸简写属性（6 条）与嵌套对象方法（2 条） |
| A3 facts:check  | 12 项漂移 → 0（96 项一致）                                                                                                      | 真修：删 2 个 stale key、登记 `20261116180000`；快照过期：TODO 重写（781→308 行）、allowlist 96→107（107 条均带 reason，unregistered=0）、schema\_prefix 观测值（`new_violations=0`、`hard_fail=0`，属代码演进非回归）                |
| A3 check:ledger | 4 本账本 `stale 0 / unregistered 0`，通过                                                                                     | 2 个 stale key 是 `help/mod.rs` 的 `core_faqs`/`core_guides`：该文件已无 SQL，死条目删除；`faq.rs`/`guide.rs` 条目保留                                                                                          |
| A3 gen-manifest | `registered=167 / unregistered_pending=0 / missing_on_disk=0`，无漂移                                                       | `20261116180000` 生产账本已应用（`success=t`，704 行 /max 20261117235500），两表 `tenant_id NOT NULL`+RLS+FORCE + 各 1 策略经只读核验；登记为 `status: applied`，非待应用                                                  |
| A4 剩余红灯         | `p7.not_legal=375`（P6 修复后同一次生效）→ 已由 E1-4 清零                                                                             | 后端 `core_permissions` 已含全部前端使用码，缺的是 `apps/web/src/config/permissions.ts` 静态声明；按拍板走 A 补真源                                                                                                    |
| E1-4 真源         | `permissions.ts` 生成块 `CORE_PERMISSION_CODES` 1096 条，`--check` 幂等（两次跑输出一致）                                               | 源 =`database/migrations` 中 32 个含 `core_permissions` 的文件（56 INSERT / 1 DELETE / 6 UPDATE 按序模拟），剔除与码同形的 resource 串；不读生产库                                                                      |
| E1-4 门禁         | `gen-permissions --check` 接 lefthook `perm-codegen`（改动 migrations /permissions.ts/ 生成器时触发）与 CI `permission-matrix-gate` | 补充：`check-api.cjs` 实测 `p6.red=0 / p7.not_legal=0 / p7.mismatch=0`，`EXIT=0`                                                                                                                  |



***

## 4. 执行次序（与审计 §8 同源）

> 展开依据：
>
> `docs/audit/2026-11/项目审计与实施方案-2026-11-17.md`
>
>  §8.1~§8.7。编号对应关系：审计 §8.2 的 B1=W7-A、B2=W7-B、B3=DEC-13、B4=W2-D、B5=W2-B、B6=W2-§17.2。
> `DEC`
>
>  列非空 = 该步的实现口径由该条决策确定（DEC-01~DEC-15 已定案，结论见 §2，不再回问）；空 = 与决策无关。DEC-04 不阻塞任何步骤，随 pdm 批次顺手实施。
> **2026-11-18 优先级重排（现行）**
>
> ：今日收敛的 A–G 七组待办与本节旧序列已合并为统一执行次序，
> 见 
>
> [待办优先级与执行次序 - 2026-11-18](./docs/audit/2026-11/待办优先级与执行次序-2026-11-18.md)
>
> 。
> 该文档给出逐项前置、是否拍板、是否触生产、可逆性、S/M/L 与验收判据，以及波次与停手条件。
> 本节以下内容保留为历史五波视图；新任务以该文档为准，不再按 §4.1/§4.2 的旧编号排期。

### 4.1 五波总览



```
第 0 波（随时可起，互不依赖）
  E0-1 P4 生产只读复核   E0-2 A1 去 strip   E0-3 A5 权限脚本 schema

第 1 波 门禁底座（A1 先行）
  A1 ─► A2 ─► A4            A5 ─► A3 ─► A6            A7 独立

第 2 波 测试与 CI
  A1/A2 ─► C1 ─► C2 ─► C3        C4（ci.yml）   C5（前端）独立
  A1~A4 绿 + C4 ─► C6 首次 CI 基线（阻塞于账号计费，非代码）

第 3 波 数据面（跨服务并行，同服务服务锁互斥）
  W2-A1 ─► W2-A3
  W2-B1 ─► B2 ─► B3 ─► B4 ─► B5 ─► B6
  W2-B3 ─► W2-C1..C3        W2-B 全绿 ─► W2-D1 断言 ─► W2-D2/D3
  W7-A（与 W2-B 逐服务互斥）─► W7-B（DEC-15，需 P4 读数）
  W2-§12.6、B43-09 独立

第 4 波 结构重构（与第 2/3 波并行）
  W3-B ─► W3-C；W3-D、W4-A/B/C/D 并行
  W1-2a ─► W1-2b/c/d ─► W1-3a ─► W1-3b ─► W1-3c；W1-4a 与 W1-2a 同起
  W1-4b(DEC-05)、W1-4c(DEC-06)、W1-5a(DEC-02) 三项待拍板
  W5-B(DEC-09) ─► W5-C；W6-A ─► W6-B/C/D；W6-E(DEC-10)
  §14.1、§14.2、§17.3、B43-11..17(DEC-07)、LEG-04..09(DEC-08) 独立

第 5 波 生产窗口
  P2（A3 后）  P1（DEC-01/12/13/15 + W7-A/W7-B）  P3（W7-A + DEC-11）
  P5（DEC-03）  P6（wms 三项前置）
```

### 4.2 步骤序列



| 序 | 步骤 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `序`） | — | — |
| --- | --- | --- | --- | --- |
| E0-1 ✅ | P4 生产只读复核（已完成 2026-11-17） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E0-1 ✅`） | — | — |
| E0-2 | A1 dev `strip="none"`（已完成 2026-11-17） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E0-2`） | — | — |
| E0-3 ✅ | A5 权限脚本 DSN 优先级与降级标注（已完成 2026-11-17） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E0-3 ✅`） | — | — |
| E0-4 | 78 处未限定 schema 的 `CREATE TABLE` 定性（已完成 2026-11-18），见 [docs/quality/unqualified-c… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E0-4`） | — | — |
| E1-1 | A2 修 clippy（已完成 2026-11-17） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E1-1`） | — | — |
| E1-2 | A4 API 闸门去 `--dry-run` + 修 check-api 假绿 + P6 解析器（已完成 2026-11-17） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E1-2`） | — | — |
| E1-3 | A3 账本 / 登记 /allowlist（已完成 2026-11-17） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E1-3`） | — | — |
| E1-4 | p7 `not_legal` 补真源：以 `core_permissions` 迁移为唯一源生成 / 校验 `apps/web/src/config/permi… | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E1-4`） | — | — |
| E1-5 | A6 文档死链与过期读数 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E1-5`） | — | — |
| E1-6 | A7 LEG-13 残余核实 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E1-6`） | — | — |
| E1-7 | A8 69 条模块级权限码非迁移种入溯源与收敛 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E1-7`） | — | — |
| E2-1 | C1 裸 `#[ignore]` 补原因（lib→svc 分批） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E2-1`） | — | — |
| E2-2 | C2 PG 用例改显式 feature | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E2-2`） | — | — |
| E2-3 | C3 清 early-return 伪绿 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E2-3`） | — | — |
| E2-4 ✅ | C4 合并 `cargo-test`/`rust-test` | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E2-4 ✅`） | — | — |
| E2-5 | C5 拆 `PluginManager.test.ts` | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E2-5`） | — | — |
| E2-6 | C6 首次 CI 基线 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E2-6`） | — | — |
| E3-1 | W2-A1 去 3 处 `SEARCH_PATH` 读取 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-1`） | — | — |
| E3-2 | W2-A3 CI 禁 `set_var` | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-2`） | — | — |
| E3-3 | W2-B1 mes 前缀归零 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-3`） | — | — |
| E3-4 | W2-B2 unified-core | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-4`） | — | — |
| E3-5 | W2-B3 finance | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-5`） | — | — |
| E3-6 | W2-B4 lims+analytics | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-6`） | — | — |
| E3-7 | W2-B5 pdm+erp | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-7`） | — | — |
| E3-8 ✅ | W2-B6 其余模块 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-8 ✅`） | — | — |
| E3-9 ✅ | W7-A 业务裸池收口（静态余 26 均为内部 / 误报） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-9 ✅`） | — | — |
| E3-10 ✅ | W2-C1..C3 停直连 `erp.opening_balances` | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-10 ✅`） | — | — |
| E3-11 ✅ | W2-D1 零运行时 DDL 断言 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-11 ✅`） | — | — |
| E3-12 ✅ | W2-D2/D3 逐服务迁走运行期 DDL | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-12 ✅`） | — | — |
| E3-13 ✅ | W2-§12.6 WS 消费组默认值区分 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-13 ✅`） | — | — |
| E3-14 ✅ | B43-09 非 HTTP 入口租户上下文评估 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-14 ✅`） | — | — |
| E3-15 ✅ | W7-B 平台语料 5 表归一 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E3-15 ✅`） | — | — |
| E4-1 ✅ | W3-B 清 `pages/` 残留 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-1 ✅`） | — | — |
| E4-2 ✅ | W3-C `@/pages/*` 收敛 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-2 ✅`） | — | — |
| E4-3 ✅（口径修正） | W3-D schema 三分 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-3 ✅（口径修正）`） | — | — |
| E4-4 ✅ | W4-A `DataTable`、W4-C `StatusBadge` 去重 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-4 ✅`） | — | — |
| E4-5 ✅ | W4-B 表单字段收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-5 ✅`） | — | — |
| E4-6 ✅ | W4-D eslint 跨层 import 规则 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-6 ✅`） | — | — |
| E4-7 | W1-2a 修脚本后重出权限快照 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-7`） | — | — |
| E4-8 | W1-2b/c/d 权限码分流与对齐 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-8`） | — | — |
| E4-9 | W1-3a/b/c 路由级权限验收（按服务清单三批） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-9`） | — | — |
| E4-10 ✅ | W1-4a 菜单分组被前端消费 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-10 ✅`） | — | — |
| E4-11 | W1-4b 同名菜单收敛 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-11`） | — | — |
| E4-12 | W1-4c dashboard 幽灵菜单定性 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-12`） | — | — |
| E4-13 | W1-5a/b/c 遗留 schema 归档 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-13`） | — | — |
| E4-14 | W5-B 状态枚举单一源 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-14`） | — | — |
| E4-15 | W5-C 组织字段口径收敛 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-15`） | — | — |
| E4-16 | W6-A 文档盘点与目录说明 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-16`） | — | — |
| E4-17 | W6-B/C/D 模块文档、OpenAPI、i18n/decode | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-17`） | — | — |
| E4-18 | W6-E 目录 34→6 重组 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-18`） | — | — |
| E4-19 | §14.1 期初余额 4 项 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-19`） | — | — |
| E4-20 | §14.2 单一率校验 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-20`） | — | — |
| E4-21 | §17.3 `200+success:false` 改语义（分批） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-21`） | — | — |
| E4-22 | B43-11/12/13/15/16/17 存量数据处置 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-22`） | — | — |
| E4-23 | LEG-04/05/07/08/09 批次去留 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-23`） | — | — |
| E4-24 | W2-§17.2 作用域 API 收敛（审计 B6） | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E4-24`） | — | — |
| E5-1 | P2 待上生产迁移 44 条 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E5-1`） | — | — |
| E5-2 | P1 宽松 RLS 8 批收紧 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E5-2`） | — | — |
| E5-3 | P3 零租户写入口收口 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E5-3`） | — | — |
| E5-4 | P5 财务网关切换 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E5-4`） | — | — |
| E5-5 | P6 wms B 路线 | 证据见 [TODO-执行证据-2026-11.md](docs/audit/2026-11/TODO-执行证据-2026-11.md)（搜 `E5-5`） | — | — |

### 4.3 并行与互斥



* **可并行**：E0-1/2/3；E1-3 与 E1-2 两条支线；E2-1/E2-4/E2-5；第 3 波跨服务（W2-B 与 W7-A 不同服务时）；第 4 波整体与第 2/3 波。

* **硬串行**：A1→A2→A4；A5→A3→A6；C1→C2→C3；W2-B1→…→B6；W2-D1→D2/D3；W3-B→W3-C；W1-2a→2b/c/d→3a→3b→3c；P1 各批之间。

* **文件 / 资源互斥**：`svc/<svc>/src/**` 受服务锁；`ci.yml` 单写者（C4 与门禁接线不同批）；`database/migrations/**` 与 `migration_manifest.yaml`+`checksums.txt` 单写者（W2-D、P2、E5-2 不得并行）。

* **顺序可调的仅两处**：E1-2（A4）若前端调用修复量大，可在 E2 之后再落地闸门；E3-14（B43-09）为只读评估，可挪到第 4 波任意空档。



***

## 5. 已关闭条目索引（本轮判定）

> 依据与证据见审计文档 §7；本节只保留 ID 与一句话理由，便于回查，不再展开。



| 条目                        | 判定  | 理由摘要                                                           |
| ------------------------- | --- | -------------------------------------------------------------- |
| W1-0                      | 已完成 | 菜单 SQL 已限定 `public.`，回归用例 `menu_e2e.rs:302`                    |
| W1-1a/b/c                 | 已完成 | 迁移 `20261107000044-46`；克隆库 bi 12 /im 2 /mobile 12              |
| W2-0                      | 已完成 | `AMBIGUOUS=0`、`CROSS_SCHEMA=0`                                 |
| W2-A2                     | 已完成 | `set_var("SEARCH_PATH")` = 0 处                                 |
| W2-B0                     | 已完成 | monitor 5 条均为 `SEARCH_PATH_DEPENDENT`                          |
| W3-A                      | 已完成 | `modules/`=0，`module-configs/`=36                              |
| W5-A                      | 已失效 | `packages/shared-constants` 不存在，引用 0                           |
| W7-0..W7-5                | 已失效 | 旧批次基线 553/169/278 已被 340 裸池口径取代                                |
| §12.5                     | 已完成 | `20261115142300` 补 13 列                                        |
| §12.7-1/2                 | 已完成 | 角色写与权限查询均已走作用域事务                                               |
| §16.1/16.2                | 已失效 | 记录性内容，无待办动作                                                    |
| §16.3                     | 已完成 | WS 路径、BFF 桥、帧签名三项均落地                                           |
| §17.4                     | 已完成 | E2E 已修                                                         |
| LEG-02                    | 已失效 | 已引入连接池预算，非 “每服务 2”                                             |
| LEG-06                    | 已失效 | 1620 基线已被 340 取代                                               |
| LEG-10                    | 已完成 | `hrm.companies` 1 行；mobile 已接 `shared-service-client`          |
| B43-01..08                | 已失效 | 基线口径更新，批次已执行                                                   |
| B43-18                    | 已失效 | 本轮已跑 typecheck / 单测 /cargo check/clippy                        |
| DEC-K11/K12/M2-02/M3/SRCH | 已定案 | 结论转入纪律，不再作为待办                                                  |
| LEG-01                    | 已改写 | 备份缺失导致子项无法复核，已并入现行 W1/W3/W4/W6 分区                              |
| LEG-03 / LEG-11 / LEG-12  | 并入  | 分别对应 W2-D1..D3、A3、W6-C，不再单列                                    |
| B43-10                    | 转纪律 | iam 禁动区约定写入 §6                                                 |
| B43-14 / DEC-M2-01        | 并入  | 分别对应 P1 的 A/B 对抗验证与 P1 剩余策略收紧                                  |
| DEC-14                    | 已完成 | 2026-11-19 分 4 批推送完毕，`origin/main..HEAD`=0；「CI 一次全绿」未达成，原因转 C6 |



***

## 6. 执行纪律



1. **服务锁**：同一服务同一时间只允许一个批次改 `svc/<svc>/src/**`；完成验收后再移交。

2. **门禁先绿**：A 批未完成前，任何 “已验证” 结论都不成立；禁止再用 `strip=none` 之类临时覆盖作为收尾证据。

3. **不跳钩子**：不 `--no-verify`、不 `LEFTHOOK=0`；门禁红就修，不写 “已知问题” 放行。

4. **迁移纪律**：不修改已应用迁移字节；新迁移必须同时更新 manifest/checksums；生产只读，窗口外不做 DDL。

5. **权限口径**：模块入口用 `require_module_access("<模块>")`，不得用 `"<模块>:admin"` 顶替模块门。

6. **iam 禁动区**（B43-10）：`unified-core/iam` 的写入路径不得绕过 `iam_write_scope` + `check_role_write_target`；无拍板不入场。

7. **占位不合并**：本文件中每个 ID 对应一件可独立验收的事；执行时可拆批，但不得把两件事合并成一条 “优化”。

8. **每批留证**：提交信息写明批次 ID 与 before/after 读数；涉及数据库的批次附只读核对 SQL 与结果。

## 7. 仓库卫生记录（2026-11-19，已完成，留证不重开）

> 依据：
>
> `docs/security/dependabot-local-audit-20261119.md`
>
>  §6–§9、
>
> `docs/security/audit-ignore-registry.md`
>
> 。本节只记录已关闭动作与可复现命令，不再作为待办。

### 7.1 依赖漏洞（GitHub 口径归零）



* Dependabot open alerts：**0**（`gh api 'repos/paulwy/TOPEMS/dependabot/alerts?state=open&per_page=100' --jq 'length'`）。

* 桌面端 `zip 8.6.0` 曾有 1 critical + 4 high：升级顺序是先 `zip@9.1.3 → 9.7.3`，再 `libsodium-sys-stable@1.24.3 → 1.24.6`；反序会报 `all possible versions conflict`（`tauri-plugin-updater` 把锁锚在 9.1.3）。

* 三条 Rust advisory 仍在上游未发版状态（`crypto-bigint 0.5.5`、`rsa 0.9.10` 已 vendor 私有补丁、`libsqlite3-sys 0.30.1` 全仓零特性未编译），逐条证据见审计文档 §7。

### 7.2 构建链根因与守卫



* `deploy/docker/Dockerfile.server` 漏 COPY `vendor/`，而 `[patch.crates-io] rsa = { path = "vendor/rsa" }` 是解析期强依赖 → 镜像必失败；已补 `COPY vendor/ ./vendor/`。

* 新增两道可机械验证的门禁：`scripts/ci/check-docker-build-context.py`（pre-push `docker-build-context`）与 `scripts/ci/check-rust-audit-invariants.py`（pre-push `rust-audit-invariants` + CI `rust-audit` step）；两套均做过反向验证（删行 / 注入探针即红）。

### 7.3 RLS 策略快照口径（以限定名为准）



* 根因：`pg_policies.qual/with_check` 由 `pg_get_expr` 渲染，输出受**会话&#x20;**`search_path` 影响；本机 `mes,public` → 裸名，演练 / CI 固定 `pg_catalog` → `mes.process_flows`。语义与 OID 相同，纯文本差异。

* 口径：生成器 `scripts/ci/lib/rls-policy-snapshot.mjs` 统一注入 `PGOPTIONS="-c search_path=pg_catalog"`；快照按限定名入库；`finance_u8_import_records` 的 2 条新策略保留；**不手工改快照文本**。

* 复核：`MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor` → `[5/6] Gate RLS-SNAP PASS`（798 表 / 810 策略）；改后只读重跑 61s 亦 PASS。2026-11-20 新增 `[6/6] Gate MENU-PERM`，演练总耗时 83s，341 个菜单码 PASS。

### 7.4 分支与历史卫生



| 项    | 结果                                                                                                       | 可还原性                                                                           |
| ---- | -------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| 本地分支 | 15 → 3（`main`、`w7-b4-wms-rls-window-runbook`、`wcs-save-20261012`）                                        | `~/TOPEMS-local-branches-archive-20261119.bundle`（177M，`git bundle verify` 通过） |
| 远端分支 | 31 → 3（`main`、`fix/i18n-placeholder-cleanup`、`w7-b4-wms-rls-window-runbook`）                             | `~/TOPEMS-remote-branches-archive-20261119.bundle`（128M，同样 verify 通过）          |
| 判定依据 | 12 个 `--merged origin/main`；9 个 `git cherry` 未合入 = 0；6 个重写前备份（落后 7235 个提交）经业务确认后删除                       | 删前均已打包                                                                         |
| 仓库体积 | `git gc --prune=now` 后 `.git` 339M → 232M；整仓 5.4G（`node_modules` 1.7G / `releases` 1.6G / `target` 1.4G） | —                                                                              |
| 密钥扫描 | `gitleaks-full`（CI 口径 `--remotes`）8893 commits / 773MB / 51s，`no leaks found`                            | —                                                                              |
| 本地归档分支 | `w2d2-local-archive`、`scope-local-archive`：**保留不推**（不入远端、不参与合并，仅作本地追溯）                              | 保留原分支；不打包、不删除                                                              |

### 7.5 CI 红的唯一原因与发布判据



* 所有 workflow 的 job 注解均为 `The job was not started because recent account payments have failed or your spending limit needs to be increased`：**job 未启动**，与代码无关，只能账号侧处理（Settings → Billing & plans）。

* 计费恢复前，发布判据改为：**本地 pre-push 门禁全绿 +&#x20;**`gitleaks-full`**&#x20;PASS + drill&#x20;**`[5/5]`**&#x20;PASS**；CI 绿不可作为依据。计费恢复后执行 C6 建立基线即可；§0.1 中 `facts:check` / `check:ledger` 两项已于 2026-11-19 核销为绿。
