# AGENTS.md — TOPEMS 仓库协作入口

Rust 模块化单体（Cargo workspace 43 个 crate，`svc/` 下 28 个服务）+ React 19 pnpm 单体仓（`apps/web`、`apps/mobile`、`apps/desktop`、`packages/*`）。

本文件给所有 AI 编码工具和自动化代理用，只回答三件事：去哪查、跑什么命令、什么不能碰。细则以 `docs/` 为准。

## 先读这三份

- `docs/architecture/modular-monolith-design.md` — 7 个模块组（core / erp / finance / crm / wms / advanced / ai）的边界与归属。
- `docs/developer/git-workflow.md` — 分支、提交、审查、发布。
- `scripts/ci/ledger-meta.json` — 每个账本的 owner、复核日期、失效与核销规则。

## 环境前提

- Rust 由 `rust-toolchain.toml` 锁定 nightly-2026-07-01，不要切回其他工具链（Homebrew rust 已废弃）。
- `.cargo/config.toml` 已配 sccache（`rustc-wrapper`）、sparse registry、`target-dir=target`、`SQLX_OFFLINE=true`。改这几项前先读文件内的注释，都是踩过坑的结果。
- 前端 `pnpm@9.15.9`，工作区定义见根 `package.json`。
- **新拉的 worktree 没有依赖，前端门禁会假红**：`git worktree add` 出来的目录不带 `node_modules`，也不带 `packages/*/dist`（构建产物不入库），直接 `pnpm --filter topems-portal typecheck` 会得到成百条 `TS7006 implicitly has an 'any' type` / `TS2307 Cannot find module`——原因是依赖与生成物缺失，不是代码问题。要么在该 worktree 里 `pnpm install`（并构建 `packages/*`），要么把主仓的 `node_modules`、`packages/*/node_modules`、`packages/*/dist` 链/拷进去；判绿以依赖完整的那份工作区为准（本机主仓 `/Users/air/TOPEMS` 有完整依赖）。
- **worktree 别放 `/tmp`**：本机 `/tmp` 会被系统清理（2026-12-31 实测：三个 `/tmp` worktree 连同未提交改动一起消失，只剩已推送的提交）。放 `~/.cache/<name>`，并保持「先推送、再依赖本地目录」的习惯。
- **主仓 `/Users/air/TOPEMS` 是共享工作区，默认只读**：同一目录会被多个 agent 会话同时使用（2027-01-02 实测：一条会话收尾时跑 `git checkout -- .`，另一条会话已把 HEAD 切到自己的分支；只差几秒就会丢别人的未提交改动）。改动一律在 `~/.cache/<name>` 的独立 worktree 里做；**不要**在主仓 `checkout` / `switch` / `stash` / `checkout -- .` / `reset`；删 worktree 前先 `git status`，`--force` 只用于自己建的那份；判断「合没合进 main」用 `git show origin/main:<path>` / `git log origin/main` / `gh pr view <n>`，不要看工作区文件（HEAD 可能挂着别人的分支）。细则与取证方法见 `docs/developer/git-workflow.md` 的「共享工作区：主仓只读」。
- 数据库默认离线。需要连库时显式 `SQLX_OFFLINE=false`，且只连测试库（`TEST_DATABASE_URL`）；DSN 指向 `*_prod` 一律拒绝。
- `.github/workflows/` 的写入只走 SSH push（`git push`），不走 token 的 API/HTTPS：缺 `workflow` scope 时 GitHub 对这类文件统一返回 404，会把真实原因藏起来。远端是否可达先实测（`git ls-remote origin HEAD` / `gh api rate_limit`）再下结论，不要凭一次失败断言「不可达」。
- **本机（`air`）的 GitHub 身份是协作账号 `topmap163`**：gh 活跃账号 `topmap163`（`paulwy` 虽已登录但 inactive），SSH 私钥 `~/.ssh/id_ed25519_topmap163_v2`（`github.com` 经 `ssh.github.com` 转发，仓库 `core.sshCommand` 已固定该私钥），提交身份 `topmap163 <topmap163@users.noreply.github.com>`。对 `paulwy/TOPEMS` 有 push、无 admin（改不了分支保护）；token 含 `workflow` scope，`paulwy` 的不含。本机没有 paulwy 私钥；`require_last_push_approval` 已于 2026-12-30 关闭，推送身份不再卡审批，但 author/committer 会进 blame，所以同步 main 仍按分支作者身份走（见 `docs/developer/git-workflow.md`）。反向同理：`topmap163` 的分支不要在 xingzhai 上用 `paulwy` 身份合并 main 后推送；同步 main 统一走 `bash scripts/dev/sync-main.sh`（身份不符直接拒）。

