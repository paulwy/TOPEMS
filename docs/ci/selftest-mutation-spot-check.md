# 门禁自证的 mutation 抽查（2026-12-07）

## 为什么需要这一层

门禁自证已经有四道防线，本文件记录第四道：

1. `--selftest`：脚本自带夹具，证明判据「坏样本红 / 好样本绿」。
2. 覆盖率账本（`gate-selftest-coverage.py --check`）：证明每条门禁有自证，且进了 runner。
3. runner 标记断言（`run-gate-selftests.sh` 的 `run()`）：证明自证**真的执行了**（rc=0 且输出带自证标记），堵「静默忽略 --selftest」的空转。
4. **mutation 抽查（本层）**：selftest 的夹具与实现同源、同时写错时，第 1 层仍然全绿。这里用**外部独立构造**的坏输入再验一遍 red 支——门禁必须红，干净输入必须放行。

## 当前覆盖（23 类，已覆盖全部「可外部注入」门禁）

| case | 坏输入 | 门禁命令 | 期望 |
|---|---|---|---|
| `destructive-sql` | `DROP TABLE public.core_menus;`（无豁免标记） | `check-destructive-sql.mjs --check-file <tmp> --strict` | rc≠0 且输出含 `drop_table` |
| `hardcoded-passwords` | `PASSWORD=admin123` | `check-hardcoded-passwords.mjs --paths scripts/ci/.mutation-probe/dirty.sh` | rc≠0 且含 `weak-admin-default` |
| `menu-consistency` | 重复 navItems code + 基线缺条目（`MENU_AUDIT_ROOT` 临时仓） | `audit_menu_consistency.py --gate` | rc≠0 且含 `orphan_FE` |
| `design-tokens` | `style={{color:'#ff0000'}}`（`GATE_SCAN_ROOTS` 临时目录） | `check-design-tokens.cjs --strict` | rc≠0 |
| `nav-route` | 导航多出 `billing`，路由/映射未注册（`GATE_WEB_ROOT`） | `check-nav-route.cjs --strict --json` | rc≠0 且含 `billing` |
| `icons` | 引用 `IconThatDoesNotExistXyz`（`GATE_WEB_ROOT` 临时 web 根） | `check-icons.cjs --strict` | rc≠0 且含 `缺失图标: 1` |
| `migration-txn-blocks` | 迁移文件自带 `BEGIN;`（`MIG_TXN_ROOT` 临时仓 + `--scope worktree`） | `check-migration-txn-blocks.py` | rc≠0 且含文件名 |
| `route-annotation-paths` | 注解 `path = "/wrong/orders"`，handler 实际挂 `/api/demo/orders`（`GATE_ROUTE_REPO` + `--live-csv`） | `check-route-annotation-paths.py` | rc≠0 且含 `[FIX]` |
| `api-boundary` | 前端 `apiClient.mes.get('/widgets')`，后端只注册 `/other`（三个 `GATE_*` 钩子） | `check-api-boundary.cjs` | rc≠0 且含 `widgets` |
| `schema-boundary` | 裸 `sqlx::query("... other_schema.t_demo")`（`GATE_SVC_DIR` + `GATE_SCHEMA_BOUNDARY_ALLOWLIST`） | `check-schema-boundary.cjs` | rc≠0 且含 `other_schema` |
| `error-handling` | `ApiResponse::error(format!("…{}", e))` 拼原始错误（`GATE_SVC_DIR`/`GATE_LIB_DIR`/baseline 四个钩子） | `check-error-handling.cjs --strict` | rc≠0 且含 `leak-internal-error` |
| `nullable-mapping` | 假扫描器喂「可空列 × 非 Option」（`GATE_NULLABLE_SCANNER`/`GATE_NULLABLE_CATALOG`） | `check-nullable-mapping.mjs --gate` | rc≠0 且含 `new\|...mut_probe.rs:42` |
| `axum-layer-order` | `tenant` 写在 `auth` 之后（`GATE_REPO_ROOT` 临时仓） | `check-axum-layer-order.cjs --fail-fast` | rc≠0 且含 `R1` |
| `config-sources` | `ports.env` 端口 +7 漂移（六份真相源复制到 `GATE_REPO_ROOT`） | `check-config-sources.cjs --check` | rc≠0 且含 `A:` |
| `baseline-integrity` | 临时 git 仓里回填 `20250101000000_*.sql`（版本 ≤ 锚点） | `check-baseline-integrity.mjs --json` | rc≠0 且含 `新增迁移版本必须 > 锚点` |
| `repo-tenant-nil-bind` | `sqlx::query(...).bind(Uuid::nil())` | `check-repo-tenant-nil-bind.cjs`（`GATE_REPO_ROOT`） | rc≠0 且含 `nil 租户绑定` |
| `pool-direct-system-scope` | `TenantScope::system()` + `fetch_all(&state.pool)` | `check-pool-direct-system-scope.py`（`GATE_REPO_ROOT`） | rc≠0 且含 `POOL-SYSTEM` |
| `a11y` | `IconButton` 缺 `aria-label`（`GATE_WEB_ROOT` 临时 web 根） | `check-a11y.cjs --strict --json` | rc≠0 且命中文件名 |
| `dependency-audit` | 假审计 JSON 里新增 `critical`（`GATE_AUDIT_JSON`/`GATE_AUDIT_ALLOWLIST`） | `check-dependency-audit.cjs` | rc≠0 且含 `BLOCKS` |
| `group2-services` | `plugin.yaml` 端口 9102 vs 常量 9101（`GATE_REPO_ROOT` 临时仓） | `check-group2-services.cjs` | rc≠0 且含 `不一致` |
| `glossary` | en 侧译法走样为 `Pending approval`（非白名单别名，`GATE_GLOSSARY_*` 临时目录） | `verify-glossary.cjs --strict` | rc=1 且含 `total_violations` |
| `spec-doc-placeholder` | 临时仓里删掉占位声明的 spec path（`GATE_SPEC_REPO`） | `spec-doc-placeholder-check.mjs` | rc=1 且含 `死占位` |

