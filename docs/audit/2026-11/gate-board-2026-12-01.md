# 门禁看板（pre-push 52 条全量复跑 · 当轮快照）

> 条数口径：本表是 2026-12-01 当轮复跑的**快照**，当时 pre-push 为 52 条。
> 其后新增第 53 条 `migration-order`（§8.4）、第 54 条 `migration-txn-blocks`（§8.7）、第 55 条 `shell-pipefail-grepq`（§8.8）、第 56 条 `status-code-write-align`（§8.16），本表未重跑，条数不回填。
> 状态变化：`migration-drill-anchor` 转绿（原 FAIL 归因有误，§8.7）；`ledger-ddl-drift`、`migration-insert-shape` 两条 SKIP 是**假 SKIP**——`pipefail + git | grep -q` 恒失败，修后真跑均 PASS（§8.8）。

> 2026-12-01 00:5x CST 复跑；HEAD 为 scm 请求事务收敛 + clippy/fmt/shellcheck 收口之后的提交。
> 复跑方式：`TOPEMS_AUDIT_DSN="dbname=topems_prod" python3 scripts/ci/run-gate-board.py`
> （lefthook 只在第一条红处中止，这里允许失败继续跑完，才能看到「当前 HEAD 到底红几条」）。

## 为什么会有这张表

审计收尾阶段要回答的不是「门禁有没有红」，而是**「红的每条归谁」**。22 条 DB 门禁在无 `DATABASE_URL`
时会自打印 SKIP，看起来全绿；实际带 DSN 复跑后，真正暴露的只有 5 条，且没有一条属于本轮改造。

## 结果

摘要：**FAIL 5 / PASS 43 / SKIP 4**