## 命令粒度：默认窄，全量只在合并前

| 场景 | 用 | 不要用 |
|------|----|--------|
| 编译单个 crate | `cargo check -p <crate>` | `cargo check --workspace` |
| 测试单个 crate | `cargo nextest run -p <crate>` | `cargo test --workspace` |
| 单个前端包 | `pnpm --filter <pkg> typecheck` / `build` | `pnpm -r build` |
| 全量 Rust（合前） | `npm run verify:rust-full` | — |
| 全量前端（合前） | `npm run verify:web-full` | — |
| 两者并行 | `npm run verify:full`（日志在 `target/verify-full/`） | — |

`package.json` 里还有 changed-only 入口（`check:error-handling:changed`、`check:design-tokens:ci`），只改局部代码时优先用它们。

`-p` 后面写的是**包名**不是目录名（`svc/unified-core` 的包名是 `topems-unified-core`）。脚本按目录定位 crate 时用 `scripts/lib/crate-pkg.sh` 的 `crate_pkg_name`，规则见 `docs/developer/standards/cargo-package-name-usage.md`；写错由 `scripts/ci/check-cargo-pkg-names.py`（Gate CPN）在 pre-commit 拦。

sccache 命中率掉下来先查 `sccache --show-stats`，通常是 dev/release profile 产物混叠，按 profile 清旧产物，不要整目录删 `target/`。

## 门禁：`lefthook.yml` 是唯一事实来源

- 条数以 `lefthook.yml` 实数为准（文档里不要写死数字）：`grep -c "^    [a-z].*:$" lefthook.yml` 只是粗估，权威入口是 `bash scripts/ci/gen-gate-index.py` 生成的 `docs/ci/gate-index.md`。
- 一次看全貌、允许失败跑完：`python3 scripts/ci/run-gate-board.py --json /tmp/gb.json --md /tmp/gb.md`；先摸底加 `--skip-heavy`。
- 判定语义：PASS=退出码 0，FAIL≠0，SKIP=条目自带开关，TIMEOUT=超时。**SKIP 不算红，但也不等于跑过。**
- 按标签定位脚本：读 `docs/ci/gate-index.md`（由 `scripts/ci/gen-gate-index.py` 从 `lefthook.yml` 生成，按 hook + tag 分组，勿手改）；需要现查时 `grep -n "tags:" -A2 lefthook.yml`。

按域速查（代表性脚本，非全量）：

- 迁移 / 台账：`check-migration-order.py`、`check-manifest-yaml.py`、`gen-manifest.sh --check`、`check-migration-immutability.py`、`check-migration-txn-blocks.py`、`check-destructive-sql.mjs`、`check-ledger-ddl-drift.sh`
- RLS / 权限：`scripts/audit-rls-coverage.py`、`check-rls-grant-context.cjs`、`check-rls-policy-shape.sh`、`check-menu-permission-codes.mjs`、`check-iam-legacy-rbac.py`、`audit-fe-permission-codes.mjs`
- 租户隔离：`check-tenant-context.cjs`、`check-real-module-tenant-middleware.mjs`、`check-repo-tenant-nil-bind.cjs`、`check-tenant-integrity.mjs`
- API / OpenAPI 契约：`check-api-coverage.cjs`、`check-openapi-coverage.cjs`、`check-route-annotation-paths.py`、`api-contract.mjs`、`auto-insert-utoipa-permission.cjs`
- 前端：`check-design-tokens.cjs`、`check-i18n.cjs`、`check-icons.cjs`、`check-nav-route.cjs`
- 代码卫生：`check-error-handling.cjs`、`check-empty-handlers.mjs`、`check-dead-table-references.mjs`、`check-silent-fallback.mjs`、`check-axum-layer-order.cjs`
- 安全：`check-gitleaks-full.sh`、`check-sensitive-info.sh`、`check-hardcoded-passwords.mjs`、`check-no-prod-dsn-defaults.sh`

## 门禁红了怎么办：先判口径，再判代码