每个 case 同时跑一份干净输入，必须 rc=0——只红不绿是假红，同样不算通过。

## 运行

```bash
python3 scripts/ci/mutation-spot-check.py                 # 全部 case
python3 scripts/ci/mutation-spot-check.py --only=design-tokens
python3 scripts/ci/mutation-spot-check.py --json
```

已挂进 `scripts/ci/run-gate-selftests.sh`（第 97 项，约 23s，全量 97 项约 108s）。

## 覆盖面入账（第 5 道守卫，2026-12-07 追加）

抽查本身也要有账本，否则"覆盖了 8 类"只是文档里的一句话：

- `mutation-spot-check.py --covers-json` 是唯一真相，输出 `CASE_GATES`（case → 被测门禁脚本）。改抽查只改这张表，账本不另存副本。
- 账本 `gate-selftest-coverage.py` 自动把「带外部注入钩子的门禁」——源码里读 `GATE_*` / `*_ROOT` 的 `scripts/ci/check-*` 与 `scripts/audit_*.py`，再加已进抽查的「参数注入型」（`--check-file` / `--paths`）——作为分母，算出 `mutation_covered` / `mutation_missing` 写进基线。
- 两条判据都只降不增：`mutation_missing` 出现新条目即红；`mutation_covered / mutation_injectable_total` 比率下降即红（分子分母交叉乘法，避免浮点误差）。
- 现状：可注入 **21** 条、已覆盖 **21** 条、缺口 **0**。基线里 `mutation_missing` 为空，因此**任何新增带注入钩子的门禁只要没写 case，`--check` 立刻红**——覆盖面成为只升不降的硬约束，而不再是存量债账本。

效果：新增一条带 `GATE_*` 钩子的门禁却没写 case，`--check` 直接报「未被 mutation 抽查覆盖」并 FAIL——"覆盖面"从文档挪进了判据。

## env 抽查（本地通道，2026-12-07 追加）

账本里 7 条环境型门禁（`ENV_DB_GATES`）需要真实 DB，CI runner 起不了库，所以另开一条只在本地跑的通道：

```bash
python3 scripts/ci/mutation-spot-check.py --env            # DSN 默认 dbname=topems_prod
python3 scripts/ci/mutation-spot-check.py --env --dsn "dbname=topems_prod"
```

每条 env case 至少两个断言，能接假 DSN 的再加第三个：

1. **注入必红**：`--probe` 在真实库临时造违规对象（跑完自删）→ 门禁必须红且命中规则；
2. **干净库必绿**：真实库 `--check` / `--gate` 必须 rc=0；
3. **fail-closed**：给一个不存在的 DSN（或从 `PATH` 里去掉 `psql`）→ 必须红，不许「库挂了还绿」。

| case | 门禁脚本 | 注入方式 | 断言口径 |
|---|---|---|---|
| `rls-coverage` | `audit-rls-coverage.py` | 临时建裸奔表 `public._probe_rls_bare` | probe 双分支 + gate 绿 + 假 DSN 红（rc=2） |
| `migration-state` | `audit_migration_state.py` | 临时目录里放同版本、内容被改过的一条迁移（`--migrations-dir`） | 注入后 `checksum_drift=1` rc=1 + gate 绿 + 假 DSN rc=2 |
| `status-dead-columns` | `gen-status-dead-column-report.py` | 改临时副本里的判定 | probe 判红 + check 绿 + 去掉 `psql` 后 rc=2（DSN 固定 topems_prod） |
| `status-legacy-schema` | `audit-legacy-schema.py` | 临时建废弃表 `_deprecated_probe` | probe 判红 + check 绿 + 假 DSN 红 |
| `status-default-conflict` | `audit-status-default-conflict.py` | 临时建 `status DEFAULT 'zzz'` 表 | probe 判红 + check 绿 + 假 DSN 红 |
| `resource-read-gaps` | `audit-resource-read-gaps.py` | 临时建缺 create 权限的资源 | probe 双分支 + gate 绿 + 假 DSN 红 |
| `plugin-token-enforce` | `audit-plugin-token-enforce.py` | 离线结构检查，`--probe` 自带注入 | probe 有效 + `--readiness` 绿 |