| # | 门禁 | 结果 | 用时(s) | 失败尾部 |
|---|---|---|---|---|
| 1 | `shellcheck-workspace` | PASS | 14.9 | ✅ [shellcheck] 179 个脚本 0 告警 0 语法错误 |
| 2 | `design-tokens-all` | PASS | 0.9 | ✅ 扫描完成 |
| 3 | `token-layer-conflicts` | PASS | 0.0 | [Gate TOKEN-LAYERS] PASS：冲突 22 ≤ 基线 22 |
| 4 | `menu-db-verify` | PASS | 0.4 | [GATE] PASS: 菜单前端↔DB 基线与运行时一致 |
| 5 | `migration-state-db` | PASS | 0.2 | [GATE] PASS: 迁移基线一致（无重复版本、无 checksum 漂移） |
| 6 | `perm-3way-db` | FAIL | 0.4 |   处理：注解改成库里真码，或（确属新能力）补迁移 seed 权限；若确认是历史遗留可 --update-annotation-baseline 播种。 |
| 7 | `portal-coverage` | PASS | 0.2 | [C2][Gate] PASS：未接 355 个（基线 355，本次已接 0 个） |
| 8 | `auth-cookie-hardening` | PASS | 0.3 |   （WARN 不阻断：1 条事实记录） |
| 9 | `public-write-routes` | PASS | 0.2 | [Gate PUBLIC-WRITE] PASS：无鉴权层无未登记的写路由（已登记 2 条） |
| 10 | `fe-permission-codes` | PASS | 0.2 | [Gate FE-PERM-CODES] PASS：前端权限判断无悬空码（库 1192 码，已登记豁免 0 条） |
| 11 | `status-evidence` | PASS | 0.3 | [evidence] PASS 文档中的代码证据仍全部成立 |
| 12 | `status-liveness` | PASS | 0.9 | [liveness] PASS untouched 0 张仍零提及 |
| 13 | `status-candidates` | PASS | 0.1 | [candidates] PASS 候选 37 列与 evidence 一致 |
| 14 | `status-flow` | PASS | 5.1 | [flow-design] PASS 56 列 / 25 条边与代码一致 |
| 15 | `status-undecided` | PASS | 27.0 | [undecided] PASS 11 列仍无人定义 |
| 16 | `status-frozen` | PASS | 0.0 | [frozen] PASS 11 列与快照一致、前提仍成立 |
| 17 | `status-sibling` | PASS | 0.0 | [sibling] PASS 69 列，分类 {'none': 56, 'upgrade_flow': 11, 'inherit_subject': 2} |
| 18 | `status-scope` | PASS | 0.0 | [scope] PASS 34 列，分层 {'internal': 30, 'page_pending': 4} |
| 19 | `status-confirm` | PASS | 0.0 | [confirm] PASS 0 列待业务确认 |
| 20 | `status-input` | PASS | 0.2 | [input] PASS 30 列，{'insert_only': 14, 'none': 8, 'handler': 8} |
| 21 | `status-parity` | PASS | 0.1 | [parity] PASS 6 对；允许的已知不一致 0 条 |
| 22 | `status-apply` | PASS | 0.7 | [apply] PASS G 批迁移覆盖候选 9 列 |
| 23 | `status-closure` | PASS | 1.1 | [flow-closure] PASS 12 列（闭合 6） |
| 24 | `status-dead-columns` | PASS | 3.2 | [dead-columns] PASS 20 列判定未漂移 |
| 25 | `status-legacy-schema` | PASS | 0.4 | [legacy-schema] PASS 归档表 58 张全空；plugin_* 只剩 plugin_finance；lims 在役旧表 3 张 |
| 26 | `status-default-conflict` | PASS | 0.1 | [status-default-conflict] PASS 所有状态列默认值都落在自己的约束内 |
| 27 | `resource-read-gaps` | PASS | 0.1 | [Gate RESOURCE-READ] PASS：write-only 资源 0 个 |
| 28 | `status-vocab` | PASS | 0.6 | [status-vocab][Gate] PASS：状态字面量未超出基线（前端 484 值 / 后端 444 值） |
| 29 | `shadow-copies` | PASS | 0.1 | [Gate SHADOW] PASS：无影子副本复活 |
| 30 | `rls-coverage` | PASS | 0.3 | [Gate RLS-COVERAGE] PASS：L1 裸奔 0 张（基线 0）；allow_all 6 张均已登记；空上下文放行 3 张均已登记 |
| 31 | `docker-build-context` | PASS | 0.0 | [OK] patch path 依赖 vendor/rsa 均已进入 3 个 Docker 构建上下文 |
| 32 | `module-write-parity` | PASS | 0.0 | [module-write-parity] checked=14 failures=0 |
| 33 | `search-path-env` | PASS | 0.5 | [search-path-env] OK 扫描 2078 个 Rust 文件，SEARCH_PATH 环境读写 0 处 |
| 34 | `test-ignore-reason` | PASS | 0.3 | [ignore-reason] OK 扫描 2078 个 Rust 文件，裸 #[ignore] 0 处（已有原因 471 处） |
| 35 | `rust-audit-invariants` | PASS | 2.9 | [OK] 4 组不变量成立：sqlite-off / no-ecdsa / rsa-vendored / registry-sync |
| 36 | `gitleaks-full` | PASS | 21.2 | [90m12:53AM[0m [32mINF[0m [1mno leaks found[0m |
| 37 | `migration-drill-anchor` | FAIL | 1.8 |             permission denied to create extension）；该限制与门禁判定无关，需 DBA 侧解决。 |
| 38 | `config-consistency` | PASS | 0.0 | ✅ 配置一致性校验通过：services.yaml 29 服务 ↔ ports.env 38 项 ↔ nginx upstream 8099 2 份 conf ↔ 监听地址默认回环（nginx 直代 2 份 conf） ↔ env 凭据口径 |
| 39 | `schema-defense-check` | PASS | 0.4 | schema-defense: PASS（errors=0 warnings=0） |
| 40 | `ledger-ddl-drift` | SKIP | 0.1 | [32m[Gate DRIFT] SKIP[0m 本次推送未涉及迁移/结构相关路径（database/migrations\|baseline\|checksums\|scripts/migration\|断言清单） |
| 41 | `manifest-drift` | FAIL | 4.6 |   20261202000025  database/migrations/20261202000025_archive_unimplemented_portal_tables.sql |
| 42 | `migration-insert-shape` | SKIP | 0.1 | [32m[Gate INSERT] SKIP[0m 本次推送未涉及迁移文件（database/migrations\|svc/*/migrations\|migrations） |
| 43 | `cargo-check-workspace` | FAIL | 6.3 |    注：若本地有未提交改动，先 git stash 再 rebase，完成后 git stash pop。 |
| 44 | `cargo-fmt-check` | FAIL | 7.1 |  } |
| 45 | `cargo-clippy-workspace` | PASS | 0.9 |     Finished `dev` profile [optimized + debuginfo] target(s) in 0.62s |
| 46 | `cargo-test-workspace` | SKIP | 0.0 |   需要测试时：TOPEMS_PUSH_TEST=1 git push  或  bash scripts/dev/run-local-gates.sh --rust |
| 47 | `domain-probe` | SKIP | 0.0 | [33m[Gate DP] SKIP[0m domain-probe（需部署机手动执行：bash scripts/dev/domain-probe.sh；CI 未接入） |
| 48 | `decode-contract` | PASS | 1.4 | [32m[Gate DC] OK[0m 已用 scripts/ci/data/prod_cols.psv 完成解码契约扫描（report-only；high 命中需人工复核）。 |
| 49 | `frontend-mock-fallback` | PASS | 0.0 |  |
| 50 | `wms-lock-budget` | PASS | 14.1 | [bench] long: pgbench -n -M prepared -c 20 -j 8 -t 3000 -f /var/folders/2q/6603lqfn2257_1b9fr48hskm0000gn/T/wms_gate_vva |
| 51 | `wms-post-commit-publish` | PASS | 0.1 | [Gate WMS-POST-COMMIT-PUBLISH] PASS |
| 52 | `plugin-token-enforce` | PASS | 0.1 | [Gate PLUGIN-TOKEN] PASS |

## 5 条红的归因

| 门禁 | 现象 | 归因 | 处置 |
|---|---|---|---|
| `perm-3way-db` | OpenAPI 注解新增 1 个库里没有的权限码 `unified-core:flow:template:write` | 他人 staged 的 `svc/unified-core/src/modules/flow/template.rs` | 不改：注解与 seed 由该改动作者一并提交 |
| `manifest-drift` | 68 条漂移（registered 342 / disk 937，missing_on_disk 30、unregistered_pending 38） | 其中 3 条是他人未应用的迁移（`20261201120000/130000/140000`） | 暂不 `gen-manifest.sh`：现在重写会把他人工地未提交的迁移登记进 manifest |
| `cargo-fmt-check` | 92 处 `Diff in` | 全部落在 `lib/shared-auth/src/auth.rs`、`svc/ai/**`、`svc/communication/**`、`svc/erp/addressbook*`、`svc/server/**`、`svc/unified-core/**`——均为他人未提交文件 | 本轮已把自己动过的 10 个 Rust 文件 fmt 干净（提交 `7fde7289b`）|
| `cargo-check-workspace` | `check-stale-base.sh` 判定分支落后 origin/main | 本地大量提交未推送（push 前必然存在） | 属工作流态，不是代码问题；推送后自然消失 |
| `migration-drill-anchor` | ~~`validate.sh` 失败~~ **已转绿（2026-12-01）** | 原归因（快照含 `CREATE EXTENSION`、非特权角色恢复不了）**是错的**：真正原因是演练角色 `topems_test_runner` 缺 `LOGIN`，第一步连库就 FATAL，后面 6 步一步未跑。修好 LOGIN 后依次暴露：11 条迁移自带 BEGIN/COMMIT（进 allowlist + 新增第 54 条门禁）、RLS 快照落后 14 张表（重出并 review） | 现 `drill:anchor` PASS 267s（anchor=20261117235500，6/6 步）。详见清单 §8.7、审计报告续三十三 |

## 本轮已消掉的红（对照上一轮 18 条）

- `shellcheck-workspace`：`install-release.sh` SC2034（未用循环变量）→ `for _ in`，179 脚本 0 告警。
- `cargo-clippy-workspace`：scm 24 条 `as_conversions` / `cast_*` → try_from/from + 两处函数级 allow。
- `status-flow` / `status-input`：写入点漂移（G 批在 `lims/test_method.rs` 加行）→ `--write` 重出，56 列 / 30 列。
- `menu-db-verify` / `migration-state-db` / `resource-read-gaps` / `shadow-copies` / `rls-coverage`：
  此前看板显示 FAIL 是因为没有 DSN 时命令被 shell 解析坏；带 `TOPEMS_AUDIT_DSN` 复跑**全部 PASS**。
- `cargo-test-workspace` / `domain-probe`：门禁自带开关默认 SKIP（push 链路已把 cargo test 移出）。
- `decode-contract` / `frontend-mock-fallback`：同样属看板首轮的压平缺陷，修 runner 后 PASS。

## 复跑

```bash
# 全量（带库，约 4 分钟）
TOPEMS_AUDIT_DSN="dbname=topems_prod" python3 scripts/ci/run-gate-board.py

# 只跑静态那批，跳过 cargo/gitleaks/演练
python3 scripts/ci/run-gate-board.py --skip-heavy

# 单条
python3 scripts/ci/run-gate-board.py --only status-
```

## 第 56 条 `status-code-write-align`（2026-12-01）

值域闭合的第四面：代码写进去的值必须落在该列 CHECK 的允许集内。前三面（CHECK 存在 / 默认值合法 / 前后端一致）都绿，接口照样可能 500——本轮就检出 4 列（详见 §8.16）。

- 判据：`scripts/audit-status-code-vs-check.py`，复用 `audit-status-flow-closure.py` 的读写判定与语句归属，归属必须带 schema（`erp.suppliers` 与 `srm.suppliers` 同名不同表）。
- 自证：`--probe` 双分支——越界写必须命中，合规写必须放行，0.1s。
- glob 限定 `svc/**/*.rs`、`database/migrations/**sc**`、脚本自身；无 DSN 时 SKIP（与 `resource-read-gaps` 同口径）。
- 当前实测：108 约束 / 107 组写入值（SET 75 + INSERT 32）/ 越界 0，PASS 0.7s。