- **同一条红只开一个 PR（占用协议）**：动手前先 `gh pr list --state open --limit 200 --json number,title,headRefName,files --jq '.[] | select(.title|test("<门禁名>"))'`，再看最近 10 次合并提交是否已修同一处（`git log --oneline -10 -- <文件>`）。已被别人在改的，就去评论/等，不要平行开分支——2026-12-09 一次 clippy+基线修复开了两个同内容 PR，白跑一轮 CI 还占了一个合并号。同一条红重复开分支同理。
- **改动之前先跑 `bash scripts/dev/preflight.sh`**：按改动面挑「分钟级、只读、不连库」的门禁（`--rust` 加 fmt/clippy，`--web` 加 typecheck，`--full` 加迁移漂移）。红在本地，比红在 CI 便宜一个数量级。
- **同一条红由两条门禁互相矛盾产生**（例如 `perm-codegen` 说「文件少一条」、`perm-3way` 说「前端多一条」），先假定判据本身错了：修生成器/口径，不许挑一边迁就，更不许改基线或 allowlist 换绿。
- **生成器不许按「形态」猜结构**：解析 `core_permissions` 这类 INSERT 认列清单，按列名取 `code` 列，不依赖列序；解析不出列清单或 `VALUES` 必须回退旧逻辑，并在 `--selftest` 里反证至少三条：列序变化仍取对列、字面量含逗号/转义引号不串列、解析失败必须回退而不是静默漏项。
- **缺库不等于放行**：有合规非生产库就跑真门禁；确实没有时，`LEFTHOOK_EXCLUDE` 只排「脚本自身拒绝对生产库运行」（如 `check-rls-permissions.cjs`）或「本机确无该库」的条目，并在 PR 正文逐条给等价证据：只读事务试跑（`BEGIN; \i <file>; ROLLBACK;`，回滚后确认数据未变）、对应静态门禁结果、CI 里真正跑它的 job。这不是 `--no-verify`。
- **`SKIP` 要能落地**：环境型门禁写明在哪台机器 / 哪个 lane 上真跑过；写不出就是没跑过，不算绿。

## 派生资产：代码先走必红

`bash scripts/ci/regen-derived.sh` 只读巡检，有漂移退 1 并告诉你该跑哪条 `--write`。

- `--write`：重生 checksums/manifest 等机械资产 + 模块服务映射。
- `--with-openapi`：连 OpenAPI spec 一起刷，走 `cargo run -p topems-server --bin openapi-gen`，分钟级。
- 单点入口：`regen-assets.sh`（checksums / manifest / RLS 快照 / 状态词基线）、`generate-module-service-map.mjs`、`scripts/openapi/generate.sh`。

改路由或改模块归属后，先跑这一步，再提交。否则 `openapi-gate`、`manifest-drift`、`module-service-map` 三处会一起红。

**main 的必过 check 是两条：`ci-fast` 与 `Heavy Verdict · 长跑汇总`，都由 ruleset `main-protect` 定义**（2026-12-31 把 `Heavy Verdict` 设回 required；12-30~12-31 中间有过一段只剩 `ci-fast` 的漂移窗口，当时重活红不拦合并）。 `ci-fast` 是 `ci.yml` 最后一个汇总 job，只汇总 `changes` / `shellcheck` / `config-registry-gate` / `changelog-gate` / 前端 lint·i18n·令牌 / axum·错误处理·静默兜底·status-provenance / `gate-selftest` / `environment-check` 这些分钟级门禁，外加 `migration validate --check` 与 `gen-manifest.sh --check`（派生漂移在合并前就拦）。重活（cargo-check/test/coverage、db-tests、前端 build、migration drill）照常在 PR 与 main 上跑，但**不逐条进 required**——只通过 `Heavy Verdict` 这一个汇总口进；逐条设必过等于把合并卡成小时级。`Heavy Verdict` 会把被 cancel 的重活判红，所以撞 `timeout-minutes` 或 runner 抖动的 run 要 rerun 到真绿，而不是当成「跳过」。

required 集合、审批参数由 **ruleset `main-protect`（#28758341）** 定义。经典分支保护已整体收进 ruleset，`branches/main/protection` 现在返回 **404**，不要再拿它当口径；要改先读 `gh api repos/paulwy/TOPEMS/rulesets/28758341`。审批侧仍生效的三条：任何 push 都作废已有批准（`dismiss_stale_reviews_on_push`）、PR 作者不能批自己的 PR（平台硬规则）、request-changes 不会因新推送消失；`require_last_push_approval` 已于 2026-12-30 关闭（变更记录见 `docs/developer/git-workflow.md`）。**改动顺序固定**：先把带该 job 的 PR 合进 main，再设 required；反序会让所有 PR 卡在「这条 check 在 main 上还从未出现」的窗口里。