第 3 条的来历是顺手修出来的真 bug：`audit-rls-coverage.py --gate --dsn` 连库失败时此前打 `SKIP` 并 `return 0`，等于库挂了门禁照样通过，现在改成 `ERROR` + `return 2`。

账本新增 `env_mutation_covered / env_mutation_injectable_total / env_mutation_missing`，分母 = `ENV_DB_GATES` 对应的审计脚本，同样只降不增；`--env` 不进 runner（无库环境会误红），当前 **7/7**，缺口 0。

前置条件：本机开发库必须与迁移账本一致（`audit_migration_state.py --gate --dsn "dbname=topems_prod"` rc=0），否则 `migration-state` 这条会真红。库不干净时先按 `docs/database/local-db-alignment-2026-12-07.md` 对齐。

`migration-state` 自 2026-12-22 起另有**离线自证**：`python3 scripts/audit_migration_state.py --selftest`（不连库），逐条断言 I3 登记判定的 5 种边界——有效放行、过期重判红、缺 ticket / expires 非 ISO 日期按未登记判红、到期当天仍有效、到期次日失效——并体检真实登记表 `scripts/ci/migration-checksum-drift-allow.json` 每条字段齐全。注入用例的 rc=1 语义不变（未登记版本被改仍判红）。

### env-only 自证入账

这 7 条门禁在账本里**不是「无自证」**，而是 **env-only 自证**：`gate ∈ ENV_DB_GATES` 且它的脚本已被 `ENV_CASES` 覆盖 → `covered=True` + `env_only=True`，执行点是本机 `--env` 通道而不是 runner。所以 pre-push 覆盖从 60/67 走到 **67/67**，runner 仍是 97 项（CI 无库，不跑 env 项）。

守卫三条，缺一不可：

1. `uncovered_gates` 基线已清空——新增一条没有自证的门禁即红；
2. `env_only_gates` 基线冻结且「只许不丢」——某条 env case 被删或改名、或脚本移出 `ENV_DB_GATES`，该 gate 的自证消失即红；
3. 账本 `--selftest` 断言 `env_only_gates` 必须等于 `ENV_DB_GATES` 全集——新增一条 env 型门禁却没接 env 抽查，账本自证直接失败。
4. **case 强度**（2026-12-07 追加）：账本 `--selftest` 用 AST 逐个体检 **两类 case** 函数（`case_*` 23 条与 `env_case_*` 7 条），要求每个函数体至少 2 处 `returncode` 比较、有真实 `run(...)` 调用，且函数数量与登记表（`CASES`/`CASE_GATES`、`ENV_DB_GATES`）对齐——挡住把 case 写成 `return (..., True, True, "")`、让覆盖面变成空壳的退化。实测反证：分别把 `case_a11y` 与 `env_case_plugin_token_enforce` 改成恒真返回，账本自证都在当场 FAIL 并点名该函数。

### 批次收尾一键验证

这四层分散在四个入口，单跑一个都会漏（最常见的漏法就是只跑 runner，把 env 通道和账本自证落下）：

```bash
bash scripts/ci/local-batch-verify.sh                 # 迁移基线 → 账本 check/selftest → env 抽查 → 97 项 runner
bash scripts/ci/local-batch-verify.sh --skip-runner   # 只跑需要库的前三层（约 30s）
```

任一步失败即 `rc=1`，`[local-batch] FAIL` 会点名哪一层没过。它**不挂** pre-push / CI（需要真实库），因此也不进覆盖率分母。

## 如何补下一批 case

1. 选一个「有独立可注入入口」的门禁：`--check-file` / `--paths` / `GATE_*_ROOT` / `*_ROOT` 等环境钩子优先。
2. 写一个 `case_*()`：坏输入 → 跑门禁 → 断言 rc≠0 **且**命中具体规则 id（不是只判 rc）；再跑干净输入 → 断言 rc=0。
3. 注册进 `CASES`，**并在 `CASE_GATES` 里登记被测门禁脚本**（账本靠它算覆盖面，漏登即红）。两者不同步时脚本自身会以 rc=1 拒绝运行。禁止改真实仓文件（加钩子除外），禁止改门禁判据本身。

## 边界与注意

- 夹具一律 `tempfile`；`hardcoded-passwords` 的 `--paths` 按 ROOT 解析，夹具落在 `scripts/ci/.mutation-probe/`，`finally` 必删，跑完 `git status` 必须干净。
- 不改门禁脚本，避免工作树污染与「mutation 打到测试自身」的假阳性。
- 本层是**抽样**，不是全量：96 项逐项定制注入成本过高，按季度轮换、每批 2–4 项（env 通道单独计账），重点覆盖「可注入 + 高价值」的门禁（安全 / 迁移 / 前端约束 / 菜单一致性）。
- 抽查失败意味着：门禁在真实坏输入下不红 → 先修门禁判据，再把 case 改为期望红；若 input 本身不构成违规，调 case 而不是调期望。