## 迁移变更五步

**先分配版本号，不要手排时间戳**：`bash scripts/migration/new.sh <slug>` 取「磁盘最大值 / 当前时间」的较大者并原子占位，直接产出 `database/migrations/<14 位>_<slug>.sql`。手排必撞车——2026-12-09 菜单回填就与 #1124 撞在 `20261209230000`，靠改号 + 重生 checksums 才收场。

1. `bash scripts/migration/validate.sh --check` — 只读判漂移。**不要用默认模式**，它会重写 `checksums.txt` 给当前磁盘内容背书。
2. 在 `database/migration_manifest.yaml` 人工补条目（`why_deferred` / `evidence` 这类业务语义字段脚本不会生成，`--force --write` 会洗掉它们）。
3. `bash scripts/ci/regen-assets.sh --write` — 补 checksums 与机械登记。
4. `bash scripts/ci/regen-derived.sh` 复核；`manifest-drift`、`migration-order`、`migration-txn-blocks` 必须绿。
5. 新增表或新增 `status` 列时补四件套：checksums → manifest 的 `effect`/`destructive_scan` → `docs/database/status-check-catalog.json`（`node scripts/ci/dump-status-checks.mjs`）→ `packages/shared-types/src/status-registry.generated.ts`（`node scripts/gen-status-registry.mjs --write`）。漏最后两件会在 `status-catalog` / `status-enum` 上被拦。catalog 只补本次涉及的表，不做全库重生，避免把他人的库漂移混进自己的 PR。

## 巡检

`bash scripts/ci/patrol-migration-drift.sh`，建议 30 分钟一次。输出契约：`PATROL_RESULT=GREEN|RED|ERROR` 对应退出码 `0|1|3`。**ERROR（DB-UNREACHABLE）表示库连不上，不是 RED，不得记成插队迁移。**

## 禁止

- 为了让门禁变绿去改基线或 allowlist。核销必须走 `ledger-meta.json` 的规则：下调计数 + 手写更新 `reviewed_at`（脚本自动刷写等于取消复核）。
- 在本机重复跑全量编译或全量 e2e；全量 e2e 由 self-hosted runner 承担。
- 把 `*_prod` DSN 传给任何 check / test 脚本。
- 删除迁移、回滚、发布脚本而不登记理由（`check-migration-deletion.py` 会拦，理由写进 allowlist）。
- 用正则做结构性批量改写（死代码摘除、注解补登、错误处理注入）。用 ast-grep 按语法结构改，正则一定误伤。
- 实体层用 `f64` 承载金额（金额全链 `Decimal`；比率/分数/概率/阈值才用 `f64`，见 `docs/developer/standards/money-type-convention.md`）。

## 服务启停

`./scripts/topems.sh start|stop|status|restart|logs|build <服务>`；批量 `start-all` / `stop-all`。前端开发 `pnpm dev` 走 `scripts/start-local.sh`。

## 文档导航

架构 `docs/architecture/`；规范 `docs/developer/standards/`（日期 `date-type-convention.md`、金额 `money-type-convention.md`）；质量快照 `docs/quality/facts-latest.json`（`npm run facts:check`）；API `docs/api/`；审计与看板产物 `docs/audit/<年-月>/`；仓库清单 `node scripts/generate-inventory.mjs --json`（不落盘，避免合并期漂移）。

## 提交前自检

1. `bash scripts/dev/preflight.sh`（改动面自动挑门禁；Rust 改动加 `--rust`，前端改动加 `--web`），再 `npm run lint` + `pnpm typecheck`（只跑改动面）。
2. 与改动相关的 changed-only 门禁。
3. `python3 scripts/ci/run-gate-board.py --skip-heavy`，红了先修，不要 `--no-verify`。
4. 迁移或派生资产有改动 → 先 `regen-derived.sh` 复核。
5. 用 `--no-verify` 推送前，必须单独跑一次 `bash scripts/ci/check-cargo-fmt.sh`（全仓口径）。`--no-verify` 会跳过 lefthook 的增量 fmt 检查，而 CI 的 `cargo fmt --check --all` 不是 required check，漏跑的格式违规会直接落进 main。
6. nullable 批次（`check-nullable-mapping.mjs --write-baseline` 收棘轮）收尾固定跑一次 `cargo fmt --all` 再提交：每批要改十几处 `Option` 解码，漏跑就会以一个独立的 fmt PR 回流。
